# Écran virtuel pour la calculatrice

La calculatrice devient un vrai deuxième écran Windows : on y glisse des fenêtres. L'écran apparaît au lancement du client et disparaît à l'arrêt.

## Une seule fois

```
powershell -ExecutionPolicy Bypass -File .\ecran-virtuel.ps1
```

Windows demande une autorisation d'administrateur. Le script active le pilote d'écran virtuel de Parsec et lui ajoute 960×720, 1280×960 et 640×480. Pour revenir en arrière : même commande avec `-Retirer`.

## Ensuite

```
.\target\release\ti-screen-turbo.exe --virtuel --mode fluide
```

| Option | Effet |
|---|---|
| `--virtuel` | 960×720, le réglage conseillé |
| `--virtuel 1280x960` | plus de place, texte plus petit |
| `--virtuel 640x480` | certaines fenêtres dépassent |
| `--echelle N` | échelle Windows voulue en % (150 par défaut) ; si Windows la refuse, la plus grande permise, 100 % en 960×720 |

## Pourquoi 960×720

- La calculatrice affiche 320×240. Il faut la même forme (4:3) et un multiple exact : 960×720 donne 3 × 3 pixels Windows pour un pixel, donc un texte régulier.
- 720 lignes suffisent à la plupart des fenêtres de Windows ; en 640×480, beaucoup dépassent.
- Windows y refuse l'échelle 150 % et reste à 100 % (constaté le 25/12/2026). Pour un texte plus gros : le zoom de l'application (Ctrl et +), ou `--virtuel 640x480`.
