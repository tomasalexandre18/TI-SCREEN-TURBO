# TI-SCREEN-TURBO, l'app

`cargo run --release` ; l'exe est `target/release/TI-SCREEN-TURBO.exe`. `--tray` démarre fenêtre fermée. Parcours complet : `../docs/parcours-app.html`.

| Fichier | Rôle |
|---|---|
| `ui/app.slint` | la fenêtre (Slint, dessinée par wgpu) |
| `src/service.rs` | surveille, vérifie, installe, affiche ; tourne fenêtre fermée |
| `src/kit.rs` | ce qui doit être sur la calculatrice ; télécharge arTIfiCE 2.1 et contrôle son empreinte |
| `src/apropos.rs` | page « À propos » ; `fichiers/licences.txt` est fait par `../paquet/licences.py` |
| `src/maj.rs` | mises à jour de l'app, depuis les releases GitHub ; seulement dans les versions distribuées (`TI_DISTRIBUEE`) |
| `src/tray.rs` | icône, menu, notifications, verrouillage du PC |
| `src/prefs.rs` | réglages (`%LOCALAPPDATA%\TI-SCREEN-TURBO`), démarrage avec Windows |

- `--apercu DOSSIER LANGUE` : une image de chaque écran, sans calculatrice.
- `fichiers/clibs.8xg` : bibliothèques C de la CE (https://github.com/CE-Programming/toolchain).
- Compilé pour ce processeur (`.cargo/config.toml`)  : ne jamais donner cet exe, prendre ceux de `../paquet/LISEZMOI.md`.
- `%LOCALAPPDATA%\TI-SCREEN-TURBO\journal.txt` : ce que l'app a fait, avec l'heure.

## Pilotes

| Pilote | Qui l'installe |
|---|---|
| TITURBO (WinUSB) | Windows, tout seul (TITURBO 0x0607) |
| Écran virtuel (Parsec VDD 0.45) | l'app, bouton « Installer » : fichier officiel, empreinte vérifiée, autorisation administrateur |
| Mode normal (TI) | l'app, bouton « Installer » : pilote WinUSB signé par TI, pris dans l'installateur officiel de TI Connect CE ; sinon lien vers le site de TI |

Essais, version de développement seulement (lente) : `TI_SIMULER=sans-parsec` ou `sans-ti`.

## Langues

Le code est en anglais. Chaque autre langue est un fichier `langues/CODE/LC_MESSAGES/ti-screen-turbo-app.po` (Poedit sait l'ouvrir).
Pour en ajouter une : copier le dossier `fr`, changer `Language` et `X-Language-Name`, traduire. Elle apparaît toute seule dans les réglages,
et `cargo test` dit ce qui manque.

TITURBO suit le modèle : français sur TI-83 Premium CE et 82 Advanced, anglais ailleurs (`LANGUES` dans `calculatrice/src/accueil.c`).

## Windows et Linux

Ce qui dépend du système est dans `src/windows` et `src/linux`, avec les mêmes fonctions des deux côtés ; pareil dans `client/src`, et dans `gestion/src/usb`.
Linux compile, mais n'a jamais tourné. Reste à faire, marqué `A FAIRE` : écran virtuel, capture, liste des écrans, clavier et souris.
