#!/bin/bash
# Affiche les erreurs des journaux sur la page de l'exécution, lisible sans être connecté.
grep -hE '^(/.*)?error|FAILED|panicked|✘|introuvable|nécessaire|inattendue|absentes|personnel|: error |FullyQualifiedErrorId' ./*.log |
    sort -u | head -10 | sed 's/^/::error::/'
exit 0
