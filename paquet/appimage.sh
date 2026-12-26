#!/bin/bash
# Fabrique sortie/TI-SCREEN-TURBO-VERSION-x86_64.AppImage. Le bureau, PipeWire et la carte graphique restent ceux du
# systeme ; il faut une glibc au moins aussi recente qu'ici.
set -euo pipefail
cd "$(dirname "$0")"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' ../app/Cargo.toml | head -1)
exe=$(./compiler.sh)
t=$(mktemp -d)
trap 'rm -rf "$t"' EXIT
prendre() { # ADRESSE EMPREINTE FICHIER
  curl -sSfL --retry 3 -o "$3" "https://github.com/AppImage/$1"
  echo "$2  $3" | sha256sum -c --quiet
}
prendre appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0 "$t/outil"
prendre type2-runtime/releases/download/20251108/runtime-x86_64 2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d "$t/moteur"
chmod +x "$t/outil"
r="$t/racine"
./poser.sh "$exe" "$r"
strip "$r/usr/bin/ti-screen-turbo"
# l'app demande elle-meme le droit USB
rm -r "$r/usr/lib"
sed 's|^Exec=.*|Exec=ti-screen-turbo|' ti-screen-turbo.desktop > "$r/ti-screen-turbo.desktop"
cp ../installateur/icone.png "$r/ti-screen-turbo.png"
ln -s usr/bin/ti-screen-turbo "$r/AppRun"
mkdir -p sortie
ARCH=x86_64 "$t/outil" --appimage-extract-and-run --no-appstream --runtime-file "$t/moteur" "$r" "sortie/TI-SCREEN-TURBO-$version-x86_64.AppImage"
