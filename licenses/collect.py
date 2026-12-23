#!/usr/bin/env python3
"""Rassemble les licences de tout ce qui est compilé dans l'app : macos/RARAR/Licences.txt.

À relancer après chaque changement de dépendances :  python3 licenses/collect.py
"""
import json, pathlib, re, subprocess

root = pathlib.Path(__file__).resolve().parent.parent
target = "aarch64-apple-darwin"
meta = json.loads(subprocess.check_output(
    ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", target], cwd=root / "engine"))
tree = subprocess.check_output(
    ["cargo", "tree", "--locked", "-p", "rarar-ffi", "--target", target, "-e", "normal", "--prefix", "none",
     "-f", "{p}"], cwd=root / "engine", text=True)
used = {tuple(line.split()[:2]) for line in tree.splitlines() if line.strip()}
names = re.compile(r"^(licen[sc]e|copying|copyright|notice|unlicense)", re.I)

groups, missing = {}, []
for p in sorted(meta["packages"], key=lambda p: p["name"]):
    if (p["name"], "v" + p["version"]) not in used or p["name"].startswith("rarar-"):
        continue
    folder = pathlib.Path(p["manifest_path"]).parent
    files = sorted(f for f in folder.iterdir() if f.is_file() and names.match(f.name))
    texts = [f.read_text(errors="replace").strip() for f in files]
    title = f"{p['name']} {p['version']} ({p['license'] or 'voir le texte'})"
    if not texts:
        missing.append(f"{title}  {p['repository'] or ''}")
    for t in texts:
        # Le même texte ne figure qu'une fois, suivi de toutes les bibliothèques concernées.
        groups.setdefault(re.sub(r"\s+", " ", t), (t, []))[1].append(title)

registry = next(pathlib.Path(p["manifest_path"]).parent for p in meta["packages"] if p["name"] == "unrar_sys")
unrar = (registry / "vendor/unrar/license.txt").read_text(errors="replace").strip()
zstd = next(pathlib.Path(p["manifest_path"]).parent for p in meta["packages"] if p["name"] == "zstd-sys")
zstd_license = (zstd / "zstd/LICENSE").read_text().strip()

line = "=" * 78
# Les titres Markdown n'ont pas de sens dans un texte brut.
notice = re.sub(r"^#+ (.*)$", lambda m: m[1].upper(), (root / "NOTICE.md").read_text(), flags=re.M).strip()
out = [notice, line, "LICENCE MIT (RARAR et RustyRAR)", line,
       (root / "LICENSE").read_text().strip(), line, "UNRAR", line, unrar, line, "ZSTANDARD", line, zstd_license]
for text, titles in sorted(groups.values(), key=lambda g: g[1]):
    out += [line, "\n".join(sorted(set(titles))), line, text]
if missing:
    out += [line, "Bibliothèques publiées sans fichier de licence, sous la licence indiquée", line, "\n".join(missing)]
(root / "macos/RARAR/Licences.txt").write_text("\n\n".join(out) + "\n")
print(f"{len(used)} bibliothèques, {len(groups)} textes, {len(missing)} sans fichier de licence")
print("\n".join(missing))
print(sorted({p["license"] for p in meta["packages"] if (p["name"], "v" + p["version"]) in used and p["license"]}))
