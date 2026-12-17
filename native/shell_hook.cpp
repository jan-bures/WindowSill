#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <atomic>

// The Rust transition function runs on this thread. No UI, COM or I/O here.
extern "C" unsigned tb_key(unsigned vk, bool down, bool injected, bool modified);
namespace {
HANDLE thread{}, ready{};
DWORD tid{};
std::atomic<bool> installed{};
LRESULT CALLBACK keyboard(int code, WPARAM wp, LPARAM lp) {
  if (code == HC_ACTION) {
    auto &key = *reinterpret_cast<const KBDLLHOOKSTRUCT *>(lp);
    if (!(key.flags & LLKHF_INJECTED)) {
      bool down = wp == WM_KEYDOWN || wp == WM_SYSKEYDOWN;
      bool modified = down && ((key.flags & LLKHF_ALTDOWN) ||
          ((GetAsyncKeyState(VK_CONTROL) | GetAsyncKeyState(VK_SHIFT) |
            GetAsyncKeyState(VK_MENU)) & 0x8000));
      unsigned decision = tb_key(key.vkCode, down, false, modified);
      if (decision & 2) {
        INPUT mask[2]{};
        mask[0].type = mask[1].type = INPUT_KEYBOARD;
        mask[0].ki.wVk = mask[1].ki.wVk = 0xff;
        mask[1].ki.dwFlags = KEYEVENTF_KEYUP;
        SendInput(2, mask, sizeof(INPUT));
      }
      if (decision & 1)
        return 1;
    }
  }
  return CallNextHookEx(nullptr, code, wp, lp);
}
DWORD WINAPI pump(void *) {
  MSG msg{};
  PeekMessageW(&msg, nullptr, 0, 0, PM_NOREMOVE);
  HHOOK hook = SetWindowsHookExW(WH_KEYBOARD_LL, keyboard, GetModuleHandleW(nullptr), 0);
  installed = hook != nullptr;
  SetEvent(ready);
  if (hook) {
    while (GetMessageW(&msg, nullptr, 0, 0) > 0) {
      TranslateMessage(&msg);
      DispatchMessageW(&msg);
    }
    UnhookWindowsHookEx(hook);
    installed = false;
  }
  return 0;
}
} // namespace
void shell_unhook() {
  if (!thread)
    return;
  PostThreadMessageW(tid, WM_QUIT, 0, 0);
  WaitForSingleObject(thread, INFINITE);
  CloseHandle(thread);
  thread = nullptr;
}
bool shell_hook() {
  ready = CreateEventW(nullptr, TRUE, FALSE, nullptr);
  if (!ready)
    return false;
  thread = CreateThread(nullptr, 0, pump, nullptr, 0, &tid);
  if (thread)
    WaitForSingleObject(ready, INFINITE);
  CloseHandle(ready);
  if (thread && installed)
    return true;
  shell_unhook();
  return false;
}
