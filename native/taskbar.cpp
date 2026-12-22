// UI-thread AppBars. All foreign HWND discovery and image extraction run on
// workers.
#define WIN32_LEAN_AND_MEAN
#include <windows.h>

#include <algorithm>
#include <appmodel.h>
#include <atomic>
#include <commctrl.h>
#include <cstdint>
#include <cstdlib>
#include <dwmapi.h>
#include <mutex>
#include <propkey.h>
#include <shellapi.h>
#include <shobjidl.h>
#include <unordered_set>
#include <vector>
#include <wrl/client.h>

bool shell_arm();
bool shell_hide(bool restart);
void shell_disarm(bool restore);
bool shell_hook();
void shell_unhook();
extern "C" void tb_cleanup() noexcept;
extern "C" void tb_dwm_preview_clear() noexcept;
extern "C" void tb_restore_native_notifications() noexcept;

extern "C" bool tb_interactive() noexcept;
static bool localWindow(HWND h) {
  DWORD pid = 0;
  return h && GetWindowThreadProcessId(h, &pid) && pid == GetCurrentProcessId();
}
extern "C" bool tb_transparency() noexcept {
  if (!tb_interactive()) return false;
  static const bool supported = [] {
    using Version = LONG(WINAPI *)(OSVERSIONINFOW *);
    auto query = reinterpret_cast<Version>(GetProcAddress(GetModuleHandleW(L"ntdll.dll"), "RtlGetVersion"));
    OSVERSIONINFOW v{sizeof(v)};
    return query && !query(&v) && v.dwBuildNumber >= 22621;
  }();
  HIGHCONTRASTW hc{sizeof(hc)};
  if (!supported || !SystemParametersInfoW(SPI_GETHIGHCONTRAST, sizeof(hc), &hc, 0)
      || (hc.dwFlags & HCF_HIGHCONTRASTON)) return false;
  DWORD value = 1, bytes = sizeof(value);
  return RegGetValueW(HKEY_CURRENT_USER,
      L"Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize",
      L"EnableTransparency", RRF_RT_REG_DWORD, nullptr, &value, &bytes) != ERROR_SUCCESS || value != 0;
}
namespace {
struct AccentPolicy {
  int state, flags;
  DWORD tint; // AABBGGRR
  int animation;
};
struct CompositionAttribute {
  int id;
  void *data;
  SIZE_T size;
};
// DWM's documented transient backdrop only blurs behind an active window that
// keeps its caption or sizing frame. Flyout cards, previews and taskbar pills
// have neither, so DWM paints them a flat grey instead. The accent policy has
// no such condition, and this tint reproduces WinUI's AcrylicBackgroundFill.
bool blurBehind(HWND h, bool on, bool dark) noexcept {
  using Set = BOOL(WINAPI *)(HWND, CompositionAttribute *);
  static const auto set = reinterpret_cast<Set>(GetProcAddress(
      GetModuleHandleW(L"user32.dll"), "SetWindowCompositionAttribute"));
  if (!set) return false;
  constexpr int disabled = 0, acrylic = 4, accentPolicy = 19;
  AccentPolicy policy{on ? acrylic : disabled, on ? 2 : 0,
                      on ? (dark ? 0xd92c2c2cu : 0xd9fcfcfcu) : 0u, 0};
  CompositionAttribute data{accentPolicy, &policy, sizeof(policy)};
  return set(h, &data) != FALSE;
}
} // namespace
extern "C" bool tb_apply_acrylic(HWND h, bool dark, int corner_pref, bool enabled) noexcept {
  if (!tb_interactive() || !localWindow(h)) return false;
  // Winit borderless windows keep WS_CAPTION / WS_BORDER / WS_SYSMENU and
  // WS_EX_WINDOWEDGE, causing stray caption buttons and a wide active-window
  // drop shadow that bleeds across adjacent floating cards. Use clean WS_POPUP
  // (matching makePill) so Acrylic surfaces have tight, symmetrical elevation.
  const LONG_PTR style = GetWindowLongPtrW(h, GWL_STYLE);
  const LONG_PTR cleaned =
      (style & ~(WS_CAPTION | WS_BORDER | WS_THICKFRAME | WS_SYSMENU |
                 WS_MINIMIZEBOX | WS_MAXIMIZEBOX)) |
      WS_POPUP;
  const LONG_PTR ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
  const LONG_PTR cleaned_ex = ex & ~WS_EX_WINDOWEDGE;
  if (cleaned != style || cleaned_ex != ex) {
    if (cleaned != style) SetWindowLongPtrW(h, GWL_STYLE, cleaned);
    if (cleaned_ex != ex) SetWindowLongPtrW(h, GWL_EXSTYLE, cleaned_ex);
    SetWindowPos(h, nullptr, 0, 0, 0, 0,
                 SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
  }
  const BOOL mode = dark;
  wchar_t title[32]{};
  const BOOL exclude_peek =
      !(GetWindowTextW(h, title, ARRAYSIZE(title)) && wcscmp(title, L"WindowSill") == 0);
  const DWORD none = 0xfffffffe;
  const bool active = enabled && tb_transparency();
  const int no_backdrop = 1;
  const MARGINS margins{};
  const auto policy = DWMNCRP_USEWINDOWSTYLE;
  DwmSetWindowAttribute(h, DWMWA_NCRENDERING_POLICY, &policy, sizeof(policy));
  DwmSetWindowAttribute(h, DWMWA_EXCLUDED_FROM_PEEK, &exclude_peek, sizeof(exclude_peek));
  DwmSetWindowAttribute(h, 20, &mode, sizeof(mode));
  DwmSetWindowAttribute(h, 33, &corner_pref, sizeof(corner_pref));
  DwmSetWindowAttribute(h, 34, &none, sizeof(none));
  DwmExtendFrameIntoClientArea(h, &margins);
  DwmSetWindowAttribute(h, 38, &no_backdrop, sizeof(no_backdrop));
  return blurBehind(h, active, dark) && active;
}
namespace {
LRESULT CALLBACK pillProc(HWND h, UINT msg, WPARAM w, LPARAM l) {
  if (msg == WM_NCHITTEST) return HTTRANSPARENT;
  if (msg == WM_MOUSEACTIVATE) return MA_NOACTIVATE;
  if (msg == WM_ERASEBKGND) return 1;
  if (msg == WM_CLOSE) return 0;
  return DefWindowProcW(h,msg,w,l);
}
HWND makePill() {
  static const ATOM atom = [] {
    WNDCLASSW c{};
    c.lpfnWndProc = pillProc;
    c.hInstance = GetModuleHandleW(nullptr);
    c.lpszClassName = L"WindowSill.Pill";
    c.hbrBackground = reinterpret_cast<HBRUSH>(GetStockObject(BLACK_BRUSH));
    return RegisterClassW(&c);
  }();
  // A Win32 owner would force the backdrop above the bar. Dock owns its lifetime.
  return atom ? CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
      MAKEINTATOM(atom), L"", WS_POPUP, 0,0,1,1, nullptr,nullptr,GetModuleHandleW(nullptr),nullptr) : nullptr;
}
std::recursive_mutex lifecycle;
std::atomic<bool> replacing{};
UINT taskbarCreated{};
int stripHeight{}; // Set by Rust before the first dock.
ULONGLONG nextCheck{};
bool restartPending{};
void maintain(bool restart);
std::atomic<bool> enabled{}, dirty{}, display{};
std::mutex guard;
std::unordered_set<HWND> bars, registered;
std::unordered_set<HMONITOR> activeMonitors;
constexpr UINT callback = WM_APP + 0x511;
struct Monitor {
  HMONITOR id;
  RECT bounds, work;
  UINT dpi, primary;
};
bool info(HMONITOR id, Monitor &m) {
  MONITORINFO i{sizeof(i)};
  if (!GetMonitorInfoW(id, &i))
    return false;
  using Query = HRESULT(WINAPI *)(HMONITOR, int, UINT *, UINT *);
  static auto dll =
      LoadLibraryExW(L"Shcore.dll", nullptr, LOAD_LIBRARY_SEARCH_SYSTEM32);
  static auto query =
      dll ? reinterpret_cast<Query>(GetProcAddress(dll, "GetDpiForMonitor"))
          : nullptr;
  UINT x = 96, y = 96;
  if (!query || FAILED(query(id, 0, &x, &y)) || !x)
    x = 96;
  m = {id, i.rcMonitor, i.rcWork, x, i.dwFlags & MONITORINFOF_PRIMARY};
  return true;
}
void remove(HWND h) {
  {
    std::lock_guard lock(guard);
    bars.erase(h);
    if (!registered.erase(h))
      return;
  }
  APPBARDATA data{sizeof(data), h};
  SHAppBarMessage(ABM_REMOVE, &data);
}
struct Dock {
  HMONITOR monitor;
  bool busy = false, lowered = false, shellActive = false;
  bool positionPending = false;
  ULONGLONG lastPosChanged = 0;
  int workRepairAttempts = 0;
  RECT rect{};
  std::vector<HWND> pills;
  std::vector<RECT> spans;
  std::vector<RECT> hitSpans;
  bool dark = false;
  bool clickThrough = false;
  void syncRegion(HWND bar, bool wantClickThrough, const RECT *rects, size_t count) {
    bool same = (clickThrough == wantClickThrough) && (hitSpans.size() == count);
    for (size_t i = 0; same && i < count; ++i)
      same = EqualRect(&hitSpans[i], &rects[i]) != FALSE;
    if (same) return;
    clickThrough = wantClickThrough;
    hitSpans.assign(rects, rects + count);
    if (!clickThrough || hitSpans.empty()) {
      SetWindowRgn(bar, nullptr, TRUE);
      return;
    }
    HRGN combined = nullptr;
    for (const auto &s : hitSpans) {
      HRGN part = CreateRectRgn(s.left - 1, s.top - 1, s.right + 1, s.bottom + 1);
      if (!part) continue;
      if (!combined) {
        combined = part;
      } else {
        CombineRgn(combined, combined, part, RGN_OR);
        DeleteObject(part);
      }
    }
    if (combined && !SetWindowRgn(bar, combined, TRUE))
      DeleteObject(combined);
  }
  void trim(size_t count = 0) {
    while (pills.size() > count) {
      auto h = pills.back();
      pills.pop_back();
      if (localWindow(h)) DestroyWindow(h);
    }
  }
  void sync(HWND bar, bool force = false) {
    RECT r{};
    if (!enabled || !IsWindowVisible(bar) || !GetWindowRect(bar,&r)) {
      trim();
      return;
    }
    trim(spans.size());
    HWND above = bar;
    for (size_t i=0; i<spans.size(); ++i) {
      const auto &s = spans[i];
      bool fresh = i == pills.size();
      if (fresh) {
        auto h = makePill();
        if (!h) return;
        pills.push_back(h);
      }
      HWND h = pills[i];
      if ((fresh || force) && !tb_apply_acrylic(h,dark,2,true)) {
        trim();
        return;
      }
      RECT old{}, target{s.left+r.left,s.top+r.top,s.right+r.left,s.bottom+r.top};
      if (fresh || force || !GetWindowRect(h,&old) || !EqualRect(&old,&target) ||
          GetWindow(h,GW_HWNDPREV)!=above || !IsWindowVisible(h))
        SetWindowPos(h,above,target.left,target.top,s.right-s.left,s.bottom-s.top,
                     SWP_NOACTIVATE | SWP_SHOWWINDOW);
      above=h;
    }
  }
};
extern "C" bool tb_position_due(ULONGLONG last, ULONGLONG now, RECT cached,
                                RECT current, RECT target) noexcept {
  return now - last >= 250 &&
         (!EqualRect(&cached, &target) || !EqualRect(&current, &target));
}
extern "C" bool tb_work_area_needs_repair(RECT work, RECT target,
                                          int attempts) noexcept {
  return work.bottom > target.top && attempts < 5;
}
extern "C" RECT tb_strip(RECT bounds, RECT work, UINT dpi, bool replace, int dip) noexcept {
  RECT r = replace ? bounds : work;
  r.top = r.bottom - MulDiv(dip, dpi, 96);
  return r;
}
bool place(HWND h, Dock &dock, bool notification = false) {
  Monitor m{};
  if (!enabled || dock.busy || !info(dock.monitor, m))
    return false;
  RECT r = tb_strip(m.bounds, m.work, m.dpi, replacing, stripHeight);
  RECT current{};
  if (!GetWindowRect(h, &current))
    return false;
  if (notification) {
    auto now = GetTickCount64();
    if (!tb_position_due(dock.lastPosChanged, now, dock.rect, current, r))
      return true;
    dock.lastPosChanged = now;
  }
  dock.busy = true;
  bool ok = true;
  if (replacing && !EqualRect(&dock.rect, &r)) {
    APPBARDATA data{sizeof(data), h, callback, ABE_BOTTOM, r};
    ok = SHAppBarMessage(ABM_QUERYPOS, &data) != FALSE;
    if (ok) {
      // Keep the requested work-area edge even if auto-hide owns a thin lip.
      data.rc.top = (std::min)(data.rc.bottom, r.top);
      ok = SHAppBarMessage(ABM_SETPOS, &data) != FALSE;
    }
  }
  if (ok) {
    // Cache the reservation independently of a transient HWND move failure.
    dock.rect = r;
    if (!EqualRect(&r, &current))
      ok = SetWindowPos(h, nullptr, r.left, r.top, r.right - r.left,
                        r.bottom - r.top, SWP_NOACTIVATE | SWP_NOZORDER) != FALSE;
  }
  dock.sync(h);
  dock.busy = false;
  return ok;
}
extern "C" bool tb_covered(RECT r, RECT bounds, bool visible) noexcept {
  return visible && r.left <= bounds.left && r.top <= bounds.top &&
         r.right >= bounds.right && r.bottom >= bounds.bottom;
}
extern "C" bool tb_bar_lowered(bool covered, bool shell_active) noexcept {
  return covered && !shell_active;
}
static bool isShellOrDesktop(HWND w) {
  if (w == GetShellWindow() || w == GetDesktopWindow())
    return true;
  wchar_t cls[64]{};
  if (!GetClassNameW(w, cls, ARRAYSIZE(cls)))
    return true;
  return !wcscmp(cls, L"Progman") || !wcscmp(cls, L"WorkerW") ||
         !wcscmp(cls, L"Shell_TrayWnd") ||
         !wcscmp(cls, L"Shell_SecondaryTrayWnd");
}
void fullscreen(HWND h, Dock &dock) {
  bool covered = false;
  if (!dock.shellActive) {
    Monitor m{};
    if (info(dock.monitor, m)) {
      const DWORD self = GetCurrentProcessId();
      for (HWND w = GetTopWindow(nullptr); w; w = GetWindow(w, GW_HWNDNEXT)) {
        if (!IsWindowVisible(w) || IsIconic(w) || isShellOrDesktop(w))
          continue;
        DWORD pid = 0;
        if (!GetWindowThreadProcessId(w, &pid) || pid == self)
          continue;
        auto ex = GetWindowLongPtrW(w, GWL_EXSTYLE);
        if ((ex & WS_EX_TOOLWINDOW) ||
            ((ex & WS_EX_NOACTIVATE) && !(ex & WS_EX_APPWINDOW)))
          continue;
        DWORD cloaked = 0;
        if (SUCCEEDED(DwmGetWindowAttribute(w, DWMWA_CLOAKED, &cloaked,
                                            sizeof(cloaked))) &&
            cloaked)
          continue;
        RECT r{}, inter{};
        if (!GetWindowRect(w, &r) || !IntersectRect(&inter, &r, &m.bounds) ||
            MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST) != dock.monitor)
          continue;
        if (tb_covered(r, m.bounds, true)) {
          covered = true;
          break;
        }
        // Small always-on-top overlays (e.g. PiP) should not raise the bar over
        // a fullscreen window behind them on this monitor.
        if (ex & WS_EX_TOPMOST)
          continue;
        break;
      }
    }
  }
  const bool lowered = tb_bar_lowered(covered, dock.shellActive);
  if (dock.lowered != lowered) {
    dock.lowered = lowered;
    SetWindowPos(h, lowered ? HWND_BOTTOM : HWND_TOPMOST, 0, 0, 0, 0,
                 SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    dock.sync(h, true);
  }
}
LRESULT CALLBACK procedure(HWND h, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR id,
                           DWORD_PTR ptr) {
  auto d = reinterpret_cast<Dock *>(ptr);
  if (msg == WM_ENDSESSION && wp)
    tb_cleanup();
  if (msg == WM_MOUSEACTIVATE)
    return MA_NOACTIVATE;
  if (msg == WM_DESTROY || (msg == WM_SHOWWINDOW && !wp)) {
    d->trim();
    if (msg == WM_DESTROY) remove(h);
  }
  if (msg == WM_NCDESTROY) {
    remove(h);
    RemoveWindowSubclass(h, procedure, id);
    delete d;
  } else if (msg == WM_DISPLAYCHANGE || msg == WM_DPICHANGED) {
    display = true;
    d->workRepairAttempts = 0;
    nextCheck = 0;
  } else if (taskbarCreated && msg == taskbarCreated && replacing) {
    // All bars receive this broadcast. Coalesce re-registration on the timer.
    restartPending = true;
    nextCheck = 0;
  } else if (msg == callback) {
    // A SETPOS notifies every bar. Never queue another message per event.
    if (wp == ABN_POSCHANGED && replacing && !d->busy)
      d->positionPending = true;
    if (wp == ABN_FULLSCREENAPP)
      fullscreen(h, *d);
    return 0;
  } else if (msg == WM_TIMER && wp == id && enabled) {
    if (replacing && GetTickCount64() >= nextCheck) {
      bool restart = restartPending;
      restartPending = false;
      maintain(restart);
    }
    fullscreen(h, *d);
    d->sync(h);
    RECT r{};
    if (!d->busy && d->positionPending && replacing) {
      d->positionPending = false;
      place(h, *d, true);
    } else if (!d->busy && GetWindowRect(h, &r) && !EqualRect(&r, &d->rect))
      place(h, *d);
    return 0;
  }
  return DefSubclassProc(h, msg, wp, lp);
}
std::unordered_set<HWND> allBars() {
  std::lock_guard lock(guard);
  return bars;
}
bool dockBar(HWND h, Dock &dock, bool restart) {
  if (replacing) {
    bool add;
    {
      std::lock_guard lock(guard);
      add = registered.insert(h).second;
    }
    Monitor m{};
    bool repair = false;
    if (restart) {
      dock.workRepairAttempts = 0;
    } else if (!add && info(dock.monitor, m)) {
      RECT target = tb_strip(m.bounds, m.work, m.dpi, replacing, stripHeight);
      if (m.work.bottom <= target.top) {
        dock.workRepairAttempts = 0;
      } else if (tb_work_area_needs_repair(m.work, target,
                                           dock.workRepairAttempts)) {
        repair = true;
        ++dock.workRepairAttempts;
      }
    }
    if (add || restart || repair) {
      if (repair) {
        APPBARDATA rm{sizeof(rm), h};
        SHAppBarMessage(ABM_REMOVE, &rm);
      }
      APPBARDATA data{sizeof(data), h, callback};
      if (!SHAppBarMessage(ABM_NEW, &data) && (add || repair)) {
        std::lock_guard lock(guard);
        registered.erase(h);
        return false;
      }
      dock.rect = {};
    }
  }
  return place(h, dock);
}
bool reposition(bool restart) {
  bool all_ok = true;
  for (auto h : allBars()) {
    DWORD_PTR ptr = 0;
    if (GetWindowSubclass(h, procedure, callback, &ptr)) {
      auto &d = *reinterpret_cast<Dock *>(ptr);
      MONITORINFO current{sizeof(current)};
      if (!GetMonitorInfoW(d.monitor, &current)) {
        display = true; // Rune will retire the disconnected monitor's HWND.
        continue;
      }
      if (!d.busy && !dockBar(h, d, restart))
        all_ok = false;
    }
  }
  return all_ok;
}
void deactivate() {
  if (!replacing.exchange(false))
    return;
  restartPending = false;
  shell_unhook();
  std::unordered_set<HWND> old;
  {
    std::lock_guard lock(guard);
    registered.swap(old);
  }
  for (auto h : old) {
    APPBARDATA data{sizeof(data), h};
    SHAppBarMessage(ABM_REMOVE, &data);
  }
  shell_disarm(true);
  if (enabled)
    reposition(false);
}
void maintain(bool restart) {
  std::lock_guard lock(lifecycle);
  nextCheck = GetTickCount64() + 5000;
  if (!replacing)
    return;
  if (!shell_hide(restart))
    deactivate();
  else if (!reposition(restart))
    OutputDebugStringW(L"WindowSill: retrying bar placement on next check.\n");
}
} // namespace
extern "C" void tb_set_active_monitors(const HMONITOR *monitors,
                                       size_t count) noexcept {
  if (!tb_interactive())
    return;
  std::unordered_set<HMONITOR> next;
  if (monitors) {
    for (size_t i = 0; i < count; ++i)
      next.insert(monitors[i]);
  }
  {
    std::lock_guard lock(guard);
    activeMonitors = next;
  }
  for (auto h : allBars()) {
    DWORD_PTR ptr = 0;
    if (!GetWindowSubclass(h, procedure, callback, &ptr))
      continue;
    auto &d = *reinterpret_cast<Dock *>(ptr);
    const bool active = next.count(d.monitor) != 0;
    if (d.shellActive == active)
      continue;
    d.shellActive = active;
    if (active) {
      d.lowered = false;
      SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0,
                   SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
      d.sync(h, true);
    } else {
      fullscreen(h, d);
    }
  }
}
extern "C" void tb_sync_pills(HMONITOR monitor, const RECT *rects, size_t count, bool dark, bool acrylic, bool click_through) noexcept {
  if (!tb_interactive() || count > 12) return;
  for (auto h : allBars()) {
    DWORD_PTR ptr = 0;
    if (!GetWindowSubclass(h,procedure,callback,&ptr)) continue;
    auto &d = *reinterpret_cast<Dock *>(ptr);
    if (d.monitor != monitor) continue;
    d.syncRegion(h, click_through, rects, count);
    if (acrylic) {
      d.spans.assign(rects,rects+count);
    } else {
      d.spans.clear();
    }
    bool changed = d.dark != dark;
    d.dark = dark;
    d.sync(h,changed);
  }
}
extern "C" void tb_set_strip_height(int dip) noexcept {
  std::lock_guard lock(lifecycle);
  if (!enabled || dip <= 0 || dip == stripHeight)
    return;
  stripHeight = dip;
  for (auto h : allBars()) {
    DWORD_PTR ptr = 0;
    if (GetWindowSubclass(h, procedure, callback, &ptr))
      reinterpret_cast<Dock *>(ptr)->workRepairAttempts = 0;
  }
  if (!reposition(false))
    OutputDebugStringW(L"WindowSill: a bar resize is pending.\n");
}
extern "C" bool tb_replace(bool on) noexcept {
  std::lock_guard lock(lifecycle);
  if (!on) {
    deactivate();
    return true;
  }
  if (replacing)
    return true;
  if (!enabled || allBars().empty() || !shell_arm())
    return false;
  if (!shell_hook()) {
    shell_disarm(false);
    return false;
  }
  replacing = true;
  maintain(false);
  return replacing.load();
}
extern "C" bool tb_replacing() noexcept { return replacing.load(); }
extern "C" void tb_cleanup() noexcept {
  std::lock_guard lock(lifecycle);
  tb_dwm_preview_clear();
  tb_restore_native_notifications();
  enabled = false;
  {
    std::lock_guard barLock(guard);
    activeMonitors.clear();
  }
  for (auto h : allBars()) {
    DWORD_PTR ptr = 0;
    if (GetWindowSubclass(h,procedure,callback,&ptr))
      reinterpret_cast<Dock *>(ptr)->trim();
  }
  deactivate();
}
extern "C" bool tb_interactive() noexcept { return enabled.load(); }
extern "C" void tb_enable() noexcept {
  SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
  taskbarCreated = RegisterWindowMessageW(L"TaskbarCreated");
  if (std::atexit(tb_cleanup) == 0)
    enabled = true;
}
extern "C" int tb_monitors(Monitor *dest, int cap) noexcept {
  if (!enabled)
    return 0;
  struct Buffer {
    Monitor *data;
    int len, cap;
  } b{dest, 0, cap};
  EnumDisplayMonitors(
      nullptr, nullptr,
      [](HMONITOR id, HDC, LPRECT, LPARAM p) -> BOOL {
        auto &b = *reinterpret_cast<Buffer *>(p);
        if (b.len < b.cap && info(id, b.data[b.len]))
          ++b.len;
        return TRUE;
      },
      reinterpret_cast<LPARAM>(&b));
  return b.len;
}
extern "C" bool tb_changed() noexcept { return display.exchange(false); }
extern "C" void tb_dock(HWND h, HMONITOR monitor) noexcept {
  if (!enabled)
    return;
  const LONG_PTR ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
  if ((ex & WS_EX_NOACTIVATE) == 0) {
    SetWindowLongPtrW(h, GWL_EXSTYLE, ex | WS_EX_NOACTIVATE);
    SetWindowPos(h, nullptr, 0, 0, 0, 0,
                 SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE |
                     SWP_FRAMECHANGED);
  }
  const BOOL exclude_peek = TRUE;
  DwmSetWindowAttribute(h, DWMWA_EXCLUDED_FROM_PEEK, &exclude_peek, sizeof(exclude_peek));
  auto d = new Dock{monitor};
  if (!SetWindowSubclass(h, procedure, callback,
                         reinterpret_cast<DWORD_PTR>(d))) {
    delete d;
    return;
  }
  std::lock_guard lock(lifecycle);
  {
    std::lock_guard barLock(guard);
    if (!enabled)
      return;
    d->shellActive = activeMonitors.count(monitor) != 0;
    bars.insert(h);
  }
  if (replacing && !shell_hide(false))
    deactivate();
  if (!dockBar(h, *d, false))
    OutputDebugStringW(L"WindowSill: initial bar placement is pending.\n");
  SetTimer(h, callback, 750, nullptr);
  fullscreen(h, *d);
}
extern "C" void tb_focus_bar(HMONITOR monitor) noexcept {
  HWND bar = nullptr;
  {
    std::lock_guard lock(guard);
    for (HWND h : bars) {
      DWORD_PTR ptr = 0;
      if (GetWindowSubclass(h, procedure, callback, &ptr) &&
          reinterpret_cast<Dock *>(ptr)->monitor == monitor) {
        bar = h;
        break;
      }
    }
  }
  if (bar) SetForegroundWindow(bar);
}
extern "C" bool tb_rect(HMONITOR id, Monitor *m, RECT *r) noexcept {
  if (!enabled || !info(id, *m))
    return false;
  std::lock_guard lock(guard);
  for (HWND h : bars) {
    DWORD_PTR ptr = 0;
    if (GetWindowSubclass(h, procedure, callback, &ptr) &&
        reinterpret_cast<Dock *>(ptr)->monitor == id)
      return GetWindowRect(h, r) != FALSE;
  }
  return false;
}
extern "C" bool tb_cursor(POINT *p) noexcept {
  return enabled && GetCursorPos(p);
}
extern "C" void tb_clock(WORD *out) noexcept {
  SYSTEMTIME t;
  GetLocalTime(&t);
  out[0] = t.wHour;
  out[1] = t.wMinute;
  out[2] = t.wDay;
  out[3] = t.wMonth;
  out[4] = t.wYear;
}
namespace {
thread_local std::vector<HWINEVENTHOOK> hooks;
thread_local std::unordered_set<HWND> attention;
void CALLBACK event(HWINEVENTHOOK, DWORD ev, HWND h, LONG obj, LONG child,
                    DWORD, DWORD) {
  if (!h || obj != OBJID_WINDOW || child != CHILDID_SELF)
    return;
  if (ev == EVENT_SYSTEM_ALERT)
    attention.insert(h);
  if (ev == EVENT_SYSTEM_FOREGROUND || ev == EVENT_OBJECT_DESTROY)
    attention.erase(h);
  dirty = true;
}
bool eligible(HWND h, DWORD &pid) {
  if (!IsWindowVisible(h) || !GetWindowThreadProcessId(h, &pid) ||
      pid == GetCurrentProcessId() || h == GetShellWindow())
    return false;
  auto ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
  if ((ex & WS_EX_TOOLWINDOW) ||
      (!(ex & WS_EX_APPWINDOW) &&
       (GetWindow(h, GW_OWNER) || (ex & WS_EX_NOACTIVATE))))
    return false;
  DWORD cloaked = 0;
  DwmGetWindowAttribute(h, DWMWA_CLOAKED, &cloaked, sizeof(cloaked));
  return !cloaked;
}
bool is_window_active(HWND h) {
  HWND fg = GetForegroundWindow();
  if (!fg || !h)
    return false;
  if (fg == h)
    return true;
  return GetAncestor(fg, GA_ROOT) == h || GetAncestor(fg, GA_ROOTOWNER) == h ||
         GetWindow(fg, GW_OWNER) == h;
}
using Receiver = void (*)(void *, HWND, DWORD, HMONITOR, UINT, const RECT *,
                          const wchar_t *, const wchar_t *, const wchar_t *);
struct Sink {
  Receiver receive;
  void *context;
};
BOOL CALLBACK visit(HWND h, LPARAM p) {
  DWORD pid = 0;
  if (!eligible(h, pid))
    return TRUE;
  wchar_t title[1024]{}, path[32768]{}, aumid[512]{};
  GetWindowTextW(h, title, 1024);
  if (!*title && !(GetWindowLongPtrW(h, GWL_EXSTYLE) & WS_EX_APPWINDOW))
    return TRUE;
  if (HANDLE proc =
          OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid)) {
    DWORD n = 32768;
    if (!QueryFullProcessImageNameW(proc, 0, path, &n))
      path[0] = 0;
    UINT32 size = 512;
    if (GetApplicationUserModelId(proc, &size, aumid) != ERROR_SUCCESS)
      aumid[0] = 0;
    CloseHandle(proc);
  }
  Microsoft::WRL::ComPtr<IPropertyStore> store;
  if (SUCCEEDED(SHGetPropertyStoreForWindow(h, IID_PPV_ARGS(&store)))) {
    PROPVARIANT v{};
    if (SUCCEEDED(store->GetValue(PKEY_AppUserModel_ID, &v)) &&
        v.vt == VT_LPWSTR && v.pwszVal)
      wcsncpy_s(aumid, v.pwszVal, _TRUNCATE);
    PropVariantClear(&v);
  }
  if (!aumid[0] && path[0]) {
    auto slash = wcsrchr(path, L'\\');
    wchar_t cls[64]{};
    if (slash && !_wcsicmp(slash + 1, L"explorer.exe") &&
        GetClassNameW(h, cls, ARRAYSIZE(cls)) &&
        !wcscmp(cls, L"CabinetWClass"))
      wcsncpy_s(aumid, L"Microsoft.Windows.Explorer", _TRUNCATE);
  }
  const bool iconic = IsIconic(h) != FALSE;
  RECT frame{};
  if (!iconic) {
    if (FAILED(DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &frame,
                                     sizeof(frame))))
      GetWindowRect(h, &frame);
  }
  auto &sink = *reinterpret_cast<Sink *>(p);
  sink.receive(sink.context, h, pid,
               MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST),
               (is_window_active(h) ? 1 : 0) | (iconic ? 2 : 0) |
                   (attention.count(h) ? 4 : 0) | (IsZoomed(h) ? 8 : 0),
               &frame, title, path, aumid);
  return TRUE;
}
struct Canvas {
  HDC dc = CreateCompatibleDC(nullptr);
  HBITMAP bmp{};
  HGDIOBJ old{};
  BYTE *pixels{};
  Canvas(int w, int h) {
    BITMAPINFO b{};
    auto &i = b.bmiHeader;
    i.biSize = sizeof(i);
    i.biWidth = w;
    i.biHeight = -h;
    i.biPlanes = 1;
    i.biBitCount = 32;
    bmp = CreateDIBSection(dc, &b, DIB_RGB_COLORS,
                           reinterpret_cast<void **>(&pixels), nullptr, 0);
    if (bmp && dc)
      old = SelectObject(dc, bmp);
  }
  ~Canvas() {
    if (old)
      SelectObject(dc, old);
    if (bmp)
      DeleteObject(bmp);
    if (dc)
      DeleteDC(dc);
  }
};
} // namespace
// The frontmost window that Windows itself would activate next.
HWND top_task_window() noexcept {
  DWORD pid = 0;
  for (HWND h = GetTopWindow(nullptr); h; h = GetWindow(h, GW_HWNDNEXT))
    if (eligible(h, pid) && !IsIconic(h))
      return h;
  return nullptr;
}
extern "C" void tb_hooks(bool start) noexcept {
  if (start && enabled) {
    for (DWORD e :
         {EVENT_OBJECT_CREATE, EVENT_OBJECT_DESTROY, EVENT_OBJECT_SHOW,
          EVENT_OBJECT_HIDE, EVENT_SYSTEM_FOREGROUND, EVENT_OBJECT_NAMECHANGE,
          EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND,
          EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_ALERT})
      if (auto hook =
              SetWinEventHook(e, e, nullptr, event, 0, 0,
                              WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS))
        hooks.push_back(hook);
  } else {
    for (auto hook : hooks)
      UnhookWinEvent(hook);
    hooks.clear();
  }
}
extern "C" bool tb_wait() noexcept {
  MsgWaitForMultipleObjectsEx(0, nullptr, 100, QS_ALLINPUT,
                              MWMO_INPUTAVAILABLE);
  MSG m;
  while (PeekMessageW(&m, nullptr, 0, 0, PM_REMOVE)) {
    TranslateMessage(&m);
    DispatchMessageW(&m);
  }
  return dirty.exchange(false);
}
extern "C" void tb_windows(Receiver receive, void *context) noexcept {
  if (enabled) {
    Sink sink{receive, context};
    EnumWindows(visit, reinterpret_cast<LPARAM>(&sink));
  }
}
extern "C" void tb_action(HWND h, DWORD expected, int action) noexcept {
  DWORD pid = 0;
  if (!enabled || !eligible(h, pid) || pid != expected)
    return;
  if (action == 2)
    PostMessageW(h, WM_CLOSE, 0, 0);
  else if (action == 1)
    ShowWindowAsync(h, SW_MINIMIZE);
  else {
    if (IsIconic(h))
      ShowWindowAsync(h, SW_RESTORE);
    SetForegroundWindow(h);
  }
}
extern "C" void tb_action_group(const HWND *hwnds, const DWORD *pids,
                                size_t count, int action) noexcept {
  if (!enabled || !hwnds || !pids || !count)
    return;
  if (action == 2) {
    for (size_t i = 0; i < count; ++i) {
      DWORD pid = 0;
      if (eligible(hwnds[i], pid) && pid == pids[i])
        PostMessageW(hwnds[i], WM_CLOSE, 0, 0);
    }
    return;
  }
  if (action == 1) {
    for (size_t i = 0; i < count; ++i) {
      DWORD pid = 0;
      if (eligible(hwnds[i], pid) && pid == pids[i])
        ShowWindowAsync(hwnds[i], SW_MINIMIZE);
    }
    return;
  }
  // Restore and bring every member of the snap group to the front together,
  // finishing with the primary (first) window in the foreground.
  std::vector<HWND> valid;
  valid.reserve(count);
  for (size_t i = 0; i < count; ++i) {
    DWORD pid = 0;
    if (eligible(hwnds[i], pid) && pid == pids[i])
      valid.push_back(hwnds[i]);
  }
  if (valid.empty())
    return;
  for (auto it = valid.rbegin(); it != valid.rend(); ++it) {
    if (IsIconic(*it))
      ShowWindowAsync(*it, SW_RESTORE);
    SetWindowPos(*it, HWND_TOP, 0, 0, 0, 0,
                 SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
  }
  SetForegroundWindow(valid.front());
}
extern "C" bool tb_icon(HWND h, DWORD expected, const wchar_t *path,
                        BYTE *out) noexcept {
  DWORD pid = 0;
  if (!enabled || (h && (!eligible(h, pid) || pid != expected)))
    return false;
  DWORD_PTR raw = 0;
  if (h)
    for (int kind : {ICON_BIG, ICON_SMALL2, ICON_SMALL}) {
      if (SendMessageTimeoutW(h, WM_GETICON, kind, 144,
                              SMTO_ABORTIFHUNG | SMTO_BLOCK, 35, &raw) &&
          raw)
        break;
    }
  HICON icon = reinterpret_cast<HICON>(
      raw ? raw : (h ? GetClassLongPtrW(h, GCLP_HICON) : 0));
  SHFILEINFOW file{};
  if (!icon && *path &&
      SHGetFileInfoW(path, 0, &file, sizeof(file),
                     SHGFI_ICON | SHGFI_LARGEICON))
    icon = file.hIcon;
  Canvas c(48, 48);
  bool ok = false;
  if (c.old && icon) {
    memset(c.pixels, 0, 48 * 48 * 4);
    ok = DrawIconEx(c.dc, 0, 0, icon, 48, 48, 0, nullptr, DI_NORMAL) != FALSE;
    GdiFlush();
    for (int i = 0; i < 48 * 48 * 4; i += 4) {
      auto a = c.pixels[i + 3];
      out[i + 3] = a;
      for (int j = 0; j < 3; j++)
        out[i + j] = a ? BYTE(std::min(255, c.pixels[i + 2 - j] * 255 / a)) : 0;
    }
  }
  if (file.hIcon)
    DestroyIcon(file.hIcon);
  return ok;
}
bool tb_preview_eligible(HWND h, DWORD expected) noexcept {
  DWORD pid = 0;
  return IsWindow(h) && eligible(h, pid) && pid == expected;
}

extern "C" bool tb_animate() noexcept {
  BOOL on = FALSE;
  return enabled &&
         SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, &on, 0) && on;
}
// Retain a handle while revalidating the selected top-level window to avoid PID
// reuse.
extern "C" void tb_end_task(DWORD pid, HWND window) noexcept {
  DWORD current = 0, shell = 0;
  GetWindowThreadProcessId(GetShellWindow(), &shell);
  if (!enabled || !pid || pid == shell || !eligible(window, current) ||
      current != pid)
    return;
  if (HANDLE process = OpenProcess(PROCESS_TERMINATE, FALSE, pid)) {
    if (eligible(window, current) && current == pid && enabled)
      TerminateProcess(process, 1);
    CloseHandle(process);
  }
}

// Only the primary Rune window has this title. Shared flyouts and bars have
// distinct titles. Search only our UI thread, including a hidden first open.
extern "C" HWND tb_start_window(const RECT *bounds) noexcept {
  if (!enabled) return nullptr;
  struct Request { const RECT *bounds; HWND found; } request{bounds};
  EnumThreadWindows(GetCurrentThreadId(), [](HWND h, LPARAM arg) -> BOOL {
    wchar_t title[64]{};
    DWORD pid = 0;
    if (!GetWindowThreadProcessId(h, &pid) || pid != GetCurrentProcessId() ||
        !GetWindowTextW(h, title, ARRAYSIZE(title)) || wcscmp(title, L"WindowSill"))
      return TRUE;
    auto &req = *reinterpret_cast<Request *>(arg);
    req.found = h;
    if (auto r = req.bounds)
      SetWindowPos(h, HWND_TOPMOST, r->left, r->top, r->right - r->left,
                   r->bottom - r->top, SWP_NOACTIVATE);
    else
      ShowWindow(h, SW_HIDE);
    return FALSE;
  }, reinterpret_cast<LPARAM>(&request));
  return request.found;
}

extern "C" void tb_fit_popup(HWND h, const RECT *r) noexcept {
  DWORD pid = 0;
  if (enabled && GetWindowThreadProcessId(h, &pid) &&
      pid == GetCurrentProcessId())
    SetWindowPos(h, nullptr, r->left, r->top, r->right - r->left,
                 r->bottom - r->top, SWP_NOACTIVATE | SWP_NOZORDER);
}

namespace {
LRESULT CALLBACK noActivateProc(HWND h, UINT msg, WPARAM wp, LPARAM lp,
                                UINT_PTR id, DWORD_PTR clickThrough) {
  if (msg == WM_MOUSEACTIVATE) return MA_NOACTIVATE;
  if (clickThrough && msg == WM_NCHITTEST) return HTTRANSPARENT;
  if (msg == WM_NCDESTROY) RemoveWindowSubclass(h, noActivateProc, id);
  return DefSubclassProc(h, msg, wp, lp);
}
} // namespace

extern "C" void tb_no_activate(HWND h) noexcept {
  DWORD pid = 0;
  if (!enabled || !GetWindowThreadProcessId(h, &pid) ||
      pid != GetCurrentProcessId())
    return;
  const LONG_PTR ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
  if ((ex & WS_EX_NOACTIVATE) == 0) {
    SetWindowLongPtrW(h, GWL_EXSTYLE, ex | WS_EX_NOACTIVATE);
  }
  // Always raise inactive popups (window previews) above other topmost
  // surfaces like Start or Taskbar Overflow without stealing focus.
  SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0,
               SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED);
  SetWindowSubclass(h, noActivateProc, 0x464D01, 0);
}

extern "C" void tb_click_through(HWND h) noexcept {
  DWORD pid = 0;
  if (!enabled || !GetWindowThreadProcessId(h, &pid) ||
      pid != GetCurrentProcessId())
    return;
  const LONG_PTR ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
  const LONG_PTR want = ex | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT;
  if (want != ex) {
    SetWindowLongPtrW(h, GWL_EXSTYLE, want);
  }
  SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0,
               SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED);
  SetWindowSubclass(h, noActivateProc, 0x464D01, 1);
}

extern "C" void tb_attach_companion(HWND owner, HWND companion) noexcept {
  if (!enabled || !localWindow(owner) || !localWindow(companion) ||
      owner == companion)
    return;
  if (reinterpret_cast<HWND>(GetWindowLongPtrW(companion, GWLP_HWNDPARENT)) !=
      owner) {
    SetWindowLongPtrW(companion, GWLP_HWNDPARENT,
                      reinterpret_cast<LONG_PTR>(owner));
    SetWindowPos(companion, HWND_TOPMOST, 0, 0, 0, 0,
                 SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
  }
}

extern "C" bool tb_is_foreground(HWND h) noexcept {
  return is_window_active(h);
}

extern "C" bool tb_is_iconic(HWND h) noexcept {
  return h && IsIconic(h) != FALSE;
}

extern "C" HWND tb_foreground_window() noexcept {
  HWND fg = GetForegroundWindow();
  if (!fg)
    return nullptr;
  DWORD pid = 0;
  if (eligible(fg, pid))
    return fg;
  HWND root = GetAncestor(fg, GA_ROOTOWNER);
  if (root && root != fg && eligible(root, pid))
    return root;
  HWND owner = GetWindow(fg, GW_OWNER);
  if (owner && owner != fg && eligible(owner, pid))
    return owner;
  return nullptr;
}

extern "C" bool tb_start_is_foreground() noexcept {
  HWND fg = GetForegroundWindow();
  if (!localWindow(fg)) return false;
  wchar_t title[64]{};
  return GetWindowTextW(fg, title, ARRAYSIZE(title)) &&
         wcscmp(title, L"WindowSill") == 0;
}
