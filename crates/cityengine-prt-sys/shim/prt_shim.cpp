// C ABI shim around the CityEngine PRT C++ SDK. Each entry point traps C++
// exceptions (reported via out-status + prt_last_error) so none reach Rust, and
// converts UTF-8 <-> wchar_t at the boundary.

#include "prt_shim.h"

#include <prt/API.h>
#include <prt/AttributeMap.h>          // not pulled in by API.h
#include <prt/Cache.h>                 // not pulled in by API.h
#include <prt/MemoryOutputCallbacks.h> // not pulled in by API.h
#include <prt/ResolveMap.h>            // not pulled in by API.h
#include <prt/StringUtils.h>

#include <cstdint>
#include <cstdlib>
#include <cstring>
#include <cwchar>
#include <memory>
#include <string>
#include <vector>

namespace {

// Per-thread last-error message; prt_last_error() returns its c_str().
thread_local std::string g_last_error;

void set_last_error(const char *msg) { g_last_error = (msg != nullptr) ? msg : ""; }

// RAII for PRT's create()/destroy() contract (cf. prt4cmd's ObjectPtr). The
// wrapper structs own these, so cleanup is automatic and the create functions
// stay exception-safe.
struct PrtDeleter {
    void operator()(const prt::Object *p) const noexcept {
        if (p != nullptr) {
            p->destroy();
        }
    }
};
struct LogHandlerDeleter {
    void operator()(prt::ConsoleLogHandler *h) const noexcept {
        if (h != nullptr) {
            prt::removeLogHandler(h);
            h->destroy();
        }
    }
};
using ObjectPtr = std::unique_ptr<const prt::Object, PrtDeleter>;
using ResolveMapPtr = std::unique_ptr<const prt::ResolveMap, PrtDeleter>;
using LogHandlerPtr = std::unique_ptr<prt::ConsoleLogHandler, LogHandlerDeleter>;

// UTF-8 -> wchar_t via the SDK's StringUtils (guess size, retry if too small).
std::wstring to_wstring(const char *utf8) {
    if (utf8 == nullptr) {
        return {};
    }
    std::vector<wchar_t> buf(std::strlen(utf8) + 1); // UTF-16/32 units <= UTF-8 bytes
    size_t size = buf.size();
    prt::StringUtils::toUTF16FromUTF8(utf8, buf.data(), &size);
    if (size > buf.size()) {
        buf.resize(size);
        prt::StringUtils::toUTF16FromUTF8(utf8, buf.data(), &size);
    }
    return std::wstring(buf.data());
}

// wchar_t -> malloc'd UTF-8 C string (freed by prt_string_free); null on OOM.
char *dup_utf8(const wchar_t *ws) {
    if (ws == nullptr) {
        return nullptr;
    }
    size_t cap = std::wcslen(ws) * 4 + 1; // UTF-8 is at most 4 bytes per code point
    char *out = static_cast<char *>(std::malloc(cap));
    if (out == nullptr) {
        return nullptr;
    }
    size_t size = cap;
    prt::StringUtils::toUTF8FromUTF16(ws, out, &size);
    if (size > cap) { // didn't fit (shouldn't happen given the bound above)
        char *bigger = static_cast<char *>(std::realloc(out, size));
        if (bigger == nullptr) {
            std::free(out);
            return nullptr;
        }
        out = bigger;
        prt::StringUtils::toUTF8FromUTF16(ws, out, &size);
    }
    return out;
}

// Copy a C string into a malloc'd buffer (freed by prt_string_free); null if null.
char *dup_cstr(const char *s) {
    if (s == nullptr) {
        return nullptr;
    }
    const size_t n = std::strlen(s) + 1;
    char *out = static_cast<char *>(std::malloc(n));
    if (out != nullptr) {
        std::memcpy(out, s, n);
    }
    return out;
}

// First zero-parameter rule annotated @StartRule, or empty if none found.
std::wstring find_start_rule(const prt::RuleFileInfo *rfi) {
    if (rfi == nullptr) {
        return {};
    }
    for (size_t ri = 0; ri < rfi->getNumRules(); ++ri) {
        const prt::RuleFileInfo::Entry *rule = rfi->getRule(ri);
        if (rule->getNumParameters() != 0) {
            continue;
        }
        for (size_t ai = 0; ai < rule->getNumAnnotations(); ++ai) {
            if (std::wcscmp(rule->getAnnotation(ai)->getName(), L"@StartRule") == 0) {
                return rule->getName();
            }
        }
    }
    return {};
}

} // namespace

struct PrtSession {
    ObjectPtr handle;
};

struct PrtLogHandler {
    LogHandlerPtr handler;
};

struct PrtResolveMap {
    ResolveMapPtr map;
};

struct PrtAttributeMapBuilder {
    std::unique_ptr<prt::AttributeMapBuilder, PrtDeleter> builder;
};

struct PrtAttributeMap {
    std::unique_ptr<const prt::AttributeMap, PrtDeleter> map;
};

extern "C" {

const char *prt_last_error(void) { return g_last_error.c_str(); }

void prt_string_free(char *s) { std::free(s); }

char *prt_version(void) {
    try {
        const prt::Version *v = prt::getVersion();
        if (v == nullptr) {
            set_last_error("prt::getVersion returned null");
            return nullptr;
        }
        return dup_cstr(v->mVersion); // mVersion is a UTF-8/ASCII C string
    } catch (const std::exception &e) {
        set_last_error(e.what());
        return nullptr;
    } catch (...) {
        set_last_error("unknown C++ exception in prt_version");
        return nullptr;
    }
}

char *prt_status_description(int32_t status) {
    try {
        // getStatusDescription returns a UTF-8/ASCII C string.
        return dup_cstr(prt::getStatusDescription(static_cast<prt::Status>(status)));
    } catch (...) {
        set_last_error("unknown C++ exception in prt_status_description");
        return nullptr;
    }
}

void prt_set_log_level(int32_t level) {
    try {
        prt::setLogLevel(static_cast<prt::LogLevel>(level));
    } catch (...) {
        // Best effort: never throw across the boundary.
    }
}

PrtSession *prt_session_create(const char *const *ext_paths, size_t n_paths, int32_t log_level,
                               int32_t *out_status) {
    try {
        // reserve() so the c_str() pointers stay valid (no reallocation).
        std::vector<std::wstring> wpaths;
        wpaths.reserve(n_paths);
        std::vector<const wchar_t *> wptrs;
        wptrs.reserve(n_paths);
        for (size_t i = 0; i < n_paths; ++i) {
            wpaths.emplace_back(to_wstring(ext_paths[i]));
            wptrs.push_back(wpaths.back().c_str());
        }

        prt::Status st = prt::STATUS_OK;
        ObjectPtr handle(
            prt::init(wptrs.data(), wptrs.size(), static_cast<prt::LogLevel>(log_level), &st));
        if (out_status != nullptr) {
            *out_status = static_cast<int32_t>(st);
        }
        if (!handle) {
            set_last_error("prt::init returned null");
            return nullptr;
        }
        // If `new` throws, `handle` is destroyed on unwind; otherwise the wrapper
        // takes ownership.
        return new PrtSession{std::move(handle)};
    } catch (const std::exception &e) {
        set_last_error(e.what());
        if (out_status != nullptr) {
            *out_status = PRT_SHIM_INTERNAL;
        }
        return nullptr;
    } catch (...) {
        set_last_error("unknown C++ exception in prt_session_create");
        if (out_status != nullptr) {
            *out_status = PRT_SHIM_INTERNAL;
        }
        return nullptr;
    }
}

void prt_session_destroy(PrtSession *session) { delete session; }

PrtLogHandler *prt_console_log_handler_create(int32_t *out_status) {
    try {
        LogHandlerPtr handler(
            prt::ConsoleLogHandler::create(prt::LogHandler::ALL, prt::LogHandler::ALL_COUNT));
        if (!handler) {
            set_last_error("prt::ConsoleLogHandler::create returned null");
            if (out_status != nullptr) {
                *out_status = PRT_SHIM_INTERNAL;
            }
            return nullptr;
        }
        const prt::Status st = prt::addLogHandler(handler.get());
        if (out_status != nullptr) {
            *out_status = static_cast<int32_t>(st);
        }
        return new PrtLogHandler{std::move(handler)};
    } catch (const std::exception &e) {
        set_last_error(e.what());
        if (out_status != nullptr) {
            *out_status = PRT_SHIM_INTERNAL;
        }
        return nullptr;
    } catch (...) {
        set_last_error("unknown C++ exception in prt_console_log_handler_create");
        if (out_status != nullptr) {
            *out_status = PRT_SHIM_INTERNAL;
        }
        return nullptr;
    }
}

void prt_log_handler_destroy(PrtLogHandler *handler) { delete handler; }

PrtResolveMap *prt_resolve_map_create(const char *rpk_uri, int32_t *out_status) {
    try {
        if (rpk_uri == nullptr) {
            set_last_error("rpk_uri is null");
            if (out_status != nullptr) {
                *out_status = PRT_SHIM_INTERNAL;
            }
            return nullptr;
        }
        prt::Status st = prt::STATUS_OK;
        ResolveMapPtr map(prt::createResolveMap(to_wstring(rpk_uri).c_str(), nullptr, &st));
        if (out_status != nullptr) {
            *out_status = static_cast<int32_t>(st);
        }
        if (!map) {
            set_last_error("prt::createResolveMap returned null");
            return nullptr;
        }
        return new PrtResolveMap{std::move(map)};
    } catch (const std::exception &e) {
        set_last_error(e.what());
        if (out_status != nullptr) {
            *out_status = PRT_SHIM_INTERNAL;
        }
        return nullptr;
    } catch (...) {
        set_last_error("unknown C++ exception in prt_resolve_map_create");
        if (out_status != nullptr) {
            *out_status = PRT_SHIM_INTERNAL;
        }
        return nullptr;
    }
}

void prt_resolve_map_destroy(PrtResolveMap *resolve_map) { delete resolve_map; }

char *prt_resolve_map_find_cgb_key(const PrtResolveMap *resolve_map, int32_t *out_status) {
    try {
        if (resolve_map == nullptr) {
            set_last_error("resolve_map is null");
            if (out_status != nullptr) {
                *out_status = PRT_SHIM_INTERNAL;
            }
            return nullptr;
        }
        prt::Status st = prt::STATUS_OK;
        const wchar_t *key = resolve_map->map->findCGBKey(&st);
        if (out_status != nullptr) {
            *out_status = static_cast<int32_t>(st);
        }
        if (key == nullptr) {
            set_last_error("ResolveMap::findCGBKey returned null");
            return nullptr;
        }
        return dup_utf8(key);
    } catch (const std::exception &e) {
        set_last_error(e.what());
        if (out_status != nullptr) {
            *out_status = PRT_SHIM_INTERNAL;
        }
        return nullptr;
    } catch (...) {
        set_last_error("unknown C++ exception in prt_resolve_map_find_cgb_key");
        if (out_status != nullptr) {
            *out_status = PRT_SHIM_INTERNAL;
        }
        return nullptr;
    }
}

char *prt_resolve_map_get_string(const PrtResolveMap *resolve_map, const char *key,
                                 int32_t *out_status) {
    try {
        if (resolve_map == nullptr || key == nullptr) {
            set_last_error("resolve_map or key is null");
            if (out_status != nullptr) {
                *out_status = PRT_SHIM_INTERNAL;
            }
            return nullptr;
        }
        prt::Status st = prt::STATUS_OK;
        const wchar_t *val = resolve_map->map->getString(to_wstring(key).c_str(), &st);
        if (out_status != nullptr) {
            *out_status = static_cast<int32_t>(st);
        }
        if (val == nullptr) {
            set_last_error("ResolveMap::getString returned null");
            return nullptr;
        }
        return dup_utf8(val);
    } catch (const std::exception &e) {
        set_last_error(e.what());
        if (out_status != nullptr) {
            *out_status = PRT_SHIM_INTERNAL;
        }
        return nullptr;
    } catch (...) {
        set_last_error("unknown C++ exception in prt_resolve_map_get_string");
        if (out_status != nullptr) {
            *out_status = PRT_SHIM_INTERNAL;
        }
        return nullptr;
    }
}

PrtAttributeMapBuilder *prt_attribute_map_builder_create(int32_t *out_status) {
    try {
        std::unique_ptr<prt::AttributeMapBuilder, PrtDeleter> b(prt::AttributeMapBuilder::create());
        if (!b) {
            set_last_error("prt::AttributeMapBuilder::create returned null");
            if (out_status != nullptr) {
                *out_status = PRT_SHIM_INTERNAL;
            }
            return nullptr;
        }
        if (out_status != nullptr) {
            *out_status = PRT_STATUS_OK;
        }
        return new PrtAttributeMapBuilder{std::move(b)};
    } catch (const std::exception &e) {
        set_last_error(e.what());
        if (out_status != nullptr) {
            *out_status = PRT_SHIM_INTERNAL;
        }
        return nullptr;
    } catch (...) {
        set_last_error("unknown C++ exception in prt_attribute_map_builder_create");
        if (out_status != nullptr) {
            *out_status = PRT_SHIM_INTERNAL;
        }
        return nullptr;
    }
}

void prt_attribute_map_builder_destroy(PrtAttributeMapBuilder *builder) { delete builder; }

void prt_amb_set_bool(PrtAttributeMapBuilder *b, const char *key, bool value) {
    if (b == nullptr || !b->builder || key == nullptr) {
        return;
    }
    try {
        b->builder->setBool(to_wstring(key).c_str(), value);
    } catch (...) {
    }
}

void prt_amb_set_int(PrtAttributeMapBuilder *b, const char *key, int32_t value) {
    if (b == nullptr || !b->builder || key == nullptr) {
        return;
    }
    try {
        b->builder->setInt(to_wstring(key).c_str(), value);
    } catch (...) {
    }
}

void prt_amb_set_float(PrtAttributeMapBuilder *b, const char *key, double value) {
    if (b == nullptr || !b->builder || key == nullptr) {
        return;
    }
    try {
        b->builder->setFloat(to_wstring(key).c_str(), value);
    } catch (...) {
    }
}

void prt_amb_set_string(PrtAttributeMapBuilder *b, const char *key, const char *value) {
    if (b == nullptr || !b->builder || key == nullptr || value == nullptr) {
        return;
    }
    try {
        b->builder->setString(to_wstring(key).c_str(), to_wstring(value).c_str());
    } catch (...) {
    }
}

void prt_amb_set_bool_array(PrtAttributeMapBuilder *b, const char *key, const bool *values,
                            size_t count) {
    if (b == nullptr || !b->builder || key == nullptr || (values == nullptr && count > 0)) {
        return;
    }
    try {
        b->builder->setBoolArray(to_wstring(key).c_str(), values, count);
    } catch (...) {
    }
}

void prt_amb_set_int_array(PrtAttributeMapBuilder *b, const char *key, const int32_t *values,
                           size_t count) {
    if (b == nullptr || !b->builder || key == nullptr || (values == nullptr && count > 0)) {
        return;
    }
    try {
        b->builder->setIntArray(to_wstring(key).c_str(), values, count);
    } catch (...) {
    }
}

void prt_amb_set_float_array(PrtAttributeMapBuilder *b, const char *key, const double *values,
                             size_t count) {
    if (b == nullptr || !b->builder || key == nullptr || (values == nullptr && count > 0)) {
        return;
    }
    try {
        b->builder->setFloatArray(to_wstring(key).c_str(), values, count);
    } catch (...) {
    }
}

void prt_amb_set_string_array(PrtAttributeMapBuilder *b, const char *key,
                              const char *const *values, size_t count) {
    if (b == nullptr || !b->builder || key == nullptr || (values == nullptr && count > 0)) {
        return;
    }
    try {
        std::vector<std::wstring> wvals;
        wvals.reserve(count);
        std::vector<const wchar_t *> wptrs;
        wptrs.reserve(count);
        for (size_t i = 0; i < count; ++i) {
            wvals.emplace_back(to_wstring(values[i]));
            wptrs.push_back(wvals.back().c_str());
        }
        b->builder->setStringArray(to_wstring(key).c_str(), wptrs.data(), count);
    } catch (...) {
    }
}

PrtAttributeMap *prt_attribute_map_build(PrtAttributeMapBuilder *b, int32_t *out_status) {
    try {
        if (b == nullptr || !b->builder) {
            set_last_error("null attribute map builder");
            if (out_status != nullptr) {
                *out_status = PRT_SHIM_INTERNAL;
            }
            return nullptr;
        }
        std::unique_ptr<const prt::AttributeMap, PrtDeleter> map(
            b->builder->createAttributeMapAndReset());
        if (!map) {
            set_last_error("createAttributeMap returned null");
            if (out_status != nullptr) {
                *out_status = PRT_SHIM_INTERNAL;
            }
            return nullptr;
        }
        if (out_status != nullptr) {
            *out_status = PRT_STATUS_OK;
        }
        return new PrtAttributeMap{std::move(map)};
    } catch (const std::exception &e) {
        set_last_error(e.what());
        if (out_status != nullptr) {
            *out_status = PRT_SHIM_INTERNAL;
        }
        return nullptr;
    } catch (...) {
        set_last_error("unknown C++ exception in prt_attribute_map_build");
        if (out_status != nullptr) {
            *out_status = PRT_SHIM_INTERNAL;
        }
        return nullptr;
    }
}

void prt_attribute_map_destroy(PrtAttributeMap *map) { delete map; }

void prt_bytes_free(uint8_t *bytes) { std::free(bytes); }

void prt_generate(PrtSession *session, const PrtResolveMap *resolve_map, const PrtShape *shapes,
                  size_t shape_count, const char *encoder_id, uint8_t **out_bytes, size_t *out_len,
                  int32_t *out_status) {
    if (out_bytes != nullptr) {
        *out_bytes = nullptr;
    }
    if (out_len != nullptr) {
        *out_len = 0;
    }
    try {
        if (session == nullptr || resolve_map == nullptr || !resolve_map->map ||
            (shapes == nullptr && shape_count > 0) || encoder_id == nullptr) {
            set_last_error("null argument to prt_generate");
            if (out_status != nullptr) {
                *out_status = PRT_SHIM_INTERNAL;
            }
            return;
        }
        const prt::ResolveMap *rm = resolve_map->map.get();
        const std::wstring wEncoder = to_wstring(encoder_id);

        std::unique_ptr<prt::CacheObject, PrtDeleter> cache(
            prt::CacheObject::create(prt::CacheObject::CACHE_TYPE_DEFAULT));

        prt::Status st = prt::STATUS_OK;
        const wchar_t *cgbKey = rm->findCGBKey(&st);
        if (cgbKey == nullptr) {
            set_last_error("ResolveMap::findCGBKey returned null");
            if (out_status != nullptr) {
                *out_status = static_cast<int32_t>(st);
            }
            return;
        }
        const wchar_t *cgbURI = rm->getString(cgbKey, &st);
        if (cgbURI == nullptr) {
            set_last_error("CGB key did not resolve to a URI");
            if (out_status != nullptr) {
                *out_status = static_cast<int32_t>(st);
            }
            return;
        }

        std::unique_ptr<const prt::RuleFileInfo, PrtDeleter> rfi(
            prt::createRuleFileInfo(cgbURI, cache.get(), &st));
        const std::wstring autoStartRule = find_start_rule(rfi.get());

        std::unique_ptr<prt::InitialShapeBuilder, PrtDeleter> isb(
            prt::InitialShapeBuilder::create());
        std::unique_ptr<prt::AttributeMapBuilder, PrtDeleter> emptyAttrsBuilder(
            prt::AttributeMapBuilder::create());
        if (!cache || !isb || !emptyAttrsBuilder) {
            set_last_error("PRT object creation failed (is PRT initialized?)");
            if (out_status != nullptr) {
                *out_status = PRT_SHIM_INTERNAL;
            }
            return;
        }
        std::unique_ptr<const prt::AttributeMap, PrtDeleter> emptyAttrs(
            emptyAttrsBuilder->createAttributeMap());

        std::vector<std::unique_ptr<const prt::InitialShape, PrtDeleter>> shapeOwners;
        std::vector<const prt::InitialShape *> initialShapes;
        shapeOwners.reserve(shape_count);
        initialShapes.reserve(shape_count);
        for (size_t i = 0; i < shape_count; ++i) {
            const PrtShape &s = shapes[i];
            const prt::Status geoSt = isb->setGeometry(s.vertices, s.vertex_count, s.indices,
                                                       s.index_count, s.face_counts, s.face_count);
            if (geoSt != prt::STATUS_OK) {
                set_last_error("InitialShapeBuilder::setGeometry failed (check vertices/faces)");
                if (out_status != nullptr) {
                    *out_status = static_cast<int32_t>(geoSt);
                }
                return;
            }
            const std::wstring startRule =
                (s.start_rule != nullptr) ? to_wstring(s.start_rule) : autoStartRule;
            if (startRule.empty()) {
                set_last_error("no start rule: pass one or ensure the package has a @StartRule");
                if (out_status != nullptr) {
                    *out_status = PRT_SHIM_INTERNAL;
                }
                return;
            }
            const std::wstring name = (s.name != nullptr) ? to_wstring(s.name) : L"shape";
            const prt::AttributeMap *attrs =
                (s.attributes != nullptr) ? s.attributes->map.get() : emptyAttrs.get();
            const prt::Status setSt =
                isb->setAttributes(cgbKey, startRule.c_str(), s.seed, name.c_str(), attrs, rm);
            if (setSt != prt::STATUS_OK) {
                set_last_error("InitialShapeBuilder::setAttributes failed");
                if (out_status != nullptr) {
                    *out_status = static_cast<int32_t>(setSt);
                }
                return;
            }
            const prt::InitialShape *shape = isb->createInitialShapeAndReset(&st);
            if (shape == nullptr) {
                set_last_error("createInitialShape failed");
                if (out_status != nullptr) {
                    *out_status = static_cast<int32_t>(st);
                }
                return;
            }
            shapeOwners.emplace_back(shape);
            initialShapes.push_back(shape);
        }

        std::unique_ptr<const prt::EncoderInfo, PrtDeleter> encInfo(
            prt::createEncoderInfo(wEncoder.c_str()));
        if (!encInfo) {
            set_last_error("createEncoderInfo failed (unknown encoder id?)");
            if (out_status != nullptr) {
                *out_status = PRT_SHIM_INTERNAL;
            }
            return;
        }
        const prt::AttributeMap *validated = nullptr;
        const prt::Status optSt = encInfo->createValidatedOptionsAndStates(nullptr, &validated);
        if (optSt != prt::STATUS_OK || validated == nullptr) {
            set_last_error("createValidatedOptionsAndStates failed");
            if (out_status != nullptr) {
                *out_status =
                    (validated == nullptr) ? PRT_SHIM_INTERNAL : static_cast<int32_t>(optSt);
            }
            return;
        }
        std::unique_ptr<const prt::AttributeMap, PrtDeleter> validatedOpts(validated);

        std::unique_ptr<prt::MemoryOutputCallbacks, PrtDeleter> moc(
            prt::MemoryOutputCallbacks::create());
        if (!moc) {
            set_last_error("MemoryOutputCallbacks::create returned null");
            if (out_status != nullptr) {
                *out_status = PRT_SHIM_INTERNAL;
            }
            return;
        }

        const wchar_t *encoders[] = {wEncoder.c_str()};
        const prt::AttributeMap *encoderOpts[] = {validatedOpts.get()};
        const prt::Status genSt =
            prt::generate(initialShapes.data(), initialShapes.size(), nullptr, encoders, 1,
                          encoderOpts, moc.get(), cache.get(), nullptr);
        if (out_status != nullptr) {
            *out_status = static_cast<int32_t>(genSt);
        }
        if (genSt != prt::STATUS_OK) {
            set_last_error("prt::generate failed");
            return;
        }

        // Return the single block this encoder produced; error on zero or more
        // than one so nothing is silently dropped.
        const uint8_t *match = nullptr;
        size_t matchSize = 0;
        size_t matchCount = 0;
        const size_t blockCount = moc->getNumBlocks();
        for (size_t b = 0; b < blockCount; ++b) {
            const wchar_t *eid = moc->getBlockEncoderId(b);
            if (eid != nullptr && wEncoder == eid) {
                match = moc->getBlock(b, &matchSize);
                ++matchCount;
            }
        }
        if (matchCount != 1 || match == nullptr) {
            set_last_error(matchCount > 1
                               ? "encoder produced multiple output blocks; generate fewer shapes"
                               : "encoder produced no output block");
            if (out_status != nullptr) {
                *out_status = PRT_SHIM_INTERNAL;
            }
            return;
        }
        uint8_t *outbuf = static_cast<uint8_t *>(std::malloc(matchSize));
        if (outbuf == nullptr) {
            set_last_error("out of memory copying the output block");
            if (out_status != nullptr) {
                *out_status = PRT_SHIM_INTERNAL;
            }
            return;
        }
        std::memcpy(outbuf, match, matchSize);
        if (out_bytes != nullptr) {
            *out_bytes = outbuf;
        }
        if (out_len != nullptr) {
            *out_len = matchSize;
        }
    } catch (const std::exception &e) {
        set_last_error(e.what());
        if (out_status != nullptr) {
            *out_status = PRT_SHIM_INTERNAL;
        }
    } catch (...) {
        set_last_error("unknown C++ exception in prt_generate");
        if (out_status != nullptr) {
            *out_status = PRT_SHIM_INTERNAL;
        }
    }
}

} // extern "C"
