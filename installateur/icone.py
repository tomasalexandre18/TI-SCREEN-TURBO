# Dessine icone.ico et icone.png : la calculatrice de l'icone du tray (app/src/tray.rs), en grand.
from pathlib import Path
from PIL import Image, ImageDraw
ici = Path(__file__).resolve().parent

def dessiner(n):
    N = n * 16
    im = Image.new('RGBA', (N, N))
    d = ImageDraw.Draw(im)
    def r(a, b, c, e, rayon, couleur):
        d.rounded_rectangle([a * N, b * N, c * N - 1, e * N - 1], rayon * N, couleur)
    r(.16, .02, .84, .98, .08, '#333941')
    r(.24, .11, .76, .52, .03, '#FF7A1A')
    for i in range(3):
        for j in range(2 if n < 32 else 3):
            pas = .19 if n < 32 else .125
            r(.25 + i * .185, .60 + j * pas, .38 + i * .185, .60 + j * pas + pas * .68, .015, '#D5DBE1')
    return im.resize((n, n), Image.LANCZOS)

T = [256, 128, 64, 48, 40, 32, 24, 20, 16]
images = [dessiner(n) for n in T]
images[0].save(ici / 'icone.ico', sizes=[(n, n) for n in T], append_images=images[1:])
images[0].save(ici / 'icone.png')
