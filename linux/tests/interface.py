#!/usr/bin/env python3
"""Pilote la vraie fenêtre de RARAR, comme un utilisateur et comme un lecteur d'écran.

Sur un écran virtuel, sans rien toucher aux réglages de la session :
    dbus-run-session -- xvfb-run -a -s "-screen 0 1500x740x24" python3 linux/tests/interface.py PROGRAMME [CAPTURES]
"""

import json
import os
import pathlib
import re
import subprocess
import sys
import tempfile
import time
import zipfile

program = [os.path.abspath(sys.argv[1])]
captures = pathlib.Path(sys.argv[2] if len(sys.argv) > 2 else "captures").absolute()
captures.mkdir(parents=True, exist_ok=True)
place = tempfile.TemporaryDirectory(prefix="rarar-essai-")
root = pathlib.Path(place.name)
for name in ("CONFIG", "CACHE", "DATA"):
    os.environ[f"XDG_{name}_HOME"] = str(root / name.lower())
os.environ.update(GDK_BACKEND="x11", GSK_RENDERER="cairo", GTK_A11Y="atspi", LANG="C.UTF-8", LC_ALL="C.UTF-8")
os.environ.pop("WAYLAND_DISPLAY", None)

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi

PASSWORD = "clé d’essai"
settings = root / "config/rarar/reglages.json"


def write_settings(**values):
    settings.parent.mkdir(parents=True, exist_ok=True)
    settings.write_text(json.dumps({"reveal_when_done": False, **values}))


def tree(node):
    """Tous les éléments visibles. Un élément peut disparaître pendant la lecture."""
    try:
        if node is None or not node.get_state_set().contains(Atspi.StateType.SHOWING):
            return
        yield node
        for i in range(node.get_child_count()):
            yield from tree(node.get_child_at_index(i))
    except gi.repository.GLib.Error:
        return


def window(name="rarar-gtk"):
    desktop = Atspi.get_desktop(0)
    for i in range(desktop.get_child_count()):
        app = desktop.get_child_at_index(i)
        if app and app.get_name() in (name, "RARAR"):
            for j in range(app.get_child_count()):
                yield from tree(app.get_child_at_index(j))


def texts():
    found = []
    for node in window():
        try:
            found.append(node.get_name() or "")
            if node.get_role() in (Atspi.Role.TEXT, Atspi.Role.ENTRY) and node.get_text_iface():
                found.append(Atspi.Text.get_text(node, 0, -1))
        except gi.repository.GLib.Error:
            pass
    return found


def wait(condition, what, seconds=20):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if result := condition():
            return result
        time.sleep(0.1)
    capture("echec")
    print("À l'écran :", sorted({t for t in texts() if t}), file=sys.stderr)
    raise SystemExit(f"✘ introuvable : {what}")


def see(text, seconds=20):
    return wait(lambda: any(text in t for t in texts()), f"« {text} »", seconds)


def gone(text):
    return wait(lambda: not any(text in t for t in texts()), f"disparition de « {text} »")


def element(name, *roles):
    def look():
        return next((n for n in window() if n.get_name() == name and (not roles or n.get_role() in roles)), None)

    return wait(look, f"élément « {name} »")


def xdo(*arguments):
    subprocess.run(["xdotool", *map(str, arguments)], check=True)


def center(name, *roles):
    time.sleep(0.4)  # fin des animations
    box = element(name, *roles).get_extents(Atspi.CoordType.WINDOW)
    return box.x + box.width // 2, box.y + box.height // 2


# Un menu est une fenêtre à part, sans position connue : l'essai le parcourt au clavier.
def click(name, *roles, button=1, count=1):
    x, y = center(name, *roles)
    xdo("mousemove", x, y)
    time.sleep(0.1)
    xdo("click", "--repeat", count, "--delay", 60, button)
    time.sleep(0.3)


def press(name, role=Atspi.Role.PUSH_BUTTON):
    """Active un bouton comme un lecteur d'écran. GTK décale la position des plus petits."""
    time.sleep(0.4)
    assert element(name, role).get_action_iface().do_action(0)
    time.sleep(0.3)


def key(*keys):
    xdo("key", *keys)
    time.sleep(0.3)


def tab_to(name):
    for _ in range(12):
        if any(n.get_name().startswith(name) and n.get_state_set().contains(Atspi.StateType.FOCUSED) for n in window()):
            return
        key("Tab")
    wait(lambda: False, f"« {name} » avec la touche Tab", 0)


def add_keys():
    """Donne une touche aux caractères absents du clavier virtuel.

    Sinon xdotool les ajoute au vol et les retire aussitôt : sur une machine chargée, GTK lit la touche trop tard et les perd.
    """
    layout = subprocess.check_output(["setxkbmap", "-print"], text=True)
    layout, done = re.subn(r'(xkb_symbols\s*\{ include "[^"]*")', r"\1 key <FK13> { [ eacute, rightsinglequotemark ] };", layout)
    assert done == 1, layout
    subprocess.run(["xkbcomp", "-w", "0", "-", os.environ["DISPLAY"]], input=layout, text=True, check=True)


def write(text):
    xdo("type", "--delay", 25, text)
    time.sleep(0.3)


def drag(start, end):
    xdo("mousemove", *start, "mousedown", 1)
    for step in range(1, 21):
        xdo("mousemove", *(round(a + (b - a) * step / 20) for a, b in zip(start, end)))
        time.sleep(0.04)
    time.sleep(0.5)
    xdo("mouseup", 1)
    time.sleep(0.5)


def capture(name):
    subprocess.run(["import", "-window", "root", "-crop", "1060x740+0+0", str(captures / f"{name}.png")], check=False)


def pixel(x, y):
    out = subprocess.check_output(
        ["import", "-window", "root", "-crop", f"1x1+{x}+{y}", "-depth", "8", "gray:-"])
    return out[0]


complaints = open(root / "plaintes", "w+")


def launch(*arguments):
    """La première fois, ouvre l'app ; ensuite, lui confie la demande et s'arrête aussitôt."""
    return subprocess.Popen(program + list(map(str, arguments)), stderr=complaints)


def hand_over(*arguments):
    assert launch(*arguments).wait(timeout=20) == 0


def step(text):
    print("✔", text, flush=True)


# ---- Fichiers d'essai
project = root / "Projet"
(project / "images").mkdir(parents=True)
(project / "Lisez-moi.txt").write_text("Bonjour depuis l’archive.\n")
(project / "outil_é.sh").write_text("#!/bin/sh\necho non\n")
subprocess.run(["convert", "-size", "320x200", "gradient:#3B4FE0-#1FA3C9", str(project / "images/degrade.png")], check=True)
archive = root / "Projet.zip"
with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED) as z:
    for file in sorted(project.rglob("*")):
        if file.is_file():
            z.write(file, file.relative_to(project))
protected = root / "Protégée.7z"
subprocess.run(["7z", "a", "-bd", f"-p{PASSWORD}", "-mhe=on", str(protected), str(project)], check=True, stdout=subprocess.DEVNULL)

# ---- Accueil, clair puis sombre
write_settings(theme="light")
running = launch()
see("Déposer une archive ou des fichiers")
add_keys()  # l'écran virtuel oublie son clavier tant qu'aucune app n'y est ouverte
time.sleep(0.5)
capture("clair-accueil")
light = pixel(30, 400)
key("ctrl+comma")
see("Écarter les fichiers de service")
time.sleep(0.5)
capture("clair-reglages")
click("Thème")
see("Comme le système")
key("End", "Return")
wait(lambda: json.loads(settings.read_text())["theme"] == "dark", "thème enregistré")
key("Escape")
gone("Écarter les fichiers de service")
time.sleep(0.5)
capture("sombre-accueil")
dark = pixel(30, 400)
assert light > 200 and dark < 80, f"clair : {light}, sombre : {dark}"
step("thèmes clair et sombre")

# ---- Styles : appliqués et enregistrés dès le clic, puis relus au prochain lancement
key("ctrl+comma")
for name, chosen in [("Windows 95", "windows-95"), ("Liquid Glass", "liquid-glass"), ("Cyberpunk", "cyberpunk")]:
    before = pixel(30, 400)
    press(name, Atspi.Role.TOGGLE_BUTTON)
    wait(lambda: json.loads(settings.read_text())["style"] == chosen, f"style {name} enregistré")
    wait(lambda: abs(pixel(30, 400) - before) > 15, f"style {name} appliqué sans fermer les réglages")
capture("style-reglages")
key("Escape")
gone("Effets visuels")
key("ctrl+comma")
press("Classique", Atspi.Role.TOGGLE_BUTTON)
wait(lambda: json.loads(settings.read_text())["style"] is None, "retour à l'apparence classique")
key("Escape")
gone("Effets visuels")
time.sleep(0.5)
assert abs(pixel(30, 400) - dark) < 5, "le mode sombre d'avant n'est pas revenu"
step("styles : aperçu instantané, sauvegarde et retour au classique")

# ---- Archive : navigation, aperçus, recherche
hand_over("--ouvrir", archive)
see("Lisez-moi.txt")
click("Lisez-moi.txt")
see("Bonjour depuis l’archive.")
step("aperçu du texte")
capture("sombre-archive")
click("images", count=2)
click("degrade.png")
element("Aperçu de l’image")
capture("sombre-image")
step("dossier ouvert et aperçu de l'image")
key("alt+Up")
see("Lisez-moi.txt")
key("ctrl+f")
write("degr")
gone("Lisez-moi.txt")
see("degrade.png")
key("Escape")
see("Lisez-moi.txt")
step("recherche")

click("outil_é.sh", count=2)
see("RARAR ne le lance pas depuis une archive")
key("Escape")
gone("RARAR ne le lance pas")
step("programme refusé")

# ---- Extraire
click("Lisez-moi.txt", button=3)
commands = wait(lambda: [n for n in window() if n.get_role() == Atspi.Role.MENU_ITEM], "menu de la liste")
assert len(commands) == 4
capture("sombre-menu")
while not commands[1].get_state_set().contains(Atspi.StateType.FOCUSED):
    key("Down")
key("Return")
see("Projet.zip est extraite")
assert (root / "Lisez-moi.txt").read_text() == "Bonjour depuis l’archive.\n"
assert not (root / "Projet 2").exists()
press("Fermer")
gone("Projet.zip est extraite")
step("extraction de la sélection par le menu")
key("ctrl+e")
see("Projet.zip est extraite")
# Le dossier « Projet » existe déjà : il n'est pas touché.
assert (root / "Projet 2/images/degrade.png").read_bytes() == (project / "images/degrade.png").read_bytes()
press("Fermer")
key("ctrl+t")
see("Projet.zip est intacte")
capture("sombre-verifiee")
press("Fermer")
step("extraction complète et vérification au clavier")

# ---- Mot de passe
hand_over("--ouvrir", protected)
see("Mot de passe nécessaire")
write("faux")
key("Return")
see("Mot de passe incorrect")
capture("sombre-mot-de-passe")
write(PASSWORD)
key("Return")
see("Protégée.7z")
wait(lambda: any(t == "Projet" for t in texts()), "contenu de l'archive protégée")
step("archive protégée, après un mot de passe faux")

# ---- Compresser
hand_over("--compresser", project)
see("Nouvelle archive")
click("Protéger par mot de passe")
click("Mot de passe")
write("un")
see("Les deux mots de passe sont différents")
tab_to("Confirmer le mot de passe")
write("un")
gone("Les deux mots de passe sont différents")
capture("sombre-compresser")
press("Compresser")
see("Projet 2.zip est prête")
made = root / "Projet 2.zip"
subprocess.run(["7z", "t", "-bd", "-pun", str(made)], check=True, stdout=subprocess.DEVNULL)
assert subprocess.run(["7z", "t", "-bd", "-pfaux", str(made)], capture_output=True).returncode != 0
press("Fermer")
step("création d'un ZIP protégé, relu par 7-Zip")

# ---- Glisser-déposer, dans les deux sens
received = root / "Reçu"
received.mkdir()
neighbour = subprocess.Popen([sys.executable, str(pathlib.Path(__file__).with_name("voisin.py")), str(received), str(archive)])
wid = wait(lambda: subprocess.run(["xdotool", "search", "--name", "^Voisin$"], capture_output=True, text=True).stdout.split(), "voisin")[-1]
xdo("windowmove", wid, 1080, 100)
time.sleep(0.7)
see("Déposer une archive ou des fichiers")
drag((1180, 270), (530, 400))
see("Lisez-moi.txt")
step("archive déposée dans la fenêtre")
drag(center("Lisez-moi.txt"), (1380, 270))
wait((received / "Lisez-moi.txt").is_file, "fichier déposé hors de l'archive")
assert (received / "Lisez-moi.txt").read_text() == "Bonjour depuis l’archive.\n"
drag(center("images"), (1380, 270))
wait((received / "images/degrade.png").is_file, "dossier déposé hors de l'archive")
step("fichier et dossier glissés hors de l'archive")
neighbour.terminate()
neighbour.wait()

# ---- Pause, reprise, annulation, et fermeture en plein travail
xdo("search", "--onlyvisible", "--name", "RARAR", "windowfocus")
large = root / "gros.bin"
with open(large, "wb") as f:
    for _ in range(600):
        f.write(os.urandom(1 << 20))


def leftovers():
    return [p.name for p in root.iterdir() if "gros" in p.name and p != large]


hand_over("--7z", large)
see("Compression de gros.7z")
press("Mettre en pause")
see("en pause")
capture("sombre-pause")
press("Reprendre")
element("Mettre en pause")
press("Annuler et effacer le travail incomplet")
gone("Compression de gros.7z")
assert not leftovers(), leftovers()
step("pause, reprise et annulation, sans fichier incomplet")

# ---- Fenêtre étroite, puis fermeture
# Sans gestionnaire de fenêtres, personne ne rend le clavier à RARAR.
xdo("search", "--onlyvisible", "--name", "RARAR", "windowsize", 400, 700, "windowfocus")
time.sleep(1)
see("Lisez-moi.txt")
capture("sombre-etroite")
step("fenêtre étroite")
assert running.poll() is None
hand_over("--7z", large)
press("Mettre en pause")
see("en pause")
key("ctrl+q")
see("Quitter RARAR et arrêter le travail en cours ?")
press("Arrêter et quitter")
running.wait(timeout=20)
assert running.returncode == 0
assert not leftovers(), leftovers()
assert not list((root / "cache/rarar").glob("*")), "fichiers temporaires oubliés"
step("fermeture en plein travail, sans fichier temporaire oublié")

# ---- Réglage « extraire aussitôt », appliqué au double-clic
write_settings(theme="light", style="ocean", extract_on_open=True)
running = launch(archive)
see("Projet.zip est extraite")
wait(lambda: 10 < pixel(30, 400) < 80, "style enregistré, au lancement")
capture("style-extraite")
hand_over("--ouvrir", archive)
see("Lisez-moi.txt")
click("Lisez-moi.txt")
see("Bonjour depuis l’archive.")
capture("style-archive")
key("ctrl+q")
running.wait(timeout=20)
step("ouverture par double-clic, avec le style enregistré")
complaints.seek(0)
found = [line for line in complaints if "WARNING" in line and "Locale not supported" not in line or "CRITICAL" in line or "panicked" in line]
assert not found, "".join(found)
step("aucune plainte de GTK")
print("Interface : tout est bon.")
