#define WIN32_LEAN_AND_MEAN
#include <windows.h>

#include <atomic>
#include <mutex>
#include <ole2.h>
#include <shlobj.h>
#include <string>
#include <uiautomation.h>
#include <unordered_set>
#include <vector>
#include <wrl/client.h>

namespace {
using Microsoft::WRL::ComPtr;
using HasExe = bool (*)(void *, const wchar_t *);
using Emit = void (*)(void *, const wchar_t *, const wchar_t *, int);
struct Apartment {
  HRESULT hr = CoInitializeEx(nullptr, COINIT_MULTITHREADED);
  ~Apartment() {
    if (SUCCEEDED(hr))
      CoUninitialize();
  }
};
std::wstring property(IUIAutomationElement *item, PROPERTYID id) {
  VARIANT v{};
  std::wstring result;
  if (SUCCEEDED(item->GetCurrentPropertyValue(id, &v)) && v.vt == VT_BSTR &&
      v.bstrVal)
    result = v.bstrVal;
  VariantClear(&v);
  return result;
}
std::wstring runtime(IUIAutomationElement *item) {
  SAFEARRAY *ids = nullptr;
  if (FAILED(item->GetRuntimeId(&ids)) || !ids)
    return {};
  LONG low = 0, high = -1;
  SafeArrayGetLBound(ids, 1, &low);
  SafeArrayGetUBound(ids, 1, &high);
  std::wstring key;
  for (LONG i = low; i <= high && i - low < 64; i++) {
    int id = 0;
    if (FAILED(SafeArrayGetElement(ids, &i, &id))) {
      key.clear();
      break;
    }
    key += std::to_wstring(id) + L".";
  }
  SafeArrayDestroy(ids);
  return key;
}
void activate(IUIAutomation *u, IUIAutomationElement *item, HWND root, RECT r) {
  ComPtr<IUIAutomationInvokePattern> invoke;
  if (SUCCEEDED(item->GetCurrentPatternAs(UIA_InvokePatternId,
                                          IID_PPV_ARGS(&invoke))) &&
      invoke && SUCCEEDED(invoke->Invoke()))
    return;
  // Only deliver a fallback to the verified tray child. No cursor movement,
  // global input synthesis or clicks through another window.
  POINT p = {r.left + (r.right - r.left) / 2, r.top + (r.bottom - r.top) / 2};
  HWND child = WindowFromPoint(p);
  ComPtr<IUIAutomationElement> hit;
  BOOL match = FALSE;
  if (!child || GetAncestor(child, GA_ROOT) != root ||
      FAILED(u->ElementFromPoint(p, &hit)) ||
      FAILED(u->CompareElements(hit.Get(), item, &match)) || !match ||
      !ScreenToClient(child, &p))
    return;
  auto xy = MAKELPARAM(p.x, p.y);
  if (PostMessageW(child, WM_LBUTTONDOWN, MK_LBUTTON, xy))
    PostMessageW(child, WM_LBUTTONUP, 0, xy);
}
} // namespace

// 1 is the overflow chevron, 2 the input provider, 3 other shell chrome.
// Language abbreviations are ambiguous until tray metadata has been joined.
extern "C" int tb_chrome(const wchar_t *aid, const wchar_t *cls,
                         const wchar_t *name) noexcept {
  auto matches = [&](const wchar_t *key) {
    return !_wcsicmp(aid, key) || !_wcsicmp(cls, key);
  };
  auto named = [&](const wchar_t *text) {
    auto label = name + wcsspn(name, L" \t\r\n");
    auto n = wcslen(text);
    return !_wcsnicmp(label, text, n) &&
           (!label[n] || wcschr(L" \t\r\n,:(", label[n]));
  };
  if (matches(L"SystemTray.ChevronIconView") ||
      matches(L"SystemTray.ChevronButton") || matches(L"NotificationChevron") ||
      matches(L"Notification Chevron") || named(L"Show hidden icons") ||
      named(L"Notification Chevron") || named(L"Zobrazit skryté ikony"))
    return 1;
  if (matches(L"LanguageButton") || matches(L"InputIndicator") || matches(L"SystemTray.InputIndicator") ||
      matches(L"SystemTray.LanguageTextBlock") ||
      matches(L"TrayInputIndicator") || named(L"Input Switcher") ||
      named(L"Indikátor vstupu") || named(L"Přepínač vstupu") ||
      named(L"Indikátor zadávání") || named(L"Input Indicator"))
    return 2;
  for (auto id :
       {L"SystemTray.OmniButton", L"SystemTray.ControlCenterButton",
        L"SystemTray.QuickSettingsButton",
        L"SystemTray.NotificationCenterButton", L"SystemTray.ClockButton",
        L"SystemTray.ShowDesktopButton", L"SystemTray.TouchKeyboardButton",
        L"SystemTray.PenWorkspaceButton"})
    if (matches(id))
      return 3;
  for (auto label :
       {L"Touch keyboard", L"Dotyková klávesnice", L"Windows Ink",
        L"Pen menu", L"Nabídka pera", L"Virtual touchpad", L"Virtuální touchpad",
        L"Quick settings", L"Notification Center", L"Show desktop",
        L"Rychlá nastavení", L"Centrum oznámení", L"Zobrazit plochu"})
    if (named(label))
      return 3;
  return 0;
}
// Only use a partial label on the main tray, after ruling out a real
// application with the same metadata join used to populate tray icons.
extern "C" int tb_tray_kind(const wchar_t *aid, const wchar_t *cls,
                            const wchar_t *name, bool main, HasExe has_exe,
                            void *ctx) noexcept {
  int kind = tb_chrome(aid, cls, name);
  if (kind || !has_exe || !main || wcscmp(aid, L"SystemTrayIcon"))
    return kind;
  if (wcslen(name) == 3 && wcsspn(name, L"ABCDEFGHIJKLMNOPQRSTUVWXYZ") == 3)
    return has_exe(ctx, name) ? 0 : 2;
  for (auto word : {L"zadávání", L"Indicator", L"Input", L"Přepínač vstupu"})
    if (FindStringOrdinal(FIND_FROMSTART, name, -1, word, -1, TRUE) >= 0)
      return has_exe(ctx, name) ? 0 : 2;
  return 0;
}
static bool active_language(const std::wstring &name) {
  HWND fg = GetForegroundWindow();
  auto layout = GetKeyboardLayout(GetWindowThreadProcessId(fg, nullptr));
  auto locale =
      MAKELCID(LOWORD(reinterpret_cast<ULONG_PTR>(layout)), SORT_DEFAULT);
  wchar_t code[16]{};
  for (auto type : {LOCALE_SABBREVLANGNAME, LOCALE_SISO639LANGNAME, LOCALE_SISO639LANGNAME2}) {
    if (GetLocaleInfoW(locale, type, code, ARRAYSIZE(code))) {
      CharUpperBuffW(code, static_cast<DWORD>(wcslen(code)));
      if (name == code)
        return true;
    }
  }
  return false;
}
static bool visit(Emit emit, void *ctx, const wchar_t *requested,
                  const wchar_t *expected, int chrome, HasExe has_exe) noexcept {
  try {
    HWND bar = FindWindowW(L"Shell_TrayWnd", nullptr);
    if (!bar)
      return false;
    DWORD pid = 0, shell = 0;
    GetWindowThreadProcessId(bar, &pid);
    GetWindowThreadProcessId(GetShellWindow(), &shell);
    if (!pid || pid != shell)
      return false;
    Apartment com;
    ComPtr<IUIAutomation> u;
    if (FAILED(com.hr) ||
        FAILED(CoCreateInstance(CLSID_CUIAutomation, nullptr,
                                CLSCTX_INPROC_SERVER, IID_PPV_ARGS(&u))))
      return false;
    ComPtr<IUIAutomationCondition> buttons;
    VARIANT v{};
    v.vt = VT_I4;
    v.lVal = UIA_ButtonControlTypeId;
    if (FAILED(
            u->CreatePropertyCondition(UIA_ControlTypePropertyId, v, &buttons)))
      return false;
    if (chrome) {
      ComPtr<IUIAutomationCondition> split, either;
      v.lVal = UIA_SplitButtonControlTypeId;
      if (FAILED(u->CreatePropertyCondition(UIA_ControlTypePropertyId, v, &split)) ||
          FAILED(u->CreateOrCondition(buttons.Get(), split.Get(), &either)))
        return false;
      buttons = either;
    }
    HWND notify = FindWindowExW(bar, nullptr, L"TrayNotifyWnd", nullptr);
    struct Area {
      HWND root;
      HWND target;
      bool main;
    };
    std::vector<Area> areas;
    auto collect = [&](HWND root, bool main) {
      DWORD owner = 0;
      if (!root || !GetWindowThreadProcessId(root, &owner) || owner != pid)
        return;
      // On Windows 11 24H2+, XAML taskbar and overflow buttons live inside
      // DesktopWindowContentBridge children that ElementFromHandle(Shell_TrayWnd)
      // skips while the taskbar is hidden or auto-hidden.
      struct Collector {
        std::vector<Area> *areas;
        HWND root;
        bool main;
      } col{&areas, root, main};
      EnumChildWindows(
          root,
          [](HWND child, LPARAM lp) -> BOOL {
            wchar_t cls[96]{};
            if (GetClassNameW(child, cls, ARRAYSIZE(cls)) &&
                !wcscmp(cls, L"Windows.UI.Composition.DesktopWindowContentBridge")) {
              auto &c = *reinterpret_cast<Collector *>(lp);
              c.areas->push_back({c.root, child, c.main});
            }
            return TRUE;
          },
          reinterpret_cast<LPARAM>(&col));
      areas.push_back({root, root, main});
    };
    collect(bar, true);
    if (!chrome) {
      collect(FindWindowW(L"TopLevelWindowForOverflowXamlIsland", nullptr),
              false);
      collect(FindWindowW(L"NotifyIconOverflowWindow", nullptr), false);
    }
    std::unordered_set<std::wstring> seen;
    for (const auto &entry : areas) {
      HWND root = entry.root;
      HWND area = entry.target;
      ComPtr<IUIAutomationElement> base;
      ComPtr<IUIAutomationElementArray> items;
      if (FAILED(u->ElementFromHandle(area, &base)) || !base ||
          FAILED(base->FindAll(TreeScope_Descendants, buttons.Get(), &items)) ||
          !items)
        continue;
      int n = 0;
      items->get_Length(&n);
      for (int i = 0; i < n && i < 256; ++i) {
        ComPtr<IUIAutomationElement> item;
        if (FAILED(items->GetElement(i, &item)) || !item)
          continue;
        auto cls = property(item.Get(), UIA_ClassNamePropertyId),
             aid = property(item.Get(), UIA_AutomationIdPropertyId);
        auto name = property(item.Get(), UIA_NamePropertyId);
        int kind = tb_tray_kind(aid.c_str(), cls.c_str(), name.c_str(),
                                entry.main, has_exe, ctx);
        if (chrome) {
          // A three-letter app name such as VPN is not enough to activate
          // an arbitrary button. Confirm the foreground layout for short IDs.
          if (chrome == 2 && aid == L"SystemTrayIcon" && name.size() == 3 &&
              !active_language(name))
            continue;
          if (chrome != kind &&
              !(chrome == 2 && !kind && cls == L"SystemTray.NormalButton" &&
                active_language(name) && has_exe && !has_exe(ctx, name.c_str())))
            continue;
          ComPtr<IUIAutomationInvokePattern> invoke;
          if (SUCCEEDED(item->GetCurrentPatternAs(UIA_InvokePatternId,
                                                  IID_PPV_ARGS(&invoke))) &&
              invoke && SUCCEEDED(invoke->Invoke()))
            return true;
          ComPtr<IUIAutomationTogglePattern> toggle;
          if (SUCCEEDED(item->GetCurrentPatternAs(UIA_TogglePatternId,
                                                  IID_PPV_ARGS(&toggle))) &&
              toggle && SUCCEEDED(toggle->Toggle()))
            return true;
          continue;
        }
        if (kind)
          continue;
        if (cls != L"SystemTray.NormalButton" &&
            cls != L"SystemTray.NotifyIconView" &&
            cls != L"SystemTray.AccentText" &&
            aid != L"SystemTray.NotifyIconView" &&
            !(cls == L"ToolbarWindow32" && !entry.main)) {
          if (!entry.main || !notify || cls != L"ToolbarWindow32")
            continue;
          RECT bounds{}, tray{};
          if (FAILED(item->get_CurrentBoundingRectangle(&bounds)) ||
              !GetWindowRect(notify, &tray) ||
              !PtInRect(&tray, {bounds.left, bounds.top}))
            continue;
        }
        auto key = runtime(item.Get());
        RECT r{};
        if (key.empty() || name.empty() ||
            FAILED(item->get_CurrentBoundingRectangle(&r)))
          continue;
        if (!requested) {
          if (seen.insert(key).second)
            emit(ctx, key.c_str(), name.c_str(), entry.main);
        } else if (key == requested && name == expected) {
          activate(u.Get(), item.Get(), root, r);
          return true;
        }
      }
    }
  } catch (...) {
  }
  return false;
}

extern "C" bool tb_interactive() noexcept;
extern "C" bool tb_tray_lease(ULONGLONG, bool) noexcept;
ULONGLONG shell_reveal(HWND) noexcept;

static ULONGLONG invoke_chrome(int kind, HasExe has_exe, void *ctx) noexcept {
  if (!tb_interactive())
    return 0;
  AllowSetForegroundWindow(ASFW_ANY);
  HWND bar = FindWindowW(L"Shell_TrayWnd", nullptr);
  DWORD pid = 0, shell = 0;
  if (!bar || !GetWindowThreadProcessId(bar, &pid) ||
      !GetWindowThreadProcessId(GetShellWindow(), &shell) || pid != shell)
    return 0;
  auto token = shell_reveal(bar);
  if (!token)
    return 0;
  auto limit = GetTickCount64() + 300;
  do {
    if (visit(nullptr, ctx, nullptr, nullptr, kind, has_exe))
      return tb_tray_lease(token, true) ? token : 0;
    if (token == 1 || GetTickCount64() >= limit)
      break;
    Sleep(25);
  } while (tb_interactive() && FindWindowW(L"Shell_TrayWnd", nullptr) == bar &&
           GetTickCount64() <= limit);
  tb_tray_lease(token, false);
  return 0;
}
extern "C" ULONGLONG tb_native_input(HasExe has_exe, void *ctx) noexcept {
  return invoke_chrome(2, has_exe, ctx);
}
extern "C" ULONGLONG tb_native_overflow() noexcept {
  return invoke_chrome(1, nullptr, nullptr);
}

// Explorer's own context menus. Its taskbar stays hidden while WindowSill
// replaces it, but the XAML island still answers UI Automation and places the
// menu relative to the button. Moving the island first therefore puts the real
// menu, submenus included, above WindowSill's button.
extern "C" bool tb_replacing() noexcept;
void shell_home_islands(HWND bar) noexcept;
HWND top_task_window() noexcept;
namespace {
enum NativeMenu { StartMenu = 1, NetworkMenu, SoundMenu, ClockMenu };
struct MenuTarget {
  ComPtr<IUIAutomationElement> element;
  HWND island{};
  RECT rect{};
};
MenuTarget find_menu_target(IUIAutomation *u, HWND bar, int kind) {
  std::vector<HWND> islands;
  EnumChildWindows(
      bar,
      [](HWND child, LPARAM lp) -> BOOL {
        wchar_t cls[96]{};
        if (GetClassNameW(child, cls, ARRAYSIZE(cls)) &&
            !wcscmp(cls, L"Windows.UI.Composition.DesktopWindowContentBridge"))
          reinterpret_cast<std::vector<HWND> *>(lp)->push_back(child);
        return TRUE;
      },
      reinterpret_cast<LPARAM>(&islands));
  ComPtr<IUIAutomationCondition> buttons;
  VARIANT v{};
  v.vt = VT_I4;
  v.lVal = UIA_ButtonControlTypeId;
  if (FAILED(u->CreatePropertyCondition(UIA_ControlTypePropertyId, v, &buttons)))
    return {};
  for (HWND island : islands) {
    ComPtr<IUIAutomationElement> root;
    ComPtr<IUIAutomationElementArray> items;
    if (FAILED(u->ElementFromHandle(island, &root)) || !root ||
        FAILED(root->FindAll(TreeScope_Descendants, buttons.Get(), &items)) ||
        !items)
      continue;
    int n = 0;
    items->get_Length(&n);
    MenuTarget best;
    for (int i = 0; i < n && i < 256; ++i) {
      ComPtr<IUIAutomationElement> item;
      RECT r{};
      if (FAILED(items->GetElement(i, &item)) || !item)
        continue;
      auto cls = property(item.Get(), UIA_ClassNamePropertyId);
      bool match =
          kind == StartMenu
              ? property(item.Get(), UIA_AutomationIdPropertyId) == L"StartButton"
          : kind == NetworkMenu ? cls == L"SystemTray.AccentButton"
          : kind == SoundMenu   ? cls == L"SystemTray.OmniButtonRight"
                                : cls == L"SystemTray.OmniButton";
      if (!match || FAILED(item->get_CurrentBoundingRectangle(&r)) ||
          r.right <= r.left)
        continue;
      // The network button is the accent button closest to the volume button.
      if (!best.element || r.right > best.rect.right)
        best = {item, island, r};
    }
    if (best.element)
      return best;
  }
  return {};
}
struct Popup {
  HWND window;
  RECT rect;
};
std::vector<Popup> popups(DWORD explorer) {
  std::vector<Popup> found;
  for (HWND h = nullptr;
       (h = FindWindowExW(nullptr, h, L"Xaml_WindowedPopupClass", nullptr));) {
    DWORD pid = 0;
    RECT r{};
    if (!IsWindowVisible(h) || !GetWindowThreadProcessId(h, &pid) ||
        pid != explorer || !GetWindowRect(h, &r))
      continue;
    found.push_back({h, r});
  }
  return found;
}
// Tooltips use the same window class, so skip what was already on screen.
HWND find_menu(DWORD explorer, const std::vector<Popup> &before) {
  for (auto &popup : popups(explorer)) {
    bool old = false;
    for (auto &b : before)
      old |= b.window == popup.window && EqualRect(&b.rect, &popup.rect);
    if (!old)
      return popup.window;
  }
  return nullptr;
}
bool over_popup(DWORD explorer) {
  POINT cursor{};
  GetCursorPos(&cursor);
  for (auto &popup : popups(explorer))
    if (PtInRect(&popup.rect, cursor))
      return true;
  return false;
}
bool pressed(int key) { return (GetAsyncKeyState(key) & 0x8000) != 0; }
int pressed_buttons() {
  return (pressed(VK_LBUTTON) ? 1 : 0) | (pressed(VK_RBUTTON) ? 2 : 0) |
         (pressed(VK_MBUTTON) ? 4 : 0);
}
// Windows only honours the process behind the latest input, and Explorer took
// the last key or click. An empty mouse event moves that right here.
void take_foreground(HWND window) {
  INPUT nothing{};
  nothing.type = INPUT_MOUSE;
  SendInput(1, &nothing, sizeof(INPUT));
  SetForegroundWindow(window);
}
std::mutex menu_lock;
std::atomic<unsigned> menu_request{};
} // namespace

// Blocks until the menu closes, so it needs a worker thread. False means that
// Explorer showed nothing and the caller should open its own menu.
extern "C" bool tb_native_menu(int kind, int center, int bottom) noexcept {
  try {
    const unsigned request = ++menu_request;
    std::lock_guard lock(menu_lock);
    if (request != menu_request)
      return true; // A newer right-click owns the menu.
    SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    HWND bar = FindWindowW(L"Shell_TrayWnd", nullptr);
    DWORD pid = 0, shell = 0;
    // An Explorer taskbar that is still on screen must not be rearranged.
    if (!tb_interactive() || !tb_replacing() || !bar ||
        !GetWindowThreadProcessId(bar, &pid) ||
        !GetWindowThreadProcessId(GetShellWindow(), &shell) || pid != shell)
      return false;
    Apartment com;
    ComPtr<IUIAutomation> u;
    if (FAILED(com.hr) ||
        FAILED(CoCreateInstance(CLSID_CUIAutomation, nullptr,
                                CLSCTX_INPROC_SERVER, IID_PPV_ARGS(&u))))
      return false;
    struct Home {
      HWND bar;
      ~Home() { shell_home_islands(bar); }
    } home{bar};
    shell_home_islands(bar);
    static HWND last{};
    if (HWND now = GetForegroundWindow(); now != bar)
      last = now;
    const HWND previous = last;
    AllowSetForegroundWindow(ASFW_ANY);
    // Opening the menu activates the hidden taskbar, which then slides between
    // its autohide positions. Let that finish before measuring anything.
    take_foreground(bar);
    RECT rest{};
    for (int i = 0, still = 0; i < 20 && still < 3; ++i) {
      Sleep(15);
      RECT r{};
      GetWindowRect(bar, &r);
      still = GetForegroundWindow() == bar && EqualRect(&r, &rest) ? still + 1 : 0;
      rest = r;
    }
    // WindowSill's bar never activates, so a press on it would leave the menu
    // open. Close it by handing focus back, unless Windows already moved it.
    // Explorer's hidden button would otherwise keep it and show its tooltip.
    auto refocus = [&] {
      if (GetForegroundWindow() != bar)
        return;
      // A WindowSill flyout that had focus is gone by now.
      const bool back = IsWindow(previous) && IsWindowVisible(previous);
      const HWND next = back ? previous : top_task_window();
      take_foreground(next ? next : GetShellWindow());
    };
    auto target = find_menu_target(u.Get(), bar, kind);
    ComPtr<IUIAutomationElement3> element;
    if (!target.element || FAILED(target.element.As(&element))) {
      refocus();
      return false;
    }
    // Explorer leaves this much space between a menu and its button.
    const int gap = MulDiv(14, GetDpiForWindow(bar), 96);
    const RECT &r = target.rect;
    if (!SetWindowPos(target.island, nullptr, center - (r.left + r.right) / 2,
                      bottom + gap - r.top, 0, 0,
                      SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE |
                          SWP_NOSENDCHANGING)) {
      refocus();
      return false;
    }
    Sleep(30);
    const auto before = popups(pid);
    if (FAILED(element->ShowContextMenu())) {
      refocus();
      return false;
    }
    const auto limit = GetTickCount64() + 1500;
    HWND menu = nullptr;
    while (!(menu = find_menu(pid, before))) {
      if (GetTickCount64() > limit || request != menu_request) {
        refocus();
        return request != menu_request;
      }
      Sleep(10);
    }
    auto dismiss = [&] {
      for (int i = 0; i < 8 && IsWindowVisible(menu); ++i)
        Sleep(15);
      refocus();
      for (int i = 0; i < 3; ++i) {
        for (int j = 0; j < 10 && IsWindowVisible(menu); ++j)
          Sleep(15);
        if (!IsWindowVisible(menu) || GetForegroundWindow() != bar)
          return;
        INPUT keys[2]{};
        keys[0].type = keys[1].type = INPUT_KEYBOARD;
        keys[0].ki.wVk = keys[1].ki.wVk = VK_ESCAPE;
        keys[1].ki.dwFlags = KEYEVENTF_KEYUP;
        SendInput(2, keys, sizeof(INPUT));
      }
    };
    int buttons = pressed_buttons();
    bool dismissed = false;
    ULONGLONG escaped = 0;
    GetAsyncKeyState(VK_ESCAPE); // Forget presses from before the menu.
    while (IsWindowVisible(menu)) {
      Sleep(15);
      const bool open = IsWindowVisible(menu);
      const int now = pressed_buttons();
      // The low bit also reports a tap that fell between two polls.
      if (GetAsyncKeyState(VK_ESCAPE) & 0x8001)
        escaped = GetTickCount64();
      if (request != menu_request || !tb_interactive() ||
          ((now & ~buttons) && open && !over_popup(pid))) {
        dismiss();
        dismissed = true;
        break;
      }
      buttons = now;
    }
    // A chosen command may still be bringing its own window forward.
    if (!dismissed && GetTickCount64() - escaped > 1000)
      for (int i = 0; i < 100 && request == menu_request &&
                      GetForegroundWindow() == bar;
           ++i)
        Sleep(15);
    refocus();
    return true;
  } catch (...) {
    return false;
  }
}

extern "C" void tb_tray(Emit emit, void *ctx, const wchar_t *requested,
                        const wchar_t *expected, HasExe has_exe) noexcept {
  visit(emit, ctx, requested, expected, 0, has_exe);
}

using BadgeEmit = void (*)(void *, const wchar_t *, const wchar_t *);
// Read Explorer's canonical taskbar badges (both ITaskbarList3::SetOverlayIcon
// and WinRT BadgeUpdateManager) directly from TaskListButtonAutomationPeer.
extern "C" void tb_taskbar_badges(BadgeEmit emit, void *ctx) noexcept {
  if (!emit)
    return;
  try {
    HWND bar = FindWindowW(L"Shell_TrayWnd", nullptr);
    if (!bar)
      return;
    DWORD pid = 0, shell = 0;
    GetWindowThreadProcessId(bar, &pid);
    GetWindowThreadProcessId(GetShellWindow(), &shell);
    if (!pid || pid != shell)
      return;
    std::vector<HWND> bridges;
    EnumChildWindows(
        bar,
        [](HWND child, LPARAM lp) -> BOOL {
          wchar_t cls[96]{};
          if (GetClassNameW(child, cls, ARRAYSIZE(cls)) &&
              !wcscmp(cls, L"Windows.UI.Composition.DesktopWindowContentBridge"))
            reinterpret_cast<std::vector<HWND> *>(lp)->push_back(child);
          return TRUE;
        },
        reinterpret_cast<LPARAM>(&bridges));
    bridges.push_back(bar);
    Apartment com;
    ComPtr<IUIAutomation> u;
    if (FAILED(com.hr) ||
        FAILED(CoCreateInstance(CLSID_CUIAutomation, nullptr,
                                CLSCTX_INPROC_SERVER, IID_PPV_ARGS(&u))))
      return;
    ComPtr<IUIAutomationCondition> taskBtn;
    VARIANT v{};
    v.vt = VT_BSTR;
    v.bstrVal = SysAllocString(L"Taskbar.TaskListButtonAutomationPeer");
    if (!v.bstrVal)
      return;
    HRESULT hr =
        u->CreatePropertyCondition(UIA_ClassNamePropertyId, v, &taskBtn);
    VariantClear(&v);
    if (FAILED(hr) || !taskBtn)
      return;
    ComPtr<IUIAutomationTreeWalker> raw;
    if (FAILED(u->get_RawViewWalker(&raw)) || !raw)
      return;
    std::unordered_set<std::wstring> seen;
    for (HWND target : bridges) {
      ComPtr<IUIAutomationElement> root;
      ComPtr<IUIAutomationElementArray> items;
      if (FAILED(u->ElementFromHandle(target, &root)) || !root ||
          FAILED(root->FindAll(TreeScope_Descendants, taskBtn.Get(), &items)) ||
          !items)
        continue;
      int n = 0;
      items->get_Length(&n);
      for (int i = 0; i < n && i < 256; ++i) {
        ComPtr<IUIAutomationElement> btn;
        if (FAILED(items->GetElement(i, &btn)) || !btn)
          continue;
        auto aid = property(btn.Get(), UIA_AutomationIdPropertyId);
        constexpr wchar_t prefix[] = L"Appid: ";
        if (aid.size() <= 7 || _wcsnicmp(aid.c_str(), prefix, 7) != 0)
          continue;
        std::wstring appid = aid.substr(7);
        if (!seen.insert(appid).second)
          continue;
        auto help = property(btn.Get(), UIA_HelpTextPropertyId);
        bool has_badge = false;
        std::wstring badge_text;
        ComPtr<IUIAutomationElement> child;
        if (SUCCEEDED(raw->GetFirstChildElement(btn.Get(), &child))) {
          while (child) {
            auto cid = property(child.Get(), UIA_AutomationIdPropertyId);
            auto cls = property(child.Get(), UIA_ClassNamePropertyId);
            if (cid == L"OverlayIcon" ||
                cid.find(L"Badge") != std::wstring::npos ||
                cls == L"TextBlock") {
              has_badge = true;
              if (cls == L"TextBlock" && badge_text.empty()) {
                auto name = property(child.Get(), UIA_NamePropertyId);
                if (!name.empty())
                  badge_text = std::move(name);
              }
            }
            ComPtr<IUIAutomationElement> next;
            if (FAILED(raw->GetNextSiblingElement(child.Get(), &next)))
              break;
            child = next;
          }
        }
        if (has_badge) {
          const auto &text = !help.empty() ? help : badge_text;
          if (!text.empty())
            emit(ctx, appid.c_str(), text.c_str());
        }
      }
      if (!seen.empty())
        break;
    }
  } catch (...) {
  }
}

// Metadata only. Never materialize old registry records as live tray items.
extern "C" void tb_tray_metadata(void (*emit)(void *, const wchar_t *,
                                              const wchar_t *, int),
                                 void *ctx) noexcept {
  HKEY root = nullptr;
  if (RegOpenKeyExW(HKEY_CURRENT_USER, L"Control Panel\\NotifyIconSettings", 0,
                    KEY_ENUMERATE_SUB_KEYS, &root) != ERROR_SUCCESS)
    return;
  for (DWORD i = 0; i < 4096; ++i) {
    wchar_t key[256]{}, path[2048]{}, tip[1024]{};
    DWORD len = ARRAYSIZE(key);
    auto status =
        RegEnumKeyExW(root, i, key, &len, nullptr, nullptr, nullptr, nullptr);
    if (status != ERROR_SUCCESS)
      break;
    DWORD size = sizeof(path);
    if (RegGetValueW(root, key, L"ExecutablePath",
                     RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ, nullptr, path,
                     &size) != ERROR_SUCCESS)
      continue;
    size = sizeof(tip);
    if (RegGetValueW(root, key, L"InitialTooltip", RRF_RT_REG_SZ, nullptr, tip,
                     &size) != ERROR_SUCCESS)
      tip[0] = 0;
    DWORD promoted = 0;
    size = sizeof(promoted);
    if (RegGetValueW(root, key, L"IsPromoted", RRF_RT_REG_DWORD, nullptr,
                     &promoted, &size) != ERROR_SUCCESS)
      promoted = 0;
    // Explorer also stores paths relative to a known-folder GUID.
    if (path[0] == L'{' && path[37] == L'}' && path[38] == L'\\') {
      path[38] = 0;
      GUID folder{};
      PWSTR base = nullptr;
      if (SUCCEEDED(CLSIDFromString(path, &folder)) &&
          SUCCEEDED(SHGetKnownFolderPath(folder, KF_FLAG_DONT_VERIFY, nullptr,
                                         &base))) {
        wchar_t resolved[4096]{};
        if (wcslen(base) < 2048 &&
            swprintf_s(resolved, L"%s\\%s", base, path + 39) > 0)
          emit(ctx, resolved, tip, promoted == 1);
      }
      CoTaskMemFree(base);
    } else {
      emit(ctx, path, tip, promoted == 1);
    }
  }
  RegCloseKey(root);
}
