#define WIN32_LEAN_AND_MEAN
#include <windows.h>

#include <algorithm>
#include <atomic>
#include <cwctype>
#include <memory>
#include <roapi.h>
#include <string>
#include <vector>
#include <winrt/Windows.Foundation.Collections.h>
#include <winrt/Windows.Media.Control.h>
#include <winrt/Windows.Media.h>
#include <winrt/Windows.Storage.Streams.h>

extern "C" int fm_decode(BYTE *, DWORD, BYTE *, UINT) noexcept;
namespace {
using namespace winrt::Windows::Media;
using namespace winrt::Windows::Media::Control;
using namespace winrt::Windows::Storage::Streams;
using Manager = GlobalSystemMediaTransportControlsSessionManager;
using Session = GlobalSystemMediaTransportControlsSession;
using Status = GlobalSystemMediaTransportControlsSessionPlaybackStatus;

constexpr auto spotify_aumid = L"SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify";
constexpr auto ytm_crx = L"_crx_cinhimbnkkaeohfgghhklpknlkffjgod";

std::wstring lower_str(std::wstring s) {
  for (auto &ch : s)
    ch = static_cast<wchar_t>(std::towlower(ch));
  return s;
}

bool contains_ci(const std::wstring &haystack, const wchar_t *needle) {
  return haystack.find(needle) != std::wstring::npos;
}

bool is_spotify_aumid(const std::wstring &low) {
  return low == L"spotifyab.spotifymusic_zpdnekdrzrea0!spotify" ||
         low.starts_with(L"spotifyab.spotifymusic_") ||
         low == L"spotify.exe" || low.ends_with(L"\\spotify.exe");
}

bool is_ytm_app_aumid(const std::wstring &low) {
  return contains_ci(low, ytm_crx) || contains_ci(low, L"youtube-music") ||
         contains_ci(low, L"youtubemusic") ||
         contains_ci(low, L"ytmdesktop") ||
         contains_ci(low, L"youtube music") ||
         contains_ci(low, L"pear-desktop");
}

bool is_browser_aumid(const std::wstring &low) {
  return low == L"msedge" || low.starts_with(L"msedge.") ||
         low == L"microsoftedge" || low.starts_with(L"microsoftedge.") ||
         low.starts_with(L"microsoft.microsoftedge") || low == L"chrome" ||
         low.starts_with(L"chrome.") || low.starts_with(L"brave") ||
         low.starts_with(L"firefox") || low.starts_with(L"opera") ||
         low.starts_with(L"vivaldi") || low.starts_with(L"arc");
}

struct WindowTitleScan {
  bool has_ytm = false;
  bool foreground_plain_youtube = false;
};

WindowTitleScan scan_browser_titles() {
  WindowTitleScan scan{};
  HWND fg = GetForegroundWindow();
  EnumWindows(
      [](HWND h, LPARAM arg) -> BOOL {
        if (!IsWindowVisible(h))
          return TRUE;
        wchar_t title[512]{};
        int len = GetWindowTextW(h, title, ARRAYSIZE(title));
        if (len <= 0)
          return TRUE;
        auto low = lower_str(std::wstring(title, len));
        if (contains_ci(low, L"youtube music")) {
          reinterpret_cast<WindowTitleScan *>(arg)->has_ytm = true;
        }
        return TRUE;
      },
      reinterpret_cast<LPARAM>(&scan));
  if (fg) {
    wchar_t title[512]{};
    int len = GetWindowTextW(fg, title, ARRAYSIZE(title));
    if (len > 0) {
      auto low = lower_str(std::wstring(title, len));
      if (contains_ci(low, L" - youtube") && !contains_ci(low, L"youtube music"))
        scan.foreground_plain_youtube = true;
    }
  }
  return scan;
}

struct Apartment {
  Apartment() { winrt::check_hresult(RoInitialize(RO_INIT_MULTITHREADED)); }
  ~Apartment() { RoUninitialize(); }
};
template <class T> auto wait(T op) {
  using winrt::Windows::Foundation::AsyncStatus;
  if (op.wait_for(std::chrono::seconds(5)) != AsyncStatus::Completed) {
    op.Cancel();
    winrt::throw_hresult(E_ABORT);
  }
  return op.GetResults();
}
struct Reading {
  int status, flags, source;
  int64_t start, position, end;
  int art;
  wchar_t title[256], artist[256], app_id[256];
};
struct Feed {
  Apartment apartment;
  Manager manager = wait(Manager::RequestAsync());
  int filter = 1; // 0 = Any (Spotify/YTM), 1 = Spotify, 2 = YouTube Music
  Session session{nullptr};
  int session_source = 0; // 1 = Spotify, 2 = YouTube Music
  Session sticky_ytm{nullptr};
  std::shared_ptr<std::atomic<int>> events =
      std::make_shared<std::atomic<int>>(0);
  Manager::SessionsChanged_revoker sessions;
  Manager::CurrentSessionChanged_revoker current_changed;
  Session::PlaybackInfoChanged_revoker playback;
  Session::TimelinePropertiesChanged_revoker timeline;
  Session::MediaPropertiesChanged_revoker metadata;
  auto notify(int bit) {
    return [events = events, bit](auto const &, auto const &) noexcept {
      events->fetch_or(bit);
    };
  }
  explicit Feed(int mode) : filter(mode) {
    if (!manager)
      winrt::throw_hresult(E_ACCESSDENIED);
    sessions = manager.SessionsChanged(winrt::auto_revoke, notify(2));
    current_changed =
        manager.CurrentSessionChanged(winrt::auto_revoke, notify(2));
  }
  int classify(Session const &candidate, const WindowTitleScan &scan,
               bool inspect_browser) {
    auto raw = candidate.SourceAppUserModelId();
    auto low = lower_str(std::wstring(raw.c_str(), raw.size()));
    if (is_spotify_aumid(low))
      return 1;
    if (is_ytm_app_aumid(low))
      return 2;
    if (!is_browser_aumid(low))
      return 0;
    if (filter == 1)
      return 0;
    if (!inspect_browser)
      return (sticky_ytm && sticky_ytm == candidate) ? 2 : 0;
    bool matched = false;
    bool has_album = false;
    try {
      auto props = wait(candidate.TryGetMediaPropertiesAsync());
      if (props) {
        has_album = !props.AlbumTitle().empty() || !props.AlbumArtist().empty();
        bool is_music_type = false;
        if (auto pt = props.PlaybackType())
          is_music_type = pt.Value() == MediaPlaybackType::Music;
        // YouTube Music populates AlbumTitle / AlbumArtist (or Music playback
        // type), whereas ordinary YouTube videos leave album metadata empty.
        if (has_album || is_music_type)
          matched = true;
        else if (scan.has_ytm && !props.Title().empty())
          matched = true;
      }
    } catch (...) {
    }
    if (matched) {
      sticky_ytm = candidate;
      return 2;
    }
    if (sticky_ytm && sticky_ytm == candidate) {
      if (scan.foreground_plain_youtube && !has_album) {
        sticky_ytm = nullptr;
        return 0;
      }
      return 2;
    }
    return 0;
  }
  bool accepts(int src) const {
    if (src == 0)
      return false;
    return filter == 0 || filter == src;
  }
  std::pair<Session, int> match(bool inspect_browser) {
    Session current{nullptr};
    try {
      current = manager.GetCurrentSession();
    } catch (...) {
    }
    WindowTitleScan scan{};
    if (inspect_browser && filter != 1)
      scan = scan_browser_titles();
    int best_score = -1;
    Session best{nullptr};
    int best_source = 0;
    bool ambiguous = false;
    for (auto const &candidate : manager.GetSessions()) {
      int src = classify(candidate, scan, inspect_browser);
      if (!accepts(src))
        continue;
      auto info = candidate.GetPlaybackInfo();
      if (!info)
        continue;
      auto state = info.PlaybackStatus();
      if (state != Status::Playing && state != Status::Paused)
        continue;
      auto raw = candidate.SourceAppUserModelId();
      auto low = lower_str(std::wstring(raw.c_str(), raw.size()));
      int score = (state == Status::Playing ? 10 : 2) +
                  (current && candidate == current ? 4 : 0) +
                  (is_browser_aumid(low) ? 0 : 1);
      if (score > best_score) {
        best = candidate;
        best_source = src;
        best_score = score;
        ambiguous = false;
      } else if (score == best_score) {
        ambiguous = true;
      }
    }
    if (ambiguous && filter == 1)
      return {nullptr, 0};
    return {best, best_source};
  }
  bool same() {
    if (!session || !accepts(session_source))
      return false;
    for (auto const &candidate : manager.GetSessions()) {
      if (candidate == session) {
        if (filter == 0)
          return true;
        auto raw = candidate.SourceAppUserModelId();
        auto low = lower_str(std::wstring(raw.c_str(), raw.size()));
        if (filter == 1)
          return is_spotify_aumid(low);
        if (filter == 2)
          return is_ytm_app_aumid(low) ||
                 (is_browser_aumid(low) && sticky_ytm && sticky_ytm == session);
      }
    }
    return false;
  }
  void bind() {
    auto [next, src] = match(true);
    if (next == session && src == session_source)
      return;
    playback.revoke();
    timeline.revoke();
    metadata.revoke();
    session = next;
    session_source = src;
    if (!session)
      return;
    playback = session.PlaybackInfoChanged(winrt::auto_revoke, notify(1));
    timeline = session.TimelinePropertiesChanged(winrt::auto_revoke, notify(1));
    metadata = session.MediaPropertiesChanged(winrt::auto_revoke, notify(2));
  }
};
int cover(IRandomAccessStreamReference const &ref, BYTE *rgba) noexcept try {
  if (!ref)
    return 0;
  auto stream = wait(ref.OpenReadAsync());
  if (!stream || !stream.Size() || stream.Size() > 16 * 1024 * 1024)
    return 0;
  auto n = uint32_t(stream.Size());
  DataReader reader(stream.GetInputStreamAt(0));
  if (wait(reader.LoadAsync(n)) != n)
    return 0;
  std::vector<BYTE> bytes(n);
  reader.ReadBytes(bytes);
  return fm_decode(bytes.data(), n, rgba, 512);
} catch (...) {
  return 0;
}
void copy_text(wchar_t *out, const winrt::hstring &str) {
  auto n = std::min<size_t>(255, str.size());
  std::copy_n(str.c_str(), n, out);
  out[n] = 0;
}
} // namespace

// Verification must not enumerate sessions.
extern "C" int fm_media_available() noexcept try {
  Apartment apartment;
  return bool(wait(Manager::RequestAsync()));
} catch (...) {
  return 0;
}
extern "C" Feed *fm_media_start(int filter) noexcept try {
  return new Feed(filter);
} catch (...) {
  return nullptr;
}
extern "C" void fm_media_stop(Feed *f) noexcept { delete f; }
extern "C" int fm_media_changes(Feed *f) noexcept {
  return f->events->exchange(0);
}
extern "C" int fm_media_read(Feed *f, int detail, Reading *out,
                             BYTE *rgba) noexcept try {
  // A playback-only update is merged with the displayed track. It cannot
  // silently bind another session, even one with the same package identity.
  if ((detail == 1 || detail == 3) && !f->same())
    return 0;
  if (detail != 1 && detail != 3)
    f->bind();
  auto &s = f->session;
  if (!s || !f->accepts(f->session_source))
    return 0;
  auto playback = s.GetPlaybackInfo();
  if (!playback)
    return 0;
  auto status = playback.PlaybackStatus();
  out->status = status == Status::Playing  ? 1
                : status == Status::Paused ? 2
                                           : 0;
  out->source = f->session_source;
  if (!out->status)
    return 0;
  if (detail) {
    auto flags = playback.Controls();
    if (flags) {
      bool can_play = flags.IsPlayEnabled() || flags.IsPlayPauseToggleEnabled();
      bool can_pause =
          flags.IsPauseEnabled() || flags.IsPlayPauseToggleEnabled();
      out->flags = (can_play ? 1 : 0) | (can_pause ? 2 : 0) |
                   (flags.IsPreviousEnabled() ? 4 : 0) |
                   (flags.IsNextEnabled() ? 8 : 0);
    }
    try {
      auto time = s.GetTimelineProperties();
      if (time && time.EndTime() > time.StartTime()) {
        out->start = time.StartTime().count();
        if (flags && flags.IsPlaybackPositionEnabled())
          out->flags |= 16;
        out->end = time.EndTime().count();
        out->position =
            std::clamp<int64_t>(time.Position().count(), out->start, out->end);
        if (out->status == 1) {
          auto updated = time.LastUpdatedTime();
          auto elapsed = (winrt::clock::now() - updated).count();
          if (updated.time_since_epoch().count() > 0 && elapsed > 0)
            out->position +=
                (std::min<int64_t>)(elapsed, out->end - out->position);
        }
      }
    } catch (...) {
      out->end = 0;
    }
    if (detail == 2 || detail == 3) {
      if (!f->same())
        return 0;
      auto props = wait(s.TryGetMediaPropertiesAsync());
      if (props && f->same()) {
        copy_text(out->title, props.Title());
        copy_text(out->artist, props.Artist());
        copy_text(out->app_id, s.SourceAppUserModelId());
        try {
          if (detail == 2)
            out->art = cover(props.Thumbnail(), rgba);
        } catch (...) {
          out->art = 0;
        }
      }
    }
  }
  return f->same() && !(f->events->load() & 2);
} catch (...) {
  return -1;
}

extern "C" int fm_media_action(Feed *f, int op) noexcept try {
  if (!f->same())
    return 0;
  auto &s = f->session;
  auto info = s.GetPlaybackInfo();
  if (!info)
    return 0;
  auto flags = info.Controls();
  if (!flags || !f->same() || (f->events->load() & 2))
    return 0;
  switch (op) {
  case 1:
    if (info.PlaybackStatus() != Status::Paused)
      return 0;
    if (flags.IsPlayEnabled())
      return wait(s.TryPlayAsync());
    if (flags.IsPlayPauseToggleEnabled())
      return wait(s.TryTogglePlayPauseAsync());
    return 0;
  case 2:
    if (info.PlaybackStatus() != Status::Playing)
      return 0;
    if (flags.IsPauseEnabled())
      return wait(s.TryPauseAsync());
    if (flags.IsPlayPauseToggleEnabled())
      return wait(s.TryTogglePlayPauseAsync());
    return 0;
  case 4:
    return flags.IsPreviousEnabled() && wait(s.TrySkipPreviousAsync());
  case 8:
    return flags.IsNextEnabled() && wait(s.TrySkipNextAsync());
  default:
    return 0;
  }
} catch (...) {
  return 0;
}

extern "C" int fm_media_seek(Feed *f, int64_t position_100ns) noexcept try {
  if (!f->same() || (f->events->load() & 2))
    return 0;
  auto &s = f->session;
  auto info = s.GetPlaybackInfo();
  auto time = s.GetTimelineProperties();
  if (!time || time.EndTime() <= time.StartTime() || !info ||
      !info.Controls() || !info.Controls().IsPlaybackPositionEnabled() ||
      !f->same() || (f->events->load() & 2))
    return 0;
  return wait(s.TryChangePlaybackPositionAsync(std::clamp<int64_t>(
      position_100ns, time.StartTime().count(), time.EndTime().count())));
} catch (...) {
  return 0;
}

// A preview owns one MTA worker. Keep the actual session reference there so
// a late click cannot operate on a different tab or the global media session.
namespace {
std::wstring media_key(std::wstring name) {
  CharLowerBuffW(name.data(), static_cast<DWORD>(name.size()));
  name.erase(0, name.find_last_of(L"\\/") + 1);
  if (name.ends_with(L".exe"))
    name.resize(name.size() - 4);
  if (name.starts_with(L"spotifyab.spotifymusic_"))
    return L"spotify";
  if (contains_ci(name, ytm_crx) || contains_ci(name, L"youtube-music") ||
      contains_ci(name, L"youtubemusic") || contains_ci(name, L"ytmdesktop") ||
      contains_ci(name, L"youtube music"))
    return L"youtube-music";
  if (name.starts_with(L"appleinc.applemusic_"))
    return L"applemusic";
  if (name.starts_with(L"microsoft.zunemusic_"))
    return L"microsoft.media.player";
  if (name == L"microsoftedge" || name.starts_with(L"microsoftedge.") ||
      name.starts_with(L"msedge."))
    return L"msedge";
  if (name.starts_with(L"chrome."))
    return L"chrome";
  return name;
}
int affinity(PCWSTR source, const std::wstring &id, const std::wstring &key) {
  if (!id.empty() && !_wcsicmp(source, id.c_str()))
    return 4;
  return !key.empty() && media_key(source) == key ? 2 : 0;
}
struct PreviewSession {
  Apartment apartment;
  Manager manager = wait(Manager::RequestAsync());
  Session bound{nullptr};
  std::wstring id, key;
  PreviewSession(PCWSTR app, PCWSTR exe)
      : id(app), key(media_key(*exe ? exe : app)) {}
  Session find() {
    int best = 0;
    Session selected{nullptr};
    bool ambiguous = false;
    for (auto const &s : manager.GetSessions()) {
      auto source = s.SourceAppUserModelId();
      int score = affinity(source.c_str(), id, key);
      if (!score)
        continue;
      auto info = s.GetPlaybackInfo();
      if (!info)
        continue;
      auto state = info.PlaybackStatus();
      if (state == Status::Playing)
        ++score;
      else if (state != Status::Paused)
        continue;
      if (score > best) {
        selected = s;
        best = score;
        ambiguous = false;
      } else if (score == best)
        ambiguous = true;
    }
    return ambiguous ? nullptr : selected;
  }
};
} // namespace
extern "C" PreviewSession *tb_media_begin(PCWSTR id, PCWSTR exe) noexcept try {
  auto session = std::make_unique<PreviewSession>(id, exe);
  return session->manager ? session.release() : nullptr;
} catch (...) {
  return nullptr;
}
extern "C" void tb_media_end(PreviewSession *p) noexcept { delete p; }
extern "C" int tb_media_state(PreviewSession *p, int op) noexcept try {
  auto s = p->find();
  if (!s || (op && s != p->bound))
    return 0;
  auto info = s.GetPlaybackInfo();
  if (!info)
    return 0;
  auto c = info.Controls();
  if (!c)
    return 0;
  bool playing = info.PlaybackStatus() == Status::Playing;
  if (op) {
    if (op == 4 && c.IsPreviousEnabled())
      wait(s.TrySkipPreviousAsync());
    if (op == 8 && c.IsNextEnabled())
      wait(s.TrySkipNextAsync());
    if (op == 1 && !playing && c.IsPlayEnabled())
      wait(s.TryPlayAsync());
    if (op == 2 && playing && c.IsPauseEnabled())
      wait(s.TryPauseAsync());
    if ((op == 1 || op == 2) && c.IsPlayPauseToggleEnabled() &&
        !(playing ? c.IsPauseEnabled() : c.IsPlayEnabled()) &&
        op == (playing ? 2 : 1))
      wait(s.TryTogglePlayPauseAsync());
    return tb_media_state(p, 0);
  }
  p->bound = s;
  return 64 | (playing ? 16 : 0) |
         (media_key(s.SourceAppUserModelId().c_str()) == L"spotify" ? 32 : 0) |
         (c.IsPlayEnabled() || c.IsPlayPauseToggleEnabled() ? 1 : 0) |
         (c.IsPauseEnabled() || c.IsPlayPauseToggleEnabled() ? 2 : 0) |
         (c.IsPreviousEnabled() ? 4 : 0) | (c.IsNextEnabled() ? 8 : 0);
} catch (...) {
  return 0;
}

extern "C" int tb_media_match(PCWSTR source, PCWSTR app, PCWSTR exe) noexcept
    try {
  return affinity(source, app, media_key(*exe ? exe : app));
} catch (...) {
  return 0;
}
