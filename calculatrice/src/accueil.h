// Page d'accueil. Ne depend de rien d'autre que de la memoire d'ecran : apercu.c la dessine aussi sur le PC.
#pragma once
#include <stdbool.h>
#include <stdint.h>

typedef enum { SANS_CABLE, BRANCHE, TERMINE, MUET, DEBRANCHE, ERREUR, DIRECT } page_t;

// a choisir avant le premier dessin
typedef enum { ANGLAIS, FRANCAIS } langue_t;
extern langue_t langue;

// `message` : ligne envoyee par le PC a la fin d'une session, ou vide. `tout` : l'ecran contenait autre
// chose ; sinon, seules les lignes differentes de la page d'avant sont redessinees.
void accueil(page_t page, const char *message, bool tout);
// `niveau` : 0 a 4
void batterie(uint8_t niveau, bool charge);
// points qui bougent pendant une attente ; a appeler chaque seconde
void animer(page_t page, uint8_t temps);
