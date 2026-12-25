#include "accueil.h"
#include <stddef.h>

#ifndef ECRAN
#define ECRAN ((uint16_t *)0xD40000)
#endif

typedef struct { uint8_t code, largeur; uint16_t debut; } lettre_t;
typedef struct { uint8_t hauteur, nombre; const lettre_t *lettres; const uint8_t *pixels; } police_t;
#include "polices.h"

#define RVB(r, v, b) ((uint16_t)(((r) >> 3) << 11 | ((v) >> 2) << 5 | (b) >> 3))
#define FOND RVB(13, 17, 23)
#define CARTE RVB(28, 35, 46)
#define TOUCHE RVB(48, 58, 74)
#define BLANC RVB(240, 244, 248)
#define GRIS RVB(152, 164, 180)
#define BLEU RVB(56, 189, 248)
#define VERT RVB(74, 222, 128)
#define ORANGE RVB(251, 176, 64)
#define ROUGE RVB(248, 113, 113)

// L'ecran est range en 320 colonnes de 240 pixels.
#ifdef __ez80__
// dessin.asm
void remplir(uint16_t *d, int l, int h, uint16_t c);
void glyphe(uint16_t *d, const uint8_t *o, uint8_t l, uint8_t q, const uint16_t *teintes);
#define TEINTES ((uint16_t *)0xD0A900)      // libre, et multiple de 256
#else
// memes dessins, pour l'apercu sur PC
static void remplir(uint16_t *d, int l, int h, uint16_t c) {
    for (; l; l--, d += 240)
        for (int i = 0; i < h; i++) d[i] = c;
}
static void glyphe(uint16_t *d, const uint8_t *o, uint8_t l, uint8_t q, const uint16_t *teintes) {
    for (; l; l--, d += 240)
        for (int i = 0; i < 4 * q; i++) {
            uint8_t n = o[i / 4] >> i % 4 * 2 & 3;
            if (i % 4 == 3) { if (i == 4 * q - 1) o += q; }
            if (n) d[i] = teintes[n];
        }
}
static uint16_t TEINTES[4];
#endif

static void rectangle(int x, int y, int l, int h, uint16_t c) {
    if (l > 0 && h > 0) remplir(ECRAN + (unsigned)x * 240 + y, l, h, c);
}

static void arrondi(int x, int y, int l, int h, uint16_t c) {
    rectangle(x + 2, y, l - 4, h, c);
    rectangle(x + 1, y + 1, 1, h - 2, c);
    rectangle(x + l - 2, y + 1, 1, h - 2, c);
    rectangle(x, y + 2, 1, h - 4, c);
    rectangle(x + l - 1, y + 2, 1, h - 4, c);
}

static uint16_t melange(uint16_t a, uint16_t b, uint8_t n) {
    uint8_t m = 3 - n;
    uint8_t r = ((a >> 11) * m + (b >> 11) * n) / 3;
    uint8_t v = ((a >> 5 & 63) * m + (b >> 5 & 63) * n) / 3;
    uint8_t q = ((a & 31) * m + (b & 31) * n) / 3;
    return (uint16_t)r << 11 | (uint16_t)v << 5 | q;
}

// Renvoie l'abscisse de la suite. UTF-8, lettres accentuees du francais seulement ; coupe au bord du cadre.
// `fond` : couleur deja peinte dessous.
static int texte(const police_t *p, int x, int y, const char *s, uint16_t c, uint16_t fond) {
    TEINTES[0] = fond;
    TEINTES[1] = melange(fond, c, 1);
    TEINTES[2] = melange(fond, c, 2);
    TEINTES[3] = c;
    const lettre_t *fin = p->lettres + p->nombre;
    while (*s) {
        uint8_t code = *s++;
        if (code == 0xC3 && *s) code = (uint8_t)*s++ + 0x40;
        const lettre_t *l = p->lettres;
        // la police complete commence par tout l'ASCII, dans l'ordre
        if (p->nombre > 95 && code >= 32 && code < 127) l += code - 32;
        while (l != fin && l->code != code) l++;
        if (l == fin) continue;
        if (x + l->largeur > 302) break;
        glyphe(ECRAN + (unsigned)x * 240 + y, p->pixels + l->debut, l->largeur, p->hauteur / 4, TEINTES);
        x += l->largeur;
    }
    return x;
}

// Une langue de plus : une entree ici et dans langue_t, et ses lettres dans polices.py.
static const struct {
    const char *slogan, *touche, *quitter, *lumiere;
    struct { const char *titre, *un, *deux; uint16_t couleur; } pages[DIRECT];
} LANGUES[] = {
[ANGLAIS] = {"Your PC, live on your calculator", "clear", "Quit", "Brightness", {
    [SANS_CABLE] = {"Plug in the USB cable", "Connect the calculator to your PC.", "", BLEU},
    [BRANCHE] = {"PC connected", "Start TI-SCREEN-TURBO on the PC:", "the picture will appear by itself.", VERT},
    [TERMINE] = {"Session ended", "The PC stopped sending.", "Start it again on the PC to resume.", BLEU},
    [MUET] = {"The PC is not responding", "Program closed, or PC asleep.", "Start it again on the PC to resume.", ORANGE},
    [DEBRANCHE] = {"Cable unplugged", "The picture has stopped.", "Plug it back in to resume.", ORANGE},
    [ERREUR] = {"USB unavailable", "Quit with clear, then reopen TITURBO.", "If it persists, reset the calculator.", ROUGE},
}},
[FRANCAIS] = {"Le PC en direct sur la calculatrice", "annul", "Quitter", "Luminosité", {
    [SANS_CABLE] = {"Branche le câble USB", "Relie la calculatrice à un port USB du PC.", "", BLEU},
    [BRANCHE] = {"PC détecté", "Lance ti-screen-turbo sur le PC :", "l'image arrivera toute seule.", VERT},
    [TERMINE] = {"Session terminée", "Le PC a arrêté l'envoi.", "Relance ti-screen-turbo pour reprendre.", BLEU},
    [MUET] = {"Le PC ne répond plus", "Programme fermé, ou PC en veille.", "Relance ti-screen-turbo pour reprendre.", ORANGE},
    [DEBRANCHE] = {"Câble débranché", "L'image s'est arrêtée.", "Rebranche-le : elle reprendra toute seule.", ORANGE},
    [ERREUR] = {"USB indisponible", "Quitte avec annul, puis relance TITURBO.", "Si ça continue, redémarre la calculatrice.", ROUGE},
}},
};
langue_t langue;
#define PAGES LANGUES[langue].pages

void animer(page_t page, uint8_t temps) {
    if (page != SANS_CABLE && page != BRANCHE) return;
    for (uint8_t i = 0; i < 3; i++)
        arrondi(266 + 11 * i, 104, 7, 7, i == temps % 3 ? PAGES[page].couleur : TOUCHE);
}

void batterie(uint8_t niveau, bool charge) {
    if (niveau > 4) niveau = 4;
    rectangle(274, 210, 28, 14, GRIS);
    rectangle(302, 214, 2, 6, GRIS);
    rectangle(276, 212, 24, 10, FOND);
    rectangle(277, 213, 1 + niveau * 21 / 4, 8, charge || niveau > 1 ? VERT : ROUGE);
}

// Une ligne du cadre, si elle change.
static void ligne(const police_t *p, int y, const char **avant, const char *s, uint16_t c, bool vide) {
    if (!vide) {
        if (*avant == s) return;
        rectangle(32, y, 270, p->hauteur, CARTE);
    }
    *avant = s;
    texte(p, 32, y, s, c, CARTE);
}

void accueil(page_t page, const char *message, bool tout) {
    static const char *titre, *un, *deux;
    const uint16_t c = PAGES[page].couleur;
    if (tout) {
        rectangle(0, 0, 320, 240, FOND);
        int x = texte(&TITRE, 16, 18, "TI-SCREEN ", BLANC, FOND);
        texte(&TITRE, x, 18, "turbo", BLEU, FOND);
        texte(&TEXTE, 17, 52, LANGUES[langue].slogan, GRIS, FOND);
    }

    if (tout) arrondi(16, 84, 288, 104, CARTE);
    rectangle(16, 92, 4, 88, c);
    ligne(&ETAT, 96, &titre, PAGES[page].titre, c, tout);
    if (message[0]) un = NULL;      // meme adresse, autre contenu
    ligne(&TEXTE, 130, &un, message[0] ? message : PAGES[page].un, BLANC, tout);
    ligne(&TEXTE, 154, &deux, PAGES[page].deux, GRIS, tout);
    animer(page, 0);
    if (!tout) return;

    arrondi(16, 206, 48, 22, TOUCHE);
    texte(&TEXTE, 23, 207, LANGUES[langue].touche, BLANC, TOUCHE);
    texte(&TEXTE, 70, 207, LANGUES[langue].quitter, GRIS, FOND);
    arrondi(132, 206, 36, 22, TOUCHE);
    for (uint8_t i = 0; i < 5; i++) {       // fleches haut et bas
        rectangle(140 + i, 219 - i, 1, 1 + i, BLANC);
        rectangle(148 - i, 219 - i, 1, 1 + i, BLANC);
        rectangle(152 + i, 214, 1, 1 + i, BLANC);
        rectangle(160 - i, 214, 1, 1 + i, BLANC);
    }
    texte(&TEXTE, 174, 207, LANGUES[langue].lumiere, GRIS, FOND);
}
