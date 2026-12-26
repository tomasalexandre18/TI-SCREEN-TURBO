#!/bin/bash
# Recompile TITURBO sous Linux et echoue si ce qui est enregistre dans le depot ne vient pas du code : l'app embarque
# bin/TITURBO.8xp. Laisse le nouveau dans bin/.
set -euo pipefail
cd "$(dirname "$0")"
t=$(mktemp -d)
trap 'rm -rf "$t"' EXIT
# un autre compilateur donnerait d'autres octets
curl -sSfL --retry 3 -o "$t/ce.tar.gz" https://github.com/CE-Programming/toolchain/releases/download/v13.0/CEdev-Linux.tar.gz
echo "21ecdfd9b8d9ffc9c2b45e0dc78ec4dc024e82d484cd245f6534941fdbcf397f  $t/ce.tar.gz" | sha256sum -c --quiet
tar -xf "$t/ce.tar.gz" -C "$t"
cp bin/TITURBO.bin bin/TITURBO.8xp src/decodeur.h ../client/src/adresses.rs "$t"
rm -rf obj
python3 assembler.py "$t/CEdev"
PATH="$t/CEdev/bin:$PATH" make -B
cmp src/decodeur.h "$t/decodeur.h"
cmp ../client/src/adresses.rs "$t/adresses.rs"
cmp bin/TITURBO.bin "$t/TITURBO.bin"
# l'en-tete contient l'heure de fabrication, sur 42 octets
cmp -i 53 bin/TITURBO.8xp "$t/TITURBO.8xp"
echo "TITURBO vient bien du code"
