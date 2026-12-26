#!/bin/bash
# Range le programme et ses fichiers comme une fois installes : `poser.sh PROGRAMME DOSSIER`.
set -euo pipefail
cd "$(dirname "$0")"
install -Dm755 "$1" "$2/usr/bin/ti-screen-turbo"
install -Dm644 70-ti-screen-turbo.rules "$2/usr/lib/udev/rules.d/70-ti-screen-turbo.rules"
install -Dm644 ti-screen-turbo.desktop "$2/usr/share/applications/ti-screen-turbo.desktop"
install -Dm644 ../app/fichiers/licences.txt "$2/usr/share/licenses/ti-screen-turbo/licences.txt"
install -Dm644 ../installateur/icone.png "$2/usr/share/icons/hicolor/256x256/apps/ti-screen-turbo.png"
