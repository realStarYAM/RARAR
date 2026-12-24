#!/bin/bash
# Fabrique les paquets Linux dans dist/ : DEB, TAR.GZ et AppImage, chacun avec son empreinte SHA-256.
# Ils conviennent aux systèmes au moins aussi récents que celui-ci : les paquets publiés viennent
# d'Ubuntu 24.04, sur GitHub Actions.
set -euo pipefail
cd "$(dirname "$0")"
racine=$(cd .. && pwd)
id=io.github.realstaryam.RARAR
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml)
case $(uname -m) in
    x86_64) arch=x64 deb=amd64 machine=x86_64 ;;
    aarch64) arch=arm64 deb=arm64 machine=aarch64 ;;
    *) echo "Architecture non prise en charge : $(uname -m)" >&2; exit 1 ;;
esac
# Lanceur officiel d'AppImage, dans une version fixe : son empreinte est contrôlée avant usage.
lanceur=https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-$machine
declare -A empreintes=(
    [x86_64]=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d
    [aarch64]=00cbdfcf917cc6c0ff6d3347d59e0ca1f7f45a6df1a428a0d6d8a78664d87444
)
cible=${CARGO_TARGET_DIR:-$PWD/target}
sortie=${SORTIE:-$racine/dist}
nom=RARAR-Linux-$arch
date=$(git log -1 --format=%cs 2>/dev/null || date +%F)
SOURCE_DATE_EPOCH=$(date -d "$date" +%s)
export SOURCE_DATE_EPOCH
umask 022
travail=$(mktemp -d)
trap 'rm -rf "$travail"' EXIT
mkdir -p "$sortie"

echo "== Construction"
# Aucun chemin de cette machine dans le programme publié.
export RUSTFLAGS="--remap-path-prefix=$HOME=~ --remap-path-prefix=$racine=RARAR"
export CXXFLAGS="-ffile-prefix-map=$HOME=~" CFLAGS="-ffile-prefix-map=$HOME=~"
cargo build --release --locked
programme=$cible/release/rarar-gtk
[ "$("$programme" --version)" = "RARAR $version" ]
if grep -qaF -e "$HOME/" -e "$racine/" "$programme"; then
    echo "Le programme contient un chemin personnel" >&2; exit 1
fi

# Ce que les trois paquets ont en commun. $1 : dossier « usr », $2 : commande écrite dans les menus.
remplir() {
    install -Dm755 "$programme" "$1/bin/rarar-gtk"
    "$programme" --integrer "$1/share" "$2"
    mkdir -p "$1/share/metainfo"
    sed "s/@VERSION@/$version/; s/@DATE@/$date/" "data/$id.metainfo.xml" > "$1/share/metainfo/$id.metainfo.xml"
}

echo "== DEB"
arbre=$travail/deb
remplir "$arbre/usr" /usr/bin/rarar-gtk
chmod 644 "$arbre"/usr/share/kio/servicemenus/*
documents=$arbre/usr/share/doc/rarar
install -Dm644 Licences.txt "$documents/Licences.txt"
{
    cat ../LICENSE; echo; cat ../NOTICE.md
    printf '\nTextes complets de toutes les licences : /usr/share/doc/rarar/Licences.txt\n'
    printf 'Sur Debian, voir aussi /usr/share/common-licenses/LGPL-2.1 et /usr/share/common-licenses/Apache-2.0.\n'
} > "$documents/copyright"
install -d "$arbre/usr/share/man/man1"
gzip -9n < data/rarar-gtk.1 > "$arbre/usr/share/man/man1/rarar-gtk.1.gz"
printf 'rarar (%s) stable; urgency=medium\n\n  * https://github.com/realStarYAM/RARAR/releases\n\n -- %s  %s\n' \
    "$version" "Rodrigue & Adel <190850510+realStarYAM@users.noreply.github.com>" "$(LC_ALL=C date -uRd "$date")" |
    gzip -9n > "$documents/changelog.gz"
mkdir -p "$travail/debian" "$arbre/DEBIAN"
printf 'Source: rarar\n\nPackage: rarar\nArchitecture: any\n' > "$travail/debian/control"
dependances=$(cd "$travail" && dpkg-shlibdeps -O "$arbre/usr/bin/rarar-gtk" 2>/dev/null | sed -n 's/^shlibs:Depends=//p')
[ -n "$dependances" ]
cat > "$arbre/DEBIAN/control" <<FIN
Package: rarar
Version: $version
Architecture: $deb
Maintainer: Rodrigue & Adel <190850510+realStarYAM@users.noreply.github.com>
Installed-Size: $(du -sk "$arbre/usr" | cut -f1)
Depends: $dependances, adwaita-icon-theme
Recommends: python3-nautilus, xdg-desktop-portal
Section: utils
Priority: optional
Homepage: https://github.com/realStarYAM/RARAR
Description: open, create and check archives
 RARAR opens RAR, ZIP, 7z, TAR, GZ and ZST archives, and creates ZIP and 7z
 archives with optional AES-256 encryption. It adds its commands to the menus
 of Nautilus, Nemo, Dolphin and Thunar. The interface is in French.
FIN
(cd "$arbre" && find usr -type f -print0 | sort -z | xargs -0 md5sum) > "$arbre/DEBIAN/md5sums"
dpkg-deb --root-owner-group -Zxz --build "$arbre" "$sortie/$nom.deb"

echo "== TAR.GZ"
arbre=$travail/tar/RARAR
install -Dm755 "$programme" "$arbre/bin/rarar-gtk"
install -Dm644 ../macos/RARAR/Assets.xcassets/Logo.imageset/Logo.png "$arbre/share/icons/hicolor/512x512/apps/$id.png"
install -m755 data/installer.sh "$arbre/installer.sh"
install -m644 Licences.txt "$arbre/Licences.txt"
cat > "$arbre/LISEZ-MOI.txt" <<'FIN'
RARAR pour Linux

Essayer sans installer :  ./bin/rarar-gtk
Installer pour soi     :  ./installer.sh
Retirer                :  ./installer.sh --retirer

Il faut GTK 4.14 et Libadwaita 1.5, ou plus récents.
FIN
tar -C "$travail/tar" --sort=name --owner=0 --group=0 --numeric-owner --mtime="@$SOURCE_DATE_EPOCH" -cf - RARAR |
    gzip -9n > "$sortie/$nom.tar.gz"

echo "== AppImage"
arbre=$travail/RARAR.AppDir
remplir "$arbre/usr" rarar-gtk
# Les menus sont écrits plus tard, chez l'utilisateur, avec le vrai chemin de l'AppImage.
rm -r "$arbre"/usr/share/{nautilus-python,nemo,kio,Thunar}
mkdir -p "$arbre/usr/lib" "$arbre/usr/share/rarar"/{schemas,modules}
ln -s usr/bin/rarar-gtk "$arbre/AppRun"
cp "$arbre/usr/share/applications/$id.desktop" "$arbre/$id.desktop"
sed -i 's/^Exec=.*/Exec=rarar-gtk %F/' "$arbre/$id.desktop" "$arbre/usr/share/applications/$id.desktop"
cp "$arbre/usr/share/icons/hicolor/512x512/apps/$id.png" "$arbre/$id.png"
ln -s "$id.png" "$arbre/.DirIcon"
cp -r /usr/share/icons/Adwaita "$arbre/usr/share/icons/"
rm -rf "$arbre/usr/share/icons/Adwaita/cursors"
cp /usr/share/glib-2.0/schemas/org.gtk.gtk4.Settings.*.xml "$arbre/usr/share/rarar/schemas/"
glib-compile-schemas "$arbre/usr/share/rarar/schemas"

# Bibliothèques laissées au système : pilotes graphiques, serveur d'affichage, C, C++ et polices. Des
# copies s'accorderaient mal avec celles du système (même choix que la liste officielle d'AppImage).
exclues='^(ld-linux.*|lib(c|m|dl|rt|pthread|resolv|util|gcc_s|stdc\+\+|z|expat|EGL|GL|GLX|GLdispatch|OpenGL|drm|gbm|X11|X11-xcb|xcb|xcb-.*|wayland-client|fontconfig|freetype|harfbuzz|fribidi|com_err|uuid)\.so.*)$'
modules=$(pkg-config --variable=gdk_pixbuf_moduledir gdk-pixbuf-2.0)
racines=("$programme")
for module in "$modules"/libpixbufloader[-_]svg.so; do
    [ ! -f "$module" ] || { cp "$module" "$arbre/usr/lib/"; racines+=("$module"); }
done
ldd "${racines[@]}" | awk '$2 == "=>" && $3 ~ /^\// { print $3 }' | sort -u | while read -r lib; do
    base=$(basename "$lib")
    [[ $base =~ $exclues ]] && continue
    cp -L "$lib" "$arbre/usr/lib/$base"
    paquet=$({ dpkg -S "$(readlink -f "$lib")" || dpkg -S "$lib"; } 2>/dev/null | head -1 | cut -d: -f1)
    [ -f "/usr/share/doc/$paquet/copyright" ] || { echo "Licence introuvable : $lib" >&2; exit 1; }
    install -Dm644 "/usr/share/doc/$paquet/copyright" "$arbre/usr/share/doc/$paquet/copyright"
done
install -Dm644 /usr/share/doc/adwaita-icon-theme/copyright "$arbre/usr/share/doc/adwaita-icon-theme/copyright"
install -Dm644 Licences.txt "$arbre/usr/share/doc/rarar/copyright"
# Un nom sans dossier : le module est trouvé dans usr/lib, où que l'AppImage soit montée.
requete=$(command -v gdk-pixbuf-query-loaders || echo "$(dirname "$modules")/../../gdk-pixbuf-2.0/gdk-pixbuf-query-loaders")
"$requete" "$arbre"/usr/lib/libpixbufloader*.so 2>/dev/null | sed "s|$arbre/usr/lib/||" > "$arbre/usr/share/rarar/loaders.cache" || true
strip --strip-unneeded "$arbre"/usr/lib/*.so*
# shellcheck disable=SC2016
patchelf --set-rpath '$ORIGIN' "$arbre"/usr/lib/*.so*
# shellcheck disable=SC2016
patchelf --set-rpath '$ORIGIN/../lib' "$arbre/usr/bin/rarar-gtk"
if grep -rqF -e "$HOME/" -e "$racine/" "$arbre"; then
    echo "L'AppImage contient un chemin personnel" >&2; exit 1
fi

curl -fsSL --retry 3 -o "$travail/lanceur" "$lanceur"
echo "${empreintes[$machine]}  $travail/lanceur" | sha256sum -c --quiet
unset SOURCE_DATE_EPOCH
mksquashfs "$arbre" "$travail/image" -root-owned -noappend -no-progress -quiet -comp zstd -Xcompression-level 19 -b 256K \
    -mkfs-time "$(date -d "$date" +%s)" -all-time "$(date -d "$date" +%s)" >/dev/null
cat "$travail/lanceur" "$travail/image" > "$sortie/$nom.AppImage"
chmod 755 "$sortie/$nom.AppImage"

cd "$sortie"
for fichier in "$nom".{deb,tar.gz,AppImage}; do
    sha256sum "$fichier" > "$fichier.sha256"
done
ls -l "$nom".*
