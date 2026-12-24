#!/bin/bash
# Installe, essaie et retire les trois paquets de dist/, tels qu'ils seront publiés.
#     linux/tests/paquets.sh [--installer] [deb|tar.gz|AppImage]...
# « --installer » installe le DEB dans le système (il faut sudo) ; sinon, il est seulement déplié.
set -euo pipefail
ici=$(cd "$(dirname "$0")" && pwd)
racine=$(cd "$ici/../.." && pwd)
paquets=${SORTIE:-$racine/dist}
captures=${CAPTURES:-$racine/captures}
case $(uname -m) in x86_64) nom=RARAR-Linux-x64 ;; *) nom=RARAR-Linux-arm64 ;; esac
id=io.github.realstaryam.RARAR
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$ici/../Cargo.toml")
installer=
if [ "${1:-}" = --installer ]; then installer=1; shift; fi
[ $# -gt 0 ] || set -- deb tar.gz AppImage

travail=$(mktemp -d)
trap 'rm -rf "$travail"' EXIT
echoue() { echo "error: $*" >&2; exit 1; }

fenetre() {
    # Un dossier de session à part : deux essais en même temps ne se gênent pas.
    session=$(mktemp -d "$travail/session.XXX")
    XDG_RUNTIME_DIR=$session dbus-run-session -- xvfb-run -a -s "-screen 0 1500x740x24" python3 "$ici/interface.py" "$1" "$captures/$2"
}

# $1 : dossier « share », $2 : programme attendu dans les menus
menus() {
    desktop-file-validate "$1/applications/$id.desktop"
    python3 "$ici/gestionnaires.py" "$1/nautilus-python/extensions/rarar.py"
    for fichier in "applications/$id.desktop" nautilus-python/extensions/rarar.py nemo/actions/rarar-zip.nemo_action \
        kio/servicemenus/rarar-archives.desktop Thunar/sendto/rarar-compresser.desktop; do
        grep -qF "$2" "$1/$fichier" || echoue "$fichier ne lance pas $2"
    done
    for icone in "512x512/apps/$id.png" "symbolic/apps/$id-symbolic.svg"; do
        [ -s "$1/icons/hicolor/$icone" ] || echoue "icône absente : $icone"
    done
}

essai_deb() {
    lintian --fail-on error "$paquet"
    [ "$(dpkg-deb -f "$paquet" Version)" = "$version" ] || echoue "version du DEB"
    if [ -z "$installer" ]; then
        dpkg-deb -x "$paquet" "$travail/deb"
        base=$travail/deb
    else
        sudo apt-get install -y --no-install-recommends "$paquet"
        base=
    fi
    appstreamcli validate --no-net "$base/usr/share/metainfo/$id.metainfo.xml"
    menus "$base/usr/share" /usr/bin/rarar-gtk
    fenetre "$base/usr/bin/rarar-gtk" deb
    if [ -n "$installer" ]; then
        # Le double-clic sur une archive doit pouvoir choisir RARAR.
        for type in application/vnd.rar application/zip application/x-7z-compressed; do
            gio mime "$type" | grep -qF "$id.desktop" || echoue "RARAR n'est pas proposé pour $type"
        done
        sudo apt-get remove -y rarar
        ! find /usr -ipath '*rarar*' -not -path "$racine/*" 2>/dev/null | grep . || echoue "fichiers oubliés après le retrait"
    fi
}

essai_targz() {
    export HOME="$travail/maison é"
    export XDG_DATA_HOME="$HOME/.local/share"
    mkdir -p "$HOME"
    tar -xzf "$paquet" -C "$travail"
    "$travail/RARAR/installer.sh"
    menus "$HOME/.local/share" "$HOME/.local/opt/RARAR/bin/rarar-gtk"
    fenetre "$HOME/.local/bin/rarar-gtk" tar
    "$travail/RARAR/installer.sh"   # une mise à jour, par-dessus
    "$HOME/.local/opt/RARAR/installer.sh" --retirer
    ! find "$HOME" -iname '*rarar*' | grep . || echoue "fichiers oubliés après le retrait"
}

essai_AppImage() {
    # Sans FUSE, le lanceur sait se déplier : même contenu, démarrage plus lent.
    command -v fusermount3 >/dev/null || command -v fusermount >/dev/null || export APPIMAGE_EXTRACT_AND_RUN=1
    copie="$travail/Mes apps/RARAR.AppImage"
    mkdir -p "$travail/Mes apps"
    cp "$paquet" "$copie"
    chmod +x "$copie"
    [ "$("$copie" --version)" = "RARAR $version" ] || echoue "version de l'AppImage"
    (cd "$travail" && "$copie" --appimage-extract >/dev/null)
    appdir=$travail/squashfs-root
    # Tout ce qui n'est pas laissé au système doit venir de l'AppImage.
    ldd "$appdir/usr/bin/rarar-gtk" | tee "$travail/ldd"
    ! grep "not found" "$travail/ldd" || echoue "bibliothèque absente"
    for lib in libgtk-4 libadwaita-1 libglib-2.0 libgdk_pixbuf-2.0 libpango-1.0 libcairo; do
        grep -E "$lib\.so.*squashfs-root/usr/" "$travail/ldd" >/dev/null || echoue "$lib vient du système"
    done
    fenetre "$copie" appimage
    export XDG_DATA_HOME="$travail/donnees"
    "$copie" --integrer
    menus "$XDG_DATA_HOME" "$copie"
    # Une AppImage plus récente, au même endroit : à l'ouverture, elle complète les menus de l'ancienne.
    icone=$XDG_DATA_HOME/icons/hicolor/symbolic/apps/$id-symbolic.svg
    rm "$icone"
    session=$(mktemp -d "$travail/session.XXX")
    # shellcheck disable=SC2016
    XDG_RUNTIME_DIR=$session GDK_BACKEND=x11 GSK_RENDERER=cairo dbus-run-session -- xvfb-run -a bash -c '
        "$1" & for _ in {1..150}; do [ ! -s "$2" ] || break; sleep .2; done; kill $!; wait $! || true' _ "$copie" "$icone"
    menus "$XDG_DATA_HOME" "$copie"
    "$copie" --retirer
    ! find "$XDG_DATA_HOME" -iname '*rarar*' | grep . || echoue "menus oubliés après le retrait"
}

for sorte in "$@"; do
    echo "== $sorte"
    paquet=$paquets/$nom.$sorte
    (cd "$paquets" && sha256sum -c "$nom.$sorte.sha256")
    # Un sous-shell : les dossiers personnels d'essai ne servent qu'à ce paquet.
    (trap - EXIT; "essai_${sorte/./}")
    echo "✔ $sorte"
done
