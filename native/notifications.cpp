#define WIN32_LEAN_AND_MEAN
#include <windows.h>

#include <algorithm>
#include <chrono>
#include <mutex>
#include <roapi.h>
#include <string>
#include <vector>
#include <winrt/Windows.ApplicationModel.h>
#include <winrt/Windows.Foundation.Collections.h>
#include <winrt/Windows.UI.Notifications.Management.h>
#include <winrt/Windows.UI.Notifications.h>

namespace {
using namespace winrt::Windows::UI::Notifications;
using namespace winrt::Windows::UI::Notifications::Management;
using Emit = void (*)(void *, unsigned, long long, const wchar_t *,
                      const wchar_t *, const wchar_t *, const wchar_t *);
using RemoveEmit = void (*)(void *, unsigned);

struct Apartment {
  HRESULT hr = RoInitialize(RO_INIT_MULTITHREADED);
  ~Apartment() {
    if (SUCCEEDED(hr))
      RoUninitialize();
  }
};

void emit_one(UserNotification const &n, Emit emit, void *ctx) noexcept {
  try {
    if (!n)
      return;
    auto notif = n.Notification();
    if (!notif)
      return;
    auto visual = notif.Visual();
    if (!visual)
      return;
    auto binding =
        visual.GetBinding(KnownNotificationBindings::ToastGeneric());
    if (!binding)
      return;
    auto texts = binding.GetTextElements();
    std::wstring title, body;
    for (auto const &node : texts) {
      auto line = node.Text();
      if (title.empty()) {
        title = std::wstring(line.c_str(), std::min<size_t>(line.size(), 160));
      } else if (body.size() < 500) {
        if (!body.empty())
          body += L" ";
        body.append(line.c_str(),
                    std::min<size_t>(line.size(), 500 - body.size()));
      }
    }
    std::wstring app;
    std::wstring aumid;
    try {
      auto info = n.AppInfo();
      if (info) {
        try {
          app = info.DisplayInfo().DisplayName().c_str();
        } catch (...) {
        }
        try {
          aumid = info.AppUserModelId().c_str();
        } catch (...) {
        }
      }
    } catch (...) {
    }
    emit(ctx, n.Id(), winrt::clock::to_time_t(n.CreationTime()), app.c_str(),
         aumid.c_str(), title.c_str(), body.c_str());
  } catch (...) {
  }
}

struct Change {
  bool added;
  unsigned id;
};

struct NotificationWatch {
  Apartment com;
  UserNotificationListener listener{nullptr};
  UserNotificationListener::NotificationChanged_revoker revoker;
  HANDLE signal{nullptr};
  HANDLE dir_watch{INVALID_HANDLE_VALUE};
  bool subscribed = false;
  std::mutex mu;
  std::vector<Change> pending;
  bool full_sync = false;

  explicit NotificationWatch(HANDLE wake_event) noexcept : signal(wake_event) {
    if (FAILED(com.hr))
      return;
    try {
      auto cur = UserNotificationListener::Current();
      // Do not request UI consent from a worker, especially in an unpackaged
      // process.
      if (!cur || cur.GetAccessStatus() !=
                      UserNotificationListenerAccessStatus::Allowed)
        return;
      listener = cur;
      wchar_t local_app[MAX_PATH]{};
      DWORD n = GetEnvironmentVariableW(L"LOCALAPPDATA", local_app,
                                        static_cast<DWORD>(std::size(local_app)));
      if (n > 0 && n < std::size(local_app)) {
        std::wstring dir(local_app, n);
        dir += L"\\Microsoft\\Windows\\Notifications";
        dir_watch = FindFirstChangeNotificationW(
            dir.c_str(), FALSE,
            FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_SIZE);
      }
      try {
        revoker = listener.NotificationChanged(
            winrt::auto_revoke,
            [this](UserNotificationListener const &,
                   UserNotificationChangedEventArgs const &args) noexcept {
              try {
                bool added =
                    args.ChangeKind() == UserNotificationChangedKind::Added;
                unsigned id = args.UserNotificationId();
                {
                  std::lock_guard lock(mu);
                  if (pending.size() >= 512) {
                    pending.clear();
                    full_sync = true;
                  } else if (!full_sync) {
                    pending.push_back({added, id});
                  }
                }
                if (signal)
                  SetEvent(signal);
              } catch (...) {
              }
            });
        subscribed = true;
      } catch (...) {
        subscribed = false;
      }
    } catch (...) {
      listener = nullptr;
      subscribed = false;
    }
  }

  ~NotificationWatch() noexcept {
    try {
      revoker.revoke();
    } catch (...) {
    }
    if (dir_watch != INVALID_HANDLE_VALUE) {
      FindCloseChangeNotification(dir_watch);
      dir_watch = INVALID_HANDLE_VALUE;
    }
    listener = nullptr;
  }
};
} // namespace

extern "C" HANDLE tb_event_create() noexcept {
  return CreateEventW(nullptr, FALSE, FALSE, nullptr);
}
extern "C" void tb_event_set(HANDLE h) noexcept {
  if (h)
    SetEvent(h);
}
extern "C" bool tb_event_wait(HANDLE h, unsigned timeout_ms) noexcept {
  if (!h)
    return false;
  return WaitForSingleObject(h, timeout_ms) == WAIT_OBJECT_0;
}
extern "C" void tb_event_close(HANDLE h) noexcept {
  if (h)
    CloseHandle(h);
}

extern "C" NotificationWatch *tb_notifications_open(HANDLE wake_event) noexcept {
  try {
    auto *w = new NotificationWatch(wake_event);
    if (!w->listener) {
      delete w;
      return nullptr;
    }
    return w;
  } catch (...) {
    return nullptr;
  }
}

extern "C" bool tb_notifications_subscribed(NotificationWatch *w) noexcept {
  return w && w->subscribed;
}

// Waits passively at 0% CPU for either signal (returns 1), a filesystem write
// in %LOCALAPPDATA%\Microsoft\Windows\Notifications (returns 2), or timeout
// (returns 0).
extern "C" int tb_notifications_wait(NotificationWatch *w,
                                     unsigned timeout_ms) noexcept {
  if (!w || !w->signal)
    return 0;
  HANDLE handles[2]{w->signal, w->dir_watch};
  DWORD count = (w->dir_watch != INVALID_HANDLE_VALUE) ? 2 : 1;
  DWORD r = WaitForMultipleObjects(count, handles, FALSE, timeout_ms);
  if (r == WAIT_OBJECT_0)
    return 1;
  if (count == 2 && r == WAIT_OBJECT_0 + 1) {
    if (!FindNextChangeNotification(w->dir_watch)) {
      FindCloseChangeNotification(w->dir_watch);
      w->dir_watch = INVALID_HANDLE_VALUE;
    }
    return 2;
  }
  return 0;
}

extern "C" void tb_notifications_drain_dir(NotificationWatch *w) noexcept {
  if (!w || w->dir_watch == INVALID_HANDLE_VALUE)
    return;
  for (int i = 0; i < 64; ++i) {
    if (WaitForSingleObject(w->dir_watch, 0) != WAIT_OBJECT_0)
      break;
    if (!FindNextChangeNotification(w->dir_watch)) {
      FindCloseChangeNotification(w->dir_watch);
      w->dir_watch = INVALID_HANDLE_VALUE;
      break;
    }
  }
}

extern "C" bool tb_notifications_snapshot(NotificationWatch *w, Emit emit,
                                          void *ctx) noexcept {
  if (!w || !w->listener || !emit)
    return false;
  try {
    auto op = w->listener.GetNotificationsAsync(NotificationKinds::Toast);
    if (op.wait_for(std::chrono::seconds(4)) !=
        winrt::Windows::Foundation::AsyncStatus::Completed) {
      op.Cancel();
      return false;
    }
    for (auto const &n : op.GetResults())
      emit_one(n, emit, ctx);
    return true;
  } catch (...) {
    return false;
  }
}

// Drains queued NotificationChanged events. Returns 0 if nothing changed, 1 if
// incremental changes were emitted, 2 if a full snapshot was emitted instead.
extern "C" int tb_notifications_poll_changes(NotificationWatch *w, Emit emit,
                                             void *ctx, RemoveEmit on_remove,
                                             void *rctx) noexcept {
  if (!w || !w->listener)
    return 0;
  std::vector<Change> changes;
  bool need_full = false;
  {
    std::lock_guard lock(w->mu);
    need_full = w->full_sync;
    w->full_sync = false;
    changes.swap(w->pending);
  }
  if (need_full) {
    return tb_notifications_snapshot(w, emit, ctx) ? 2 : 0;
  }
  if (changes.empty())
    return 0;
  for (auto const &c : changes) {
    if (!c.added) {
      if (on_remove)
        on_remove(rctx, c.id);
      continue;
    }
    try {
      auto n = w->listener.GetNotification(c.id);
      if (n) {
        if (emit)
          emit_one(n, emit, ctx);
      } else if (on_remove) {
        on_remove(rctx, c.id);
      }
    } catch (...) {
    }
  }
  return 1;
}

extern "C" void tb_notifications_remove(NotificationWatch *w,
                                        const unsigned *remove,
                                        size_t count) noexcept {
  if (!w || !w->listener || !remove || !count)
    return;
  for (size_t i = 0; i < count; ++i) {
    try {
      w->listener.RemoveNotification(remove[i]);
    } catch (...) {
    }
  }
}

extern "C" void tb_notifications_close(NotificationWatch *w) noexcept {
  delete w;
}
