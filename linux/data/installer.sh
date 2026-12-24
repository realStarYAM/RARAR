#!/bin/sh
# Installe RARAR pour l'utilisateur, sans droits d'administrateur. « ./installer.sh --retirer » l'enlève.
set -eu
ici=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
dossier="$HOME/.local/opt/RARAR"
lien="$HOME/.local/bin/rarar-gtk"

if [ "${1:-}" = --retirer ]; then
    [ ! -x "$dossier/bin/rarar-gtk" ] || "$dossier/bin/rarar-gtk" --retirer
    [ "$(readlink "$lien" 2>/dev/null)" != "$dossier/bin/rarar-gtk" ] || rm -f "$lien"
    rm -rf "$dossier"
    echo "RARAR est retiré. Les réglages restent dans ~/.config/rarar."
    exit 0
fi

if ! "$ici/bin/rarar-gtk" --version >/dev/null 2>&1; then
    echo "RARAR a besoin de GTK 4.14 et de Libadwaita 1.5, ou plus récents." >&2
    echo "  Ubuntu, Debian : sudo apt install libgtk-4-1 libadwaita-1-0" >&2
    echo "  Fedora         : sudo dnf install gtk4 libadwaita" >&2
    echo "  Arch           : sudo pacman -S gtk4 libadwaita" >&2
    echo "Sur un système plus ancien, l'AppImage contient déjà tout." >&2
    exit 1
fi
if [ "$ici" != "$dossier" ]; then
    mkdir -p "$dossier.nouveau"
    cp -R "$ici/." "$dossier.nouveau/"
    rm -rf "$dossier"
    mv "$dossier.nouveau" "$dossier"
fi
mkdir -p "$(dirname "$lien")"
ln -sfn "$dossier/bin/rarar-gtk" "$lien"
"$dossier/bin/rarar-gtk" --integrer
echo "RARAR est installé : il se trouve dans le menu des applications."
