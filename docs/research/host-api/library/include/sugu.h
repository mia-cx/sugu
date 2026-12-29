/* PROTOTYPE, throwaway: the C side of the Sugu plugin library.
 *
 * Text this library returns stays valid until the next call with the same
 * `sugu_plugins`; names from sugu_next() last until sugu_close(). Text a service returns is copied before the service is
 * called again. Nothing here needs freeing except the `sugu_plugins`. */
#ifndef SUGU_H
#define SUGU_H
#include <stddef.h>

typedef struct sugu_plugins sugu_plugins;

/* A String uses `text` and `len`. An Int or Bool uses `num`. The interface
 * says which, so there is no type tag to set. */
typedef struct { const char *text; size_t len; int num; } sugu_value;

/* Supplies one function from the interface. Return NULL, or why it failed. */
typedef const char *(*sugu_fn)(void *draft, const sugu_value *args, sugu_value *result);
typedef struct { const char *name; sugu_fn fn; } sugu_service;

/* Call first in main. Returns at once, except in the helper process. */
void sugu_helper(void);

/* Lists the plugins in `folder` and runs none. `services` ends with {NULL, NULL};
 * pass NULL for none. Returns NULL when the interface and services disagree. */
sugu_plugins *sugu_open(const char *interface, const char *folder, const sugu_service *services);
void sugu_close(sugu_plugins *plugins);

/* Runs one contribution. Returns 1 and fills `result`, or 0: then discard the
 * draft and show sugu_error(). */
int sugu_run(sugu_plugins *plugins, const char *point, const char *id,
             void *draft, const sugu_value *args, sugu_value *result);

/* The enabled contribution after `previous` at `point`. Start with NULL. */
const char *sugu_next(sugu_plugins *plugins, const char *point, const char *previous);

/* NULL when `id` can run, otherwise why not, such as "is not installed". */
const char *sugu_missing(sugu_plugins *plugins, const char *id);

/* The ready-made text screen: what the user typed in, text to show out. */
const char *sugu_manage(sugu_plugins *plugins, const char *line);

/* Why the last call on this thread failed. */
const char *sugu_error(void);

#endif
