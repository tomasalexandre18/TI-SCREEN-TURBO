# Variante « défilement » (0x0604)

**Pas encore essayée sur la vraie calculatrice.** Vérifiée dans l'émulateur : 600 images aléatoires, puis 305 images de 8 clips codées par ce client, toutes identiques à l'octet près. Les 6 tests du client passent.

Deux changements dans le programme de la calculatrice :

- **Décalage vers le bas.** Quand on remonte dans une page, le contenu descend. La version normale ne sait pas recopier dans ce sens et redessine presque tout. Une nouvelle opération décale un morceau de colonne en partant de la fin.
- **Recopie plus rapide**, environ 24 cycles de moins à chaque fois. C'est l'opération la plus fréquente.

Prévu par la simulation :

| Clip | Version normale | Variante |
|---|---|---|
| Page qui descend, à 60 | 38,3 dB | 59,1 dB |
| Page qui descend, exact | 34 images/s | 60 images/s |
| Caméra rapide, à 60 | 39,9 dB | 40,1 dB |
| Vidéo filmée, à 30 | 36,9 dB | 37,2 dB |
| Jeu 3D, à 60 | 39,8 dB | 39,8 dB |
| YouTube, à 60 | 42,9 dB | 42,6 dB |

## Essayer

1. Installer `calculatrice/bin/TITURBO.8xp` de ce dossier et le lancer.
2. `ti-screen-turbo-0604.exe --rejouer defilement.clip --mode fluide` : la dernière ligne doit dire « juste ».
3. Même chose avec `../../clips/jeu3d.clip`, puis en direct sur une page web.

Le programme et le client vont ensemble : chacun refuse l'autre version. Pour revenir en arrière, réinstaller `calculatrice/bin/TITURBO.8xp` du projet (0x0602).
