# ti_screen_turbo

Bibliothèque Rust qui affiche des images sur une TI-83 Premium CE / 84 Plus CE par USB : 320×240, 16 bits par pixel, jusqu'à 60 images/s. Windows seulement. La calculatrice doit faire tourner `calculatrice/bin/TITURBO.8xp`.

## Démarrer

```toml
[dependencies]
ti-screen-turbo = { path = "../TI-SCREEN-TURBO/client" }
```

```rust
use ti_screen_turbo::{Direct, Image, Reglages, couleur};

let direct = Direct::lancer(Reglages::default(), |evenement| println!("{evenement:?}"));
direct.montrer(Image::dessiner(|x, y| couleur(x as u8, y as u8, 0)));
// ...
direct.arreter()?;
```

`montrer` ne bloque jamais : si l'image précédente n'est pas encore partie, elle est remplacée. L'attente de la calculatrice, la cadence, la perte et la reprise après un débranchement sont gérées par le moteur.

- `cargo run --release --example image` : un dessin animé, 10 secondes.
- `cargo run --release --example miroir` : l'écran du PC en 10 lignes.
- `cargo doc --open` : toute la référence.

## Que choisir

| Besoin | Type |
|---|---|
| Afficher des images | `Direct`, et `Entree` pour en donner depuis un autre fil |
| Une image RGBA de n'importe quelle taille | `Image::depuis_rgba` |
| L'écran du PC | `Capture` |
| Un deuxième écran Windows | `virtuel::EcranVirtuel` (voir `LISEZMOI-ECRAN.md`) |
| Les touches de la calculatrice | `Reglages::touches` et `Evenement::Touche` ; `clavier` en fait un clavier et une souris (voir `LISEZMOI-TOUCHES.md`) |
| Choisir entre latence, fluidité et netteté | `Qualite` et `Priorites`, modifiables en direct avec `Direct::regler` |
| Parler à la calculatrice soi-même | `Calculatrice` et `codec` |

## À savoir

- Toujours laisser `Direct` ou `Calculatrice` se fermer (`arreter` ou fin de portée). Un programme tué en plein envoi peut bloquer le pilote USB jusqu'au redémarrage de TITURBO.
- Mettre `mimalloc` comme allocateur dans le programme fait gagner environ 1 ms par image.
- Un seul programme à la fois peut utiliser la calculatrice.

## Fichiers

| Fichier de `src/` | Rôle |
|---|---|
| `direct.rs` | moteur : cadence, asservissement, session, reconnexion |
| `usb.rs` | liaison avec TITURBO |
| `codec.rs`, `couleurs.rs`, `mouv.rs` | encodeur, table de couleurs, recherche de mouvements par la carte graphique |
| `capture.rs`, `gpu.rs`, `virtuel.rs` | capture, réduction par la carte graphique, écran virtuel |
| `touches.rs`, `clavier.rs`, `profils/` | touches de la calculatrice, clavier et souris du PC |
| `image.rs`, `reglages.rs`, `erreur.rs` | types publics |
| `emulateur.rs`, `hasard.rs` | calculatrice simulée et images d'essai |
| `adresses.rs` | généré par `calculatrice/assembler.py` |
| `bin/ti-screen-turbo/` | le programme en ligne de commande (`--aide`) |
