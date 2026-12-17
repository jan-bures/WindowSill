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
