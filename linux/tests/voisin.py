"""Une petite fenêtre qui joue le gestionnaire de fichiers : on glisse un fichier depuis sa moitié
gauche, et sa moitié droite copie ce qu'on y dépose."""

import shutil
import sys

import gi

gi.require_version("Gdk", "4.0")
gi.require_version("Gtk", "4.0")
from gi.repository import Gdk, Gio, GLib, GObject, Gtk

folder, *sources = sys.argv[1:]


def start(app):
    window = Gtk.ApplicationWindow(application=app, title="Voisin", default_width=400, default_height=300)
    halves = Gtk.Box(homogeneous=True)
    source, target = Gtk.Label(label="Prendre"), Gtk.Label(label="Déposer")
    halves.append(source)
    halves.append(target)

    files = Gdk.FileList.new_from_list([Gio.File.new_for_path(s) for s in sources])
    drag = Gtk.DragSource(actions=Gdk.DragAction.COPY)
    drag.connect("prepare", lambda *_: Gdk.ContentProvider.new_for_value(GObject.Value(Gdk.FileList, files)))
    source.add_controller(drag)

    def receive(_target, value, _x, _y):
        for file in value.get_files():
            path = file.get_path()
            target.set_label("Reçu")
            if GLib.file_test(path, GLib.FileTest.IS_DIR):
                shutil.copytree(path, f"{folder}/{file.get_basename()}", dirs_exist_ok=True)
            else:
                shutil.copy(path, folder)
        return True

    drop = Gtk.DropTarget.new(Gdk.FileList, Gdk.DragAction.COPY)
    drop.connect("drop", receive)
    target.add_controller(drop)
    window.set_child(halves)
    window.present()


app = Gtk.Application(application_id="io.github.realstaryam.Voisin", flags=Gio.ApplicationFlags.NON_UNIQUE)
app.connect("activate", start)
app.run([])
