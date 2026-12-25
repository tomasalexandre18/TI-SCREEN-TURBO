// Dessine chaque page d'accueil sur le PC, avec le meme code que la calculatrice :
//   gcc -O2 -o apercu apercu.c && apercu DOSSIER [fr]
#include <stdint.h>
#include <stdio.h>
#include <string.h>
static uint16_t ecran[320 * 240];
#define ECRAN ecran
#include "src/accueil.c"

int main(int n, char **a) {
    langue = n > 2 ? FRANCAIS : ANGLAIS;
    for (int p = 0; p < DIRECT; p++) {
        char nom[512];
        accueil(p, p == TERMINE ? "12 min 05, 59 fps" : "", true);
        batterie(p == MUET ? 1 : 4 - p % 4, p == BRANCHE);
        snprintf(nom, sizeof nom, "%s/page%d.ppm", n > 1 ? a[1] : ".", p);
        FILE *f = fopen(nom, "wb");
        fprintf(f, "P6 320 240 255\n");
        for (int y = 0; y < 240; y++)
            for (int x = 0; x < 320; x++) {
                uint16_t c = ecran[x * 240 + y];
                fputc((c >> 11) * 255 / 31, f); fputc((c >> 5 & 63) * 255 / 63, f); fputc((c & 31) * 255 / 31, f);
            }
        fclose(f);
    }
    // passer d'une page a l'autre doit donner la meme image que tout redessiner
    static uint16_t entier[DIRECT][320 * 240];
    int faux = 0;
    for (int p = 0; p < DIRECT; p++) {
        accueil(p, p == TERMINE ? "bilan" : "", true);
        memcpy(entier[p], ecran, sizeof ecran);
    }
    for (int p = 0; p < DIRECT; p++)
        for (int q = 0; q < DIRECT; q++) {
            accueil(p, p == TERMINE ? "autre bilan" : "", true);
            accueil(q, q == TERMINE ? "bilan" : "", false);
            faux += memcmp(entier[q], ecran, sizeof ecran) != 0;
        }
    printf("changements de page faux : %d\n", faux);
    return 0;
}
