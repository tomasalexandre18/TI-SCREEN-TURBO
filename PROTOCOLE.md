# TI-SCREEN-TURBO : protocole et encodage

Affiche l'écran du PC sur une TI-83 Premium CE / 84 Plus CE par USB, en 320×240 et 16 bits par pixel (RGB565).
Version du protocole : **6** (`bcdDevice` 0x0607 ; 0x0606 = même protocole, sans le pilote automatique).

1. [Vue d'ensemble](#1-vue-densemble)
2. [Transport USB](#2-transport-usb)
3. [Format d'un bloc](#3-format-dun-bloc)
4. [Les opérations](#4-les-opérations)
5. [Exemple décodé](#5-exemple-décodé)
6. [L'encodeur](#6-lencodeur)
7. [Limites et chiffres](#7-limites-et-chiffres)
8. [Modifier le protocole](#8-modifier-le-protocole)

## 1. Vue d'ensemble

```
PC                                                      Calculatrice (eZ80, 48 MHz)
capture d'écran -> réduction 320x240 RGB565, rangée en colonnes
                -> encodeur : quoi redessiner ?
                -> blocs de 512 octets ----- USB -----> file de 16 blocs (DMA)
                                                        -> décodeur ASM -> écran (VRAM)
```

Une image brute fait 153 600 octets. À environ 1 000 Ko/s, on n'en passerait que 6 ou 7 par seconde. On envoie donc une **liste d'ordres de dessin** qui transforme l'écran actuel en l'image suivante, sans redessiner ce qui n'a pas changé.

Deux ressources sont limitées, et l'encodeur tient compte des deux :

- **l'USB** : 47,6 cycles par octet, soit environ 24 400 cycles par bloc ;
- **le processeur** de la calculatrice : 800 000 cycles par image à 60 images/s.

Les deux travaillent en même temps. Une image dure donc à peu près `max(temps USB, temps de dessin)`.

## 2. Transport USB

| Élément | Valeur |
|---|---|
| Vitesse | Full Speed (12 Mbit/s), la calculatrice ne monte pas plus haut |
| Identifiants | VID 0x1337, PID 0x0001 |
| Endpoint 0x01 (OUT, bulk) | images, PC vers calculatrice |
| Endpoint 0x84 (IN, interrupt, 2 ms) | touches et sommes de contrôle, calculatrice vers PC |

**Pas d'ACK.** Si la file de la calculatrice est pleine, l'USB fait attendre le PC tout seul : rien ne se perd.

**Resynchronisation par le silence.** Les blocs font toujours 512 octets et rien ne marque leur début. Si le PC s'arrête au milieu d'un bloc, la calculatrice jette le morceau après environ 0,3 s de silence. C'est pourquoi le client attend 0,6 s à l'ouverture. *(Pas encore testé sur la calculatrice.)*

### La file de 16 blocs

Les blocs arrivent par DMA pendant que le processeur dessine : un en dessin, un en réception, les autres d'avance.

Un DMA ne se relance pas tout seul. La calculatrice le fait :

- quand elle passe au bloc suivant ;
- à chaque opération `relance`, que le PC glisse **tous les 5 000 cycles de dessin** environ.

Au-delà de 9 000 cycles, le petit tampon matériel (192 octets) est plein et l'USB s'arrête. Sans ces relances, une image du clip de jeu 3D à 60 images/s prend 18,5 ms au lieu de 15,6.

### Côté PC

Le flux part en morceaux de 2 Ko. Le client commence à coder l'image suivante quand il reste au plus 8 Ko en route, soit environ 8 ms. Avec moins, l'USB a des trous pendant l'encodage et la qualité baisse ; avec plus, on ajoute de la latence. Si le PC est chargé et que l'encodage s'allonge, cette avance monte d'elle-même, jusqu'à 24 Ko.

### Synchronisation avec la dalle

La dalle a sa propre mémoire. Elle est remplie depuis la VRAM, et affichée **colonne par colonne**.

**Remplissage en colonnes.** Par défaut, la VRAM est copiée ligne par ligne : les deux sens se croisent et la coupure est diagonale. TITURBO demande à la dalle de se remplir en colonnes (`LCD_MV`). La VRAM contient donc **320 colonnes de 240 pixels** : le pixel (x, y) est à l'adresse `0xD40000 + 2 × (240 x + y)`. Dans ce document et dans l'encodeur, une « ligne » est une colonne de l'écran.

**Dessiner derrière le balayage.** Le dessin va toujours dans le sens de la dalle et ne doit ni la doubler, ni être rattrapé par le tour suivant :

- `special 6` au début de l'image attend qu'un balayage commence. S'il a commencé pendant l'image précédente, on part tout de suite, sauf s'il est déjà trop loin pour qu'on finisse avant le tour suivant ;
- `special 7` attend que la dalle ait lu une colonne. Le PC en place une toutes les 4 colonnes, seulement tant que le dessin risque de la doubler.

La réception USB continue pendant ces attentes. Une image dont le dessin dure plus de deux balayages (33 ms) peut encore se couper.

**60 Hz.** La dalle tourne à 63,8 Hz d'origine. Le client allonge sa pause entre deux images (registre 0xE30006) pour la caler juste au-dessus de 60. TITURBO rétablit tout en quittant.

## 3. Format d'un bloc

```
octet 0        octets 1 à 510                    octet 511
[ drapeau ]    [ opérations ... puis des zéros ] [ 0 ]
```

- **Drapeau = 1** : un autre bloc suit tout de suite, sa réception peut être lancée d'avance.
- **Drapeau = 0** : dernier bloc de l'image. La réception suivante n'est lancée que si des données sont déjà là.
- **Un zéro à la place d'une opération termine le bloc.** C'est pourquoi le dernier octet est toujours nul.
- **Une opération n'est jamais coupée** entre deux blocs.

Le **curseur** (l'endroit où l'on dessine) est une adresse dans la VRAM, qui commence en 0xD40000. Il avance avec chaque opération, passe tout seul d'une ligne à la suivante, et garde sa valeur d'un bloc et d'une image à l'autre.

Les nombres et les couleurs sont en petit-boutiste (octet bas d'abord).

## 4. Les opérations

**L'octet d'une opération est directement l'octet bas de l'adresse du code qui l'exécute** (page 0xE30800, la mémoire la plus rapide). Il n'y a ni table ni test, juste un saut :

```asm
ld   a, (hl)     ; octet d'opération
inc  hl
ld   ixl, a      ; IX = 0xE308xx
jp   (ix)
```

Les valeurs viennent donc de l'assemblage. `calculatrice/assembler.py` les écrit dans `client/src/adresses.rs`.

`n` et `s` sont en pixels, `2n` est en octets. Les cycles sont mesurés sur une vraie TI-83 Premium CE.

### Avancer sans dessiner

| Opération | Octets qui suivent | Effet | Cycles |
|---|---|---|---|
| `sauts_11 + 22 - 2n` | aucun | saute n pixels (1 à 11) | 25 + 6 n |
| `saut` | s | saute s pixels (0 à 255) | 51 |
| `special 5` | s | remonte de deux lignes (480 pixels), puis saute s pixels | 170 |
| `special 1` | adresse (3 octets) | place le curseur n'importe où | 95 |

### Dessiner

| Opération | Octets qui suivent | Effet | Cycles |
|---|---|---|---|
| `copie_1` à `copie_4` | n pixels | pixels bruts | 38 + 15,2 n |
| `copie_v` | 2n (n ≤ 127), n pixels | pixels bruts | 38 + 15,2 n |
| `joint_1` à `joint_4` | s, n pixels | saut, puis pixels bruts | + 26 |
| `joint_v` | 2n, s, n pixels | saut, puis pixels bruts | + 26 |
| `plage_2` à `plage_7` | couleur | aplat de n pixels | 76 + 16,4 n |
| `plage_l` | 2n − 2 (n ≤ 128), couleur | aplat | 120 + 15,2 n |
| `plage_p` | n (multiple de 3, ≤ 192), couleur, son octet bas répété | aplat rapide, par `PUSH` | 167 + 7,4 n |
| `table_v` | 250 − 10n (n ≤ 25), n numéros | un octet par pixel, pris dans la table de couleurs | 91 + 47,2 n |
| `table_j` | s, 250 − 10n, n numéros | saut, puis table | + 26 |
| `mouv_1` à `mouv_5` | 2n (n ≤ 127) | recopie n pixels déjà à l'écran | 98 + 15,2 n |

`250 − 10n` paraît bizarre, mais c'est l'endroit où entrer dans une boucle déroulée de 25 pixels de 10 octets de code : la calculatrice n'a rien à compter.

### Contrôler

| Opération | Octets qui suivent | Effet |
|---|---|---|
| `relance` | aucun | si un bloc est arrivé, le range et lance le suivant |
| `special 2` | aucun | fin d'image, le reste du bloc est ignoré |
| `special 3` | aucun | demande la somme de l'écran |
| `special 4` | premier numéro, n, n couleurs | remplit la table de couleurs |
| `special 6` | adresse (3 octets) | attend un début de balayage, et le suivant si la dalle a déjà dépassé l'adresse |
| `special 7` | adresse (3 octets) | attend que la dalle ait lu jusqu'à l'adresse |

### Table de couleurs

256 couleurs de 16 bits, gardées d'une image à l'autre. Un pixel coûte alors 1 octet au lieu de 2, mais environ trois fois plus de cycles : c'est rentable quand l'USB limite, pas quand c'est le processeur.

### Déplacements

`mouv_k` recopie depuis `curseur + déplacement k`. Il y a 5 déplacements, réglables à tout moment.

Pour en régler un, le PC **écrit dans le code de la calculatrice** : il place le curseur sur `vecteur_k + 1`, puis utilise `copie_2` avec le déplacement en octets (24 bits) suivi de `18`, l'octet de code qui se trouve juste après. Il doit ensuite replacer le curseur sur l'écran.

La copie se fait octet par octet vers l'avant. Une source qui chevauche la destination relit donc ce qui vient d'être écrit.

### Somme de contrôle

Pour chacun des 153 600 octets de l'écran : `a += octet`, puis `b += a`, sur 24 bits. La réponse fait 64 octets : `A5`, `a` (3 octets), `b` (3 octets), le reste est sans signification.

Le PC simule l'écran de la calculatrice et compare cette somme à la sienne : c'est le « juste » affiché à la fin d'une lecture de clip.

### Au branchement

La table et les déplacements sont inconnus. Le client commence par mettre tout l'écran en noir, pour partir d'un contenu connu.

## 5. Exemple décodé

30 pixels rouges qui descendent depuis le coin en haut à gauche, 5 pixels laissés tels quels, puis un vert et un bleu :

```
00 | 04 01 00 00 D4 | C7 1E 00 F8 00 | 44 05 E0 07 1F 00 | 04 02 | 00 00 ...
```

| Octets | Sens |
|---|---|
| `00` | drapeau : dernier bloc de l'image |
| `04 01 00 00 D4` | `special 1` : curseur en 0xD40000, le premier pixel |
| `C7 1E 00 F8 00` | `plage_p` : 30 pixels de couleur 0xF800 (rouge) |
| `44 05 E0 07 1F 00` | `joint_2` : saute 5 pixels, puis 0x07E0 (vert) et 0x001F (bleu) |
| `04 02` | `special 2` : fin d'image |
| `00 …` | remplissage jusqu'à 512 octets |

Total : **19 octets utiles**, contre 74 pour les 37 pixels bruts. Le bloc envoyé en fait quand même 512.

Les octets d'opération sont ceux de l'assemblage actuel et changent si le décodeur change.

## 6. L'encodeur

Code : `client/src/codec.rs`. Il part toujours de **ce que la calculatrice affiche vraiment**, erreurs comprises, et non de l'image précédente du PC.

### Étape 1 : préparer

En parallèle sur plusieurs cœurs :

- **Réduction.** L'écran du PC est ramené à 320×240 par la moyenne de chaque rectangle, arrondie à la couleur 16 bits la plus proche. Cela prend 0,8 ms pour un écran 2560×1440.
- **Prix d'une erreur**, pour chaque pixel. Écart de couleur `3 R² + 6 V² + B²`, multiplié par un poids de 7 (blanc) à 12 (noir), car l'œil voit un peu mieux les défauts dans le sombre. Ce prix baisse dans les zones très détaillées, où les défauts se cachent.
- **Vieillissement.** Ne pas corriger un pixel faux coûte 40 % du prix de base en plus à chaque image où il reste faux. C'est ce qui évite les traînées.
- **Aplats.** Pour chaque pixel et 14 longueurs (2 à 192), l'erreur du meilleur aplat possible.
- **Table.** Les couleurs les plus utiles remplacent les moins utilisées.
- **Mouvement.** L'image est découpée en carrés de 16×16, comparés à l'écran actuel jusqu'à ±24 pixels en largeur et ±40 en hauteur (la hauteur est ici le sens du balayage, donc l'horizontale de l'image). Un défilement purement vertical de l'image est cherché jusqu'à ±80 pixels, pour suivre un coup de molette. La recherche se fait à demi-résolution, puis au pixel près autour des meilleurs résultats. On garde les 3 déplacements les plus utiles, complétés par la recopie de la ligne voisine.
- **Ordre du dessin.** Quand l'image glisse vite dans le sens du balayage, une recopie lirait des colonnes déjà redessinées. Les colonnes sont alors dessinées par paquets de 8, 8, 16, 32 puis 64, chacun à l'envers. Les premiers paquets sont petits, car il faut attendre que la dalle ait dépassé un paquet avant de le dessiner.

### Étape 2 : choisir les opérations

Une ligne déjà exacte est passée. Pour chacune des autres, une programmation dynamique parcourt les pixels de droite à gauche et trouve la suite d'opérations la moins chère selon le modèle :

```
coût = temps + m × erreur visible
```

- **`m` règle la qualité.** Grand, une erreur coûte cher et l'image est fidèle. Petit, on accepte des erreurs pour gagner du temps.
- **Le temps mélange USB et processeur** : `dose × temps USB + (1 − dose) × temps de dessin`. La `dose` glisse d'une image à l'autre vers la ressource qui limite.

Pour chaque pixel, il y a donc cinq choix : ne rien faire, l'envoyer brut, passer par la table, l'inclure dans un aplat, ou le recopier d'ailleurs sur l'écran.

Les lignes sont toujours traitées dans le sens de la dalle. Se limiter à un seul sens n'a rien coûté sur les clips mesurés.

**Limite connue.** Une recopie avance toujours vers la fin de la colonne. Quand le contenu descend (on remonte dans une page), elle écraserait sa propre source : l'encodeur redessine donc presque tout. La variante `variantes/defilement` corrige ce cas.

### Étape 3 : tenir la cadence

Avec `--cible 60`, le budget est de `48 000 000 / 60 × marge` cycles. L'encodeur essaie **24 valeurs de `m` en parallèle**, autour de celle de l'image précédente, et garde la meilleure qualité qui tient dans le budget.

- Quand il y a de la marge, il essaie aussi l'**exact** et le garde s'il passe. L'exact est calculé avec quatre dosages entre USB et processeur, et le plus rapide est gardé : une grosse image isolée n'est souvent freinée que par l'un des deux.
- Dans un carré de 8 × 8 pixels immobile depuis trois images, une retouche approchée compte huit fois plus cher : autant dessiner tout de suite les pixels exacts, une image fixe redevient exacte plus vite.
- `marge` corrige l'écart entre la prévision et la réalité : elle baisse de 1,5 % quand un balayage est raté et remonte très lentement (dix fois plus vite quand elle est loin de son maximum). Si le balayage est raté parce que le PC a encodé trop lentement, elle ne bouge pas : la calculatrice n'y est pour rien.
- Au-dessus de 32 images/s, une image peut dépasser un peu son budget ; la suivante rend ce temps.
- Si le PC est chargé, il essaie moins de valeurs de `m` : 12 quand l'encodage dépasse 11,5 ms, 6 quand il dépasse encore 15,5 ms. Il remonte d'un palier sous 8,2 ms.
- Si l'image ne change plus, il continue à corriger les erreurs restantes jusqu'à l'exact.

Sans `--cible`, chaque image est exacte et la cadence varie avec le contenu.

### Étape 4 : écrire les blocs

Les opérations sont rangées dans des blocs de 512 octets. L'écrivain compte les cycles, glisse les `relance`, choisit la forme la plus courte de chaque saut et met à jour la copie de l'écran.

L'encodage d'une image à 60 images/s prend environ 7 ms sur le PC de développement. Limité à 2 fils de calcul, il tient encore 59 images/s.

### Options

| Option | Effet |
|---|---|
| `--mode M` | `reactif`, `fluide` ou `net` ; se change aussi en direct, en tapant son nom |
| `--latence N`, `--fluidite N`, `--nettete N` | priorités de 0 à 10 ; en direct : `l 8`, `f 10`, `n 3` |
| `--cible N` | tient N images/s (5 à 60), avec pertes si nécessaire |
| `--perte 1` à `5` | perte maximale permise, 1 = à peine visible, 5 = tout pour la cadence (par défaut) |
| `--ecran N` | choix de l'écran à capturer |
| `--rejouer CLIP` | lit un clip à la place de l'écran, puis vérifie la somme |
| `--debit` | mesure le débit USB du port |

### Priorités

Les trois priorités se partagent le même débit USB.

| Priorité | Effet |
|---|---|
| Fluidité | 0 à 3 : 30 images/s ; 4 à 7 : 45 ; 8 à 10 : 60 |
| Latence contre netteté | chaque image remplit `1 - 0,5 × latence / (latence + netteté)` de son temps ; plus légère, elle est affichée plus tôt |
| Latence | rythme d'envoi ralenti de 1,5 % au plus, pour résorber un retard ; moins d'essais de codage si la note est d'au moins 7 et dépasse la netteté |

Mesuré sur un jeu très animé (retard = temps que met la calculatrice à vider sa file à l'arrêt du client) :

| Mode | Images/s | Retard | Qualité |
|---|---|---|---|
| `reactif` (10, 10, 4) | 59 | 44 ms | 37,4 dB |
| `fluide` (0, 10, 5) | 60 | 68 ms | 39,9 dB |
| `net` (0, 3, 10) | 30 | 123 ms | 45,3 dB |

Le rythme d'envoi doit rester plus lent que la dalle (60,2 images/s). Sinon les images légères s'empilent dans la calculatrice : 38 ms de retard en 12 s, contre 2 ms au bon rythme.

## 7. Limites et chiffres

Mesuré sur la calculatrice, somme finale juste à chaque fois. Les dB sont le PSNR pondéré par couleur que le client affiche (60 = exact).

| Clip | Cadence | Débit | Qualité |
|---|---|---|---|
| Jeu 3D, `--cible 30` | 30,1 images/s | 962 Ko/s | 45,4 dB |
| Jeu 3D, `--cible 45` | 45,3 images/s | 932 Ko/s | 41,4 dB |
| Jeu 3D, `--cible 60` | 59,9 images/s | 942 Ko/s | 39,9 dB |
| Vidéo filmée, `--cible 30` | 29,9 images/s | 929 Ko/s | 38,3 dB |
| YouTube, `--cible 60` | 59,6 images/s | 899 Ko/s | 43,7 dB |
| Jeu 3D, exact | 19,2 images/s | 987 Ko/s | exact |
| Fenêtre déplacée, exact | 38,5 images/s | 294 Ko/s | exact |

Avant la synchronisation, avec du tearing : 45,8 dB (jeu à 30), 40,2 dB (jeu à 60) et 38,6 dB (vidéo filmée).

- **Débit maximal mesuré** : 959 à 1 023 Ko/s selon le port du PC.
- **Les octets à 0xFF ralentissent l'USB** (711 à 831 Ko/s avec des données qui en sont remplies) : l'USB insère un bit après six 1 de suite.
- **Arrêter le client avec Ctrl+C.** Tué de force en plein transfert, il peut rester bloqué dans Windows (« error 5 » au lancement suivant). Relancer TITURBO libère l'USB.

## 8. Modifier le protocole

| Fichier | Rôle |
|---|---|
| `calculatrice/src/decodeur.fasmg` | décodeur et file de réception |
| `calculatrice/src/main.c` | branchement, somme, sortie du programme |
| `calculatrice/assembler.py` | assemble et écrit `decodeur.h` et `adresses.rs` |
| `client/src/codec.rs` | encodeur |
| `client/src/emulateur.rs` | copie du décodeur, pour les tests |
| `client/src/direct.rs` | cadence, envoi, reconnexion |
| `client/src/usb.rs` | liaison USB, lecture des touches et version attendue |

Après un changement du décodeur :

1. `CEDEV=<dossier CEdev> calculatrice/fabriquer.sh` (une seconde fois si `decodeur.h` ou `adresses.rs` a changé).
2. `cargo test --release`, puis `cargo build --release` dans `client/`.
3. Renvoyer `calculatrice/bin/TITURBO.8xp` sur la calculatrice. `--mire` permet de juger le tearing à l'œil.

Le client et la calculatrice doivent venir **du même assemblage**. Si les adresses changent, il faut aussi augmenter `bcdDevice` dans `usb_header.h` et `VERSION` dans `usb.rs`, sinon rien ne signale la différence.

## Partage entre carte graphique et processeur

| Étape | Où |
|---|---|
| Capture, réduction en 320×240, passage en RGB565 | carte graphique (`gpu.rs`) ; seuls 150 Ko passent en mémoire |
| Recherche grossière des déplacements (1 081 essayés, à demi-résolution) | carte graphique (`mouv.rs`), pendant que le processeur prépare l'image |
| Choix des déplacements, affinage au pixel, encodage, USB | processeur |

Si la carte n'a pas fini à temps (jeu qui la remplit), le processeur fait la recherche lui-même et la carte est laissée tranquille 2 images, puis 4, 8… jusqu'à 60. Le résultat est identique dans les deux cas.

## Session et page d'accueil

L'app affiche une page d'accueil tant qu'aucune session n'est ouverte. Le décodeur n'a pas changé : le PC écrit simplement 64 octets à l'adresse `0xD0A800` avec une copie ordinaire, puis termine l'image. L'app les lit à chaque fin d'image.

| Octet | Rôle |
|---|---|
| 0 | 1 = session ouverte, 0 = terminée |
| 1 | bit 0 : le PC promet un signe de vie ; bit 1 : le PC veut les touches |
| 2 à 63 | bilan en UTF-8, terminé par 0, affiché quand la session se termine |

- **Signe de vie :** quand l'image ne bouge pas, le PC envoie un bloc vide toutes les 500 ms. Après environ 4 s sans rien, l'app affiche « Le PC ne répond plus ».
- **Reprise :** si le PC est resté muet plus de 2 s, il rouvre la session et redessine tout l'écran, car l'accueil l'a peut-être recouvert.
- **Compatibilité :** le client accepte les apps 0x0606 et 0x0607 (la seconde se fait poser WinUSB par Windows, voir `usb_header.h` ; vérifiable avec `cargo run --release --example pilote`). L'app 0x0605 et son client sont gardés dans `variantes/secours-0605`.
- **Câble :** l'app lit la présence de la tension du PC (registre `0xE20082`, bit 1), car usbdrvce ne signale pas un débranchement. Elle réinitialise alors l'USB et affiche « Câble débranché ». Elle refait aussi ses réglages dès que le PC reconfigure la liaison (veille, réinitialisation).
- **Reconnexion :** le programme PC attend la calculatrice, au lancement comme après une coupure, puis rouvre la session et redessine la dernière image.

## Paquets de la calculatrice vers le PC

| Premier octet | Suite |
|---|---|
| `0xA5` | somme de contrôle : deux nombres de 3 octets (paquet de 64 octets) |
| `0xA6` | touches : 7 octets, un par groupe de `keypadc.h`, un bit par touche enfoncée |

- **L'USB est partagé entre les deux sens** (12 Mbit/s en tout). En mode bulk, le PC demanderait sans arrêt s'il y a une touche et volerait du temps aux images. En mode interrupt, il ne demande que toutes les 2 ms.
- **Lecture :** pendant une session avec touches, l'app balaie le clavier à chaque fin d'image, interruptions coupées (le système le balaie aussi et arrêterait un balayage continu), donc au plus 17 ms après l'appui, et n'envoie un paquet que si quelque chose change.
- **Envoi :** la puce USB n'a qu'un DMA, déjà utilisé pour recevoir. L'app attend la fin du bloc en cours (0,5 ms au plus), pousse le paquet elle-même, puis rend le DMA au décodeur sans effacer le signal de fin du bloc reçu.
- **Sortie :** toutes les touches vont au PC, donc `[on]` quitte l'app (ou `annul` gardé 3 secondes). Quand la session se termine, le clavier revient à l'app.
