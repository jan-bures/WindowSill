#define WIN32_LEAN_AND_MEAN
#include <winsock2.h>
#include <windows.h>
#include <ole2.h>

#include <algorithm>
#include <endpointvolume.h>
#include <dwmapi.h>
#include <initguid.h>
#include <propsys.h>
#include <functiondiscoverykeys_devpkey.h>
#include <highlevelmonitorconfigurationapi.h>
#include <iphlpapi.h>
#include <mmdeviceapi.h>
#include <physicalmonitorenumerationapi.h>
#include <shellapi.h>
#include <bluetoothapis.h>
#include <string>
#include <mutex>
#include <shlobj.h>
#include <knownfolders.h>
#include <uiautomation.h>
#include <vector>
#include <wrl/client.h>

namespace {
using Microsoft::WRL::ComPtr;
using Emit = void (*)(void *, int, const wchar_t *, const wchar_t *, int);
struct Reading {
  int volume, mute, network, bluetooth, battery, charging, minutes, saver, touch, pen;
};
struct Com {
  HRESULT hr = CoInitializeEx(nullptr, COINIT_MULTITHREADED);
  ~Com() {
    if (SUCCEEDED(hr))
      CoUninitialize();
  }
};
void audio(Reading &r, Emit emit, void *ctx, int volume, int mute, bool full) {
  Com apartment;
  ComPtr<IMMDeviceEnumerator> e;
  if (FAILED(apartment.hr) ||
      FAILED(CoCreateInstance(__uuidof(MMDeviceEnumerator), nullptr,
                              CLSCTX_INPROC_SERVER, IID_PPV_ARGS(&e))))
    return;
  ComPtr<IMMDevice> current;
  std::wstring selected;
  if (SUCCEEDED(e->GetDefaultAudioEndpoint(eRender, eMultimedia, &current))) {
    LPWSTR id = nullptr;
    if (SUCCEEDED(current->GetId(&id))) {
      selected = id;
      CoTaskMemFree(id);
    }
    ComPtr<IAudioEndpointVolume> v;
    if (SUCCEEDED(current->Activate(__uuidof(IAudioEndpointVolume), CLSCTX_ALL,
                                    nullptr, &v))) {
      if (volume >= 0)
        v->SetMasterVolumeLevelScalar(std::clamp(volume, 0, 100) / 100.f,
                                      nullptr);
      if (mute >= 0)
        v->SetMute(mute != 0, nullptr);
      float level = 0;
      BOOL muted = FALSE;
      if (SUCCEEDED(v->GetMasterVolumeLevelScalar(&level)) &&
          SUCCEEDED(v->GetMute(&muted))) {
        r.volume = int(level * 100 + .5f);
        r.mute = !!muted;
      }
    }
  }
  if (!full)
    return;
  ComPtr<IMMDeviceCollection> devices;
  UINT count = 0;
  if (FAILED(e->EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE, &devices)) ||
      FAILED(devices->GetCount(&count)))
    return;
  for (UINT i = 0; i < count; ++i) {
    ComPtr<IMMDevice> d;
    ComPtr<IPropertyStore> props;
    LPWSTR id = nullptr;
    if (FAILED(devices->Item(i, &d)) ||
        FAILED(d->OpenPropertyStore(STGM_READ, &props)) ||
        FAILED(d->GetId(&id)))
      continue;
    PROPVARIANT value{};
    if (SUCCEEDED(props->GetValue(PKEY_Device_FriendlyName, &value)) &&
        value.vt == VT_LPWSTR && value.pwszVal)
      emit(ctx, 0, id, value.pwszVal, selected == id);
    PropVariantClear(&value);
    CoTaskMemFree(id);
  }
}
int network() {
  ULONG size = 16384;
  std::vector<BYTE> bytes(size);
  for (int i = 0; i < 3; i++) {
    auto p = reinterpret_cast<IP_ADAPTER_ADDRESSES *>(bytes.data());
    auto error = GetAdaptersAddresses(
        AF_UNSPEC,
        GAA_FLAG_INCLUDE_GATEWAYS | GAA_FLAG_SKIP_DNS_SERVER |
            GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_ANYCAST,
        nullptr, p, &size);
    if (error == ERROR_BUFFER_OVERFLOW && size <= 4 * 1024 * 1024) {
      bytes.resize(size);
      continue;
    }
    if (error != NO_ERROR)
      return 0;
    int kind = 0;
    for (; p; p = p->Next) {
      if (p->OperStatus != IfOperStatusUp || !p->FirstUnicastAddress ||
          !p->FirstGatewayAddress)
        continue;
      if (p->IfType == IF_TYPE_ETHERNET_CSMACD)
        return 1;
      if (p->IfType == IF_TYPE_IEEE80211)
        kind = 2;
    }
    return kind;
  }
  return 0;
}
int bluetooth() {
  BLUETOOTH_FIND_RADIO_PARAMS p{sizeof(p)};
  HANDLE radio = nullptr;
  auto search = BluetoothFindFirstRadio(&p, &radio);
  if (!search)
    return -1;
  bool enabled = false;
  do {
    enabled |= BluetoothIsConnectable(radio) != FALSE;
    CloseHandle(radio);
  } while (BluetoothFindNextRadio(search, &radio));
  BluetoothFindRadioClose(search);
  return enabled;
}

// Explicit preferences win. Missing values use hardware and convertible posture.
bool visibility(PCWSTR path, PCWSTR key, bool fallback) {
  DWORD v = 0, bytes = sizeof(v);
  if (RegGetValueW(HKEY_CURRENT_USER, path, key, RRF_RT_REG_DWORD, nullptr,
                   &v, &bytes) == ERROR_SUCCESS)
    return v != 0;
  return fallback;
}
void accessories(Reading &r) {
  int flags = GetSystemMetrics(SM_DIGITIZER);
  bool touch = flags & (NID_INTEGRATED_TOUCH | NID_EXTERNAL_TOUCH);
  bool pen = flags & (NID_INTEGRATED_PEN | NID_EXTERNAL_PEN);
  r.touch = visibility(L"Software\\Microsoft\\TabletTip\\1.7",
                       L"TipbandDesiredVisibility",
                       touch && GetSystemMetrics(SM_CONVERTIBLESLATEMODE) == 0);
  r.pen = visibility(L"Software\\Microsoft\\Windows\\CurrentVersion\\PenWorkspace",
                     L"PenWorkspaceButtonDesiredVisibility", pen);
}
struct __declspec(uuid("37C994E7-432B-4834-A2F7-DCE1F13B834B"))
    ITipInvocation : IUnknown {
  virtual HRESULT STDMETHODCALLTYPE Toggle(HWND) = 0;
};
void toggleTouch() {
  Com apartment;
  const CLSID CLSID_UIHostNoLaunch = {0x4ce576fa, 0x83dc, 0x4f88,
                                      {0x95,0x1c,0x9d,0x07,0x82,0xb4,0xe3,0x76}};
  ComPtr<ITipInvocation> tip;
  if (SUCCEEDED(apartment.hr) &&
      SUCCEEDED(CoCreateInstance(CLSID_UIHostNoLaunch, nullptr,
                                 CLSCTX_LOCAL_SERVER, IID_PPV_ARGS(&tip))) &&
      SUCCEEDED(tip->Toggle(GetDesktopWindow())))
    return;
  PWSTR common = nullptr;
  if (SUCCEEDED(SHGetKnownFolderPath(FOLDERID_ProgramFilesCommon, 0, nullptr, &common))) {
    std::wstring path(common);
    CoTaskMemFree(common);
    path += L"\\Microsoft Shared\\ink\\TabTip.exe";
    ShellExecuteW(nullptr, L"open", path.c_str(), nullptr, nullptr, SW_SHOWNORMAL);
  }
}
struct Foreground {
  HWND target{};
  DWORD thread{}, process{};
};
std::mutex inputLock;
Foreground previous;
Foreground remember() {
  HWND fg = GetForegroundWindow();
  DWORD pid = 0;
  DWORD tid = GetWindowThreadProcessId(fg, &pid);
  std::lock_guard lock(inputLock);
  if (tid && pid != GetCurrentProcessId())
    previous = {fg, tid, pid};
  return previous;
}
void keyboard(Emit emit, void *ctx, const wchar_t *requested) {
  // A queued request must never retarget an unrelated newly focused application.
  auto [target,thread,process] = requested ? [&] {
    std::lock_guard lock(inputLock);
    return previous;
  }() : remember();
  HWND fg = GetForegroundWindow();
  DWORD pid = 0;
  GetWindowThreadProcessId(fg, &pid);
  DWORD check = 0;
  bool valid = target && GetWindowThreadProcessId(target, &check) == thread &&
               check == process;
  HKL active = GetKeyboardLayout(valid ? thread : 0);
  HKL layouts[128]{};
  int n = GetKeyboardLayoutList(128, layouts);
  if (requested && valid && (!fg || target == fg || pid == GetCurrentProcessId())) {
    for (int i = 0; i < n; ++i) {
      if (std::to_wstring(reinterpret_cast<UINT_PTR>(layouts[i])) == requested &&
          PostMessageW(target, WM_INPUTLANGCHANGEREQUEST, 0,
                       reinterpret_cast<LPARAM>(layouts[i]))) {
        ActivateKeyboardLayout(layouts[i], 0);
        active = layouts[i];
        break;
      }
    }
  }
  for (int i = 0; i < n; ++i) {
    auto key = std::to_wstring(reinterpret_cast<UINT_PTR>(layouts[i]));
    wchar_t locale[LOCALE_NAME_MAX_LENGTH]{}, name[128]{}, code[12]{};
    if (!LCIDToLocaleName(
            MAKELCID(LOWORD(reinterpret_cast<UINT_PTR>(layouts[i])),
                     SORT_DEFAULT),
            locale, LOCALE_NAME_MAX_LENGTH, 0))
      continue;
    wchar_t sub[128]{};
    GetLocaleInfoEx(locale, LOCALE_SLOCALIZEDDISPLAYNAME, name, 128);
    GetLocaleInfoEx(locale, LOCALE_SISO639LANGNAME2, code, 12);
    GetLocaleInfoEx(locale, LOCALE_SNATIVEDISPLAYNAME, sub, 128);
    CharUpperBuffW(code, (DWORD)wcslen(code));
    std::wstring language(name), layout(sub);
    if (PRIMARYLANGID(GetUserDefaultUILanguage()) == LANG_CZECH) {
      if (!_wcsicmp(locale, L"cs-CZ")) {
        language = L"Čeština";
        layout = L"České";
      } else if (!_wcsicmp(locale, L"en-US")) {
        language = L"Angličtina (Spojené státy)";
        layout = L"Anglické (Spojené státy)";
      }
    }
    std::wstring label = std::wstring(code) + L"\n" + language + L"\n" + layout;
    emit(ctx, 1, key.c_str(), label.c_str(), active == layouts[i]);
  }
}
} // namespace
extern "C" void tb_remember_input() noexcept { remember(); }
extern "C" void tb_controls(Reading *out, Emit emit, void *ctx, int volume,
                            int mute, const wchar_t *layout, int settings,
                            bool full) noexcept {
  try {
    // The public Core Audio endpoint API exposes no default setter. Let Windows
    // perform the selection, without depending on private PolicyConfig vtables.
    static const wchar_t *pages[] = {
        L"ms-settings:", L"ms-settings:network-wifi", L"ms-settings:bluetooth",
        L"ms-settings:powersleep", L"ms-settings:sound", L"ms-settings:typing",
        L"ms-penworkspace:", nullptr, L"ms-settings:regionlanguage"};
    if (settings == 7) toggleTouch();
    accessories(*out);
    if (settings >= 0 && settings < int(ARRAYSIZE(pages)) && pages[settings])
      ShellExecuteW(nullptr, L"open", pages[settings], nullptr, nullptr,
                    SW_SHOWNORMAL);
    keyboard(emit, ctx, layout);
    audio(*out, emit, ctx, volume, mute, full);
    out->network = network();
    if (full)
      out->bluetooth = bluetooth();
    SYSTEM_POWER_STATUS p{};
    if (GetSystemPowerStatus(&p) && p.BatteryFlag != 255 &&
        !(p.BatteryFlag & 128) && p.BatteryLifePercent <= 100) {
      out->battery = p.BatteryLifePercent;
      out->charging = !!(p.BatteryFlag & 8);
      out->saver = !!p.SystemStatusFlag;
      if (p.BatteryLifeTime != DWORD(-1))
        out->minutes = int(p.BatteryLifeTime / 60);
    }
  } catch (...) {
  }
}
extern "C" int tb_brightness(int value) noexcept {
  // Control the primary panel only. Avoid writing to an ambiguous mirrored
  // pair.
  HMONITOR m = MonitorFromPoint({0, 0}, MONITOR_DEFAULTTOPRIMARY);
  DWORD count = 0;
  PHYSICAL_MONITOR p{};
  if (!GetNumberOfPhysicalMonitorsFromHMONITOR(m, &count) || count != 1 ||
      !GetPhysicalMonitorsFromHMONITOR(m, 1, &p))
    return -1;
  DWORD lo = 0, cur = 0, hi = 0;
  int result = -1;
  if (GetMonitorBrightness(p.hPhysicalMonitor, &lo, &cur, &hi) && hi > lo &&
      cur >= lo && cur <= hi) {
    result = int((cur - lo) * 100ULL / (hi - lo));
    if (value >= 0 && value <= 100 &&
        SetMonitorBrightness(p.hPhysicalMonitor,
                             lo + DWORD((hi - lo) * 1ULL * value / 100)))
      result = value;
  }
  DestroyPhysicalMonitor(p.hPhysicalMonitor);
  return result;
}

static bool toggle_win_chord(WORD vk) noexcept {
  INPUT keys[4]{};
  const WORD codes[] = {VK_LWIN, vk, vk, VK_LWIN};
  for (int i = 0; i < 4; ++i) {
    keys[i].type = INPUT_KEYBOARD;
    keys[i].ki.wVk = codes[i];
    keys[i].ki.dwFlags = i < 2 ? 0 : KEYEVENTF_KEYUP;
  }
  UINT sent = SendInput(4, keys, sizeof(INPUT));
  if (sent && sent < 4) {
    // Release only keys that may still be down after a partial insertion.
    if (sent == 2)
      SendInput(2, keys + 2, sizeof(INPUT));
    else
      SendInput(1, keys + 3, sizeof(INPUT));
  }
  return sent == 4;
}
static bool toggle_quick() noexcept { return toggle_win_chord('A'); }
static bool toggle_notifications() noexcept { return toggle_win_chord('N'); }

extern "C" bool tb_interactive() noexcept;
extern "C" ULONGLONG tb_native_overflow() noexcept;
extern "C" bool tb_tray_lease(ULONGLONG, bool) noexcept;

extern "C" bool tb_native_quick_settings() noexcept {
  if (!tb_interactive())
    return false;
  AllowSetForegroundWindow(ASFW_ANY);
  const HRESULT apartment = CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
  auto result = ShellExecuteW(nullptr, L"open", L"ms-actioncenter:controlcenter/",
                              nullptr, nullptr, SW_SHOWNORMAL);
  if (SUCCEEDED(apartment))
    CoUninitialize();
  return reinterpret_cast<INT_PTR>(result) > 32 || toggle_quick();
}

// Kept independent of HWND discovery so the policy can be tested off desktop.
extern "C" bool tb_quick_owner_name(const wchar_t *name) noexcept {
  return name && (!_wcsicmp(name, L"ShellHost.exe") ||
                  !_wcsicmp(name, L"ShellExperienceHost.exe"));
}

namespace {
// kind: 0 = Overflow, 1 = QuickSettings, 2 = Notifications, 3 = Input
bool shell_owner(HWND h, int kind) noexcept {
  DWORD pid = 0, shell = 0;
  if (!GetWindowThreadProcessId(h, &pid))
    return false;
  if (kind == 0)
    return GetWindowThreadProcessId(GetShellWindow(), &shell) && pid == shell;
  if (kind == 3 && GetWindowThreadProcessId(GetShellWindow(), &shell) &&
      pid == shell)
    return true;
  HANDLE process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid);
  if (!process)
    return false;
  wchar_t path[MAX_PATH]{};
  DWORD size = ARRAYSIZE(path);
  bool ok = QueryFullProcessImageNameW(process, 0, path, &size);
  CloseHandle(process);
  auto name = ok ? wcsrchr(path, L'\\') : nullptr;
  if (!name)
    return false;
  if (kind == 3)
    return !_wcsicmp(name + 1, L"TextInputHost.exe") ||
           !_wcsicmp(name + 1, L"ShellHost.exe");
  if (kind == 2)
    return !_wcsicmp(name + 1, L"ShellExperienceHost.exe");
  return tb_quick_owner_name(name + 1);
}
bool visible_flyout(HWND h, RECT &r) noexcept {
  DWORD cloaked = 0;
  return IsWindowVisible(h) &&
         SUCCEEDED(DwmGetWindowAttribute(h, DWMWA_CLOAKED, &cloaked, sizeof(cloaked))) &&
         !cloaked && GetWindowRect(h, &r) && !IsRectEmpty(&r) &&
         MonitorFromRect(&r, MONITOR_DEFAULTTONULL);
}

struct NotificationClip {
  HWND hwnd = nullptr;
  int orig_x = 0;
  int orig_y = 0;
  int orig_rgn_type = ERROR;
  RECT orig_rgn_box{};
  int desired_x = 0;
  int desired_y = 0;
  int clip_bottom = 0;
  bool clipped = false;
};
std::mutex g_clip_mutex;
NotificationClip g_clip;

bool query_notification_grids(HWND h, RECT &notif, bool &has_notif, RECT &cal,
                              bool &has_cal) noexcept {
  has_notif = false;
  has_cal = false;
  const HRESULT init = CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
  if (FAILED(init) && init != RPC_E_CHANGED_MODE)
    return false;
  bool ok = false;
  {
    ComPtr<IUIAutomation> uia;
    ComPtr<IUIAutomationElement> root;
    if (SUCCEEDED(CoCreateInstance(CLSID_CUIAutomation, nullptr,
                                   CLSCTX_INPROC_SERVER, IID_PPV_ARGS(&uia))) &&
        uia && SUCCEEDED(uia->ElementFromHandle(h, &root)) && root) {
      auto find_grid = [&](const wchar_t *id, RECT &out) -> bool {
        VARIANT v{};
        v.vt = VT_BSTR;
        v.bstrVal = SysAllocString(id);
        if (!v.bstrVal)
          return false;
        ComPtr<IUIAutomationCondition> cond;
        const HRESULT hr = uia->CreatePropertyCondition(
            UIA_AutomationIdPropertyId, v, &cond);
        VariantClear(&v);
        if (FAILED(hr) || !cond)
          return false;
        ComPtr<IUIAutomationElement> el;
        if (FAILED(root->FindFirst(TreeScope_Descendants, cond.Get(), &el)) ||
            !el)
          return false;
        RECT r{};
        if (FAILED(el->get_CurrentBoundingRectangle(&r)) || r.right <= r.left ||
            r.bottom <= r.top)
          return false;
        out = r;
        return true;
      };
      has_notif = find_grid(L"NotificationCenterGrid", notif);
      has_cal = find_grid(L"CalendarCenterGrid", cal);
      ok = true;
    }
  }
  if (SUCCEEDED(init))
    CoUninitialize();
  return ok;
}
} // namespace

// Pure geometry helper kept independent of HWND discovery so DPI and bounds
// policies can be verified in unit tests.
extern "C" bool tb_compute_notification_clip(RECT wr, RECT notif, RECT cal,
                                             int monitor_right, int bar_top,
                                             int work_top, int dpi,
                                             int *out_clip_bottom, int *out_x,
                                             int *out_y) noexcept {
  const int win_w = wr.right - wr.left;
  const int win_h = wr.bottom - wr.top;
  if (win_w <= 0 || win_h <= 0 || notif.bottom <= notif.top ||
      cal.bottom <= cal.top || !out_clip_bottom || !out_x || !out_y)
    return false;
  if (dpi <= 0)
    dpi = 96;
  const int notif_top_rel = notif.top - wr.top;
  const int notif_bottom_rel = notif.bottom - wr.top;
  const int cal_top_rel = cal.top - wr.top;
  if (notif_bottom_rel <= 0 || cal_top_rel <= 0)
    return false;
  const int gap_pad = MulDiv(6, dpi, 96);
  int clip_bottom = cal_top_rel > notif_bottom_rel
                        ? std::min(notif_bottom_rel + gap_pad, cal_top_rel - 1)
                        : std::min(notif_bottom_rel, cal_top_rel - 1);
  const int min_clip = MulDiv(48, dpi, 96);
  const int max_clip = std::min(win_h, std::max(1, cal_top_rel - 1));
  clip_bottom = std::clamp(clip_bottom, std::min(min_clip, max_clip), max_clip);

  const int bar_gap = MulDiv(10, dpi, 96);
  const int top_pad = MulDiv(4, dpi, 96);
  int desired_y = (bar_top - bar_gap) - notif_bottom_rel;
  if (desired_y + notif_top_rel < work_top + top_pad)
    desired_y = work_top + top_pad - notif_top_rel;
  const int desired_x = monitor_right - win_w;

  *out_clip_bottom = clip_bottom;
  *out_x = desired_x;
  *out_y = desired_y;
  return true;
}

// Only track the foreground popup produced by this invocation. Generic
// XAML hosts may also serve unrelated surfaces. Never focus or send keys
// to those hosts. Windows owns their light dismissal.
extern "C" HWND tb_input_focus() noexcept {
  return tb_interactive() ? GetForegroundWindow() : nullptr;
}
extern "C" HWND tb_input_state(HWND before, HWND current, RECT *rect) noexcept {
  HWND h = tb_input_focus();
  wchar_t cls[80]{};
  if (!h || h == before || (current && h != current) || !rect ||
      !GetClassNameW(h, cls, ARRAYSIZE(cls)) ||
      (wcscmp(cls, L"InputIndicator") && wcscmp(cls, L"PopupHost") &&
       wcscmp(cls, L"InputApp") && wcscmp(cls, L"Windows.UI.Core.CoreWindow")) ||
      !shell_owner(h, 3) || !visible_flyout(h, *rect))
    return nullptr;
  return h;
}

extern "C" bool tb_clip_native_notifications(HWND h, int monitor_right,
                                             int bar_top, int work_top, int dpi,
                                             RECT *visible_rect) noexcept {
  if (!tb_interactive() || !h || !visible_rect)
    return false;
  RECT wr{};
  if (!visible_flyout(h, wr))
    return false;
  const int win_w = wr.right - wr.left;
  const int win_h = wr.bottom - wr.top;
  if (win_w <= 0 || win_h <= 0)
    return false;
  if (dpi <= 0)
    dpi = 96;

  std::lock_guard lock(g_clip_mutex);
  if (g_clip.clipped && g_clip.hwnd == h) {
    RECT rb{};
    const int rt = GetWindowRgnBox(h, &rb);
    if (rt != SIMPLEREGION || rb.left != 0 || rb.top != 0 ||
        rb.right != win_w || rb.bottom != g_clip.clip_bottom) {
      if (HRGN rgn = CreateRectRgn(0, 0, win_w, g_clip.clip_bottom)) {
        if (!SetWindowRgn(h, rgn, TRUE))
          DeleteObject(rgn);
      }
    }
    if (wr.left != g_clip.desired_x || wr.top != g_clip.desired_y) {
      SetWindowPos(h, nullptr, g_clip.desired_x, g_clip.desired_y, 0, 0,
                   SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
    }
    visible_rect->left = g_clip.desired_x;
    visible_rect->top = g_clip.desired_y;
    visible_rect->right = g_clip.desired_x + win_w;
    visible_rect->bottom = g_clip.desired_y + g_clip.clip_bottom;
    return true;
  }

  RECT notif{}, cal{};
  bool has_notif = false, has_cal = false;
  if (!query_notification_grids(h, notif, has_notif, cal, has_cal) ||
      !has_notif)
    return false;

  if (!has_cal) {
    *visible_rect = wr;
    return true;
  }

  int clip_bottom = 0, desired_x = 0, desired_y = 0;
  if (!tb_compute_notification_clip(wr, notif, cal, monitor_right, bar_top,
                                    work_top, dpi, &clip_bottom, &desired_x,
                                    &desired_y))
    return false;

  RECT orig_rb{};
  const int orig_rt = GetWindowRgnBox(h, &orig_rb);

  HRGN rgn = CreateRectRgn(0, 0, win_w, clip_bottom);
  if (!rgn)
    return false;
  if (!SetWindowRgn(h, rgn, TRUE)) {
    DeleteObject(rgn);
    return false;
  }

  g_clip = NotificationClip{h,         wr.left,     wr.top,   orig_rt, orig_rb,
                            desired_x, desired_y, clip_bottom, true};
  SetWindowPos(h, nullptr, desired_x, desired_y, 0, 0,
               SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);

  visible_rect->left = desired_x;
  visible_rect->top = desired_y;
  visible_rect->right = desired_x + win_w;
  visible_rect->bottom = desired_y + clip_bottom;
  return true;
}

extern "C" void tb_restore_native_notifications() noexcept {
  std::lock_guard lock(g_clip_mutex);
  if (g_clip.clipped && g_clip.hwnd && IsWindow(g_clip.hwnd)) {
    HRGN restored = nullptr;
    if (g_clip.orig_rgn_type == SIMPLEREGION &&
        !IsRectEmpty(&g_clip.orig_rgn_box)) {
      restored = CreateRectRgn(g_clip.orig_rgn_box.left, g_clip.orig_rgn_box.top,
                               g_clip.orig_rgn_box.right,
                               g_clip.orig_rgn_box.bottom);
    }
    if (!SetWindowRgn(g_clip.hwnd, restored, FALSE) && restored)
      DeleteObject(restored);
    SetWindowPos(g_clip.hwnd, nullptr, g_clip.orig_x, g_clip.orig_y, 0, 0,
                 SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
  }
  g_clip = {};
}

extern "C" bool tb_native_notifications() noexcept {
  if (!tb_interactive())
    return false;
  {
    RECT r{};
    HWND stale = nullptr;
    {
      std::lock_guard lock(g_clip_mutex);
      if (g_clip.clipped)
        stale = g_clip.hwnd;
    }
    if (stale && !visible_flyout(stale, r))
      tb_restore_native_notifications();
  }
  AllowSetForegroundWindow(ASFW_ANY);
  const HRESULT apartment = CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
  auto result = ShellExecuteW(nullptr, L"open", L"ms-actioncenter:", nullptr,
                              nullptr, SW_SHOWNORMAL);
  if (SUCCEEDED(apartment))
    CoUninitialize();
  return reinterpret_cast<INT_PTR>(result) > 32 || toggle_notifications();
}

// FindWindowEx also includes modern shell windows omitted by EnumWindows.
// Notification Center lives in a higher immersive band that FindWindowEx omits
// for non-UIAccess callers, so kind == 2 also validates GetForegroundWindow().
// Bind to one HWND once it appears, never follow a replacement during dismissal.
// kind: 0 = Overflow, 1 = QuickSettings, 2 = Notifications
extern "C" HWND tb_native_flyout_state(int kind, HWND current, RECT *rect,
                                       bool foreground) noexcept {
  if (!tb_interactive() || !rect)
    return nullptr;
  const wchar_t *classes[2] = {nullptr, nullptr};
  if (kind == 0) {
    classes[0] = L"TopLevelWindowForOverflowXamlIsland";
    classes[1] = L"NotifyIconOverflowWindow";
  } else if (kind == 1) {
    classes[0] = L"ControlCenterWindow";
    classes[1] = L"Windows.UI.Core.CoreWindow";
  } else {
    classes[0] = L"Windows.UI.Core.CoreWindow";
    classes[1] = L"Windows.UI.Core.CoreWindow";
  }
  auto found = [foreground](HWND h) {
    if (foreground) {
      DWORD pid = 0;
      if (GetWindowThreadProcessId(h, &pid) && pid)
        AllowSetForegroundWindow(pid);
      SetForegroundWindow(h);
    }
    return h;
  };
  auto is_notification_host = [](HWND h) noexcept {
    RECT notif{}, cal{};
    bool has_notif = false, has_cal = false;
    return query_notification_grids(h, notif, has_notif, cal, has_cal) &&
           has_notif;
  };
  if (current) {
    wchar_t cls[80]{};
    return GetClassNameW(current, cls, ARRAYSIZE(cls)) &&
                   (!wcscmp(cls, classes[0]) || !wcscmp(cls, classes[1])) &&
                   visible_flyout(current, *rect) && shell_owner(current, kind)
               ? found(current)
               : nullptr;
  }
  if (kind == 2) {
    HWND fg = GetForegroundWindow();
    wchar_t cls[80]{};
    if (fg && GetClassNameW(fg, cls, ARRAYSIZE(cls)) &&
        !wcscmp(cls, L"Windows.UI.Core.CoreWindow") &&
        visible_flyout(fg, *rect) && shell_owner(fg, 2) &&
        is_notification_host(fg)) {
      return found(fg);
    }
  }
  for (int i = 0; i < 2; ++i) {
    if (i == 1 && !wcscmp(classes[0], classes[1]))
      break;
    HWND h = nullptr;
    while ((h = FindWindowExW(nullptr, h, classes[i], nullptr))) {
      if (!visible_flyout(h, *rect) || !shell_owner(h, kind))
        continue;
      if (kind == 2 && !is_notification_host(h))
        continue;
      return found(h);
    }
  }
  return nullptr;
}

extern "C" int tb_flyout_buttons() noexcept {
  if (!tb_interactive())
    return 0;
  return ((GetAsyncKeyState(VK_LBUTTON) & 0x8000) ? 1 : 0) |
         ((GetAsyncKeyState(VK_RBUTTON) & 0x8000) ? 2 : 0);
}

extern "C" bool tb_flyout_needs_toggle(bool quick, bool retry, bool foreground) noexcept {
  return retry || (quick && !foreground);
}

extern "C" void tb_dismiss_native_flyout(int kind, HWND h, bool retry) noexcept {
  RECT r{};
  if (!h || !tb_native_flyout_state(kind, h, &r, false)) {
    if (kind == 2)
      tb_restore_native_notifications();
    return;
  }
  if (tb_flyout_needs_toggle(kind != 0, retry, GetForegroundWindow() == h)) {
    if (kind == 1)
      toggle_quick();
    else if (kind == 2)
      toggle_notifications();
    else
      tb_tray_lease(tb_native_overflow(), false);
    if (kind == 2 && retry) {
      for (int i = 0; i < 12; ++i) {
        Sleep(25);
        if (!visible_flyout(h, r))
          break;
      }
      tb_restore_native_notifications();
    }
    return;
  }
  PostMessageW(h, WM_KEYDOWN, VK_ESCAPE, 0x00010001);
  PostMessageW(h, WM_KEYUP, VK_ESCAPE, 0xc0010001);
}
