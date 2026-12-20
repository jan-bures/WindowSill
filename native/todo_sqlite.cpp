#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <cstdint>
#include <memory>
#include <string>

extern "C" void *fm_hold_replica(PCWSTR path, DWORD *identity) noexcept;
extern "C" void fm_release_replica(void *) noexcept;

namespace {
struct Db;
struct Statement;
using Callback = int (*)(void *, int, char **, char **);
struct Api {
    HMODULE dll = LoadLibraryExW(L"winsqlite3.dll", nullptr, LOAD_LIBRARY_SEARCH_SYSTEM32);
    ~Api() { if (dll) FreeLibrary(dll); }
    int (*open_v2)(const char *, Db **, int, const char *);
    int (*close_v2)(Db *);
    int (*busy_timeout)(Db *, int);
    int (*exec)(Db *, const char *, Callback, void *, char **);
    int (*prepare_v2)(Db *, const char *, int, Statement **, const char **);
    int (*bind_int64)(Statement *, int, int64_t);
    int (*step)(Statement *);
    const unsigned char *(*column_text)(Statement *, int);
    int (*column_bytes)(Statement *, int);
    int64_t (*column_int64)(Statement *, int);
    int (*finalize)(Statement *);
    bool resolve() {
#define LOAD(name) if (!(name = reinterpret_cast<decltype(name)>(GetProcAddress(dll, "sqlite3_" #name)))) return false
        if (!dll) return false;
        LOAD(open_v2);
        LOAD(close_v2);
        LOAD(busy_timeout);
        LOAD(exec);
        LOAD(prepare_v2);
        LOAD(bind_int64);
        LOAD(step);
        LOAD(column_text);
        LOAD(column_bytes);
        LOAD(column_int64);
        LOAD(finalize);
#undef LOAD
        return true;
    }
};
constexpr int Row = 100, Done = 101, ReadOnly = 1;
using Sink = int (*)(void *, int, int64_t, const unsigned char *, int);
}

// Only copy bytes under the read transaction. JSON decoding and projection
// happen after all statements, the database and the ancestor guard are gone.
extern "C" int fm_read_todo_replica(PCWSTR path, DWORD *identity, Sink sink, void *ctx) noexcept
try {
    std::unique_ptr<void, decltype(&fm_release_replica)> guard(fm_hold_replica(path, identity), fm_release_replica);
    Api api;
    if (!guard || !api.resolve()) return 0;
    int n = WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, path, -1, nullptr, 0, nullptr, nullptr);
    std::string utf8(n, '\0');
    if (!n || !WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, path, -1, utf8.data(), n, nullptr, nullptr))
        return 0;
    Db *db = nullptr;
    int rc = api.open_v2(utf8.c_str(), &db, ReadOnly, nullptr);
    std::unique_ptr<Db, decltype(api.close_v2)> connection(db, api.close_v2);
    auto exec = [&](const char *sql) { return api.exec(db, sql, nullptr, nullptr, nullptr) == 0; };
    auto prepare = [&](const char *sql) {
        Statement *s = nullptr;
        api.prepare_v2(db, sql, -1, &s, nullptr);
        return std::unique_ptr<Statement, decltype(api.finalize)>(s, api.finalize);
    };
    if (rc || api.busy_timeout(db, 1000) || !exec("PRAGMA query_only = ON;")) return 0;
    {
        auto version = prepare("PRAGMA user_version;");
        if (!version || api.step(version.get()) != Row || api.column_int64(version.get(), 0) != 2)
            return 0;
    }
    if (!exec("BEGIN DEFERRED;")) return 0;
    int64_t cursor = 0;
    auto emit = [&](Statement *s, int snapshot) {
        const auto text = api.column_text(s, 1);
        return text && sink(ctx, snapshot, api.column_int64(s, 0), text, api.column_bytes(s, 1));
    };
    {
        auto s = prepare("SELECT cursor, state FROM snapshot WHERE id = 1;");
        if (!s) return 0;
        rc = api.step(s.get());
        if (rc == Row) {
            cursor = api.column_int64(s.get(), 0);
            if (cursor < 0 || !emit(s.get(), 1)) return 0;
        } else if (rc != Done) return 0;
    }
    {
        auto s = prepare("SELECT seq, event FROM events WHERE seq > ?1 ORDER BY seq ASC;");
        if (!s || api.bind_int64(s.get(), 1, cursor)) return 0;
        while ((rc = api.step(s.get())) == Row)
            if (!emit(s.get(), 0)) return 0;
        if (rc != Done) return 0;
    }
    return exec("COMMIT;");
}
catch (...) { return 0; }

// Read-only lookup of the active OpenCode credential JSON without touching any
// other table or launching an OpenCode server process.
// Returns: 1 = credential found, 0 = no active credential, -1 = read/open error.
extern "C" int fm_read_opencode_credential(PCWSTR path, BYTE *dest, DWORD cap,
                                           DWORD *used) noexcept
try {
    if (!path || !*path || !dest || !cap || !used) return -1;
    *used = 0;
    Api api;
    if (!api.resolve()) return -1;
    int n = WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, path, -1, nullptr, 0, nullptr, nullptr);
    std::string utf8(n, '\0');
    if (!n || !WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, path, -1, utf8.data(), n, nullptr, nullptr))
        return -1;
    Db *db = nullptr;
    int rc = api.open_v2(utf8.c_str(), &db, ReadOnly, nullptr);
    std::unique_ptr<Db, decltype(api.close_v2)> connection(db, api.close_v2);
    if (rc || !db) return -1;
    if (api.busy_timeout(db, 1000) ||
        api.exec(db, "PRAGMA query_only = ON;", nullptr, nullptr, nullptr) != 0)
        return -1;
    {
        Statement *tbl_raw = nullptr;
        rc = api.prepare_v2(
            db,
            "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'credential';",
            -1, &tbl_raw, nullptr);
        std::unique_ptr<Statement, decltype(api.finalize)> tbl(tbl_raw, api.finalize);
        if (rc || !tbl) return -1;
        rc = api.step(tbl.get());
        if (rc == Done) return 0;
        if (rc != Row) return -1;
    }
    Statement *raw = nullptr;
    const char *sql =
        "SELECT value FROM credential "
        "WHERE integration_id = 'opencode' AND active = 1 "
        "ORDER BY time_updated DESC LIMIT 1;";
    rc = api.prepare_v2(db, sql, -1, &raw, nullptr);
    std::unique_ptr<Statement, decltype(api.finalize)> stmt(raw, api.finalize);
    if (rc || !stmt) return -1;
    rc = api.step(stmt.get());
    if (rc == Done) return 0;
    if (rc != Row) return -1;
    const auto *text = api.column_text(stmt.get(), 0);
    int bytes = api.column_bytes(stmt.get(), 0);
    if (!text || bytes <= 0 || static_cast<DWORD>(bytes) > cap) return -1;
    memcpy(dest, text, static_cast<size_t>(bytes));
    *used = static_cast<DWORD>(bytes);
    return 1;
}
catch (...) { return -1; }
