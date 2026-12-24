/* Interface C du moteur RARAR.
 *
 * Toutes les chaînes sont en UTF-8, terminées par zéro. Les réponses sont en JSON et doivent
 * être rendues avec rarar_string_free. Toutes les fonctions acceptent NULL sans planter et
 * peuvent être appelées depuis n'importe quel thread. */
#ifndef RARAR_H
#define RARAR_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct RararJob RararJob;

/* Version du moteur. Chaîne statique, à ne pas libérer. */
const char *rarar_version(void);

void rarar_string_free(char *string);

/* Les thèmes de l'app, dans l'ordre où les montrer : [{"id", "name", "dark", "background", ...}, ...]. */
char *rarar_themes(void);

/* Contenu d'une archive : {"ok": {...}} ou {"error": {"code", "message"}}.
 * `password` peut être NULL. Bloquant : à appeler hors du thread principal. */
char *rarar_list(const char *path, const char *password);

/* Aperçu borné d'un fichier de l'archive, sans rien écrire sur le disque :
 * {"ok": {"kind": "text" | "image" | "binary", ...}} ou {"error": {...}}. Bloquant. */
char *rarar_preview(const char *path, const char *entry, const char *password);

/* Lance un travail dans son propre thread, et rend la main aussitôt.
 * {"kind": "create",  "options": {...}}
 * {"kind": "extract", "options": {...}}
 * {"kind": "test",    "options": {"archivePath", "password", "threads"}} */
RararJob *rarar_job_start(const char *request);

/* État du travail :
 * {"state": "running" | "paused" | "finished" | "failed" | "cancelled",
 *  "progress": {...}, "summary": {...}, "error": {"code", "message"}} */
char *rarar_job_poll(const RararJob *job);

void rarar_job_set_paused(const RararJob *job, uint8_t paused);

/* Demande l'arrêt. Le travail est terminé, et ses restes effacés, quand
 * rarar_job_poll annonce un état final. */
void rarar_job_cancel(const RararJob *job);

/* Annule si besoin, attend la fin, puis libère. Le pointeur ne doit plus servir ensuite. */
void rarar_job_free(RararJob *job);

#ifdef __cplusplus
}
#endif

#endif
