# Paquets et publication

Pousser un tag `vX.Y.Z` sur GitHub fabrique tout et crée la version (`.github/workflows/release.yml`). Rien d'autre ne le lance. Si un seul paquet échoue, rien n'est publié.

1. Mettre `X.Y.Z` dans `app/Cargo.toml` (puis `cargo check` pour `Cargo.lock`) et dans `PKGBUILD` (`pkgver`, avec `pkgrel=1`).
2. `python paquet/licences.py` si `Cargo.lock` a changé : la CI refuse des licences périmées.
3. `git tag vX.Y.Z && git push origin vX.Y.Z`

| Fichier | Pour |
|---|---|
| `TI-SCREEN-TURBO-Setup.exe` | Windows, installeur |
| `TI-SCREEN-TURBO-Portable.exe` | Windows, sans installation |
| `ti-screen-turbo-…-x86_64.pkg.tar.zst` | Arch |
| `ti-screen-turbo_…_amd64.deb` | Debian 13, Ubuntu 24.04, et plus récents |
| `TITURBO.8xp`, `clibs.8xg` | la calculatrice, pour l'installer à la main |
| `LICENSES.txt` | toutes les licences |
| `TI-SCREEN-TURBO-…-x86_64.AppImage` | les autres, glibc 2.39 ou plus |

Linux : il faut KDE Plasma en Wayland.

- L'app embarque `calculatrice/bin/TITURBO.8xp` : le recompiler et l'enregistrer avant le tag, avec la CE v13.0. La CI le recompile (`calculatrice/verifier.sh`) et refuse de publier s'il ne vient pas du code.
- `preparer.sh` installe de quoi compiler, `deb.sh` et `appimage.sh` fabriquent dans `sortie/`.
