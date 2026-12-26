# Fabrique sortie/TI-SCREEN-TURBO-Setup.exe, et le meme programme sans installation, -Portable.exe. Usage : python faire.py
# L'exe distribue differe de `cargo build` : tout processeur 64 bits recent, rien a installer a cote, aucun chemin de ce PC.
import os, re, shutil, subprocess, sys
from pathlib import Path

ici = Path(__file__).resolve().parent
app = ici.parent / 'app'
maison = Path.home()
CIBLE = 'x86_64-pc-windows-msvc'
version = re.search(r'^version = "(.+)"', (app / 'Cargo.toml').read_text(encoding='utf-8'), re.M)[1]

options = ['-Ctarget-cpu=x86-64-v2', '-Ctarget-feature=+crt-static', '-Clink-arg=/PDBALTPATH:%_PDB%']
# le dernier qui correspond gagne : du plus large au plus precis
options += [f'--remap-path-prefix={a}={b}' for a, b in ((maison, 'pc'), (maison / '.cargo', 'cargo'), (ici.parent, 'src'))]
env = os.environ | {'CARGO_ENCODED_RUSTFLAGS': '\x1f'.join(options), 'TI_DISTRIBUEE': '1'}
subprocess.run(['cargo', 'build', '--release', '--target', CIBLE, *sys.argv[1:]], cwd=app, env=env, check=True)

exe = app / 'target' / CIBLE / 'release' / 'TI-SCREEN-TURBO.exe'
d = exe.read_bytes().lower()
nom = maison.name.lower()
# le dossier personnel, pas le nom seul : il peut etre dans les licences
chemins = [f'{s}{nom}{s}' for s in '\\/']
restes = [m.start() for c in chemins for t in (c.encode(), c.encode('utf-16-le')) for m in re.finditer(re.escape(t), d)]
if restes:
    sys.exit(f'{len(restes)} fois le nom du dossier personnel dans l\'exe, par exemple : ' + repr(d[max(0, restes[0] - 60):restes[0] + 80]))
for dll in (b'vcruntime140', b'msvcp140', b'api-ms-win-crt'):
    if dll in d:
        sys.exit(f'{dll.decode()} : il faudrait l\'installer a cote')

iscc = Path(os.environ['ProgramFiles(x86)']) / 'Inno Setup 6/ISCC.exe'
subprocess.run([iscc, '/Qp', f'/DVersion={version}', f'/DBinaire={exe}', ici / 'installateur.iss'], check=True)
shutil.copy(exe, ici / 'sortie/TI-SCREEN-TURBO-Portable.exe')
for s in sorted((ici / 'sortie').glob('*.exe')):
    print(s, f'{s.stat().st_size / 1e6:.1f} Mo')
