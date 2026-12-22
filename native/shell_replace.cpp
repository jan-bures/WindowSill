// Session-local recovery data. No files, registry settings or inherited handles.
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <cwchar>
#include <mutex>

extern "C" bool tb_replacing() noexcept;
extern "C" bool tb_interactive() noexcept;
#include <initializer_list>
#include <shellapi.h>

namespace {
constexpr wchar_t mapping[] = L"Local\\WindowSill.Recovery.v21";
constexpr wchar_t assigned[] = L"Local\\WindowSill.Assigned.v21";
constexpr wchar_t ready[] = L"Local\\WindowSill.Ready.v21";
constexpr wchar_t stop[] = L"Local\\WindowSill.Stop.v21";
struct Recovery {
  DWORD parent, child;
  UINT saved_state;
  LONG state_changed, restoring;
};
Recovery *snapshot{};
HANDLE section{}, acknowledged{}, cancel{}, process{}, identity{};
HWND preparedTray{};

bool explorer(HWND h) {
  wchar_t cls[64]{};
  if (!GetClassNameW(h, cls, ARRAYSIZE(cls)) ||
      (wcscmp(cls, L"Shell_TrayWnd") && wcscmp(cls, L"Shell_SecondaryTrayWnd")))
    return false;
  DWORD pid = 0;
  if (!GetWindowThreadProcessId(h, &pid))
    return false;
  HANDLE owner = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid);
  if (!owner)
    return false;
  wchar_t path[MAX_PATH]{};
  DWORD size = ARRAYSIZE(path);
  bool ok = QueryFullProcessImageNameW(owner, 0, path, &size);
  CloseHandle(owner);
  auto name = ok ? wcsrchr(path, L'\\') : nullptr;
  return name && !_wcsicmp(name + 1, L"explorer.exe");
}

// Only the primary Explorer HWND that we revealed may bypass maintenance.
// A generation protects a later request from a delayed worker or watch drop.
std::mutex trayLock;
HWND revealed{};
LONG_PTR revealedOldEx{};
bool revealedCloaked = false;
ULONGLONG generation = 1, deadline{};
constexpr UINT bottomFlags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;

void uncloak(HWND h) {
  if (!h || !explorer(h))
    return;
  if (h == revealed && revealedCloaked) {
    SetLayeredWindowAttributes(h, 0, 255, LWA_ALPHA);
    SetWindowLongPtrW(h, GWL_EXSTYLE, revealedOldEx);
    revealedCloaked = false;
  } else {
    LONG_PTR ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
    if (ex & WS_EX_LAYERED) {
      SetLayeredWindowAttributes(h, 0, 255, LWA_ALPHA);
      SetWindowLongPtrW(h, GWL_EXSTYLE,
                        ex & ~(WS_EX_LAYERED | WS_EX_TRANSPARENT));
    }
  }
}

} // namespace
// A native context menu borrows Explorer's XAML island for as long as it is
// open. The island always rests at its taskbar's origin, so this also repairs
// the taskbar when WindowSill is killed with a menu on screen.
void shell_home_islands(HWND bar) noexcept {
  if (!explorer(bar))
    return;
  for (HWND h = nullptr;
       (h = FindWindowExW(bar, h,
                          L"Windows.UI.Composition.DesktopWindowContentBridge",
                          nullptr));) {
    RECT r{};
    POINT origin{};
    if (GetWindowRect(h, &r) && ClientToScreen(bar, &origin) &&
        (r.left != origin.x || r.top != origin.y))
      SetWindowPos(h, nullptr, 0, 0, 0, 0,
                   SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE |
                       SWP_NOSENDCHANGING);
  }
}
namespace {
BOOL CALLBACK tray(HWND h, LPARAM restore) {
  if (!explorer(h))
    return TRUE;
  if (restore) {
    shell_home_islands(h);
    uncloak(h);
    ShowWindow(h, SW_SHOW);
    SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0,
                 SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW | SWP_NOACTIVATE);
    PostMessageW(h, WM_SIZE, 0, 0);
    InvalidateRect(h, nullptr, TRUE);
  } else {
    std::lock_guard lock(trayLock);
    if (h == revealed && GetTickCount64() < deadline) {
      SetWindowPos(h, HWND_BOTTOM, 0, 0, 0, 0, bottomFlags);
      return TRUE;
    }
    if (h == revealed) {
      ShowWindow(h, SW_HIDE);
      uncloak(h);
      revealed = nullptr;
      return TRUE;
    }
    if (IsWindowVisible(h))
      ShowWindow(h, SW_HIDE);
  }
  return TRUE;
}

APPBARDATA taskbar() {
  HWND h = FindWindowW(L"Shell_TrayWnd", nullptr);
  return {sizeof(APPBARDATA), h && explorer(h) ? h : nullptr};
}

void restoreDesktop() {
  if (snapshot && InterlockedCompareExchange(&snapshot->state_changed, 0, 1) == 1) {
    auto abd = taskbar();
    // Explorer may itself be restarting during recovery.
    for (int i = 0; !abd.hWnd && i < 20; ++i) {
      Sleep(100);
      abd = taskbar();
    }
    if (abd.hWnd) {
      abd.lParam = snapshot->saved_state;
      SHAppBarMessage(ABM_SETSTATE, &abd);
    }
  }
  // Rediscover all current trays, including displays added since arming.
  // ABM_REMOVE / ABM_SETSTATE let Explorer recalculate its own work areas.
  EnumWindows(tray, 1);
}

void release() {
  if (snapshot)
    UnmapViewOfFile(snapshot);
  snapshot = nullptr;
  preparedTray = nullptr;
  for (HANDLE *h : {&process, &identity, &acknowledged, &cancel, &section}) {
    if (*h)
      CloseHandle(*h);
    *h = nullptr;
  }
}
bool launch() {
  section = CreateFileMappingW(INVALID_HANDLE_VALUE, nullptr, PAGE_READWRITE,
                               0, sizeof(Recovery), mapping);
  if (!section || GetLastError() == ERROR_ALREADY_EXISTS)
    return false; // Another desktop owner or its recovering guard.
  snapshot = static_cast<Recovery *>(
      MapViewOfFile(section, FILE_MAP_WRITE, 0, 0, sizeof(Recovery)));
  auto abd = taskbar();
  if (!snapshot || !abd.hWnd)
    return false;
  *snapshot = {};
  snapshot->parent = GetCurrentProcessId();
  snapshot->saved_state = static_cast<UINT>(SHAppBarMessage(ABM_GETSTATE, &abd));
  identity = CreateEventW(nullptr, TRUE, FALSE, assigned);
  if (!identity || GetLastError() == ERROR_ALREADY_EXISTS)
    return false;
  acknowledged = CreateEventW(nullptr, TRUE, FALSE, ready);
  if (!acknowledged || GetLastError() == ERROR_ALREADY_EXISTS)
    return false;
  cancel = CreateEventW(nullptr, TRUE, FALSE, stop);
  if (!cancel || GetLastError() == ERROR_ALREADY_EXISTS)
    return false;
  wchar_t exe[32768], cmd[32768];
  DWORD n = GetModuleFileNameW(nullptr, exe, ARRAYSIZE(exe));
  if (!n || n >= ARRAYSIZE(exe))
    return false;
  PROCESS_INFORMATION pi{};
  auto spawn = [&](DWORD extra) {
    // CreateProcessW may modify its command line, including on failure.
    STARTUPINFOW si{sizeof(si)};
    return _snwprintf_s(cmd, ARRAYSIZE(cmd), _TRUNCATE,
                        L"\"%s\" --restore-guard %lu", exe, snapshot->parent) >= 0 &&
           CreateProcessW(exe, cmd, nullptr, nullptr, FALSE,
                          CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP | extra,
                          nullptr, nullptr, &si, &pi);
  };
  if (!spawn(CREATE_BREAKAWAY_FROM_JOB) && !spawn(0))
    return false;
  process = pi.hProcess;
  snapshot->child = pi.dwProcessId;
  CloseHandle(pi.hThread);
  if (!SetEvent(identity))
    return false;
  HANDLE handles[] = {process, acknowledged};
  return WaitForMultipleObjects(2, handles, FALSE, 5000) == WAIT_OBJECT_0 + 1;
}
} // namespace

extern "C" bool tb_restore_guard(DWORD parent) noexcept {
  SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
  section = OpenFileMappingW(FILE_MAP_WRITE, FALSE, mapping);
  if (section)
    snapshot = static_cast<Recovery *>(
        MapViewOfFile(section, FILE_MAP_WRITE, 0, 0, sizeof(Recovery)));
  identity = OpenEventW(SYNCHRONIZE, FALSE, assigned);
  if (!snapshot || !identity || WaitForSingleObject(identity, 5000) != WAIT_OBJECT_0 ||
      snapshot->parent != parent ||
      snapshot->child != GetCurrentProcessId()) {
    release();
    return false;
  }
  process = OpenProcess(SYNCHRONIZE, FALSE, parent);
  acknowledged = OpenEventW(EVENT_MODIFY_STATE, FALSE, ready);
  cancel = OpenEventW(SYNCHRONIZE, FALSE, stop);
  bool ok = process && acknowledged && cancel && SetEvent(acknowledged);
  if (ok) {
    // Same idle wait as WaitForSingleObject, with a second handle for toggle-off.
    HANDLE handles[] = {cancel, process};
    DWORD result = WaitForMultipleObjects(2, handles, FALSE, INFINITE);
    if (result == WAIT_OBJECT_0 + 1) {
      // If the parent died mid-restore, replay the idempotent state write.
      if (InterlockedCompareExchange(&snapshot->restoring, 0, 1) == 1)
        InterlockedExchange(&snapshot->state_changed, 1);
      restoreDesktop();
    }
    ok = result != WAIT_FAILED;
  }
  release();
  return ok;
}

// 0 failure, 1 no reveal needed, >1 a session owned by the Rust watch.
extern "C" bool tb_lease_valid(ULONGLONG token, ULONGLONG current,
                               ULONGLONG now, ULONGLONG until) noexcept {
  return token > 1 && token == current && now < until;
}
ULONGLONG shell_reveal(HWND bar) noexcept {
  std::lock_guard lock(trayLock);
  if (!tb_interactive() || !bar || !explorer(bar))
    return 0;
  if (!tb_replacing() || (bar != revealed && IsWindowVisible(bar)))
    return 1;
  // Keep Explorer's taskbar invisible and click-through while it anchors the
  // native overflow / input flyout so the native strip never slides out behind
  // WindowSill's floating pills.
  if (bar != revealed || !revealedCloaked) {
    revealedOldEx = GetWindowLongPtrW(bar, GWL_EXSTYLE);
    SetWindowLongPtrW(bar, GWL_EXSTYLE,
                      revealedOldEx | WS_EX_LAYERED | WS_EX_TRANSPARENT);
    SetLayeredWindowAttributes(bar, 0, 0, LWA_ALPHA);
    revealedCloaked = true;
  }
  if (!SetWindowPos(bar, HWND_BOTTOM, 0, 0, 0, 0, bottomFlags | SWP_SHOWWINDOW)) {
    uncloak(bar);
    return 0;
  }
  revealed = bar;
  deadline = GetTickCount64() + 1800;
  return ++generation;
}
extern "C" bool tb_tray_lease(ULONGLONG token, bool keep) noexcept {
  if (token == 1)
    return true;
  std::lock_guard lock(trayLock);
  if (!revealed || token != generation)
    return false;
  auto bar = revealed;
  auto now = GetTickCount64();
  if (tb_interactive() && tb_replacing() && explorer(bar)) {
    if (keep && tb_lease_valid(token, generation, now, deadline)) {
      deadline = now + 1500;
      SetWindowPos(bar, HWND_BOTTOM, 0, 0, 0, 0, bottomFlags);
      return true;
    }
    ShowWindow(bar, SW_HIDE);
    uncloak(bar);
  }
  revealed = nullptr;
  return false;
}
void shell_disarm(bool restore) {
  {
    std::lock_guard lock(trayLock);
    revealed = nullptr;
  }
  if (restore && snapshot) {
    if (snapshot->state_changed)
      InterlockedExchange(&snapshot->restoring, 1);
    restoreDesktop();
    InterlockedExchange(&snapshot->restoring, 0);
  }
  if (process && cancel) {
    SetEvent(cancel);
    WaitForSingleObject(process, 2000);
  }
  release();
}
bool shell_arm() {
  if (launch())
    return true;
  shell_disarm(false);
  return false;
}
bool shell_hide(bool restart) {
  if (!snapshot || !process || WaitForSingleObject(process, 0) != WAIT_TIMEOUT)
    return false;
  auto abd = taskbar();
  if (!abd.hWnd) {
    preparedTray = nullptr;
    return true; // Retry during maintenance when Explorer is back.
  }
  if (restart || preparedTray != abd.hWnd) {
    UINT state = static_cast<UINT>(SHAppBarMessage(ABM_GETSTATE, &abd));
    if (!(state & ABS_AUTOHIDE)) {
      // Publish before the call so a kill inside it cannot lose recovery.
      InterlockedExchange(&snapshot->state_changed, 1);
      abd.lParam = state | ABS_AUTOHIDE;
      SHAppBarMessage(ABM_SETSTATE, &abd);
    }
    preparedTray = abd.hWnd;
  }
  return EnumWindows(tray, 0) != FALSE;
}

extern "C" void tb_restore_taskbar() noexcept {
  auto abd = taskbar();
  if (abd.hWnd) {
    UINT state = static_cast<UINT>(SHAppBarMessage(ABM_GETSTATE, &abd));
    if (state & ABS_AUTOHIDE) {
      abd.lParam = state & ~ABS_AUTOHIDE;
      SHAppBarMessage(ABM_SETSTATE, &abd);
    }
  }
  restoreDesktop();
}
