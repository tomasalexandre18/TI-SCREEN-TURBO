# Paquets et publication

Pousser un tag `vX.Y.Z` sur GitHub fabrique tout et crée la version (`.github/workflows/release.yml`). Rien d'autre ne le lance. Si un seul paquet échoue, rien n'est publié.

1. Mettre `X.Y.Z` dans `app/Cargo.toml` (puis `cargo check` pour `Cargo.lock`) et dans `PKGBUILD` (`pkgver`, avec `pkgrel=1`).
2. `python paquet/licences.py` si `Cargo.lock` a changé : la CI refuse des licences périmées.
3. Écrire la partie `## X.Y.Z` de `CHANGELOG.md`, en anglais : elle devient la description de la release (`python paquet/notes.py X.Y.Z` la montre). La CI refuse une version qui n'y est pas.
4. `git tag vX.Y.Z && git push origin vX.Y.Z`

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

- L'app embarque TITURBO, qui n'est pas dans le dépôt : `calculatrice/fabriquer.sh` le fabrique dans `calculatrice/bin`, à faire avant de compiler l'app. La CI le fait toute seule.
- `preparer.sh` installe de quoi compiler, `deb.sh` et `appimage.sh` fabriquent dans `sortie/`.

## Mises à jour

L'app cherche une version plus récente au démarrage, puis une fois par jour, et ne fait rien sans un clic. Setup, Portable et AppImage se remplacent ; Arch et `.deb` ouvrent la page de la release.

- Le dépôt doit être public.
- Ne pas changer la fin des noms : `-Setup.exe`, `-Portable.exe`, `-x86_64.AppImage`.
- Activer les releases immuables dans les réglages du dépôt GitHub.
- Essai : compiler avec `TI_MAJ_ESSAI=http://127.0.0.1:PORT`, qui répond à `/latest` comme GitHub.
