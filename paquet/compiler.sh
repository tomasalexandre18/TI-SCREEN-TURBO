#!/bin/bash
# Compile l'app pour la distribuer : tout processeur 64 bits recent, aucun chemin de ce PC. Affiche ou est le programme.
set -euo pipefail
cd "$(dirname "$0")/../app"
export PATH="$HOME/.cargo/bin:$PATH" RUSTFLAGS="-Ctarget-cpu=x86-64-v2 --remap-path-prefix=$HOME=home" TI_DISTRIBUEE=1
cargo build --release --locked >&2
exe="$PWD/target/release/TI-SCREEN-TURBO"
if grep -qF -e "$HOME/.cargo" -e "$HOME/.rustup" "$exe"; then
  echo "le dossier personnel est reste dans le programme" >&2
  exit 1
fi
echo "$exe"
