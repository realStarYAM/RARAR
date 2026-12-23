<p align="center">
  <img src="macos/RARAR/Assets.xcassets/Logo.imageset/Logo.png" width="160" alt="Logo RARAR">
</p>

<h1 align="center">RARAR</h1>

<p align="center"><b>Deux amis, une compression.</b><br>Créé par Rodrigue & Adel</p>

<p align="center">
  <a href="../../releases/latest"><b>Télécharger pour macOS</b></a> ·
  <a href="docs/versions/1.0.0.md">Nouveautés</a> ·
  <a href="NOTICE.md">Licences et crédits</a>
</p>

<p align="center"><a href="../../actions/workflows/tests.yml"><img src="../../actions/workflows/tests.yml/badge.svg" alt="État des tests"></a></p>

RARAR ouvre, crée et vérifie des archives. L'interface est native, en SwiftUI et Liquid Glass ; le
moteur est en Rust et utilise tous les cœurs du processeur.

![Accueil de RARAR](docs/captures/accueil.png)

## Fonctionnalités

| Format | Ouvrir | Créer |
|---|---|---|
| ZIP, 7z | oui, AES-256 compris | oui, AES-256 en option |
| RAR 4 et 5 | oui (plusieurs volumes : pas encore testé) | non, format propriétaire |
| TAR, GZ, ZST, TAR.GZ, TAR.ZST | oui | non |

- Aperçu des fichiers sans extraire l'archive, recherche et navigation dans les dossiers.
- Progression, vitesse et temps restant ; pause, reprise et annulation sans fichier incomplet.
- Glisser-déposer, menu Services du Finder et ouverture par double-clic.
- Aucun fichier n'est jamais écrasé : si un nom est pris, le nouveau est numéroté.
- Modes clair et sombre.

| | |
|---|---|
| ![Une archive ouverte](docs/captures/archive.png) | ![Création d'une archive](docs/captures/compresser.png) |
| ![Compression en cours](docs/captures/progression.png) | ![Extraction en cours](docs/captures/extraction.png) |

## Installer

Il faut un Mac Apple Silicon sous macOS 27.

1. Télécharger `RARAR.dmg` depuis la [dernière version](../../releases/latest).
2. Ouvrir l'image et glisser RARAR dans Applications.
3. L'app n'est pas notarisée par Apple. Si macOS la bloque au premier lancement, aller dans
   Réglages Système > Confidentialité et sécurité, puis choisir « Ouvrir quand même ».

Pour vérifier le téléchargement, placer `RARAR.dmg.sha256` à côté du DMG :

```bash
shasum -a 256 -c RARAR.dmg.sha256
```

## Construire

Il faut Xcode 27 et Rust ([rustup.rs](https://rustup.rs)).

```bash
./package.sh
```

Le script crée `dist/RARAR.app` et `dist/RARAR.dmg`. Tests du moteur, puis de l'app :

```bash
cd engine && cargo test
```

```bash
xcodebuild test -project macos/RARAR.xcodeproj -scheme RARAR -destination 'platform=macOS,arch=arm64'
```

GitHub Actions lance ces tests à chaque modification. Une étiquette `v1.2.3` construit l'app et la
publie, avec les notes de `docs/versions/1.2.3.md`.

## Organisation

- `engine/crates/rarar-core` : le moteur.
- `engine/crates/rarar-ffi` : l'interface C utilisée par l'app.
- `engine/crates/rarar-cli` : l'outil en ligne de commande `rarar`.
- `macos` : l'app, son icône et ses tests.
- `licenses/collect.py` : régénère `macos/RARAR/Licences.txt` après un changement de dépendances.

## Licences et crédits

RARAR est distribué sous licence [MIT](LICENSE). Les crédits et les licences des projets utilisés
sont dans [NOTICE.md](NOTICE.md), et dans l'app : menu Aide > Licences et crédits.
