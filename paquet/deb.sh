#!/bin/bash
# Fabrique sortie/ti-screen-turbo_VERSION_amd64.deb. Il va aussi sur les Debian et Ubuntu plus recents que celui ou il
# tourne : le faire sur le plus ancien, Ubuntu 24.04.
set -euo pipefail
cd "$(dirname "$0")"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' ../app/Cargo.toml | head -1)
exe=$(./compiler.sh)
t=$(mktemp -d)
trap 'rm -rf "$t"' EXIT
r="$t/racine"
./poser.sh "$exe" "$r"
strip "$r/usr/bin/ti-screen-turbo"
# les bibliotheques liees, avec leur nom et leur version ici
mkdir "$t/debian"
printf 'Source: ti-screen-turbo\n\nPackage: ti-screen-turbo\nArchitecture: amd64\n' > "$t/debian/control"
liees=$(cd "$t" && dpkg-shlibdeps -O racine/usr/bin/ti-screen-turbo | sed 's/^shlibs:Depends=//')
# celles que l'app ouvre en marchant ; kscreen-doctor regle le zoom de l'ecran virtuel
mkdir "$r/DEBIAN"
cat > "$r/DEBIAN/control" <<FIN
Package: ti-screen-turbo
Version: $version
Architecture: amd64
Maintainer: TI-SCREEN-TURBO
Installed-Size: $(du -sk "$r/usr" | cut -f1)
Depends: $liees, curl, libegl1, libwayland-client0, libxkbcommon0, pipewire, pkexec, xdg-utils
Recommends: kwin-wayland, libkscreen-bin | libkf5screen-bin, mesa-vulkan-drivers | libvulkan1
Section: utils
Priority: optional
Description: PC screen on a TI-84 Plus CE or TI-83 Premium CE over USB
 Needs KDE Plasma on Wayland.
FIN
install -Dm644 ../app/fichiers/licences.txt "$r/usr/share/doc/ti-screen-turbo/copyright"
chmod -R u=rwX,go=rX "$r"
mkdir -p sortie
f="sortie/ti-screen-turbo_${version}_amd64.deb"
dpkg-deb --root-owner-group --build "$r" "$f"
