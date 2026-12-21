# Plan : purge de la quarantaine et CI

État : **codé sur `claude/ci-and-purge`, CI Windows et essai manuel en attente.** Base : `4f60c44` (0.15.0).

> Décision du 21/12/2026 : suppression définitive depuis Récupération, sans Corbeille Windows. Les passages du lot 2 sur la Corbeille et la limite de 260 caractères ne s'appliquent plus.
Deux livraisons séparées, la CI d'abord : elle servira à vérifier la purge.

## Lot 1 · CI

Constat : `clippy -D warnings` échoue avec Rust 1.100.1, car `fetch_update` est déprécié (`src-tauri/src/main.rs:103`). Le workflow installe « stable » sans version fixe et ne se lance qu'à la main.

- [ ] `main.rs:103` : remplacer `fetch_update` par `try_update`
- [ ] Ajouter `rust-toolchain.toml` à la racine : canal `1.100.1`, composants `rustfmt` et `clippy`
- [ ] `.github/workflows/windows.yml` : installer la version de ce fichier, retirer `rustup default stable`
- [ ] Déclencher sur `push` vers `main` et sur `pull_request`, garder `workflow_dispatch`, annuler les exécutions dépassées (`concurrency`)
- [ ] Séparer en deux jobs parallèles :
  - `rust` sur Windows : `build.ps1`, fmt, clippy
  - `interface` sur Ubuntu : build front, puis `qa/preview.cjs` aux échelles 1, 1.25 et 1.5
- [ ] `CONTRIBUTING.md` : indiquer que la version de Rust est fixée par le dépôt

Terminé quand : les deux jobs sont verts sur la branche.

Risque : les tests Rust n'ont pas pu être lancés hors Windows. Le runner GitHub est administrateur, alors que Plume refuse certaines actions dans ce cas. Des tests peuvent donc échouer : corriger la cause, ne pas les ignorer.

## Lot 2 · Purge de la quarantaine

Constat : la page Récupération a déjà un bouton « Corbeille », mais il refuse les dossiers de profil et les caches vérifiés. La règle est écrite quatre fois : `vault()` et `change_files()` dans `main.rs`, `prepare_recycle()` dans `cleanup.rs`, `canRecycle()` dans `findingSelection.ts`.

### Choix proposé
Étendre le bouton existant et passer par la Corbeille Windows, sans suppression définitive par Plume.
- Plume garde son principe : aucune suppression récursive.
- L'utilisateur a un dernier filet. L'espace est libéré quand il vide la Corbeille.
- Le dossier de quarantaine part entier, avec sa fiche. Le restaurer depuis la Corbeille devrait donc le faire réapparaître dans Plume (à vérifier sous Windows).

### Ce qui devient purgeable
| Élément en quarantaine | Aujourd'hui | Après |
|---|---|---|
| Fichiers temporaires, programmes locaux | Oui | Oui |
| Caches et réglages vérifiés du profil | Non | **Oui** |
| Dossiers de profil avec empreinte | Non | **Oui** |
| Anciennes sauvegardes sans empreinte | Non | Non |
| Dossiers protégés (`retained_folder`) | Non | Non |
| Registre, raccourcis, données machine | Non | Non |

### Rust
- [ ] `cleanup.rs` : créer une seule règle, `recyclable(&Item)`, appelée par `vault()`, `change_files()` et `prepare_recycle()`
- [ ] `prepare_recycle()` : garder le contrôle de l'empreinte et du contenu exact juste avant l'envoi
- [ ] Vérifier la longueur de tous les chemins internes : `SHFileOperationW` est limité à 260 caractères et le contrôle actuel ne porte que sur le dossier racine. Trop long = refus clair, rien n'est déplacé
- [ ] Conserver `FOF_WANTNUKEWARNING` : Windows prévient si l'élément est trop gros pour la Corbeille
- [ ] Confirmation : lister les chemins et la taille totale, dire que l'espace sera libéré en vidant la Corbeille, et avertir si des réglages personnels sont inclus

### Interface
- [ ] `canRecycle()` : s'appuyer sur `restoreOnly` et `unverified` fournis par Rust, sans recopier la règle
- [ ] Récupération : afficher la taille totale de la quarantaine
- [ ] Renommer le bouton « Mettre à la Corbeille » / « Move to Recycle Bin »
- [ ] Après un retrait, proposer un lien vers Récupération pour libérer l'espace

### Documentation
- [ ] README FR et EN : préciser que le retrait met en quarantaine, et comment libérer l'espace
- [ ] `docs/guide.md`, `CHANGELOG.md`

### Tests
- [ ] Rust, `recyclable` : un cas par ligne du tableau
- [ ] Rust, `prepare_recycle` : contenu modifié, fichier ajouté, chemin trop long, dossier protégé → refus et contenu intact
- [ ] TypeScript : `canRecycle` ; sélection mixte avec un élément non purgeable → bouton désactivé
- [ ] QA : purge d'un cache, annulation, échec partiel, en FR et EN
- [ ] À la main dans une VM Windows : purge, restauration depuis la Corbeille, annulation, élément trop gros

Terminé quand : la CI est verte et la vérification manuelle est faite.

## Hors périmètre
Purge automatique ou planifiée, purge du registre, reprise après redémarrage, signature Authenticode, découpage de `main.tsx`.

## Bilan
- CI : Rust 1.100.1 fixé, déclenchement sur push `main` et pull request, job interface sur Ubuntu 24.04.
- Purge : règle unique `purge_block` dans `cleanup.rs`, renommage avant effacement, reprise des effacements interrompus.
- La taille totale de la quarantaine était déjà affichée : rien ajouté.
- Contrôles locaux : 110 tests front, QA aux 3 échelles, clippy pour Windows.
- `qa/journey.cjs` échoue aussi sur la version d'origine.
- Reste : résultat des tests Rust sous Windows, essai manuel dans une VM.
