#!/bin/zsh
# Construit dist/RARAR.app et dist/RARAR.dmg, puis contrôle le résultat.
set -euo pipefail
root=${0:A:h}; dist=$root/dist; work=$(mktemp -d); trap 'rm -rf $work' EXIT
mkdir -p $dist

echo "Construction…"
xcodebuild -project $root/macos/RARAR.xcodeproj -scheme RARAR -configuration Release \
    -destination 'generic/platform=macOS' -derivedDataPath ${DERIVED_DATA:-$root/macos/build} build > $work/build.log 2>&1 \
    || { grep -E "error:" $work/build.log; tail -20 $work/build.log; exit 1 }
app=${DERIVED_DATA:-$root/macos/build}/Build/Products/Release/RARAR.app

echo "Contrôles…"
[[ $(lipo -archs $app/Contents/MacOS/RARAR) == arm64 ]] || { echo "Architecture inattendue"; exit 1 }
codesign --verify --deep --strict $app
if grep -rqF "$HOME" $app; then echo "Un chemin personnel figure dans l’app :"; grep -rlF "$HOME" $app; exit 1; fi
[[ -s $app/Contents/Resources/Licences.txt ]] || { echo "Licences absentes"; exit 1 }

echo "Image disque…"
mkdir $work/RARAR
ditto $app $work/RARAR/RARAR.app
ln -s /Applications $work/RARAR/Applications
hdiutil create -quiet -volname RARAR -srcfolder $work/RARAR -fs APFS -format ULFO $work/RARAR.dmg
hdiutil verify -quiet $work/RARAR.dmg
rm -rf $dist/RARAR.app $dist/RARAR.dmg $dist/RARAR.dmg.sha256
ditto $app $dist/RARAR.app
mv $work/RARAR.dmg $dist/RARAR.dmg
(cd $dist && shasum -a 256 RARAR.dmg > RARAR.dmg.sha256)
du -sh $dist/RARAR.app $dist/RARAR.dmg
