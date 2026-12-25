# Essai : défilement par la dalle

**Pas encore lancé sur la vraie calculatrice.** Compilé seulement.

## L'idée

En jeu, la calculatrice passe beaucoup de temps à recopier l'image pour suivre la caméra. La puce de la dalle (ST7789) sait décaler toute l'image en boucle, avec une seule commande. Le décalage se fait dans le sens gauche-droite de l'écran, celui d'une caméra qui tourne.

Gain simulé à 60 images/s, si le décalage est gratuit :

| Rotation de caméra | Sans | Avec |
|---|---|---|
| Champ de vision 70° | 37,7 dB | 41,3 dB |
| Champ de vision 90° | 38,6 dB | 40,5 dB |
| Champ de vision 110° | 39,3 dB | 39,8 dB |
| Décor plat (cas idéal) | 39,9 dB | 43,5 dB |

Ces clips sont fabriqués. `jeu3d`, `youtube-irl` et `video-filmee` n'y gagnent presque rien.

**Contrepartie prévue :** jusqu'à une image de latence en plus (16 ms), et peut-être une fine bande fausse au bord de l'écran pendant une rotation dans un des deux sens.

## L'essai

Le programme n'utilise pas l'USB. N'importe quelle touche le quitte, sinon il s'arrête seul après une minute environ.

1. Quitter TITURBO, envoyer `bin/TIDALLE.8xp` et le lancer.
2. Regarder les bandes de couleur : immobiles une seconde, puis elles doivent glisser.

À noter :

- Est-ce que ça glisse ? Sinon, l'idée est morte.
- Ce qui sort d'un côté revient-il de l'autre ?
- Le mouvement est-il régulier, sans coupure ni clignotement ?
- De quel côté ça part ?
- L'écran de TI-OS est-il normal après avoir quitté ?
