#define WIN32_LEAN_AND_MEAN
#include <windows.h>

#include <algorithm>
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
  RECT rect, clip;
  int radius;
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

void releaseAll() {
  for (auto &a : active)
    DwmUnregisterThumbnail(a.thumb);
  active.clear();
}
LRESULT CALLBACK previewProc(HWND h, UINT msg, WPARAM w, LPARAM l) {
  switch (msg) {
  case WM_NCHITTEST:
    return HTTRANSPARENT;
  case WM_MOUSEACTIVATE:
    return MA_NOACTIVATE;
  case WM_ERASEBKGND:
    return 1;
  case WM_DESTROY:
    if (h == host) {
      releaseAll();
      host = owner = nullptr;
      bounds = {};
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
bool createHost(HWND popup, RECT r) {
  static const ATOM atom = registerHost();
  if (!atom)
    return false;
  host = CreateWindowExW(
      WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
      MAKEINTATOM(atom), L"", WS_POPUP, r.left, r.top, r.right - r.left,
      r.bottom - r.top, popup, nullptr, GetModuleHandleW(nullptr), nullptr);
  if (host)
    owner = popup;
  return host != nullptr;
}

// Use the full source throughout. A source crop persists across property
// updates and would be stale if a reused relationship became iconic.
bool update(const Slot &slot, bool &changed) {
  if (!tb_preview_eligible(slot.src, slot.pid))
    return false;
  auto it = std::find_if(active.begin(), active.end(), [&](const Active &a) {
    return a.slot.src == slot.src && a.slot.pid == slot.pid;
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

extern "C" void tb_dwm_preview_clear() noexcept {
  if (!tb_interactive() || !host)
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
  if (changed &&
      (!applyRegion() ||
       !SetWindowPos(host, HWND_TOPMOST, r.left, r.top, r.right - r.left,
                     r.bottom - r.top, SWP_NOACTIVATE | SWP_SHOWWINDOW))) {
    tb_dwm_preview_clear();
    return false;
  }
  bounds = r;
  return true;
}
