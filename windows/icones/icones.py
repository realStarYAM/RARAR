#!/usr/bin/env python3
"""Décline le logo de RARAR (celui de l'app macOS, sans y toucher) pour Windows.

    python windows/icones/icones.py      (demande Pillow)

- RARAR/Assets/RARAR.ico : icône de l'app, de l'installateur et des archives ;
- RARAR/Assets/Logo.png : logo affiché dans l'app ;
- msix/Assets/*.png : icônes du menu Démarrer et de la barre des tâches pour le paquet MSIX.
"""
import pathlib
from PIL import Image

here = pathlib.Path(__file__).resolve().parent
logo = Image.open(here / "../../macos/RARAR/Assets.xcassets/Logo.imageset/Logo.png").convert("RGBA")
app, msix = here / "../RARAR/Assets", here / "../msix/Assets"
app.mkdir(parents=True, exist_ok=True)
msix.mkdir(parents=True, exist_ok=True)


def at(size):
    return logo.resize((size, size), Image.LANCZOS)


sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
at(256).save(app / "RARAR.ico", sizes=[(s, s) for s in sizes], append_images=[at(s) for s in sizes[:-1]])
at(256).save(app / "Logo.png", optimize=True)


def tile(name, width, height, part):
    canvas = Image.new("RGBA", (width, height))
    side = round(min(width, height) * part)
    canvas.paste(at(side), ((width - side) // 2, (height - side) // 2))
    canvas.save(msix / name, optimize=True)


tile("Square150x150Logo.scale-200.png", 300, 300, 0.66)
tile("Square44x44Logo.scale-200.png", 88, 88, 1)
tile("StoreLogo.scale-200.png", 100, 100, 1)
for size in (16, 24, 32, 48, 256):
    tile(f"Square44x44Logo.targetsize-{size}_altform-unplated.png", size, size, 1)
