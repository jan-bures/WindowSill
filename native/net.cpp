#define WIN32_LEAN_AND_MEAN
#include <windows.h>

#include <algorithm>
#include <bcrypt.h>
#include <memory>
#include <shellapi.h>
#include <string>

#include <winhttp.h>

using std::wstring;
namespace {
struct Close {
  void operator()(HINTERNET h) const { WinHttpCloseHandle(h); }
};
using Handle = std::unique_ptr<void, Close>;
bool https(PCWSTR url, URL_COMPONENTS &u) {
  if (!url || wcsncmp(url, L"https://", 8))
    return false;
  for (auto p = url; *p; ++p)
    if (*p <= 32 || *p >= 127 || *p == '\\' || *p == '"')
      return false;
  u.dwStructSize = sizeof u;
  u.dwHostNameLength = u.dwUrlPathLength = u.dwExtraInfoLength =
      u.dwUserNameLength = u.dwPasswordLength = DWORD(-1);
  return WinHttpCrackUrl(url, 0, 0, &u) && u.nScheme == INTERNET_SCHEME_HTTPS &&
         u.dwHostNameLength && !u.dwUserNameLength && !u.dwPasswordLength &&
         u.nPort == 443 && u.dwUrlPathLength;
}
} // namespace
extern "C" DWORD fm_http(PCWSTR method, PCWSTR url, PCWSTR headers, BYTE *body,
                         DWORD length, PWSTR retry, DWORD retryChars,
                         BYTE *dest, DWORD capacity, DWORD *used) noexcept try {
  URL_COMPONENTS u{};
  if (!https(url, u) || wcschr(url, L'#') ||
      (wcscmp(method, L"GET") && wcscmp(method, L"POST") &&
       wcscmp(method, L"PUT") && wcscmp(method, L"DELETE")))
    return 0;
  wstring host(u.lpszHostName, u.dwHostNameLength);
  Handle session(WinHttpOpen(L"WindowSill/1",
                             WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, nullptr,
                             nullptr, 0));
  if (!session || !WinHttpSetTimeouts(session.get(), 5000, 7000, 10000, 10000))
    return 0;
  Handle connection(WinHttpConnect(session.get(), host.c_str(), u.nPort, 0));
  if (!connection)
    return 0;
  Handle request(WinHttpOpenRequest(connection.get(), method, u.lpszUrlPath,
                                    nullptr, nullptr, nullptr,
                                    WINHTTP_FLAG_SECURE));
  auto h = request.get();
  DWORD disable = WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_COOKIES |
                  WINHTTP_DISABLE_AUTHENTICATION;
  if (!h ||
      !WinHttpSetOption(h, WINHTTP_OPTION_DISABLE_FEATURE, &disable,
                        sizeof disable) ||
      !WinHttpSendRequest(h, headers, DWORD(-1), length ? body : nullptr,
                          length, length, 0) ||
      !WinHttpReceiveResponse(h, nullptr))
    return 0;
  DWORD status = 0, size = sizeof status;
  if (!WinHttpQueryHeaders(
          h, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, nullptr,
          &status, &size, nullptr))
    return 0;
  size = retryChars * sizeof(wchar_t);
  if (!WinHttpQueryHeaders(h, WINHTTP_QUERY_CUSTOM, L"Retry-After", retry,
                           &size, nullptr))
    retry[0] = 0;
  *used = 0;
  // Error bodies can contain identifying information. Do not retain them.
  if (status < 200 || status >= 300)
    return status;
  auto start = GetTickCount64();
  while (GetTickCount64() - start < 20000) {
    DWORD n = 0;
    BYTE extra;
    if (!WinHttpReadData(h, *used == capacity ? &extra : dest + *used,
                         *used == capacity ? 1 : capacity - *used, &n))
      return 0;
    if (!n)
      return status;
    if (*used == capacity)
      return 0;
    *used += n;
  }
  return 0;
} catch (...) {
  return 0;
}

extern "C" int fm_random_bytes(BYTE *out, DWORD n) noexcept {
  return BCryptGenRandom(nullptr, out, n, BCRYPT_USE_SYSTEM_PREFERRED_RNG) == 0;
}
extern "C" int fm_sha256(BYTE *input, DWORD n, BYTE *out) noexcept {
  BCRYPT_ALG_HANDLE alg = nullptr;
  if (BCryptOpenAlgorithmProvider(&alg, BCRYPT_SHA256_ALGORITHM, nullptr, 0) !=
      0)
    return 0;
  auto ok = BCryptHash(alg, nullptr, 0, input, n, out, 32) == 0;
  BCryptCloseAlgorithmProvider(alg, 0);
  return ok;
}
// Only our own constructed destinations. No arbitrary redirect links from a
// response.
extern "C" int fm_allowed_https(PCWSTR url) noexcept try {
  URL_COMPONENTS u{};
  if (!https(url, u))
    return 0;
  wstring s(url);
  if (s == L"https://outlook.live.com/mail/0/inbox" ||
      s == L"https://outlook.office.com/mail/inbox" ||
      s == L"https://outlook.live.com/calendar/0/view/day" ||
      s == L"https://outlook.office.com/calendar/view/day")
    return 1;
  const bool weather = s.starts_with(L"https://open-meteo.com/en/docs#");
  if (!weather && !s.starts_with(L"https://accounts.spotify.com/authorize?") &&
      !s.starts_with(L"https://login.microsoftonline.com/consumers/oauth2/v2.0/"
                     L"authorize?") &&
      !s.starts_with(L"https://login.microsoftonline.com/organizations/oauth2/"
                     L"v2.0/authorize?"))
    return 0;
  auto query = s.substr(s.find_first_of(L"?#") + 1);
  while (!query.empty()) {
    auto sep = query.find(L'&');
    auto pair = query.substr(0, sep);
    auto eq = pair.find(L'=');
    if (eq == wstring::npos || !eq || eq + 1 == pair.size())
      return 0;
    auto key = pair.substr(0, eq), value = pair.substr(eq + 1);
    wstring allowed =
        weather ? L"|latitude|longitude|hourly|daily|temperature_unit|timezone|"
                : L"|client_id|response_type|redirect_uri|scope|code_challenge|"
                  L"code_challenge_method|state|nonce|prompt|show_dialog|";
    if (key.find(L'|') != wstring::npos ||
        allowed.find(L"|" + key + L"|") == wstring::npos)
      return 0;
    if (key == L"response_type" && value != L"code")
      return 0;
    if (value.find_first_not_of(L"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRS"
                                L"TUVWXYZ0123456789-_.%~,") != wstring::npos)
      return 0;
    for (size_t i = 0; i < value.size(); i++)
      if (value[i] == '%') {
        if (i + 2 >= value.size() || !iswxdigit(value[i + 1]) ||
            !iswxdigit(value[i + 2]))
          return 0;
        auto ch = wcstol(value.substr(i + 1, 2).c_str(), nullptr, 16);
        if (ch < 32 || ch == 127 || ch == '&' || ch == '=' || ch == '#' ||
            ch == '%')
          return 0;
        i += 2;
      }
    if (sep == wstring::npos)
      break;
    query.erase(0, sep + 1);
  }
  return 1;
} catch (...) {
  return 0;
}
extern "C" int fm_open_https(PCWSTR url) noexcept {
  return fm_allowed_https(url) &&
         INT_PTR(ShellExecuteW(nullptr, L"open", url, nullptr, nullptr,
                               SW_SHOWNORMAL)) > 32;
}

static long long seconds(const SYSTEMTIME &time) {
  FILETIME ft{};
  if (!SystemTimeToFileTime(&time, &ft))
    return -1;
  ULARGE_INTEGER value{ft.dwLowDateTime, ft.dwHighDateTime};
  return value.QuadPart / 10000000LL - 11644473600LL;
}
extern "C" long long fm_http_date(PCWSTR text) noexcept {
  SYSTEMTIME time{};
  return WinHttpTimeToSystemTime(text, &time) ? seconds(time) : -1;
}
extern "C" long long fm_timestamp(const SYSTEMTIME *time) noexcept {
  return seconds(*time);
}
extern "C" int fm_time(long long epoch, int local, SYSTEMTIME *time) noexcept {
  if (epoch < 0 || epoch > 253402300799LL)
    return 0;
  ULARGE_INTEGER v{};
  v.QuadPart = (epoch + 11644473600LL) * 10000000LL;
  FILETIME ft{v.LowPart, v.HighPart};
  SYSTEMTIME utc{};
  if (!FileTimeToSystemTime(&ft, &utc))
    return 0;
  if (local)
    return SystemTimeToTzSpecificLocalTimeEx(nullptr, &utc, time);
  *time = utc;
  return 1;
}
