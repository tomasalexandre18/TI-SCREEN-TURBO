# Dessine les polices de l'accueil : ecrit src/polices.h. Usage : python polices.py
# Roboto Condensed (licence Apache 2.0). 4 niveaux par pixel, rangees en colonnes comme l'ecran.
import os
from PIL import Image, ImageDraw, ImageFont

ici = os.path.dirname(os.path.abspath(__file__))
TOUT = ''.join(map(chr, range(32, 127))) + 'ÀÇÉÈÊàâçèéêîïôùû'
# les grandes tailles n'ont que les lettres dont l'accueil se sert
POLICES = [('TITRE', 'Bold', 32, 'TI-SCREENturbo '),
           ('ETAT', 'Bold', 21, "Brancheleâb USCPdéctLpmonéiraidxgsut'"
            'Plug in the USB cable PC connected Session ended The PC is not responding Cable unplugged USB unavailable'),
           ('TEXTE', 'Regular', 16, TOUT)]

with open(os.path.join(ici, 'src/polices.h'), 'w', newline='\n', encoding='utf-8') as f:
    f.write('// genere par polices.py\n')
    for nom, style, taille, lettres in POLICES:
        lettres = sorted(set(lettres))
        p = ImageFont.truetype(os.path.join(ici, f'polices/RobotoCondensed-{style}.ttf'), taille)
        boites = [p.getbbox(c) for c in lettres if c != ' ']
        haut, bas = min(b[1] for b in boites), max(b[3] for b in boites)
        h = (bas - haut + 3) // 4 * 4
        table, pixels = [], []
        for c in lettres:
            l = max(1, round(p.getlength(c)))
            im = Image.new('L', (l, h))
            ImageDraw.Draw(im).text((0, -haut), c, 255, p)
            table.append((ord(c), l, len(pixels)))
            for x in range(l):
                for y in range(0, h, 4):
                    pixels.append(sum(min(3, (im.getpixel((x, y + k)) * 3 + 127) // 255) << 2 * k for k in range(4)))
        f.write(f'static const uint8_t PIXELS_{nom}[] = {{{",".join(map(str, pixels))}}};\n')
        f.write(f'static const lettre_t LETTRES_{nom}[] = {{{",".join("{%d,%d,%d}" % t for t in table)}}};\n')
        f.write(f'static const police_t {nom} = {{{h}, {len(table)}, LETTRES_{nom}, PIXELS_{nom}}};\n')
        print(nom, h, 'pixels de haut,', len(pixels) + 4 * len(table), 'octets')
