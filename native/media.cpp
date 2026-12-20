#define WIN32_LEAN_AND_MEAN
#include <windows.h>

#include <algorithm>
#include <atomic>
#include <cwctype>
#include <fstream>
#include <memory>
#include <mutex>
#include <ole2.h>
#include <roapi.h>
#include <sstream>
#include <string>
#include <thread>
#include <uiautomation.h>
#include <vector>
#include <winrt/Windows.Foundation.Collections.h>
#include <winrt/Windows.Media.Control.h>
#include <winrt/Windows.Media.h>
#include <winrt/Windows.Storage.Streams.h>
#include <wrl/client.h>

extern "C" int fm_decode(BYTE *, DWORD, BYTE *, UINT) noexcept;
extern "C" void tb_action(HWND, DWORD, int) noexcept;
namespace {
using namespace winrt::Windows::Media;
using namespace winrt::Windows::Media::Control;
using namespace winrt::Windows::Storage::Streams;
using Manager = GlobalSystemMediaTransportControlsSessionManager;
using Session = GlobalSystemMediaTransportControlsSession;
using Status = GlobalSystemMediaTransportControlsSessionPlaybackStatus;

constexpr auto spotify_aumid = L"SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify";
constexpr auto ytm_crx = L"_crx_cinhimbnkkaeohfgghhklpknlkffjgod";
constexpr auto yt_crx = L"_crx_agimnkijcaahngcdmfeangaknmldooml";

std::wstring lower_str(std::wstring s) {
  for (auto &ch : s) {
    if (ch == 0x2018 || ch == 0x2019)
      ch = L'\'';
    else if (ch == 0x201C || ch == 0x201D)
      ch = L'"';
    else
      ch = static_cast<wchar_t>(std::towlower(ch));
  }
  return s;
}

std::wstring trim_ws(std::wstring s) {
  auto is_trim = [](wchar_t ch) {
    return std::iswspace(ch) || ch == 0x2060 || ch == 0xFEFF || ch == 0x200B;
  };
  while (!s.empty() && is_trim(s.front()))
    s.erase(s.begin());
  while (!s.empty() && is_trim(s.back()))
    s.pop_back();
  return s;
}

std::wstring clean_tab_title(const std::wstring &low) {
  auto pos = low.find(L" \u2013");
  if (pos == std::wstring::npos)
    pos = low.find(L"\u2013\u2060");
  if (pos != std::wstring::npos)
    return trim_ws(low.substr(0, pos));
  return trim_ws(low);
}

void schedule_browser_tab_capture(int source, std::wstring app_id,
                                  std::wstring title, std::wstring artist,
                                  std::wstring album);

int classify_browser_media(const std::wstring &app_low, bool playing,
                           const std::wstring &title_low,
                           const std::wstring &artist_low,
                           const std::wstring &album_low, bool has_album,
                           int prev_source);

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

bool is_youtube_app_aumid(const std::wstring &low) {
  return contains_ci(low, yt_crx);
}

bool is_browser_aumid(const std::wstring &low) {
  return low == L"msedge" || low.starts_with(L"msedge.") ||
         low == L"microsoftedge" || low.starts_with(L"microsoftedge.") ||
         low.starts_with(L"microsoft.microsoftedge") || low == L"chrome" ||
         low.starts_with(L"chrome.") || low.starts_with(L"brave") ||
         low.starts_with(L"firefox") || low.starts_with(L"opera") ||
         low.starts_with(L"vivaldi") || low.starts_with(L"arc");
}

bool is_ytm_title(const std::wstring &low) {
  return contains_ci(low, L"youtube music");
}

std::wstring strip_notification_count(const std::wstring &s) {
  if (s.size() >= 4 && s[0] == L'(') {
    size_t i = 1;
    while (i < s.size() && s[i] >= L'0' && s[i] <= L'9')
      ++i;
    if (i > 1 && i < s.size() && s[i] == L')')
      return trim_ws(s.substr(i + 1));
  }
  return s;
}

bool is_youtube_boundary(const std::wstring &s, size_t after) {
  if (after >= s.size())
    return true;
  wchar_t ch = s[after];
  if (std::iswspace(ch) || ch == L'-' || ch == 0x2013 || ch == L'|' ||
      ch == 0x200B || ch == 0x2060)
    return true;
  return false;
}

bool is_plain_youtube_title(const std::wstring &low) {
  if (is_ytm_title(low))
    return false;
  auto clean = strip_notification_count(clean_tab_title(low));
  if (clean == L"youtube")
    return true;
  static constexpr const wchar_t *prefixes[] = {
      L"youtube - ", L"youtube | ", L"youtube \u2013 ", L"youtube and ",
      L"youtube a "};
  for (auto *p : prefixes) {
    if (clean.starts_with(p))
      return true;
  }
  static constexpr const wchar_t *markers[] = {L" - youtube", L" | youtube",
                                               L"| youtube"};
  for (auto *m : markers) {
    size_t mlen = wcslen(m);
    size_t pos = low.find(m);
    while (pos != std::wstring::npos) {
      if (is_youtube_boundary(low, pos + mlen))
        return true;
      pos = low.find(m, pos + mlen);
    }
  }
  return false;
}

bool is_other_music_site_title(const std::wstring &low) {
  static constexpr const wchar_t *sites[] = {
      L"spotify",  L"soundcloud", L"apple music", L"bandcamp",
      L"tidal",    L"deezer",     L"plex",        L"pandora",
      L"twitch",   L"vimeo",      L"netflix",     L"prime video",
      L"disney+"};
  for (auto *s : sites) {
    if (contains_ci(low, s))
      return true;
  }
  return false;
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
  wchar_t title[256], artist[256], album[256], app_id[256];
};
struct Feed {
  Apartment apartment;
  Manager manager = wait(Manager::RequestAsync());
  int filter = 1; // 0 = Any, 1 = Spotify, 2 = YouTube Music
  Session session{nullptr};
  int session_source = 0; // 1 = Spotify, 2 = YouTube Music, 3 = YouTube, 4 = Browser
  Session sticky_session{nullptr};
  std::wstring sticky_title, sticky_artist;
  int sticky_source = 0;
  std::wstring last_title, last_artist, last_album, last_app_id;
  bool tab_captured = false;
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
  int classify(Session const &candidate, bool inspect_browser) {
    auto raw = candidate.SourceAppUserModelId();
    auto low = lower_str(std::wstring(raw.c_str(), raw.size()));
    if (is_spotify_aumid(low))
      return 1;
    if (is_ytm_app_aumid(low))
      return 2;
    if (is_youtube_app_aumid(low))
      return 3;
    if (!is_browser_aumid(low))
      return 0;
    if (filter == 1)
      return 0;
    if (!inspect_browser)
      return (sticky_session && sticky_session == candidate) ? sticky_source
                                                             : 0;
    auto info = candidate.GetPlaybackInfo();
    bool playing = info && info.PlaybackStatus() == Status::Playing;
    std::wstring title_low, artist_low, album_low;
    bool has_album = false;
    try {
      auto props = wait(candidate.TryGetMediaPropertiesAsync());
      if (!props)
        return 0;
      auto t = props.Title();
      if (t.empty())
        return 0;
      auto ar = props.Artist();
      auto al = props.AlbumTitle();
      auto aa = props.AlbumArtist();
      has_album = !al.empty() || !aa.empty();
      title_low = trim_ws(lower_str(std::wstring(t.c_str(), t.size())));
      artist_low = trim_ws(lower_str(std::wstring(ar.c_str(), ar.size())));
      album_low = trim_ws(lower_str(std::wstring(al.c_str(), al.size())));
    } catch (...) {
      return 0;
    }
    bool same_sticky = sticky_session && sticky_session == candidate &&
                       sticky_title == title_low && sticky_artist == artist_low;
    int prev_source = same_sticky ? sticky_source : 0;
    int src = classify_browser_media(low, playing, title_low, artist_low,
                                     album_low, has_album, prev_source);
    if (src != 0) {
      sticky_session = candidate;
      sticky_title = std::move(title_low);
      sticky_artist = std::move(artist_low);
      sticky_source = src;
    }
    return src;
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
    int best_score = -1;
    Session best{nullptr};
    int best_source = 0;
    bool ambiguous = false;
    for (auto const &candidate : manager.GetSessions()) {
      auto info = candidate.GetPlaybackInfo();
      if (!info)
        continue;
      auto state = info.PlaybackStatus();
      if (state != Status::Playing && state != Status::Paused)
        continue;
      int src = classify(candidate, inspect_browser);
      if (!accepts(src))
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
                 (is_browser_aumid(low) && session_source == 2);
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
    tab_captured = false;
    last_title.clear();
    last_artist.clear();
    last_album.clear();
    last_app_id.clear();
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
        auto t = props.Title();
        auto ar = props.Artist();
        auto al = props.AlbumTitle();
        auto ap = s.SourceAppUserModelId();
        copy_text(out->title, t);
        copy_text(out->artist, ar);
        copy_text(out->album, al);
        copy_text(out->app_id, ap);
        std::wstring tw(t.c_str(), t.size());
        if (tw != f->last_title)
          f->tab_captured = false;
        f->last_title = std::move(tw);
        f->last_artist.assign(ar.c_str(), ar.size());
        f->last_album.assign(al.c_str(), al.size());
        f->last_app_id.assign(ap.c_str(), ap.size());
        try {
          if (detail == 2)
            out->art = cover(props.Thumbnail(), rgba);
        } catch (...) {
          out->art = 0;
        }
      }
    }
    if (out->status == 1) {
      if (!f->tab_captured && !f->last_title.empty() &&
          is_browser_aumid(lower_str(f->last_app_id))) {
        f->tab_captured = true;
        schedule_browser_tab_capture(f->session_source, f->last_app_id,
                                     f->last_title, f->last_artist,
                                     f->last_album);
      }
    } else {
      f->tab_captured = false;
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

namespace {
using Microsoft::WRL::ComPtr;

struct MtaScope {
  HRESULT hr = CoInitializeEx(nullptr, COINIT_MULTITHREADED);
  ~MtaScope() {
    if (SUCCEEDED(hr))
      CoUninitialize();
  }
};

std::wstring bstr_lower(BSTR b) {
  if (!b)
    return {};
  return lower_str(std::wstring(b, SysStringLen(b)));
}

bool is_close_button(const std::wstring &cls, const std::wstring &aid,
                     const std::wstring &name) {
  if (contains_ci(cls, L"close") || contains_ci(aid, L"close"))
    return true;
  static constexpr const wchar_t *prefixes[] = {
      L"close",    L"zav\u0159\u00edt", L"schlie\u00dfen", L"fermer",
      L"cerrar",   L"chiudi",           L"fechar",         L"sluiten",
      L"zamknij",  L"\u0437\u0430\u043a\u0440\u044b\u0442\u044c",
      L"\u9589\u3058\u308b", L"\u5173\u95ed", L"\ub2eb\uae30"};
  for (auto *p : prefixes) {
    if (name.starts_with(p))
      return true;
  }
  return false;
}

bool tab_has_audio_button(IUIAutomationElement *node, int depth = 0) {
  if (!node || depth >= 4)
    return false;
  ComPtr<IUIAutomationElementArray> kids;
  if (FAILED(node->GetCachedChildren(&kids)) || !kids)
    return false;
  int len = 0;
  if (FAILED(kids->get_Length(&len)) || len <= 0)
    return false;
  for (int i = 0; i < len; ++i) {
    ComPtr<IUIAutomationElement> kid;
    if (FAILED(kids->GetElement(i, &kid)) || !kid)
      continue;
    CONTROLTYPEID ct = 0;
    if (SUCCEEDED(kid->get_CachedControlType(&ct)) &&
        ct == UIA_ButtonControlTypeId) {
      BSTR cls_b = nullptr, aid_b = nullptr, name_b = nullptr;
      kid->get_CachedClassName(&cls_b);
      kid->get_CachedAutomationId(&aid_b);
      kid->get_CachedName(&name_b);
      auto cls = bstr_lower(cls_b);
      auto aid = bstr_lower(aid_b);
      auto name = trim_ws(bstr_lower(name_b));
      SysFreeString(cls_b);
      SysFreeString(aid_b);
      SysFreeString(name_b);
      if (!is_close_button(cls, aid, name))
        return true;
    } else if (tab_has_audio_button(kid.Get(), depth + 1)) {
      return true;
    }
  }
  return false;
}

bool tab_has_audio_text(const std::wstring &low) {
  static constexpr const wchar_t *hints[] = {
      L"audio playing",
      L"playing audio",
      L"p\u0159ehr\u00e1v\u00e1 se zvuk",
      L"reproduciendo audio",
      L"lecture audio",
      L"wird wiedergegeben",
      L"riproduzione audio"};
  for (auto *h : hints) {
    if (contains_ci(low, h))
      return true;
  }
  return false;
}

int score_browser_tab(const std::wstring &name_low, bool has_audio, int source,
                      bool playing, const std::wstring &title_low,
                      const std::wstring &artist_low,
                      const std::wstring &album_low) {
  int score = 0;
  auto clean = clean_tab_title(name_low);
  if (source == 2) {
    if (is_ytm_title(name_low)) {
      score += 140;
    } else if (is_plain_youtube_title(name_low)) {
      score -= 80;
    }
  } else if (source == 3) {
    if (is_plain_youtube_title(name_low)) {
      score += 140;
    } else if (is_ytm_title(name_low)) {
      score -= 80;
    }
  } else if (source == 1) {
    if (contains_ci(name_low, L"spotify"))
      score += 140;
  }
  if (!title_low.empty()) {
    if (clean == title_low || name_low.starts_with(title_low + L" | ") ||
        name_low.starts_with(title_low + L" - ") ||
        name_low.starts_with(title_low + L" \u2022 ") ||
        name_low.starts_with(title_low + L" \u00b7 ")) {
      score += 130;
    } else if (title_low.size() >= 3 && contains_ci(name_low, title_low.c_str())) {
      score += 110;
    }
  }
  if (artist_low.size() >= 3 && contains_ci(name_low, artist_low.c_str()))
    score += 55;
  if (album_low.size() >= 3) {
    if (clean == album_low)
      score += 100;
    else if (album_low.size() >= 5 && contains_ci(name_low, album_low.c_str()))
      score += 60;
  }
  if (has_audio)
    score += playing ? 90 : 30;
  return score;
}

struct RememberedTab {
  HWND hwnd = nullptr;
  DWORD pid = 0;
  std::vector<int> runtime_id;
  bool valid() const { return hwnd && pid && !runtime_id.empty(); }
  bool operator==(const RememberedTab &o) const {
    return hwnd == o.hwnd && pid == o.pid && runtime_id == o.runtime_id;
  }
};

std::mutex remembered_mu;
RememberedTab remembered_tabs[5]; // 1 = Spotify, 2 = YTM, 3 = YouTube, 4 = Browser
bool remembered_loaded[5]{};

std::wstring remembered_tab_path(int source) {
  wchar_t base[MAX_PATH]{};
  DWORD n = GetEnvironmentVariableW(L"LOCALAPPDATA", base, MAX_PATH);
  if (!n || n >= MAX_PATH - 48)
    return {};
  std::wstring dir = std::wstring(base, n) + L"\\WindowSill";
  CreateDirectoryW(dir.c_str(), nullptr);
  return dir + L"\\media_tab_" + std::to_wstring(source) + L".txt";
}

RememberedTab get_remembered_tab(int source) {
  if (source < 1 || source > 4)
    return {};
  std::lock_guard lock(remembered_mu);
  if (!remembered_loaded[source]) {
    remembered_loaded[source] = true;
    auto path = remembered_tab_path(source);
    if (!path.empty()) {
      try {
        std::ifstream in(path.c_str());
        uint64_t raw_hwnd = 0;
        DWORD pid = 0;
        std::string ids;
        if (in >> std::hex >> raw_hwnd >> std::dec >> pid >> ids) {
          RememberedTab t;
          t.hwnd = reinterpret_cast<HWND>(static_cast<uintptr_t>(raw_hwnd));
          t.pid = pid;
          std::stringstream ss(ids);
          std::string part;
          while (std::getline(ss, part, ',')) {
            if (!part.empty())
              t.runtime_id.push_back(std::stoi(part));
          }
          if (t.valid())
            remembered_tabs[source] = std::move(t);
        }
      } catch (...) {
      }
    }
  }
  return remembered_tabs[source];
}

void set_remembered_tab(int source, const RememberedTab &tab) {
  if (source < 1 || source > 4 || !tab.valid())
    return;
  {
    std::lock_guard lock(remembered_mu);
    remembered_loaded[source] = true;
    if (remembered_tabs[source] == tab)
      return;
    remembered_tabs[source] = tab;
  }
  auto path = remembered_tab_path(source);
  if (path.empty())
    return;
  std::ofstream out(path.c_str(), std::ios::trunc);
  if (!out)
    return;
  out << std::hex << reinterpret_cast<uintptr_t>(tab.hwnd) << std::dec << ' '
      << tab.pid << ' ';
  for (size_t i = 0; i < tab.runtime_id.size(); ++i) {
    if (i)
      out << ',';
    out << tab.runtime_id[i];
  }
  out << '\n';
}

std::vector<int> safearray_ints(SAFEARRAY *sa) {
  std::vector<int> out;
  if (!sa)
    return out;
  LONG lb = 0, ub = -1;
  if (FAILED(SafeArrayGetLBound(sa, 1, &lb)) ||
      FAILED(SafeArrayGetUBound(sa, 1, &ub)) || ub < lb)
    return out;
  LONG n = (std::min<LONG>)(ub - lb + 1, 64);
  out.reserve(static_cast<size_t>(n));
  for (LONG i = 0; i < n; ++i) {
    LONG idx = lb + i;
    int val = 0;
    if (FAILED(SafeArrayGetElement(sa, &idx, &val))) {
      out.clear();
      break;
    }
    out.push_back(val);
  }
  return out;
}

std::vector<int> cached_runtime_id(IUIAutomationElement *tab) {
  VARIANT v{};
  if (SUCCEEDED(tab->GetCachedPropertyValue(UIA_RuntimeIdPropertyId, &v))) {
    std::vector<int> ids;
    if (v.vt == (VT_ARRAY | VT_I4) && v.parray)
      ids = safearray_ints(v.parray);
    VariantClear(&v);
    if (!ids.empty())
      return ids;
  }
  SAFEARRAY *sa = nullptr;
  if (SUCCEEDED(tab->GetRuntimeId(&sa)) && sa) {
    auto ids = safearray_ints(sa);
    SafeArrayDestroy(sa);
    return ids;
  }
  return {};
}

bool select_tab_element(IUIAutomationElement *tab) {
  ComPtr<IUIAutomationSelectionItemPattern> sel;
  if (SUCCEEDED(tab->GetCurrentPatternAs(UIA_SelectionItemPatternId,
                                         IID_PPV_ARGS(&sel))) &&
      sel) {
    if (SUCCEEDED(sel->Select())) {
      BOOL selected = FALSE;
      if (SUCCEEDED(sel->get_CurrentIsSelected(&selected)) && selected)
        return true;
    }
    ComPtr<IUIAutomationScrollItemPattern> scroll;
    if (SUCCEEDED(tab->GetCurrentPatternAs(UIA_ScrollItemPatternId,
                                           IID_PPV_ARGS(&scroll))) &&
        scroll) {
      scroll->ScrollIntoView();
      if (SUCCEEDED(sel->Select())) {
        BOOL selected = FALSE;
        if (SUCCEEDED(sel->get_CurrentIsSelected(&selected)) && selected)
          return true;
      }
    }
  }
  ComPtr<IUIAutomationInvokePattern> inv;
  if (SUCCEEDED(tab->GetCurrentPatternAs(UIA_InvokePatternId,
                                         IID_PPV_ARGS(&inv))) &&
      inv && SUCCEEDED(inv->Invoke()))
    return true;
  ComPtr<IUIAutomationLegacyIAccessiblePattern> leg;
  if (SUCCEEDED(tab->GetCurrentPatternAs(UIA_LegacyIAccessiblePatternId,
                                         IID_PPV_ARGS(&leg))) &&
      leg && SUCCEEDED(leg->DoDefaultAction()))
    return true;
  return false;
}

struct TabMatch {
  int total_score = 0;
  int live_score = 0;
  HWND hwnd = nullptr;
  DWORD pid = 0;
  std::vector<int> runtime_id;
  ComPtr<IUIAutomationElement> tab;
};

TabMatch find_best_browser_tab(IUIAutomation *uia, const HWND *hwnds,
                               const DWORD *pids, size_t count, int source,
                               bool playing, const std::wstring &title_low,
                               const std::wstring &artist_low,
                               const std::wstring &album_low,
                               const RememberedTab &remembered) {
  TabMatch best{};
  VARIANT v{};
  v.vt = VT_I4;
  v.lVal = UIA_TabItemControlTypeId;
  ComPtr<IUIAutomationCondition> tab_cond;
  if (FAILED(uia->CreatePropertyCondition(UIA_ControlTypePropertyId, v,
                                          &tab_cond)) ||
      !tab_cond)
    return best;

  ComPtr<IUIAutomationCacheRequest> cache;
  if (FAILED(uia->CreateCacheRequest(&cache)) || !cache)
    return best;
  cache->put_TreeScope(TreeScope_Subtree);
  cache->AddProperty(UIA_NamePropertyId);
  cache->AddProperty(UIA_ControlTypePropertyId);
  cache->AddProperty(UIA_ClassNamePropertyId);
  cache->AddProperty(UIA_AutomationIdPropertyId);
  cache->AddProperty(UIA_RuntimeIdPropertyId);

  for (size_t i = 0; i < count; ++i) {
    HWND h = hwnds[i];
    DWORD actual_pid = 0;
    if (!h || !IsWindow(h) || !GetWindowThreadProcessId(h, &actual_pid) ||
        actual_pid != pids[i])
      continue;
    ComPtr<IUIAutomationElement> win;
    if (FAILED(uia->ElementFromHandle(h, &win)) || !win)
      continue;
    ComPtr<IUIAutomationElementArray> tabs;
    if (FAILED(win->FindAllBuildCache(TreeScope_Descendants, tab_cond.Get(),
                                      cache.Get(), &tabs)) ||
        !tabs)
      continue;
    int len = 0;
    if (FAILED(tabs->get_Length(&len)) || len <= 0)
      continue;
    const bool rem_win =
        remembered.valid() && remembered.hwnd == h && remembered.pid == actual_pid;
    for (int t = 0; t < len; ++t) {
      ComPtr<IUIAutomationElement> tab;
      if (FAILED(tabs->GetElement(t, &tab)) || !tab)
        continue;
      BSTR name_b = nullptr;
      tab->get_CachedName(&name_b);
      auto name_low = bstr_lower(name_b);
      SysFreeString(name_b);
      if (name_low.empty())
        continue;
      bool audio =
          tab_has_audio_button(tab.Get()) || tab_has_audio_text(name_low);
      int live = score_browser_tab(name_low, audio, source, playing, title_low,
                                   artist_low, album_low);
      std::vector<int> rid;
      int total = live;
      if (rem_win) {
        rid = cached_runtime_id(tab.Get());
        if (rid == remembered.runtime_id)
          total += 220;
      }
      if (total > best.total_score) {
        if (rid.empty())
          rid = cached_runtime_id(tab.Get());
        best.total_score = total;
        best.live_score = live;
        best.hwnd = h;
        best.pid = actual_pid;
        best.runtime_id = std::move(rid);
        best.tab = tab;
      }
    }
  }
  return best;
}

const wchar_t *browser_exe_for_aumid(const std::wstring &low) {
  if (low == L"msedge" || low.starts_with(L"msedge.") ||
      low == L"microsoftedge" || low.starts_with(L"microsoftedge.") ||
      low.starts_with(L"microsoft.microsoftedge"))
    return L"msedge.exe";
  if (low == L"chrome" || low.starts_with(L"chrome."))
    return L"chrome.exe";
  if (low.starts_with(L"brave"))
    return L"brave.exe";
  if (low.starts_with(L"firefox"))
    return L"firefox.exe";
  if (low.starts_with(L"opera"))
    return L"opera.exe";
  if (low.starts_with(L"vivaldi"))
    return L"vivaldi.exe";
  if (low.starts_with(L"arc"))
    return L"arc.exe";
  return nullptr;
}

struct BrowserWindow {
  HWND hwnd = nullptr;
  DWORD pid = 0;
  std::wstring title_low;
  bool is_foreground = false;
};

std::vector<BrowserWindow> collect_browser_windows(const wchar_t *target_exe) {
  std::vector<BrowserWindow> out;
  if (!target_exe)
    return out;
  struct Collect {
    const wchar_t *exe;
    HWND fg;
    std::vector<BrowserWindow> *out;
  } col{target_exe, GetForegroundWindow(), &out};
  EnumWindows(
      [](HWND h, LPARAM arg) -> BOOL {
        if (!IsWindowVisible(h))
          return TRUE;
        auto &c = *reinterpret_cast<Collect *>(arg);
        DWORD pid = 0;
        if (!GetWindowThreadProcessId(h, &pid) || !pid)
          return TRUE;
        if (HANDLE proc =
                OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid)) {
          wchar_t path[1024]{};
          DWORD n = ARRAYSIZE(path);
          bool ok = QueryFullProcessImageNameW(proc, 0, path, &n) != FALSE;
          CloseHandle(proc);
          if (ok) {
            auto slash = wcsrchr(path, L'\\');
            const wchar_t *base = slash ? slash + 1 : path;
            if (!_wcsicmp(base, c.exe)) {
              wchar_t title[512]{};
              int len = GetWindowTextW(h, title, ARRAYSIZE(title));
              std::wstring low =
                  len > 0 ? lower_str(std::wstring(title, len)) : L"";
              c.out->push_back(
                  BrowserWindow{h, pid, std::move(low), h == c.fg});
            }
          }
        }
        return TRUE;
      },
      reinterpret_cast<LPARAM>(&col));
  return out;
}

int classify_browser_media(const std::wstring &app_low, bool playing,
                           const std::wstring &title_low,
                           const std::wstring &artist_low,
                           const std::wstring &album_low, bool has_album,
                           int prev_source) {
  auto target_exe = browser_exe_for_aumid(app_low);
  auto windows = collect_browser_windows(target_exe);
  const auto rem_ytm = get_remembered_tab(2);

  // 1. Inspect browser TabItems via UIA to identify the actual owning tab.
  if (!windows.empty()) {
    ComPtr<IUIAutomation> uia;
    if (SUCCEEDED(CoCreateInstance(CLSID_CUIAutomation, nullptr,
                                   CLSCTX_INPROC_SERVER,
                                   IID_PPV_ARGS(&uia))) &&
        uia) {
      VARIANT v{};
      v.vt = VT_I4;
      v.lVal = UIA_TabItemControlTypeId;
      ComPtr<IUIAutomationCondition> tab_cond;
      ComPtr<IUIAutomationCacheRequest> cache;
      if (SUCCEEDED(uia->CreatePropertyCondition(UIA_ControlTypePropertyId, v,
                                                 &tab_cond)) &&
          tab_cond && SUCCEEDED(uia->CreateCacheRequest(&cache)) && cache) {
        cache->put_TreeScope(TreeScope_Subtree);
        cache->AddProperty(UIA_NamePropertyId);
        cache->AddProperty(UIA_ControlTypePropertyId);
        cache->AddProperty(UIA_ClassNamePropertyId);
        cache->AddProperty(UIA_AutomationIdPropertyId);
        cache->AddProperty(UIA_RuntimeIdPropertyId);

        int best_score = 0;
        std::wstring best_name;
        bool best_audio = false;
        bool best_ytm = false;
        bool best_yt = false;
        bool best_rem_ytm = false;

        for (auto const &w : windows) {
          ComPtr<IUIAutomationElement> win;
          if (FAILED(uia->ElementFromHandle(w.hwnd, &win)) || !win)
            continue;
          ComPtr<IUIAutomationElementArray> tabs;
          if (FAILED(win->FindAllBuildCache(
                  TreeScope_Descendants, tab_cond.Get(), cache.Get(), &tabs)) ||
              !tabs)
            continue;
          int len = 0;
          if (FAILED(tabs->get_Length(&len)) || len <= 0)
            continue;
          const bool rem_win =
              rem_ytm.valid() && rem_ytm.hwnd == w.hwnd && rem_ytm.pid == w.pid;
          for (int t = 0; t < len; ++t) {
            ComPtr<IUIAutomationElement> tab;
            if (FAILED(tabs->GetElement(t, &tab)) || !tab)
              continue;
            BSTR name_b = nullptr;
            tab->get_CachedName(&name_b);
            auto name_low = bstr_lower(name_b);
            SysFreeString(name_b);
            if (name_low.empty())
              continue;
            bool audio =
                tab_has_audio_button(tab.Get()) || tab_has_audio_text(name_low);
            bool ytm = is_ytm_title(name_low);
            bool yt = is_plain_youtube_title(name_low);
            bool is_rem = false;
            if (rem_win && !yt) {
              auto rid = cached_runtime_id(tab.Get());
              is_rem = (rid == rem_ytm.runtime_id);
            }
            int score = 0;
            if (title_low.size() >= 3 &&
                contains_ci(name_low, title_low.c_str()))
              score += 120;
            if (audio)
              score += playing ? 100 : 30;
            if (album_low.size() >= 3 &&
                contains_ci(name_low, album_low.c_str()))
              score += 70;
            if (artist_low.size() >= 3 &&
                contains_ci(name_low, artist_low.c_str()))
              score += 40;
            if (is_rem)
              score += 50;
            if (score > best_score) {
              best_score = score;
              best_name = std::move(name_low);
              best_audio = audio;
              best_ytm = ytm;
              best_yt = yt;
              best_rem_ytm = is_rem;
            }
          }
        }
        if (best_score >= 70) {
          if (best_ytm)
            return 2;
          if (best_yt)
            return 3;
          if (best_rem_ytm &&
              (playing ? best_audio : (has_album || prev_source == 2)))
            return 2;
          if (has_album && !is_other_music_site_title(best_name))
            return 2;
          if (prev_source == 2 || prev_source == 3)
            return prev_source;
          return 4;
        }
      }
    }
  }

  // 2. Fallback when no tabs were visible (e.g. fullscreen browser video).
  for (auto const &w : windows) {
    if (title_low.size() >= 3 && contains_ci(w.title_low, title_low.c_str())) {
      if (is_ytm_title(w.title_low))
        return 2;
      if (is_plain_youtube_title(w.title_low))
        return 3;
    }
  }
  for (auto const &w : windows) {
    if (w.is_foreground) {
      if (is_ytm_title(w.title_low))
        return 2;
      if (is_plain_youtube_title(w.title_low))
        return 3;
    }
  }
  if (prev_source == 2 || prev_source == 3)
    return prev_source;
  bool any_ytm = false;
  bool any_yt = false;
  for (auto const &w : windows) {
    if (is_ytm_title(w.title_low))
      any_ytm = true;
    else if (is_plain_youtube_title(w.title_low))
      any_yt = true;
  }
  if (any_ytm && !any_yt)
    return 2;
  if (any_yt && !any_ytm)
    return 3;
  if (has_album)
    return 2;
  return 4;
}

std::atomic<bool> capture_busy{false};

void schedule_browser_tab_capture(int source, std::wstring app_id,
                                  std::wstring title, std::wstring artist,
                                  std::wstring album) {
  if (capture_busy.exchange(true))
    return;
  std::thread([source, app_id = std::move(app_id), title = std::move(title),
               artist = std::move(artist), album = std::move(album)]() noexcept {
    try {
      Sleep(350);
      auto target_exe = browser_exe_for_aumid(lower_str(app_id));
      auto windows = collect_browser_windows(target_exe);
      if (!windows.empty()) {
        std::vector<HWND> hwnds;
        std::vector<DWORD> pids;
        hwnds.reserve(windows.size());
        pids.reserve(windows.size());
        for (auto const &w : windows) {
          hwnds.push_back(w.hwnd);
          pids.push_back(w.pid);
        }
        MtaScope mta;
        ComPtr<IUIAutomation> uia;
        if ((SUCCEEDED(mta.hr) || mta.hr == RPC_E_CHANGED_MODE) &&
            SUCCEEDED(CoCreateInstance(CLSID_CUIAutomation, nullptr,
                                       CLSCTX_INPROC_SERVER,
                                       IID_PPV_ARGS(&uia))) &&
            uia) {
          RememberedTab none{};
          auto match = find_best_browser_tab(
              uia.Get(), hwnds.data(), pids.data(), hwnds.size(), source, true,
              trim_ws(lower_str(title)), trim_ws(lower_str(artist)),
              trim_ws(lower_str(album)), none);
          if (match.tab && match.live_score >= 120 &&
              !match.runtime_id.empty()) {
            set_remembered_tab(
                source,
                RememberedTab{match.hwnd, match.pid, match.runtime_id});
          }
        }
      }
    } catch (...) {
    }
    capture_busy.store(false);
  }).detach();
}
} // namespace

extern "C" bool tb_focus_media_tab(const HWND *hwnds, const DWORD *pids,
                                   size_t count, int source, bool playing,
                                   PCWSTR title, PCWSTR artist,
                                   PCWSTR album) noexcept try {
  if (!hwnds || !pids || !count)
    return false;
  MtaScope mta;
  if (FAILED(mta.hr) && mta.hr != RPC_E_CHANGED_MODE)
    return false;
  ComPtr<IUIAutomation> uia;
  if (FAILED(CoCreateInstance(CLSID_CUIAutomation, nullptr,
                              CLSCTX_INPROC_SERVER, IID_PPV_ARGS(&uia))) ||
      !uia)
    return false;

  const auto title_low = trim_ws(lower_str(title ? title : L""));
  const auto artist_low = trim_ws(lower_str(artist ? artist : L""));
  const auto album_low = trim_ws(lower_str(album ? album : L""));
  const auto remembered = get_remembered_tab(source);

  auto best = find_best_browser_tab(uia.Get(), hwnds, pids, count, source,
                                    playing, title_low, artist_low, album_low,
                                    remembered);

  const int threshold = playing ? 60 : 80;
  if (!best.tab || best.total_score < threshold)
    return false;

  if (best.live_score >= 120 && !best.runtime_id.empty()) {
    set_remembered_tab(source,
                       RememberedTab{best.hwnd, best.pid, best.runtime_id});
  }

  if (IsIconic(best.hwnd)) {
    tb_action(best.hwnd, best.pid, 0);
    if (!select_tab_element(best.tab.Get())) {
      Sleep(60);
      select_tab_element(best.tab.Get());
    }
  } else {
    select_tab_element(best.tab.Get());
    tb_action(best.hwnd, best.pid, 0);
  }
  return true;
} catch (...) {
  return false;
}
