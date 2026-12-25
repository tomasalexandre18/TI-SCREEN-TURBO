# ti_gestion

Bibliothèque Rust qui gère une TI-83 Premium CE / 84 Plus CE en mode normal : informations, fichiers, capture. Passe par le pilote USB de TI, TI Connect CE peut rester ouvert. Windows seulement.

| Besoin | Fonction | Dérange l'utilisateur |
|---|---|---|
| Savoir si une calculatrice est branchée | `chercher` | non |
| Modèle, OS, identifiant, place libre | `infos` | non |
| Un fichier est-il là, à jour, archivé ? | `presence` | non |
| Lire un fichier | `recevoir` | non |
| Envoyer, supprimer | `envoyer`, `supprimer` | non testé avec un menu ouvert |
| Tout lister | `liste` | **oui, ferme le menu ouvert** |
| Capturer l'écran | `capture` | non |
| Version d'arTIfiCE à installer | `Artifice::pour` | sans objet |

- Rien n'appuie sur une touche ni ne lance un programme : c'est voulu.
- Quand TITURBO tourne, la calculatrice change d'identité USB : `chercher` rend `Aucune`, et c'est la bibliothèque de `client/` qui prend le relais.
- Essais : `cargo test` (calculatrice simulée), `cargo run --example ti -- essai` (la vraie, avec un fichier temporaire).
- Vérifié sur une TI-83 Premium CE, OS 5.8.0. Mode examen et câble retiré en plein envoi réel : non testés.
