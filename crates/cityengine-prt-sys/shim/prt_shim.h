/*
 * C ABI shim around the CityEngine PRT C++ SDK (implemented in prt_shim.cpp).
 *
 * Strings are UTF-8. Functions returning char* transfer ownership; free with
 * prt_string_free(). Fallible functions set *out_status (PRT_STATUS_OK on
 * success, PRT_SHIM_INTERNAL for a caught C++ exception, see prt_last_error())
 * and return NULL on failure.
 */
#ifndef CITYENGINE_PRT_SHIM_H
#define CITYENGINE_PRT_SHIM_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* prt::Status value for success. */
#define PRT_STATUS_OK 0
/* Shim-internal status: a C++ exception was caught; see prt_last_error(). */
#define PRT_SHIM_INTERNAL (-1)

/* Opaque handles, defined in prt_shim.cpp. */
typedef struct PrtSession PrtSession;
typedef struct PrtLogHandler PrtLogHandler;
typedef struct PrtResolveMap PrtResolveMap;

/* Most recent shim error message on the calling thread (UTF-8). Valid until the
 * next shim call on the same thread; copy it out immediately. Never NULL. */
const char *prt_last_error(void);

/* Free a UTF-8 string returned by this shim. */
void prt_string_free(char *s);

/* PRT version string (UTF-8, heap-owned). NULL on failure. */
char *prt_version(void);

/* Description of a prt::Status value (UTF-8, heap-owned). NULL on failure. */
char *prt_status_description(int32_t status);

/* Set the global prt::LogLevel filter. */
void prt_set_log_level(int32_t level);

/* --- Session: owns the prt::init() handle. --- */
PrtSession *prt_session_create(const char *const *ext_paths, size_t n_paths,
                               int32_t log_level, int32_t *out_status);
void prt_session_destroy(PrtSession *session);

/* --- Console log handler, registered with PRT for its lifetime. --- */
PrtLogHandler *prt_console_log_handler_create(int32_t *out_status);
void prt_log_handler_destroy(PrtLogHandler *handler);

/* --- ResolveMap, built from a Rule Package (.rpk) URI. --- */
PrtResolveMap *prt_resolve_map_create(const char *rpk_uri, int32_t *out_status);
void prt_resolve_map_destroy(PrtResolveMap *resolve_map);
char *prt_resolve_map_find_cgb_key(const PrtResolveMap *resolve_map, int32_t *out_status);
char *prt_resolve_map_get_string(const PrtResolveMap *resolve_map, const char *key,
                                 int32_t *out_status);

#ifdef __cplusplus
} /* extern "C" */
#endif

#endif /* CITYENGINE_PRT_SHIM_H */
