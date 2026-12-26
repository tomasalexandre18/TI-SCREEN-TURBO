#!/bin/bash
# Fabrique bin/TITURBO.8xp, que l'app embarque : a lancer avant de compiler l'app, et apres un changement ici.
# Se sert de la toolchain CE du dossier $CEDEV, sinon la telecharge (Linux). Garder la 13.0 : une autre donne d'autres octets.
set -euo pipefail
cd "$(dirname "$0")"
t=$(mktemp -d)
trap 'rm -rf "$t"' EXIT
if [ -z "${CEDEV:-}" ]; then
  CEDEV="$t/CEdev"
  curl -sSfL --retry 3 -o "$t/ce.tar.gz" https://github.com/CE-Programming/toolchain/releases/download/v13.0/CEdev-Linux.tar.gz
  echo "21ecdfd9b8d9ffc9c2b45e0dc78ec4dc024e82d484cd245f6534941fdbcf397f  $t/ce.tar.gz" | sha256sum -c --quiet
  tar -xf "$t/ce.tar.gz" -C "$t"
fi
cp src/decodeur.h ../client/src/adresses.rs "$t"
rm -rf obj bin
py=python3
$py -c '' 2>/dev/null || py=python
$py assembler.py "$CEDEV"
PATH="$CEDEV/bin:$PATH" make
# le client et la calculatrice doivent venir du meme assemblage
for f in src/decodeur.h ../client/src/adresses.rs; do
  diff -q --strip-trailing-cr "$f" "$t/$(basename "$f")" > /dev/null || { echo "$f a change : l'enregistrer avec le code"; exit 1; }
done
