<p align="center">
  <img src="macos/RARAR/Assets.xcassets/Logo.imageset/Logo.png" width="160" alt="Logo RARAR">
</p>

<h1 align="center">RARAR</h1>

<p align="center"><b>Deux amis, une compression.</b><br>Créé par Rodrigue & Adel</p>

<p align="center">
  <a href="../../releases/latest"><b>Télécharger pour Windows et macOS</b></a> ·
  <a href="docs/versions/2.0.0.md">Nouveautés</a> ·
  <a href="NOTICE.md">Licences et crédits</a>
</p>

<p align="center"><a href="../../actions/workflows/tests.yml"><img src="../../actions/workflows/tests.yml/badge.svg" alt="État des tests"></a></p>

RARAR ouvre, crée et vérifie des archives. L'interface est native : WinUI 3 et Mica sous Windows,
SwiftUI et Liquid Glass sous macOS. Le moteur, commun aux deux, est en Rust et utilise tous les cœurs
du processeur.

| Windows | macOS |
|---|---|
| ![Accueil sous Windows](docs/captures/windows-accueil.png) | ![Accueil sous macOS](docs/captures/accueil.png) |

## Fonctionnalités

| Format | Ouvrir | Créer |
|---|---|---|
| ZIP, 7z | oui, AES-256 compris | oui, AES-256 en option |
| RAR 4 et 5 | oui (plusieurs volumes : pas encore testé) | non, format propriétaire |
| TAR, GZ, ZST, TAR.GZ, TAR.ZST | oui | non |

- Aperçu des fichiers sans extraire l'archive, recherche et navigation dans les dossiers.
- Progression, vitesse et temps restant ; pause, reprise et annulation sans fichier incomplet.
- Glisser-déposer, menu de l'Explorateur ou Services du Finder, ouverture par double-clic.
- Aucun fichier n'est jamais écrasé : si un nom est pris, le nouveau est numéroté.
- Modes clair et sombre.

| | |
|---|---|
| ![Une archive ouverte sous Windows](docs/captures/windows-archive.png) | ![Création d'une archive sous Windows](docs/captures/windows-compresser.png) |
| ![Une archive ouverte](docs/captures/archive.png) | ![Création d'une archive](docs/captures/compresser.png) |
| ![Compression en cours](docs/captures/progression.png) | ![Extraction en cours](docs/captures/extraction.png) |

## Installer sous Windows

Il faut Windows 11, sur un PC x64 ou ARM64. Télécharger depuis la [dernière version](../../releases/latest) :

- `RARAR-Windows-x64-Setup.exe` (ou `arm64`) : l'installateur. Il ne demande pas les droits
  d'administrateur et ajoute le menu RARAR à l'Explorateur.
- `RARAR-Windows-x64-Portable.zip` : à décompresser où l'on veut, réglages compris.
- `RARAR-Windows-x64.msix` : paquet non signé, à installer depuis un PowerShell administrateur avec
  `Add-AppxPackage -AllowUnsigned -Path .\RARAR-Windows-x64.msix`.

RARAR n'a pas de signature payante. Si Windows affiche « Windows a protégé votre ordinateur », choisir
« Informations complémentaires », puis « Exécuter quand même ». Pour vérifier le téléchargement,
comparer cette empreinte à celle du fichier `.sha256` :

```powershell
Get-FileHash RARAR-Windows-x64-Setup.exe
```

## Installer sous macOS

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

### Windows

Il faut Rust ([rustup.rs](https://rustup.rs)) avec les outils C++ de Visual Studio, et le SDK .NET 10.
Les paquets ARM64 se construisent sur un PC ARM64.

```powershell
powershell -ExecutionPolicy Bypass -File windows\package.ps1
```

Le script crée l'installateur, la version portable et le MSIX dans `dist`. Tests de l'app, puis de la
fenêtre, qui s'ouvre et se pilote toute seule :

```powershell
dotnet test windows\RARAR.Tests\RARAR.Tests.csproj
```

```powershell
powershell -ExecutionPolicy Bypass -File windows\tests\interface.ps1 -App windows\dist\x64\portable\RARAR -Outil engine\target\x86_64-pc-windows-msvc\release\rarar.exe
```

### macOS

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

### GitHub Actions

Les tests tournent sur Mac, PC x64 et PC ARM64 à chaque modification. Une étiquette `v1.2.3` publie les
fichiers déjà construits et testés pour ce commit, avec les notes de `docs/versions/1.2.3.md`.

## Organisation

- `engine/crates/rarar-core` : le moteur.
- `engine/crates/rarar-ffi` : l'interface C utilisée par les apps.
- `engine/crates/rarar-cli` : l'outil en ligne de commande `rarar`.
- `engine/crates/rarar-shell` : le menu de l'Explorateur Windows.
- `macos` : l'app Mac, son icône et ses tests.
- `windows` : l'app Windows, ses installateurs et ses tests.
- `licenses/collect.py` : régénère les fichiers `Licences.txt` des deux apps après un changement de dépendances.

## Licences et crédits

RARAR est distribué sous licence [MIT](LICENSE). Les crédits et les licences des projets utilisés
sont dans [NOTICE.md](NOTICE.md), et dans l'app : Réglages
sous Windows, menu Aide > Licences et crédits sous macOS.
