#!/bin/sh
# Ce qu'il faut pour compiler sur Debian ou Ubuntu neufs. A lancer en root.
set -eu
export DEBIAN_FRONTEND=noninteractive
apt-get update -q
apt-get install -qy --no-install-recommends build-essential ca-certificates clang curl dpkg-dev file libclang-dev libfontconfig-dev libpipewire-0.3-dev pkg-config
curl -sSf https://sh.rustup.rs | sh -s -- -qy --profile minimal
