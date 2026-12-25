# Assemble src/decodeur.fasmg : ecrit src/decodeur.h (le code) et ../client/src/adresses.rs (les operations).
# Usage : python assembler.py CHEMIN_CEDEV, puis make
import os, re, subprocess, sys

ce = sys.argv[1]
ici = os.path.dirname(os.path.abspath(__file__))
src = open(os.path.join(ici, 'src/decodeur.fasmg'), encoding='utf-8').read()
noms = re.findall(r'^\tdl\t(\w+)$', src[src.index('; adresses pour le PC'):], re.M)
os.makedirs(os.path.join(ici, 'obj'), exist_ok=True)
tmp, sortie = os.path.join(ici, 'obj', 'decodeur.asm'), os.path.join(ici, 'obj', 'decodeur.bin')
open(tmp, 'w', encoding='utf-8').write("include 'commands.alm'\ninclude 'ez80.alm'\n" + src)
subprocess.run([os.path.join(ce, 'bin', 'fasmg'), tmp, sortie], check=True,
               env={**os.environ, 'INCLUDE': os.path.join(ce, 'meta')})
b = open(sortie, 'rb').read()
q = len(b) - 3 * len(noms)
A = {n: int.from_bytes(b[q + 3 * i:q + 3 * i + 3], 'little') for i, n in enumerate(noms)}


def tableau(n, d):
    return f'static const uint8_t {n}[] = {{' + ','.join(map(str, d)) + '};\n'


def o(n):
    return A[n] & 255


def liste(p, r):
    return [o(f'{p}_{n}') for n in r]


with open(os.path.join(ici, 'src/decodeur.h'), 'w', newline='\n') as f:
    f.write('// genere par assembler.py\n' + tableau('CODE_RAPIDE', b[:1024]) + tableau('CODE_LENT', b[1024:q]))
with open(os.path.join(ici, '../client/src/adresses.rs'), 'w', newline='\n') as f:
    f.write(f"""// genere par calculatrice/assembler.py
const A_SPECIAL: u8 = {o('special')};
const A_COPIE: [u8; 4] = {liste('copie', range(1, 5))};
const A_COPIE_V: u8 = {o('copie_v')};
const A_JOINT: [u8; 4] = {liste('joint', range(1, 5))};
const A_JOINT_V: u8 = {o('joint_v')};
const A_SAUT: u8 = {o('saut')};
const A_RELANCE: u8 = {o('relance')};
/// saut de n pixels : A_SAUTS + 18 - 2n
const A_SAUTS: u8 = {o('sauts_9')};
const A_PLAGE: [u8; 6] = {[o(f'plage_{n}') if f'plage_{n}' in A else 0 for n in range(2, 8)]};
/// decalage vers la fin de la colonne
const A_GLISSE: u8 = {o('glisse')};
const A_VECTEUR_G: u32 = {A['vecteur_6']};
const A_PLAGE_P: u8 = {o('plage_p')};
const A_TABLE_V: u8 = {o('table_v')};
const A_TABLE_J: u8 = {o('table_j')};
const A_MOUV: [u8; 5] = {liste('mouv', range(1, 6))};
const A_VECTEUR: [u32; 5] = {[A[f'vecteur_{n}'] for n in range(1, 6)]};
""")
print(f'{q - 1024} octets lents, {len(noms)} adresses')
