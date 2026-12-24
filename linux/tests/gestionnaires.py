#!/usr/bin/env python3
"""Menu de Nautilus : ce qu'il propose, et la commande qu'il lance. Usage : gestionnaires.py rarar.py"""

import pathlib
import runpy
import sys
import tempfile
import time
import types


class Item:
    def __init__(self, name, label, icon=None):
        self.name, self.label, self.submenu, self.action = name, label, None, None

    def set_submenu(self, menu):
        self.submenu = menu

    def connect(self, _signal, action, *arguments):
        self.action = lambda: action(self, *arguments)


class Menu(list):
    append_item = list.append


class File:
    def __init__(self, path, folder=False):
        self.path, self.folder = path, folder

    def get_location(self):
        return self

    def get_path(self):
        return self.path

    def is_directory(self):
        return self.folder


# Nautilus n'est pas nécessaire : le vrai est essayé à part, dans une session graphique.
repository = types.ModuleType("gi.repository")
repository.GObject = types.SimpleNamespace(GObject=type("GObject", (), {}))
repository.Nautilus = types.SimpleNamespace(MenuProvider=type("MenuProvider", (), {}), MenuItem=Item, Menu=Menu)
sys.modules["gi"], sys.modules["gi.repository"] = types.ModuleType("gi"), repository

with tempfile.TemporaryDirectory() as folder:
    folder = pathlib.Path(folder)
    program, trace = folder / "faux rarar", folder / "trace"
    program.write_text(f'#!/bin/sh\nprintf "%s\\n" "$@" > "{trace}.tmp"\nmv "{trace}.tmp" "{trace}"\n')
    program.chmod(0o755)
    module = runpy.run_path(sys.argv[1])
    assert pathlib.Path(module["RARAR"]).is_absolute()
    module["RararMenu"].launch.__globals__["RARAR"] = str(program)
    menu = module["RararMenu"]()

    def labels(*files):
        return [i.label for i in menu.get_file_items(list(files))[0].submenu]

    assert labels(File("/a/mon_film.R01"))[:4] == ["Ouvrir avec RARAR", "Extraire ici", "Extraire vers…", "Vérifier"]
    assert labels(File("/a/un.zip"), File("/a/deux.7z"))[0] == "Extraire ici"
    assert labels(File("/a/mon_texte.txt"))[0] == "Compresser en « mon__texte.zip »"
    assert labels(File("/a/dossier.zip", True))[0] == "Compresser en « dossier.zip.zip »"
    assert labels(File("/a/a"), File("/a/b"))[1] == "Compresser en « Archive.7z »"
    assert menu.get_file_items([File(None)]) == [] and menu.get_file_items([]) == []
    strange = "/a/-l'été $HOME \"x\".zip"
    menu.get_file_items("fenêtre", [File(strange)])[0].submenu[1].action()
    for _ in range(100):
        if trace.exists():
            break
        time.sleep(0.05)
    assert trace.read_text().splitlines() == ["--extraire", "--", strange]
print("Menu de Nautilus : tout est bon.")
