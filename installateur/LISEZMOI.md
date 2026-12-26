# Installateur

`python faire.py` fabrique `sortie/TI-SCREEN-TURBO-Setup.exe`. Il faut Inno Setup 6. La version vient de `app/Cargo.toml`.

- Installe pour l'utilisateur seul, sans demande administrateur ; anglais ou français selon Windows.
- Ferme proprement l'app ouverte (`--quitter`) avant une mise à jour ou une désinstallation.
- La désinstallation enlève aussi les réglages, le journal et les téléchargements. Les pilotes de TI et de Parsec restent.
- L'exe vise tout processeur x86-64-v2 et ne demande rien à côté. `faire.py` refuse un exe où reste le nom du dossier personnel.
- `python icone.py` redessine l'icône.
