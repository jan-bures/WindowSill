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
        L"ms-penworkspace:"};
    if (settings == 7) toggleTouch();
    accessories(*out);
    if (settings >= 0 && settings < 7)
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

static bool toggle_quick() noexcept {
  INPUT keys[4]{};
  const WORD codes[] = {VK_LWIN, 'A', 'A', VK_LWIN};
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
bool shell_owner(HWND h, bool quick, bool input = false) noexcept {
  DWORD pid = 0, shell = 0;
  if (!GetWindowThreadProcessId(h, &pid))
    return false;
  if (!quick && GetWindowThreadProcessId(GetShellWindow(), &shell) && pid == shell)
    return true;
  if (!quick && !input)
    return false;
  HANDLE process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid);
  if (!process)
    return false;
  wchar_t path[MAX_PATH]{};
  DWORD size = ARRAYSIZE(path);
  bool ok = QueryFullProcessImageNameW(process, 0, path, &size);
  CloseHandle(process);
  auto name = ok ? wcsrchr(path, L'\\') : nullptr;
  return name && (input ? (!_wcsicmp(name + 1, L"TextInputHost.exe") ||
                           !_wcsicmp(name + 1, L"ShellHost.exe"))
                        : tb_quick_owner_name(name + 1));
}
bool visible_flyout(HWND h, RECT &r) noexcept {
  DWORD cloaked = 0;
  return IsWindowVisible(h) &&
         SUCCEEDED(DwmGetWindowAttribute(h, DWMWA_CLOAKED, &cloaked, sizeof(cloaked))) &&
         !cloaked && GetWindowRect(h, &r) && !IsRectEmpty(&r) &&
         MonitorFromRect(&r, MONITOR_DEFAULTTONULL);
}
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
      !shell_owner(h, false, true) || !visible_flyout(h, *rect))
    return nullptr;
  return h;
}

// FindWindowEx also includes modern shell windows omitted by EnumWindows.
// Bind to one HWND once it appears, never follow a replacement during dismissal.
extern "C" HWND tb_native_flyout_state(bool quick, HWND current, RECT *rect,
                                       bool foreground) noexcept {
  if (!tb_interactive() || !rect)
    return nullptr;
  const wchar_t *classes[] = {
      quick ? L"ControlCenterWindow" : L"TopLevelWindowForOverflowXamlIsland",
      quick ? L"Windows.UI.Core.CoreWindow" : L"NotifyIconOverflowWindow"};
  auto found = [foreground](HWND h) {
    if (foreground) {
      DWORD pid = 0;
      if (GetWindowThreadProcessId(h, &pid) && pid)
        AllowSetForegroundWindow(pid);
      SetForegroundWindow(h);
    }
    return h;
  };
  if (current) {
    wchar_t cls[80]{};
    return GetClassNameW(current, cls, ARRAYSIZE(cls)) &&
                   (!wcscmp(cls, classes[0]) || !wcscmp(cls, classes[1])) &&
                   visible_flyout(current, *rect) && shell_owner(current, quick)
               ? found(current) : nullptr;
  }
  for (auto cls : classes) {
    HWND h = nullptr;
    while ((h = FindWindowExW(nullptr, h, cls, nullptr))) {
      if (!visible_flyout(h, *rect) || !shell_owner(h, quick))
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

extern "C" void tb_dismiss_native_flyout(bool quick, HWND h, bool retry) noexcept {
  RECT r{};
  if (!h || !tb_native_flyout_state(quick, h, &r, false))
    return;
  if (tb_flyout_needs_toggle(quick, retry, GetForegroundWindow() == h)) {
    if (quick)
      toggle_quick();
    else
      tb_tray_lease(tb_native_overflow(), false);
    return;
  }
  PostMessageW(h, WM_KEYDOWN, VK_ESCAPE, 0x00010001);
  PostMessageW(h, WM_KEYUP, VK_ESCAPE, 0xc0010001);
}
