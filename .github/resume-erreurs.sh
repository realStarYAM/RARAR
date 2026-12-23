#!/bin/bash
# Affiche les erreurs des journaux sur la page de l'exécution, lisible sans être connecté.
# Une annotation par journal en échec : chaque erreur avec les lignes qui l'entourent.
erreurs='^(/.*)?error|FAILED|panicked|✘|introuvable|nécessaire|inattendue|absentes|personnel|: error |FullyQualifiedErrorId'
for journal in ./*.log; do
    extrait=$(grep -aE -B22 -A14 "$erreurs" "$journal" | tr -d '\r' | grep -avE '^test .* ok$' | head -c 6000)
    [ -n "$extrait" ] || continue
    extrait=${extrait//'%'/%25}
    echo "::error title=$(basename "$journal")::${extrait//$'\n'/%0A}"
done
exit 0
