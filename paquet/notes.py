"Ecrit la description d'une release : la partie de CHANGELOG.md, puis quel fichier prendre. python paquet/notes.py X.Y.Z"
import re
import sys
from pathlib import Path

DEPOT = 'https://github.com/tomasalexandre18/TI-SCREEN-TURBO'

def notes(v):
    texte = (Path(__file__).resolve().parent.parent / 'CHANGELOG.md').read_text(encoding='utf-8')
    parties = dict(re.findall(r'^## (\S+)[^\n]*\n(.*?)(?=^## |\Z)', texte, re.M | re.S))
    if not parties.get(v, '').strip():
        sys.exit(f'CHANGELOG.md ne dit rien de la version {v}')
    fichier = lambda n: f'[`{n}`]({DEPOT}/releases/download/v{v}/{n})'
    return f'''## What's new

{parties[v].strip()}

## Download

| System | File |
|---|---|
| Windows 10 / 11 | {fichier('TI-SCREEN-TURBO-Setup.exe')} |
| Windows, nothing to install | {fichier('TI-SCREEN-TURBO-Portable.exe')} |
| Arch | {fichier(f'ti-screen-turbo-{v}-1-x86_64.pkg.tar.zst')} |
| Debian 13, Ubuntu 24.04 and later | {fichier(f'ti-screen-turbo_{v}_amd64.deb')} |
| Other Linux | {fichier(f'TI-SCREEN-TURBO-{v}-x86_64.AppImage')} |

Plug in the calculator, open the app, follow it. `TITURBO.8xp` and `clibs.8xg` are only for installing by hand.

The files are not signed, so Windows may show a warning: *More info*, then *Run anyway*. Checksums are in `SHA256SUMS`.

[Report a bug]({DEPOT}/issues/new/choose) · Not affiliated with Texas Instruments.
'''

if __name__ == '__main__':
    sys.stdout.buffer.write(notes(sys.argv[1]).encode())
