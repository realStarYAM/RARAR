"""Menu RARAR dans Fichiers (Nautilus) : compresser et extraire d'un clic droit."""

import os
import subprocess

from gi.repository import GObject, Nautilus

RARAR = @RARAR@
# Même liste que le moteur, sans lire les fichiers : le menu doit s'ouvrir aussitôt.
EXTENSIONS = (".rar", ".zip", ".7z", ".tar", ".gz", ".tgz", ".zst", ".zstd", ".tzst")


def is_archive(path):
    name = path.lower()
    old_volume = name[-4:-2] == ".r" and name[-2:].isdigit()
    return name.endswith(EXTENSIONS) or old_volume


def archive_name(paths, folders):
    """Un seul élément donne son nom à l'archive, comme dans l'app."""
    if len(paths) > 1:
        return "Archive"
    name = os.path.basename(paths[0])
    name = name if folders[0] else os.path.splitext(name)[0]
    return name if len(name) <= 40 else name[:39] + "…"


def choices(paths, folders):
    """Ce que le menu propose : (option de RARAR, texte)."""
    if not paths:
        return []
    archives = all(is_archive(p) and not f for p, f in zip(paths, folders))
    found = []
    if archives and len(paths) == 1:
        found.append(("--ouvrir", "Ouvrir avec RARAR"))
    if archives:
        found += [("--extraire", "Extraire ici"), ("--extraire-vers", "Extraire vers…"), ("--verifier", "Vérifier")]
    name = archive_name(paths, folders)
    return found + [
        ("--zip", f"Compresser en « {name}.zip »"),
        ("--7z", f"Compresser en « {name}.7z »"),
        ("--compresser", "Compresser avec des options…"),
    ]


class RararMenu(GObject.GObject, Nautilus.MenuProvider):
    # Nautilus 4 n'envoie que les fichiers ; Nautilus 3 envoyait aussi la fenêtre.
    def get_file_items(self, *arguments):
        files = arguments[-1]
        paths = [f.get_location().get_path() for f in files]
        # Un fichier distant n'a pas de chemin.
        if None in paths:
            return []
        entries = choices(paths, [f.is_directory() for f in files])
        if not entries:
            return []
        top = Nautilus.MenuItem(name="Rarar::menu", label="RARAR", icon="io.github.realstaryam.RARAR")
        menu = Nautilus.Menu()
        top.set_submenu(menu)
        for option, label in entries:
            # Dans un menu GTK, un « _ » seul souligne la lettre suivante au lieu de s'afficher.
            item = Nautilus.MenuItem(name="Rarar::" + option.strip("-"), label=label.replace("_", "__"))
            item.connect("activate", self.launch, option, paths)
            menu.append_item(item)
        return [top]

    def launch(self, _item, option, paths):
        subprocess.Popen([RARAR, option, "--", *paths], start_new_session=True)
