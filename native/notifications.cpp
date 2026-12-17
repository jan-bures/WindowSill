#define WIN32_LEAN_AND_MEAN
#include <windows.h>

#include <roapi.h>
#include <string>
#include <winrt/Windows.ApplicationModel.h>
#include <winrt/Windows.Foundation.Collections.h>
#include <winrt/Windows.UI.Notifications.Management.h>
#include <winrt/Windows.UI.Notifications.h>
namespace {
using namespace winrt::Windows::UI::Notifications;
using namespace winrt::Windows::UI::Notifications::Management;
using Emit = void (*)(void *, unsigned, long long, const wchar_t *,
                      const wchar_t *, const wchar_t *, const wchar_t *);
struct Apartment {
  Apartment() { winrt::check_hresult(RoInitialize(RO_INIT_MULTITHREADED)); }
  ~Apartment() { RoUninitialize(); }
};
} // namespace
extern "C" void tb_notifications(Emit emit, void *ctx, const unsigned *remove,
                                 size_t count) noexcept {
  try {
    Apartment com;
    auto listener = UserNotificationListener::Current();
    // Do not request UI consent from a worker, especially in an unpackaged
    // process.
    if (!listener || listener.GetAccessStatus() !=
                         UserNotificationListenerAccessStatus::Allowed)
      return;
    // Clear only the displayed IDs. Newly arrived toasts survive Clear all.
    for (size_t i = 0; i < count; i++)
      try {
        listener.RemoveNotification(remove[i]);
      } catch (...) {
      }
    auto op = listener.GetNotificationsAsync(NotificationKinds::Toast);
    if (op.wait_for(std::chrono::seconds(4)) !=
        winrt::Windows::Foundation::AsyncStatus::Completed) {
      op.Cancel();
      return;
    }
    for (auto const &n : op.GetResults()) {
      try {
        auto visual = n.Notification().Visual();
        auto binding =
            visual.GetBinding(KnownNotificationBindings::ToastGeneric());
        if (!binding)
          continue;
        auto texts = binding.GetTextElements();
        std::wstring title, body;
        for (auto const &node : texts) {
          auto line = node.Text();
          if (title.empty())
            title =
                std::wstring(line.c_str(), std::min<size_t>(line.size(), 160));
          else if (body.size() < 500) {
            if (!body.empty())
              body += L" ";
            body.append(line.c_str(),
                        std::min<size_t>(line.size(), 500 - body.size()));
          }
        }
        auto info = n.AppInfo();
        auto app = info.DisplayInfo().DisplayName();
        std::wstring aumid;
        try {
          aumid = info.AppUserModelId().c_str();
        } catch (...) {
        }
        emit(ctx, n.Id(), winrt::clock::to_time_t(n.CreationTime()),
             app.c_str(), aumid.c_str(), title.c_str(), body.c_str());
      } catch (...) {
      }
    }
  } catch (...) {
  }
}
