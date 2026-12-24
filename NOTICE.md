# Crédits de RARAR

RARAR est créé par Rodrigue & Adel. « Deux amis, une compression. »

## RustyRAR

Le moteur de RARAR est dérivé de RustyRAR, © Sujalx7, avec des contributions de coffeerequiredev :
https://github.com/Sujalx77/Rustyrar (version 0.3.1, révision 40b6a0b).

RustyRAR est publié sous licence MIT, d'après son README et son fichier Cargo.toml. Son dépôt ne
contient pas de fichier de licence séparé ; le texte MIT standard est donc reproduit dans LICENSE.

Repris de RustyRAR, avec des adaptations : l'organisation du moteur, la détection des formats,
l'aperçu, le principe de progression et d'annulation, la protection des chemins, la lecture des
ZIP et des TAR, une partie des tests et l'outil en ligne de commande.

Changements principaux :

- création de ZIP réécrite : chaque fichier est découpé et compressé sur tous les cœurs ;
- création de 7z sur tous les cœurs, niveaux de compression respectés, noms chiffrés ;
- RAR lu au fil de l'eau, avec progression, au lieu d'être chargé entier en mémoire ;
- annulation et pause dans tous les formats, sans fichier incomplet laissé derrière ;
- liens, permissions et dates conservés ; attribut de quarantaine de macOS et marque
  « téléchargé depuis Internet » de Windows transmis ;
- lecture des GZ en plusieurs parties, ZIP64, dates exactes ;
- structures de la bibliothèque UnRAR corrigées (voir engine/crates/rarar-core/src/formats/rar_sys.rs) ;
- noms de fichiers interdits sous Windows adaptés, liens sortants refusés sur tous les systèmes ;
- interfaces entièrement nouvelles : SwiftUI sur macOS, WinUI 3 sur Windows, GTK 4 et
  Libadwaita sur Linux. L'interface de RustyRAR n'est pas reprise.

## UnRAR

La lecture des archives RAR utilise la bibliothèque UnRAR, © Alexander L. Roshal. Sa licence
interdit de s'en servir pour recréer l'algorithme de compression RAR, qui est propriétaire :

> UnRAR source code may be used in any software to handle RAR archives without limitations free of
> charge, but cannot be used to develop RAR (WinRAR) compatible archiver and to re-create RAR
> compression algorithm, which is proprietary. Distribution of modified UnRAR source code in
> separate form or as a part of other software is permitted, provided that full text of this
> paragraph, starting from "UnRAR source code" words, is included in license, or in documentation
> if license is not available, and in source code comments of resulting package.

C'est pourquoi RARAR ouvre les RAR mais n'en crée pas.

## App Windows

L'app Windows embarque .NET (licence MIT) ainsi que le Windows App SDK et WinUI, © Microsoft
Corporation, distribués selon la licence de ces paquets. Leurs textes complets figurent dans
l'app : Réglages > Licences et crédits. L'installateur est fabriqué avec Inno Setup, © Jordan
Russell et Martijn Laan.

## App Linux

L'app Linux utilise GTK 4 et Libadwaita, © le projet GNOME et leurs auteurs, sous licence LGPL 2.1 ou
ultérieure. Les paquets DEB et TAR.GZ se servent des bibliothèques du système. L'AppImage les
embarque sans modification, avec leurs dépendances ; les licences de chacune y figurent dans
`usr/share/doc`, et leur code source est disponible auprès d'Ubuntu (https://packages.ubuntu.com).
L'AppImage démarre grâce au lanceur du projet AppImage (https://github.com/AppImage/type2-runtime),
sous licence MIT, qui contient libfuse (LGPL 2.1), squashfuse (BSD), zlib et Zstandard.
