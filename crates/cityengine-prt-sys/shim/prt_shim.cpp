// C ABI shim around the CityEngine PRT C++ SDK. Each entry point traps C++
// exceptions (reported via out-status + prt_last_error) so none reach Rust, and
// converts UTF-8 <-> wchar_t at the boundary.

#include "prt_shim.h"

#include <prt/API.h>
#include <prt/ResolveMap.h> // not pulled in by API.h, but we call its methods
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

// RAII for PRT's create()/destroy() contract (cf. prt4cmd's ObjectPtr and
// prust's PRTObjectDestroyer). The wrapper structs own these, so cleanup is
// automatic and the create functions stay exception-safe.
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

} // extern "C"
