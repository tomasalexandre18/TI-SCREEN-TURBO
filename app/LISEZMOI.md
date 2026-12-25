# TI-SCREEN-TURBO, l'app

`cargo run --release` ; l'exe est `target/release/TI-SCREEN-TURBO.exe`. `--tray` démarre fenêtre fermée. Parcours complet : `../docs/parcours-app.html`.

| Fichier | Rôle |
|---|---|
| `ui/app.slint` | la fenêtre (Slint, dessinée par wgpu) |
| `src/service.rs` | surveille, vérifie, installe, affiche ; tourne fenêtre fermée |
| `src/kit.rs` | ce qui doit être sur la calculatrice ; télécharge arTIfiCE 2.1 et contrôle son empreinte |
| `src/tray.rs` | icône, menu, notifications, verrouillage du PC |
| `src/prefs.rs` | réglages (`%LOCALAPPDATA%\TI-SCREEN-TURBO`), démarrage avec Windows |

- `--apercu DOSSIER` : une image de chaque écran, sans calculatrice.
- `fichiers/clibs.8xg` : bibliothèques C de la CE (https://github.com/CE-Programming/toolchain).
- Compilé pour ce processeur (`.cargo/config.toml`) : à changer avant de donner l'exe à quelqu'un.
- `%LOCALAPPDATA%\TI-SCREEN-TURBO\journal.txt` : ce que l'app a fait, avec l'heure.

## Pilotes

| Pilote | Qui l'installe |
|---|---|
| TITURBO (WinUSB) | Windows, tout seul (TITURBO 0x0607) |
| Écran virtuel (Parsec VDD 0.45) | l'app, bouton « Installer » : fichier officiel, empreinte vérifiée, autorisation administrateur |
| Mode normal (TI) | l'app, bouton « Installer » : pilote WinUSB signé par TI, pris dans l'installateur officiel de TI Connect CE ; sinon lien vers le site de TI |

Essais, version de développement seulement (lente) : `TI_SIMULER=sans-parsec` ou `sans-ti`.
