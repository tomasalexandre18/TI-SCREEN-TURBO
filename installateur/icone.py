# Dessine icone.ico, icone.png et ../calculatrice/logo.png : le petit ecran devant le grand.
# L'icone pres de l'horloge (app/src/tray.rs) reprend le meme dessin.
from pathlib import Path
from PIL import Image, ImageDraw
ici = Path(__file__).resolve().parent
BLEU, NUIT, ORANGE, BLANC = '#2F6BFF', '#1B2030', '#FF7A1A', '#FFFFFF'

def dessiner(n):
    k = n  # 16 cases de k points, reduites ensuite
    im = Image.new('RGBA', (16 * k, 16 * k))
    d = ImageDraw.Draw(im)
    def r(a, b, c, e, rayon, couleur):
        d.rounded_rectangle([a * k, b * k, c * k - 1, e * k - 1], rayon * k, couleur)
    r(0, 1, 13, 10, 1.7, BLEU)
    r(1.4, 2.4, 11.6, 8.6, .7, NUIT)
    r(5, 6, 16, 15, 1.7, NUIT)
    r(5.6, 6.6, 15.4, 14.4, 1.3, ORANGE)
    r(7, 8, 14, 13, .6, BLANC)
    return im.resize((n, n), Image.LANCZOS)

def pixels():
    "En 16 x 16, sans flou : la calculatrice n'a pas de transparence partielle."
    im = Image.new('RGBA', (16, 16), (255, 255, 255, 0))
    d = ImageDraw.Draw(im)
    for a, b, c, e, couleur in ((0, 1, 13, 10, BLEU), (2, 3, 11, 8, NUIT), (5, 5, 15, 14, (255, 255, 255, 0)), (6, 6, 15, 14, ORANGE), (8, 8, 13, 12, BLANC)):
        d.rectangle([a, b, c - 1, e - 1], couleur)
    return im

T = [256, 128, 64, 48, 40, 32, 24, 20, 16]
images = [pixels() if n == 16 else dessiner(n) for n in T]
images[0].save(ici / 'icone.ico', sizes=[(n, n) for n in T], append_images=images[1:])
images[0].save(ici / 'icone.png')
# convimg rend la transparence en violet : fond blanc
logo = Image.new('RGBA', (16, 16), BLANC)
logo.alpha_composite(pixels())
logo.save(ici.parent / 'calculatrice/logo.png')
