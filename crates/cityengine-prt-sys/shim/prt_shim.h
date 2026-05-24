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

#include <stdbool.h>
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

/* --- Attribute maps: rule-attribute / neighborhood-variable inputs. --- */
typedef struct PrtAttributeMapBuilder PrtAttributeMapBuilder;
typedef struct PrtAttributeMap PrtAttributeMap;

PrtAttributeMapBuilder *prt_attribute_map_builder_create(int32_t *out_status);
void prt_attribute_map_builder_destroy(PrtAttributeMapBuilder *builder);
void prt_amb_set_bool(PrtAttributeMapBuilder *b, const char *key, bool value);
void prt_amb_set_int(PrtAttributeMapBuilder *b, const char *key, int32_t value);
void prt_amb_set_float(PrtAttributeMapBuilder *b, const char *key, double value);
void prt_amb_set_string(PrtAttributeMapBuilder *b, const char *key, const char *value);
void prt_amb_set_bool_array(PrtAttributeMapBuilder *b, const char *key, const bool *values,
                            size_t count);
void prt_amb_set_int_array(PrtAttributeMapBuilder *b, const char *key, const int32_t *values,
                           size_t count);
void prt_amb_set_float_array(PrtAttributeMapBuilder *b, const char *key, const double *values,
                             size_t count);
void prt_amb_set_string_array(PrtAttributeMapBuilder *b, const char *key,
                              const char *const *values, size_t count);
/* Build an immutable AttributeMap and reset the builder. */
PrtAttributeMap *prt_attribute_map_build(PrtAttributeMapBuilder *b, int32_t *out_status);
void prt_attribute_map_destroy(PrtAttributeMap *map);

/* --- Generation. --- */

/* One initial shape: geometry (CCW polygons, flat XYZ), optional rule attributes
 * and metadata. `attributes`/`name`/`start_rule` may be null (start_rule null =
 * auto-detect the @StartRule). All pointers must outlive the prt_generate call. */
typedef struct PrtShape {
    const double *vertices;
    size_t vertex_count; /* == 3 * number of vertices */
    const uint32_t *indices;
    size_t index_count;
    const uint32_t *face_counts;
    size_t face_count;
    const PrtAttributeMap *attributes;
    int32_t seed;
    const char *name;
    const char *start_rule;
} PrtShape;

/* Generate models from `shapes` using the package in `resolve_map`, encode them
 * with the PRT encoder `encoder_id` (UTF-8), and return the single output block.
 * On success `*out_bytes`/`*out_len` hold a heap buffer to free with
 * prt_bytes_free; on failure they are null/0 and *out_status carries the error
 * (including when the encoder yields zero or more than one output block). */
void prt_generate(PrtSession *session, const PrtResolveMap *resolve_map,
                  const PrtShape *shapes, size_t shape_count, const char *encoder_id,
                  uint8_t **out_bytes, size_t *out_len, int32_t *out_status);

/* Free a buffer returned by prt_generate. */
void prt_bytes_free(uint8_t *bytes);

#ifdef __cplusplus
} /* extern "C" */
#endif

#endif /* CITYENGINE_PRT_SHIM_H */
