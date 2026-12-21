#define WIN32_LEAN_AND_MEAN
#include <windows.h>

#include <algorithm>
#include <commctrl.h>
#include <cstdint>
#include <dwmapi.h>
#include <vector>

extern "C" bool tb_interactive() noexcept;
bool tb_preview_eligible(HWND, DWORD) noexcept;

// All coordinates are physical pixels relative to the popup, except its screen
// bounds.
extern "C" bool tb_dwm_fit_rect(int sw, int sh, RECT slot, RECT *out) noexcept {
  const int64_t w = int64_t(slot.right) - slot.left;
  const int64_t h = int64_t(slot.bottom) - slot.top;
  if (!out || sw <= 0 || sh <= 0 || w <= 0 || h <= 0)
    return false;
  auto a = std::clamp((h * sw + sh / 2) / sh, int64_t(1), w);
  auto b = std::clamp((w * sh + sw / 2) / sw, int64_t(1), h);
  auto x = slot.left + (w - a) / 2, y = slot.top + (h - b) / 2;
  *out = {LONG(x), LONG(y), LONG(x + a), LONG(y + b)};
  return true;
}

namespace {
// Matches Rust's repr(C) Slot. Only the shell UI thread owns these
// relationships.
struct Slot {
  HWND src;
  DWORD pid;
  uint32_t id;
  RECT rect, clip;
  int radius;
};
struct PeekTarget {
  HWND src;
  DWORD pid;
  RECT rect;
};
struct Active {
  Slot slot;
  HTHUMBNAIL thumb;
  RECT dest;
  bool keep;
};
std::vector<Active> active;
HWND host{}, owner{};
RECT bounds{};
constexpr wchar_t className[] = L"WindowSillDwmPreviewHost";

using LivePreviewFn = HRESULT(WINAPI *)(BOOL, HWND, HWND, UINT, void *);
LivePreviewFn livePreview() noexcept {
  static const LivePreviewFn fn = []() -> LivePreviewFn {
    HMODULE mod =
        LoadLibraryExW(L"dwmapi.dll", nullptr, LOAD_LIBRARY_SEARCH_SYSTEM32);
    if (!mod)
      return nullptr;
    return reinterpret_cast<LivePreviewFn>(
        GetProcAddress(mod, MAKEINTRESOURCEA(113)));
  }();
  return fn;
}

bool peekActive = false;
HWND peekSingle{};
HWND peekGroupHost{};
std::vector<HTHUMBNAIL> peekGroupThumbs;
std::vector<std::pair<HWND, DWORD>> peekGroupIds;
RECT peekGroupBounds{};
constexpr wchar_t peekClassName[] = L"WindowSillDwmPeekHost";

void releasePeekGroup() {
  for (HTHUMBNAIL t : peekGroupThumbs)
    DwmUnregisterThumbnail(t);
  peekGroupThumbs.clear();
  peekGroupIds.clear();
  peekGroupBounds = {};
  if (peekGroupHost) {
    HWND h = peekGroupHost;
    peekGroupHost = nullptr;
    DestroyWindow(h);
  }
}

void releaseAll() {
  for (auto &a : active)
    DwmUnregisterThumbnail(a.thumb);
  active.clear();
}
// Winit tracks leave on the popup. Crossing onto the thumbnail ends that
// tracking even though the pointer is still on the same logical card.
LRESULT CALLBACK popupProc(HWND h, UINT msg, WPARAM w, LPARAM l, UINT_PTR id,
                           DWORD_PTR) {
  if (msg == WM_MOUSELEAVE && h == owner && host) {
    POINT pt{};
    if (GetCursorPos(&pt)) {
      HWND hit = WindowFromPoint(pt);
      if (hit == host || hit == h) {
        TRACKMOUSEEVENT track{sizeof(track), TME_LEAVE, hit, 0};
        if (TrackMouseEvent(&track))
          return 0;
      }
    }
  }
  if (msg == WM_NCDESTROY)
    RemoveWindowSubclass(h, popupProc, id);
  return DefSubclassProc(h, msg, w, l);
}
LRESULT CALLBACK previewProc(HWND h, UINT msg, WPARAM w, LPARAM l) {
  // The clipped thumbnail is a separate top-level window. Route its input
  // to the owning Rune popup on this same UI thread. The full-screen group
  // peek must remain completely click-through.
  if (h == host && owner) {
    switch (msg) {
    case WM_NCHITTEST:
      return HTCLIENT;
    case WM_MOUSELEAVE:
      return SendMessageW(owner, msg, w, l);
    case WM_MOUSEMOVE:
    case WM_LBUTTONDOWN:
    case WM_LBUTTONDBLCLK:
    case WM_LBUTTONUP:
    case WM_MBUTTONDOWN:
    case WM_MBUTTONUP:
    case WM_RBUTTONDOWN:
    case WM_RBUTTONUP: {
      POINT pt{SHORT(LOWORD(l)), SHORT(HIWORD(l))};
      MapWindowPoints(h, owner, &pt, 1);
      return SendMessageW(owner, msg, w, MAKELPARAM(pt.x, pt.y));
    }
    case WM_MOUSEWHEEL:
    case WM_MOUSEHWHEEL:
      // Wheel coordinates are already screen-relative.
      return SendMessageW(owner, msg, w, l);
    case WM_SETCURSOR:
      return SendMessageW(owner, msg, reinterpret_cast<WPARAM>(owner), l);
    }
  }
  switch (msg) {
  case WM_NCHITTEST:
    return HTTRANSPARENT;
  case WM_MOUSEACTIVATE:
    return MA_NOACTIVATE;
  case WM_ERASEBKGND:
    return 1;
  case WM_DESTROY:
    if (h == host) {
      RemoveWindowSubclass(owner, popupProc, 1);
      releaseAll();
      host = owner = nullptr;
      bounds = {};
    } else if (h == peekGroupHost) {
      for (HTHUMBNAIL t : peekGroupThumbs)
        DwmUnregisterThumbnail(t);
      peekGroupThumbs.clear();
      peekGroupIds.clear();
      peekGroupHost = nullptr;
      peekGroupBounds = {};
    }
    break;
  }
  return DefWindowProcW(h, msg, w, l);
}
ATOM registerHost() {
  WNDCLASSW wc{};
  wc.lpfnWndProc = previewProc;
  wc.hInstance = GetModuleHandleW(nullptr);
  wc.lpszClassName = className;
  return RegisterClassW(&wc);
}
ATOM registerPeekHost() {
  WNDCLASSW wc{};
  wc.lpfnWndProc = previewProc;
  wc.hInstance = GetModuleHandleW(nullptr);
  wc.lpszClassName = peekClassName;
  return RegisterClassW(&wc);
}
bool createHost(HWND popup, RECT r) {
  static const ATOM atom = registerHost();
  if (!atom)
    return false;
  host = CreateWindowExW(
      WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
      MAKEINTATOM(atom), L"", WS_POPUP, r.left, r.top, r.right - r.left,
      r.bottom - r.top, popup, nullptr, GetModuleHandleW(nullptr), nullptr);
  if (host) {
    owner = popup;
    SetWindowSubclass(owner, popupProc, 1, 0);
    const BOOL exclude = TRUE;
    DwmSetWindowAttribute(host, DWMWA_EXCLUDED_FROM_PEEK, &exclude,
                          sizeof(exclude));
  }
  return host != nullptr;
}

// Use the full source throughout. A source crop persists across property
// updates and would be stale if a reused relationship became iconic.
bool update(const Slot &slot, bool &changed) {
  if (!tb_preview_eligible(slot.src, slot.pid))
    return false;
  auto it = std::find_if(active.begin(), active.end(), [&](const Active &a) {
    return a.slot.id == slot.id && a.slot.src == slot.src &&
           a.slot.pid == slot.pid;
  });
  if (it == active.end()) {
    HTHUMBNAIL thumb{};
    if (FAILED(DwmRegisterThumbnail(host, slot.src, &thumb)) || !thumb)
      return false;
    active.push_back({slot, thumb});
    it = active.end() - 1;
    changed = true;
  }
  SIZE size{};
  RECT dest{}, visible{};
  if (FAILED(DwmQueryThumbnailSourceSize(it->thumb, &size)) ||
      !tb_dwm_fit_rect(size.cx, size.cy, slot.rect, &dest) ||
      !IntersectRect(&visible, &dest, &slot.clip))
    return false;
  if (!EqualRect(&dest, &it->dest)) {
    DWM_THUMBNAIL_PROPERTIES props{};
    props.dwFlags = DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE |
                    DWM_TNP_OPACITY | DWM_TNP_SOURCECLIENTAREAONLY;
    props.rcDestination = dest;
    props.fVisible = TRUE;
    props.opacity = 255;
    props.fSourceClientAreaOnly = FALSE;
    if (FAILED(DwmUpdateThumbnailProperties(it->thumb, &props)))
      return false;
    changed = true;
  }
  changed |= !EqualRect(&it->slot.rect, &slot.rect) ||
             !EqualRect(&it->slot.clip, &slot.clip) ||
             it->slot.radius != slot.radius;
  *it = {slot, it->thumb, dest, true};
  return true;
}

bool applyRegion() {
  HRGN combined = CreateRectRgn(0, 0, 0, 0);
  if (!combined)
    return false;
  for (const auto &a : active) {
    auto &r = a.slot.rect;
    int d = 2 * a.slot.radius;
    RECT visible{};
    IntersectRect(&visible, &a.dest, &a.slot.clip);
    HRGN round =
        CreateRoundRectRgn(r.left, r.top, r.right + 1, r.bottom + 1, d, d);
    HRGN fitted = CreateRectRgnIndirect(&visible);
    bool ok = round && fitted &&
              CombineRgn(round, round, fitted, RGN_AND) > NULLREGION &&
              CombineRgn(combined, combined, round, RGN_OR) > NULLREGION;
    if (round)
      DeleteObject(round);
    if (fitted)
      DeleteObject(fitted);
    if (!ok) {
      DeleteObject(combined);
      return false;
    }
  }
  if (SetWindowRgn(host, combined, TRUE))
    return true; // Windows owns the region now.
  DeleteObject(combined);
  return false;
}
} // namespace

extern "C" void tb_dwm_peek_clear() noexcept {
  if (!tb_interactive())
    return;
  releasePeekGroup();
  if (peekActive) {
    if (auto fn = livePreview())
      fn(FALSE, nullptr, nullptr, 1, nullptr);
    peekActive = false;
    peekSingle = nullptr;
  }
}

extern "C" bool tb_dwm_peek_window(HWND popup, HWND src, DWORD pid) noexcept {
  if (!tb_interactive())
    return false;
  DWORD popupPid = 0;
  if (!popup ||
      GetWindowThreadProcessId(popup, &popupPid) != GetCurrentThreadId() ||
      popupPid != GetCurrentProcessId() || !tb_preview_eligible(src, pid)) {
    tb_dwm_peek_clear();
    return false;
  }
  auto fn = livePreview();
  if (!fn)
    return false;
  releasePeekGroup();
  if (peekActive && peekSingle == src)
    return true;
  if (FAILED(fn(TRUE, src, popup, 1, nullptr))) {
    tb_dwm_peek_clear();
    return false;
  }
  peekActive = true;
  peekSingle = src;
  return true;
}

extern "C" bool tb_dwm_peek_group(HWND popup, RECT monitorBounds,
                                  const PeekTarget *targets,
                                  size_t count) noexcept {
  if (!tb_interactive())
    return false;
  DWORD popupPid = 0;
  if (!popup ||
      GetWindowThreadProcessId(popup, &popupPid) != GetCurrentThreadId() ||
      popupPid != GetCurrentProcessId() || IsRectEmpty(&monitorBounds) ||
      !targets || !count) {
    tb_dwm_peek_clear();
    return false;
  }
  std::vector<std::pair<HWND, DWORD>> wanted;
  wanted.reserve(count);
  for (size_t i = 0; i < count; ++i) {
    if (tb_preview_eligible(targets[i].src, targets[i].pid) &&
        !IsRectEmpty(&targets[i].rect))
      wanted.emplace_back(targets[i].src, targets[i].pid);
  }
  if (wanted.empty()) {
    tb_dwm_peek_clear();
    return false;
  }
  if (peekActive && peekGroupHost && peekGroupIds == wanted &&
      EqualRect(&peekGroupBounds, &monitorBounds))
    return true;

  releasePeekGroup();
  peekSingle = nullptr;

  static const ATOM atom = registerPeekHost();
  if (!atom)
    return false;
  const int mw = monitorBounds.right - monitorBounds.left;
  const int mh = monitorBounds.bottom - monitorBounds.top;
  peekGroupHost = CreateWindowExW(
      WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
      MAKEINTATOM(atom), L"", WS_POPUP, monitorBounds.left, monitorBounds.top,
      mw, mh, nullptr, nullptr, GetModuleHandleW(nullptr), nullptr);
  if (!peekGroupHost)
    return false;
  const BOOL exclude = TRUE;
  DwmSetWindowAttribute(peekGroupHost, DWMWA_EXCLUDED_FROM_PEEK, &exclude,
                        sizeof(exclude));

  HRGN combined = CreateRectRgn(0, 0, 0, 0);
  if (!combined) {
    releasePeekGroup();
    return false;
  }
  int registered = 0;
  for (size_t i = 0; i < count; ++i) {
    const auto &t = targets[i];
    if (!tb_preview_eligible(t.src, t.pid) || IsRectEmpty(&t.rect))
      continue;
    HTHUMBNAIL thumb{};
    if (FAILED(DwmRegisterThumbnail(peekGroupHost, t.src, &thumb)) || !thumb)
      continue;
    SIZE size{};
    if (FAILED(DwmQueryThumbnailSourceSize(thumb, &size)) || size.cx <= 0 ||
        size.cy <= 0) {
      DwmUnregisterThumbnail(thumb);
      continue;
    }
    RECT localFrame{t.rect.left - monitorBounds.left,
                    t.rect.top - monitorBounds.top,
                    t.rect.right - monitorBounds.left,
                    t.rect.bottom - monitorBounds.top};
    RECT dest = localFrame;
    RECT winRect{};
    if (!IsIconic(t.src) && GetWindowRect(t.src, &winRect) &&
        !IsRectEmpty(&winRect)) {
      dest = {winRect.left - monitorBounds.left,
              winRect.top - monitorBounds.top,
              winRect.right - monitorBounds.left,
              winRect.bottom - monitorBounds.top};
    } else {
      tb_dwm_fit_rect(size.cx, size.cy, localFrame, &dest);
    }
    DWM_THUMBNAIL_PROPERTIES props{};
    props.dwFlags = DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE |
                    DWM_TNP_OPACITY | DWM_TNP_SOURCECLIENTAREAONLY;
    props.rcDestination = dest;
    props.fVisible = TRUE;
    props.opacity = 255;
    props.fSourceClientAreaOnly = FALSE;
    if (FAILED(DwmUpdateThumbnailProperties(thumb, &props))) {
      DwmUnregisterThumbnail(thumb);
      continue;
    }
    HRGN rgn = CreateRectRgnIndirect(&localFrame);
    if (rgn) {
      CombineRgn(combined, combined, rgn, RGN_OR);
      DeleteObject(rgn);
    }
    peekGroupThumbs.push_back(thumb);
    ++registered;
  }
  if (!registered || !SetWindowRgn(peekGroupHost, combined, TRUE)) {
    DeleteObject(combined);
    tb_dwm_peek_clear();
    return false;
  }
  // Place directly behind the preview popup so popup, thumbnail host, and
  // taskbar remain above the live group preview while desktop windows sit
  // behind it.
  SetWindowPos(peekGroupHost, popup, monitorBounds.left, monitorBounds.top, mw,
               mh, SWP_NOACTIVATE | SWP_SHOWWINDOW);
  if (auto fn = livePreview()) {
    if (SUCCEEDED(fn(TRUE, nullptr, popup, 3, nullptr)))
      peekActive = true;
  }
  peekGroupIds = std::move(wanted);
  peekGroupBounds = monitorBounds;
  return true;
}

extern "C" void tb_dwm_preview_clear() noexcept {
  if (!tb_interactive())
    return;
  tb_dwm_peek_clear();
  if (!host)
    return;
  releaseAll();
  DestroyWindow(
      host); // WM_DESTROY also handles implicit destruction by the owner.
}

extern "C" bool tb_dwm_preview_sync(HWND popup, RECT r, const Slot *slots,
                                    size_t count, BYTE *live) noexcept {
  if (!tb_interactive())
    return false;
  if (owner != popup)
    tb_dwm_preview_clear();
  DWORD pid = 0;
  if (!popup || GetWindowThreadProcessId(popup, &pid) != GetCurrentThreadId() ||
      pid != GetCurrentProcessId() || IsRectEmpty(&r) || !count || !slots ||
      !live) {
    tb_dwm_preview_clear();
    return false;
  }
  if (!host && !createHost(popup, r))
    return false;
  try {
    active.reserve(active.size() + count);
  } catch (...) {
    tb_dwm_preview_clear();
    return false;
  }
  bool changed = !EqualRect(&bounds, &r);
  for (auto &a : active)
    a.keep = false;
  for (size_t i = 0; i < count; ++i)
    live[i] = update(slots[i], changed);
  std::erase_if(active, [&](const Active &a) {
    if (!a.keep) {
      DwmUnregisterThumbnail(a.thumb);
      changed = true;
    }
    return !a.keep;
  });
  if (active.empty()) {
    if (IsWindowVisible(host))
      ShowWindow(host, SW_HIDE);
    return true;
  }
  // Clip before showing to avoid one frame of opaque margins on first open.
  // Keep both the preview popup and its DWM thumbnail host above Start/overflow.
  if (changed) {
    SetWindowPos(popup, HWND_TOPMOST, 0, 0, 0, 0,
                 SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    if (!applyRegion() ||
        !SetWindowPos(host, HWND_TOPMOST, r.left, r.top, r.right - r.left,
                      r.bottom - r.top, SWP_NOACTIVATE | SWP_SHOWWINDOW)) {
      tb_dwm_preview_clear();
      return false;
    }
  }
  bounds = r;
  return true;
}
