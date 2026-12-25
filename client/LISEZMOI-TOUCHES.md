# Les touches de la calculatrice sur le PC

```
.\target\release\ti-screen-turbo.exe --mode reactif --touches jeu
```

| Profil | Pour quoi |
|---|---|
| `voir` | affiche les touches sans rien envoyer, pour essayer |
| `jeu` | 8/4/5/6 pour se déplacer, flèches pour regarder, `2nde` ou `suppr` pour tirer, `alpha` ou `stats` pour viser, `0` pour sauter |
| `bureau` | chiffres, flèches, `entrer`, `suppr` ; `2nde` = maj, `alpha` = ctrl |
| `souris` | comme `bureau`, mais les flèches bougent la souris, `2nde` et `alpha` cliquent |
| un fichier | ton propre profil |

**Pour quitter TITURBO : `[on]`**, car `annul` part au PC (échap). Garder `annul` 3 secondes marche aussi.

Les touches agissent sur la fenêtre active du PC. Windows les ignore si cette fenêtre tourne en administrateur et pas le programme.

## Faire son profil

Un fichier texte, une ligne par touche. `base` reprend un profil fourni, ensuite on ne met que ce qui change :

```
base = jeu
vitesse = 1200          # souris, en pixels par seconde
0 = espace
math = ctrl+c
trig = position g
frac = texte €
var = rien
```

**Touches :** `f(x)` `fenetre` `zoom` `trace` `graphe` `2nde` `mode` `suppr` `alpha` `x` `stats` `math` `matrice` `prgm` `var` `annul` `exact` `trig` `resol` `frac` `puissance` `x2` `virgule` `(` `)` `division` `log` `ln` `sto` `0` à `9` `fois` `moins` `plus` `point` `negatif` `entrer` `haut` `bas` `gauche` `droite`

**Actions :**

| Écriture | Effet |
|---|---|
| `a`, `f5`, `espace`, `entree`, `echap`, `tab`, `retour`, `suppr`, `maj`, `ctrl`, `alt`, `win`, `haut`, `bas`, `gauche`, `droite`, `debut`, `fin`, `page_haut`, `page_bas` | la touche du PC |
| `ctrl+c` | plusieurs ensemble |
| `position w` | la touche à cet endroit d'un clavier américain (Z sur un AZERTY) : pour les jeux |
| `texte é` | tape ce caractère |
| `clic_gauche`, `clic_droit`, `clic_milieu`, `molette_haut`, `molette_bas` | souris |
| `souris_haut`, `souris_bas`, `souris_gauche`, `souris_droite` | bouge la souris tant que la touche est tenue |
| `rien` | ne fait rien |

Les profils fournis sont dans `src/profils/`.
