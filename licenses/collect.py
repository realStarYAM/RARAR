#!/usr/bin/env python3
"""Rassemble les licences de tout ce qui est compilé dans chaque app :
macos/RARAR/Licences.txt, windows/RARAR/Licences.txt et linux/Licences.txt.

À relancer après chaque changement de dépendances :  python3 licenses/collect.py
Les licences de .NET et de WinUI viennent des paquets NuGet : construire l'app Windows d'abord, ou
seul le fichier de macOS est refait.
"""
import json, os, pathlib, re, subprocess

root = pathlib.Path(__file__).resolve().parent.parent
line = "=" * 78
names = re.compile(r"^(licen[sc]e|copying|copyright|notice|unlicense)", re.I)


def read(path):
    return path.read_text(encoding="utf-8-sig", errors="replace").replace("\r\n", "\n").strip()


def collect(target, crates, output, extra=(), workspace="engine"):
    meta = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", target], cwd=root / workspace))
    used = set()
    for crate in crates:
        tree = subprocess.check_output(
            ["cargo", "tree", "--locked", "-p", crate, "--target", target, "-e", "normal", "--prefix", "none",
             "-f", "{p}"], cwd=root / workspace, text=True, encoding="utf-8")
        used |= {tuple(l.split()[:2]) for l in tree.splitlines() if l.strip()}

    groups, missing = {}, []
    for p in sorted(meta["packages"], key=lambda p: p["name"]):
        if (p["name"], "v" + p["version"]) not in used or p["name"].startswith("rarar-"):
            continue
        folder = pathlib.Path(p["manifest_path"]).parent
        texts = [read(f) for f in sorted(folder.iterdir()) if f.is_file() and names.match(f.name)]
        title = f"{p['name']} {p['version']} ({p['license'] or 'voir le texte'})"
        if not texts:
            missing.append(f"{title}  {p['repository'] or ''}")
        for t in texts:
            # Le même texte ne figure qu'une fois, suivi de toutes les bibliothèques concernées.
            groups.setdefault(re.sub(r"\s+", " ", t), (t, []))[1].append(title)

    def folder(name):
        return next(pathlib.Path(p["manifest_path"]).parent for p in meta["packages"] if p["name"] == name)

    # Les titres Markdown n'ont pas de sens dans un texte brut.
    notice = re.sub(r"^#+ (.*)$", lambda m: m[1].upper(), read(root / "NOTICE.md"), flags=re.M)
    out = [notice, line, "LICENCE MIT (RARAR et RustyRAR)", line, read(root / "LICENSE"),
           line, "UNRAR", line, read(folder("unrar_sys") / "vendor/unrar/license.txt"),
           line, "ZSTANDARD", line, read(folder("zstd-sys") / "zstd/LICENSE")]
    for title, text in extra:
        out += [line, title, line, text]
    for text, titles in sorted(groups.values(), key=lambda g: g[1]):
        out += [line, "\n".join(sorted(set(titles))), line, text]
    if missing:
        out += [line, "Bibliothèques publiées sans fichier de licence, sous la licence indiquée", line, "\n".join(missing)]
    (root / output).write_text("\n\n".join(out) + "\n", encoding="utf-8", newline="\n")
    print(f"{output} : {len(used)} bibliothèques, {len(groups)} textes, {len(missing)} sans fichier de licence")
    print("\n".join(missing))
    print(sorted({p["license"] for p in meta["packages"] if (p["name"], "v" + p["version"]) in used and p["license"]}))


def nuget():
    """Ce que l'app Windows embarque en plus du moteur, dans les versions indiquées par le projet."""
    project = (root / "windows/RARAR/RARAR.csproj").read_text(encoding="utf-8")
    dotnet = re.search(r"<DotNetEmbarque>(.*?)<", project)[1]
    winui = re.search(r'WindowsAppSDK\.WinUI" Version="(.*?)"', project)[1]
    packages = pathlib.Path(os.environ.get("NUGET_PACKAGES", pathlib.Path.home() / ".nuget/packages"))
    webview = next(iter(sorted((packages / "microsoft.web.webview2").glob("*"), reverse=True)), packages / "absent")
    sources = [
        (f".NET {dotnet}", packages / "microsoft.netcore.app.runtime.nativeaot.win-x64" / dotnet, ["LICENSE.TXT", "THIRD-PARTY-NOTICES.TXT"]),
        (f"Windows App SDK et WinUI {winui}", packages / "microsoft.windowsappsdk.winui" / winui, ["license.txt", "NOTICE.txt"]),
        (f"Windows App SDK, composants communs {winui}", packages / "microsoft.windowsappsdk.base" / winui, ["NOTICE.txt"]),
        (f"WebView2 {webview.name} (chargé par WinUI, non utilisé par RARAR)", webview, ["LICENSE.txt", "NOTICE.txt"]),
    ]
    if not all((folder / f).is_file() for _, folder, files in sources for f in files):
        return None
    return [(title, "\n\n".join(read(folder / f) for f in files)) for title, folder, files in sources]


collect("aarch64-apple-darwin", ["rarar-ffi"], "macos/RARAR/Licences.txt")
collect("x86_64-unknown-linux-gnu", ["rarar-gtk"], "linux/Licences.txt", workspace="linux")
if extra := nuget():
    collect("x86_64-pc-windows-msvc", ["rarar-ffi", "rarar-shell"], "windows/RARAR/Licences.txt", extra)
else:
    print("Paquets NuGet absents : windows/RARAR/Licences.txt n'est pas refait.")
