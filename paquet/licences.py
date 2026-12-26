# Ecrit app/fichiers/licences.txt : la licence du projet et celles de tout ce qui est dans les programmes distribues.
# A relancer quand Cargo.lock change. `python licences.py --verifier` echoue si le fichier n'est plus a jour.
import json, re, subprocess, sys
from pathlib import Path

ici = Path(__file__).resolve().parent
app = ici.parent / 'app'
sortie = app / 'fichiers/licences.txt'
CIBLES = ('x86_64-pc-windows-msvc', 'x86_64-unknown-linux-gnu')
MODELES = {'MIT': 'mit', 'Apache-2.0': 'apache-2.0', 'BSL-1.0': 'bsl-1.0'}


def cargo(*a):
    return subprocess.run(['cargo', *a, '--locked'], cwd=app, capture_output=True, check=True).stdout.decode('utf-8')


def lire(p):
    return '\n'.join(l.rstrip() for l in Path(p).read_text(encoding='utf-8', errors='replace').lstrip('\ufeff').splitlines()).strip('\n')


# seulement ce qui finit dans les programmes, pas les outils de compilation
dedans = set()
for c in CIBLES:
    for l in cargo('tree', '-e', 'normal', '--target', c, '--prefix', 'none', '-f', '{p}').splitlines():
        if m := re.match(r'(\S+) v(\S+)', l):
            dedans.add((m[1], m[2]))
paquets = [p for p in json.loads(cargo('metadata', '--format-version', '1'))['packages'] if p['source'] and (p['name'], p['version']) in dedans]
paquets.sort(key=lambda p: (p['name'], p['version']))

textes = {}  # texte sans mise en page -> (texte, paquets)
for p in paquets:
    d = Path(p['manifest_path']).parent
    f = sorted((x for x in d.rglob('*') if x.is_file() and re.match(r'(?i)(licen[sc]e|copying|notice|unlicense|copyright)', x.name) and x.suffix.lower() not in ('.rs', '.py', '.json', '.html')), key=lambda x: x.relative_to(d).as_posix())
    trouves = [lire(x) for x in f]
    if not trouves:
        choix = next((n for n in MODELES if n in p['license']), None) or sys.exit(f'{p["name"]} : pas de texte pour {p["license"]}')
        qui = ', '.join(re.sub(r'\s*<.*?>', '', a) for a in p['authors']) or f'the {p["name"]} contributors'
        trouves = [re.sub(r'\[year\] \[fullname\]', qui, lire(ici / f'licences/{MODELES[choix]}.txt'))]
    for t in trouves:
        if t:
            textes.setdefault(re.sub(r'\s+', ' ', t), (t, []))[1].append(f'{p["name"]} {p["version"]}')

trait = '=' * 100
o = [f'''TI-SCREEN-TURBO
Copyright (C) 2026 Alexandre TOMAS

This program is free software: you can redistribute it and/or modify it under the terms of the GNU General Public
License, version 3, as published by the Free Software Foundation. It comes without any warranty.
Source code: https://github.com/tomasalexandre18/TI-SCREEN-TURBO

Independent project. Not affiliated with, endorsed or sponsored by Texas Instruments, Parsec, Unity or any other company
or project named here. All trademarks belong to their owners.

NOT INCLUDED, downloaded from their publisher when you ask for them, under their own terms:
- TI calculator USB driver, part of TI Connect CE, (C) Texas Instruments: https://education.ti.com
- Parsec Virtual Display Driver, (C) Parsec / Unity: https://parsec.app
- arTIfiCE, by YvanTT, GPL-3.0: https://github.com/YvanTT/arTIfiCE

INCLUDED:
- CE C/C++ toolchain and libraries, by the CE Programming team, LGPL-3.0, unmodified. The libraries sent to the calculator
  and the runtime linked in TITURBO: https://github.com/CE-Programming/toolchain
- Roboto Condensed, Copyright 2011 Google Inc., Apache-2.0: letters of TITURBO's home page
- fake-input protocol, Copyright 2015 Martin Graesslin, LGPL-2.1-or-later, unmodified: https://invent.kde.org/libraries/plasma-wayland-protocols
- Slint, by SixtyFPS GmbH, used under GPL-3.0: https://slint.dev
- Rust standard library, by the Rust project, MIT OR Apache-2.0: https://www.rust-lang.org
- AppImage runtime (AppImage file only), by the AppImage project, MIT: https://github.com/AppImage/type2-runtime
- {len(paquets)} Rust packages, listed below with their licence, then the text of each licence
''']
o += [f'  {p["name"]} {p["version"]} : {p["license"] or "see text"}' + (f' : {p["repository"]}' if p['repository'] else '') for p in paquets]
for nom, f in (('GNU General Public License 3', ici.parent / 'LICENSE'), ('GNU Lesser General Public License 3', ici / 'licences/lgpl-3.0.txt'), ('GNU Lesser General Public License 2.1', ici / 'licences/lgpl-2.1.txt'), ('Apache License 2.0', ici / 'licences/apache-2.0.txt')):
    o += ['', trait, nom, trait, '', lire(f)]
deja = {re.sub(r'\s+', ' ', lire(f)) for f in (ici.parent / 'LICENSE', *(ici / 'licences').glob('*.txt'))}
for cle, (t, noms) in textes.items():
    if cle not in deja:
        o += ['', trait, *noms, trait, '', t]
texte = '\n'.join(o) + '\n'

if '--verifier' in sys.argv:
    if lire(sortie) != texte.strip('\n'):
        sys.exit('licences.txt n\'est plus a jour : python paquet/licences.py')
else:
    sortie.write_text(texte, encoding='utf-8', newline='\n')
print(f'{len(paquets)} paquets, {len(textes)} textes, {len(texte) / 1e3:.0f} Ko')
