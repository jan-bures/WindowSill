//! The UI owns exactly one immutable view per visible source. Each subscription
//! owns its own mailbox. Revocation drops the mailbox, including queued results.
pub mod graph;
pub mod http;
pub mod oauth;
pub mod photos;
mod remote;
pub use remote::web_destination;
pub mod spotify;
pub mod store;
pub mod todo;
mod todo_replica;
pub mod weather;

use crate::{
    State,
    attention::Attention,
    board::{AdapterBinding, AppTile, TileSize},
    windows::Entry,
};
use rune::{Pixels, Tx, Waker};
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

pub const SPOTIFY: &str = "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify";
pub const PHOTOS: &str = "Microsoft.Windows.Photos_8wekyb3d8bbwe!App";
pub const WEATHER: &str = "Microsoft.BingWeather_8wekyb3d8bbwe!App";
pub const MAIL: &str =
    "microsoft.windowscommunicationsapps_8wekyb3d8bbwe!microsoft.windowslive.mail";
pub const CALENDAR: &str =
    "microsoft.windowscommunicationsapps_8wekyb3d8bbwe!microsoft.windowslive.calendar";
pub const OUTLOOK: &str = "Microsoft.OutlookForWindows_8wekyb3d8bbwe!Microsoft.OutlookforWindows";
pub fn supports(entry: &Entry, provider: &str) -> bool {
    match supported(entry) {
        Some("Outlook") => matches!(provider, "Mail" | "Calendar"),
        Some(p) => p == provider,
        None => false,
    }
}
pub const YOUTUBE_MUSIC_CRX: &str = "cinhimbnkkaeohfgghhklpknlkffjgod";
pub const YOUTUBE_CRX: &str = "agimnkijcaahngcdmfeangaknmldooml";

fn is_youtube_music_entry(entry: &Entry) -> bool {
    let id = entry.identity.to_ascii_lowercase();
    let path = entry.path.to_ascii_lowercase();
    if id.contains(YOUTUBE_MUSIC_CRX) || path.contains(YOUTUBE_MUSIC_CRX) {
        return true;
    }
    if matches!(entry.kind, 0 | 1) {
        let exe = entry
            .identity
            .split('\n')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        if exe.ends_with(r"\youtube-music.exe")
            || exe.ends_with(r"\youtubemusic.exe")
            || exe.ends_with(r"\youtube music.exe")
            || exe.ends_with(r"\ytmdesktop.exe")
            || exe.ends_with(r"\pear-desktop.exe")
        {
            return true;
        }
    }
    entry.kind == 2
        && entry.identity == entry.path
        && (id.contains("youtube-music")
            || id.contains("youtubemusic")
            || id.contains("ytmdesktop")
            || id.contains("pear-desktop"))
}

pub fn supported(entry: &Entry) -> Option<&'static str> {
    if crate::catalog::is_teams(&entry.identity) {
        return None;
    }
    if is_youtube_music_entry(entry) {
        return Some("YouTubeMusic");
    }
    if matches!(entry.kind, 0 | 1) {
        let path = entry.identity.split('\n').next()?;
        let target = path.to_ascii_lowercase();
        if target.ends_with(r"\todo-desktop.exe") {
            return Some("ToDo");
        }
        if target.ends_with(r"\outlook.exe") {
            return Some("Outlook");
        }
    }
    if entry.kind != 2 || entry.identity != entry.path {
        return None;
    }
    [
        (SPOTIFY, "Spotify"),
        (PHOTOS, "Photos"),
        (WEATHER, "Weather"),
        (MAIL, "Mail"),
        (CALENDAR, "Calendar"),
        (OUTLOOK, "Outlook"),
    ]
    .into_iter()
    .find_map(|(id, name)| entry.identity.eq_ignore_ascii_case(id).then_some(name))
}

pub fn reconcile(board: &mut crate::board::BoardState, apps: &[crate::App]) {
    let entries: HashMap<_, _> = apps.iter().map(|a| (&a.key, &a.source)).collect();
    for tile in board.all_apps_mut() {
        let Some(entry) = entries.get(&tile.key) else {
            continue;
        }; // unresolved recovery pin
        let kind = supported(entry);
        if tile
            .adapter
            .parts()
            .is_some_and(|(p, _)| !supports(entry, p))
        {
            tile.adapter = AdapterBinding::None;
        }
        if kind.is_none() && matches!(tile.size, TileSize::Wide | TileSize::Large) {
            tile.size = TileSize::Medium;
        }
        if !tile.live_disabled && tile.adapter == AdapterBinding::None {
            let make: fn(String) -> AdapterBinding = match kind {
                Some("Spotify") => AdapterBinding::Spotify,
                Some("YouTubeMusic") => AdapterBinding::YouTubeMusic,
                Some("Photos") => AdapterBinding::Photos,
                Some("Weather") => AdapterBinding::Weather,
                Some("ToDo") => AdapterBinding::ToDo,
                _ => continue,
            };
            if let Some(id) = store::new_id() {
                tile.adapter = make(format!("auto-{id}"));
            }
        }
    }
}

// Defaults need no grant writes. Explicitly selected sources never silently
// fall back to another private source when a protected grant is unavailable.
pub fn options(store: &store::Store, key: &AdapterBinding) -> Option<Value> {
    let (p, id) = key.parts()?;
    if p == "NowPlaying" {
        return Some(serde_json::json!({"provider":p}));
    }
    if let Some(g) = store.get(id) {
        return (g["provider"] == p).then_some(g);
    }
    if !id.starts_with("auto-") {
        return None;
    }
    Some(match p {
        "Weather" => weather::default_grant(),
        "ToDo" => serde_json::json!({"provider":p,"view_id":"my_day","show_titles":true}),
        "Photos" | "Spotify" | "YouTubeMusic" => serde_json::json!({"provider":p}),
        _ => return None,
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
#[allow(dead_code)] // Fixed vocabulary shared with future grant types.
pub enum TileAction {
    OpenApp,
    SpotifySave,
    SpotifyUnsave,
    SpotifySeek(f32),
    OpenWeb,
    OpenForecast,
    SpotifyPlay,
    SpotifyPause,
    SpotifyPrevious,
    SpotifyNext,
    PhotoOpenCurrent,
    PhotoNext,
    PhotoOpenFolder,
    RefreshTile,
}
#[derive(Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum Status {
    Inactive,
    Active,
    Stale,
    Error {
        message: &'static str,
        retry_eligible: bool,
    },
    Locked,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum MediaSource {
    #[default]
    Spotify,
    YouTubeMusic,
    YouTube,
    Browser,
}
impl MediaSource {
    pub fn label(self) -> &'static str {
        match self {
            Self::Spotify => "Spotify",
            Self::YouTubeMusic => "YouTube Music",
            Self::YouTube => "YouTube",
            Self::Browser => "Browser",
        }
    }
    pub fn display_label(self, source_app: &str) -> &'static str {
        match self {
            Self::Browser => {
                let low = source_app.trim().to_ascii_lowercase();
                if low == "msedge"
                    || low.starts_with("msedge.")
                    || low == "microsoftedge"
                    || low.starts_with("microsoftedge.")
                    || low.starts_with("microsoft.microsoftedge")
                {
                    "Microsoft Edge"
                } else if low == "chrome" || low.starts_with("chrome.") {
                    "Chrome"
                } else if low.starts_with("brave") {
                    "Brave"
                } else if low.starts_with("firefox") {
                    "Firefox"
                } else if low.starts_with("opera") {
                    "Opera"
                } else if low.starts_with("vivaldi") {
                    "Vivaldi"
                } else if low.starts_with("arc") {
                    "Arc"
                } else {
                    "Browser"
                }
            }
            _ => self.label(),
        }
    }
}
#[derive(Clone)]
#[allow(dead_code)]
pub enum LivePayload {
    Empty,
    Spotify {
        source: MediaSource,
        source_app: String,
        playing: bool,
        title: String,
        artist: String,
        album: String,
        saved: Option<bool>,
        can_seek: bool,
        duration_ms: u64,
        position_ms: u64,
        track: Instant,
    },
    Photos {
        still: bool,
    },
    Weather(weather::Forecast),
    Mail(u32),
    Calendar(Vec<graph::Event>),
    ToDo(todo::Summary),
}
#[derive(Clone)]
pub struct TileSnapshot {
    pub binding_id: String,
    pub provider: &'static str,
    pub generation: u64,
    pub account: Option<String>,
    pub subject_id: Option<String>,
    pub views: Vec<(String, String)>,
    pub messages: Vec<graph::MailMessage>,
    pub next: Option<Instant>,
    pub source_time: Option<u64>,
    pub checked_at: Instant,
    pub expires_at: Instant,
    pub status: Status,
    pub payload: LivePayload,
    pub artwork: Option<Pixels>,
    pub actions: Vec<TileAction>,
}
impl TileSnapshot {
    fn empty(binding: &AdapterBinding, generation: u64, status: Status) -> Self {
        let (provider, id) = binding.parts().unwrap();
        let now = Instant::now();
        Self {
            provider,
            binding_id: id.into(),
            generation,
            account: None,
            subject_id: None,
            views: vec![],
            messages: vec![],
            next: None,
            source_time: None,
            checked_at: now,
            expires_at: now + Duration::from_secs(40),
            status,
            payload: LivePayload::Empty,
            artwork: None,
            actions: vec![],
        }
    }
    fn clear(&mut self, status: Status) {
        self.status = status;
        self.next = None;
        self.payload = LivePayload::Empty;
        self.views.clear();
        self.messages.clear();
        self.artwork = None;
        self.source_time = None;
        self.actions.clear();
        if self.provider == "ToDo" {
            self.actions
                .extend([TileAction::OpenApp, TileAction::RefreshTile]);
        }
    }
    fn fail(&mut self, now: Instant, transient: bool) {
        let status = Status::Error {
            message: "Update failed",
            retry_eligible: true,
        };
        if transient && now < self.expires_at && !matches!(self.payload, LivePayload::Empty) {
            self.status = status;
            self.actions.clear();
        } else {
            self.clear(status)
        }
    }
    fn expire(&mut self, now: Instant) -> bool {
        let outside_window = matches!(&self.payload,LivePayload::Weather(f) if crate::catalog::now()>=f.valid_until)
            || self.provider == "ToDo"
                && self
                    .source_time
                    .is_some_and(|at| !todo::fresh(at, crate::catalog::now()));
        if (outside_window || now >= self.expires_at) && !matches!(self.payload, LivePayload::Empty)
        {
            self.clear(Status::Stale);
            true
        } else {
            false
        }
    }
    pub fn warning(&self) -> Option<String> {
        match self.status {
            Status::Error { message, .. } if !matches!(self.payload, LivePayload::Empty) => {
                Some(format!(
                    "{message} · {}m ago",
                    self.checked_at.elapsed().as_secs() / 60
                ))
            }
            Status::Error { message, .. } => Some(message.into()),
            Status::Stale => Some("Update expired".into()),
            _ => None,
        }
    }
}

pub(super) fn pixels(packed: i32, mut bytes: Vec<u8>) -> Option<Pixels> {
    let (w, h) = (packed as u32 >> 16, packed as u32 & 65535);
    if w == 0 || h == 0 || w > 512 || h > 512 {
        return None;
    }
    bytes.truncate((w * h * 4) as usize);
    Some(Pixels::from_rgba(w, h, bytes))
}
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Detail {
    Still,
    Compact,
    Full,
}
#[derive(Clone, PartialEq, Eq)]
struct Demand {
    calendar_range: Option<(u64, u64)>,
    detail: Detail,
    reduced: bool,
    views: Vec<(String, TileSize)>,
}

enum Update {
    Replace(TileSnapshot),
    // A timeline/playback-only change never needs another thumbnail decode.
    Playback(TileSnapshot),
    Validated(Instant),
    Failed { transient: bool },
    ActionFailed,
    SignIn,
}
struct Worker {
    http: Arc<dyn http::HttpClient + Send + Sync>,
    gate: Arc<remote::Gate>,
    simulated: bool,
    key: AdapterBinding,
    generation: u64,
    demand: Demand,
    commands: mpsc::Receiver<(TileAction, Instant)>,
    output: mpsc::Sender<Update>,
    wake: Waker,
    cancel: Arc<AtomicBool>,
}
impl Worker {
    fn snapshot(&self, status: Status) -> TileSnapshot {
        TileSnapshot::empty(&self.key, self.generation, status)
    }
    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Acquire)
    }
    fn publish(&self, value: Update) {
        if !self.cancelled() && self.output.send(value).is_ok() {
            (self.wake)()
        }
    }
    fn run(self, store: store::Store, fake: Option<spotify::Fake>) {
        if matches!(self.key, AdapterBinding::ToDo(_)) {
            return todo::run(&self, &store);
        }
        let grant = options(&store, &self.key);
        if self.cancelled() {
            return;
        }
        let Some(g) = grant else {
            self.publish(Update::Failed { transient: false });
            return;
        };
        match &self.key {
            AdapterBinding::Spotify(_)
            | AdapterBinding::YouTubeMusic(_)
            | AdapterBinding::NowPlaying(_)
                if (self.simulated || cfg!(test)) && fake.is_none() => {}
            AdapterBinding::Spotify(_) => {
                spotify::run(&self, fake, &store, g, spotify::MediaFilter::Spotify)
            }
            AdapterBinding::YouTubeMusic(_) => {
                spotify::run(&self, fake, &store, g, spotify::MediaFilter::YouTubeMusic)
            }
            AdapterBinding::NowPlaying(_) => {
                spotify::run(&self, fake, &store, g, spotify::MediaFilter::Any)
            }
            AdapterBinding::Photos(_) => crate::windows::in_apartment(|| photos::run(&self, &g)),
            _ => remote::run(&self, &store, g),
        }
    }
}
struct Slot {
    demand: Demand,
    view: TileSnapshot,
    commands: mpsc::SyncSender<(TileAction, Instant)>,
    updates: mpsc::Receiver<Update>,
    cancel: Arc<AtomicBool>,
}
impl Drop for Slot {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release)
    }
}

pub struct Live {
    pub scrub: Option<(String, Instant, f32)>,
    pub hover_seek: Option<String>,
    second: u64,
    pub http: Arc<dyn http::HttpClient + Send + Sync>,
    gates: HashMap<AdapterBinding, Arc<remote::Gate>>,
    minute: u64,
    countdown_due: u64,
    pub setup_retry: HashMap<&'static str, Instant>,
    pub simulated: bool,
    pub store: store::Store,
    pub wake: Option<Waker>,
    pub reduced: std::cell::Cell<bool>,
    pub locked: bool,
    pub picker: Option<(String, mpsc::Receiver<Result<Option<Value>, ()>>)>,
    slots: HashMap<AdapterBinding, Slot>,
    pub blocked: HashSet<AdapterBinding>,
    generation: u64,
    pub fake: Option<spotify::Fake>,
}
impl Live {
    pub fn new(path: Option<std::path::PathBuf>) -> Self {
        Self {
            scrub: None,
            hover_seek: None,
            second: 0,
            http: Arc::new(http::Native),
            simulated: false,
            minute: 0,
            countdown_due: 0,
            setup_retry: HashMap::new(),
            gates: HashMap::new(),
            store: store::Store(path.map(|p| p.with_file_name("grants.bin"))),
            wake: None,
            reduced: false.into(),
            locked: false,
            picker: None,
            slots: HashMap::new(),
            blocked: HashSet::new(),
            generation: 0,
            fake: None,
        }
    }
    pub fn todo_views(&self, tile: &AppTile) -> Option<&TileSnapshot> {
        let v = &self.slots.get(&tile.adapter)?.view;
        (!self.locked && !tile.live_disabled && v.provider == "ToDo").then_some(v)
    }
    pub fn widget(&self, tile: &AppTile) -> Option<&TileSnapshot> {
        let slot = self.slots.get(&tile.adapter)?;
        (!self.locked && !tile.live_disabled && !self.blocked.contains(&tile.adapter))
            .then_some(&slot.view)
    }
    pub fn view(&self, tile: &AppTile) -> Option<&TileSnapshot> {
        let slot = self.slots.get(&tile.adapter)?;
        if self.locked
            || tile.live_disabled
            || !slot
                .demand
                .views
                .iter()
                .any(|(id, size)| *id == tile.instance_id && *size == tile.size)
        {
            return None;
        }
        let view = &slot.view;
        if tile.size == TileSize::Small
            && !matches!(
                view.payload,
                LivePayload::Photos { still: true } | LivePayload::Spotify { .. }
            )
        {
            return None;
        }
        Some(view)
    }
    pub fn now_playing(&self) -> Option<(&AdapterBinding, &TileSnapshot)> {
        if self.locked {
            return None;
        }
        self.slots.iter().find_map(|(k, slot)| {
            if matches!(k, AdapterBinding::NowPlaying(_))
                && slot.view.status == Status::Active
                && matches!(
                    &slot.view.payload,
                    LivePayload::Spotify { title, .. } if !title.trim().is_empty()
                )
            {
                Some((k, &slot.view))
            } else {
                None
            }
        })
    }
    pub fn disconnect(&mut self, key: &AdapterBinding) {
        self.gates.remove(key);
        self.invalidate(key)
    }
    pub fn invalidate(&mut self, key: &AdapterBinding) {
        self.slots.remove(key);
    }
    pub fn invoke(
        &self,
        key: &AdapterBinding,
        generation: u64,
        checked_at: Instant,
        action: TileAction,
    ) -> bool {
        let Some(slot) = self.slots.get(key) else {
            return false;
        };
        !self.locked
            && slot.view.generation == generation
            && (slot.view.expires_at > Instant::now()
                || slot.view.provider == "ToDo" && action == TileAction::RefreshTile)
            && slot.view.checked_at == checked_at
            && slot.view.actions.contains(&action)
            && slot.commands.try_send((action, checked_at)).is_ok()
    }
    pub fn media_action(
        &mut self,
        key: &AdapterBinding,
        generation: u64,
        track: Instant,
        action: TileAction,
    ) -> bool {
        let Some(slot) = self.slots.get_mut(key) else {
            return false;
        };
        let v = &mut slot.view;
        let LivePayload::Spotify {
            track: current,
            saved,
            can_seek,
            duration_ms,
            position_ms,
            ..
        } = &mut v.payload
        else {
            return false;
        };
        if self.locked
            || generation != v.generation
            || track != *current
            || Instant::now() >= v.expires_at
            || v.status != Status::Active
        {
            return false;
        }
        let seek = matches!(action,TileAction::SpotifySeek(r) if *can_seek && r.is_finite());
        if !seek && !v.actions.contains(&action) {
            return false;
        }
        if slot.commands.try_send((action, v.checked_at)).is_err() {
            return false;
        }
        match action {
            TileAction::SpotifySeek(r) => {
                *position_ms = (*duration_ms as f64 * r.clamp(0., 1.) as f64).round() as u64;
                v.checked_at = Instant::now();
            }
            TileAction::SpotifySave | TileAction::SpotifyUnsave => {
                *saved = Some(action == TileAction::SpotifySave);
                v.actions.retain(|a| *a != action);
            }
            _ => {}
        }
        true
    }
    fn subscribe(&mut self, key: AdapterBinding, demand: Demand, wake: Waker) {
        self.generation = self.generation.wrapping_add(1);
        let (tx, commands) = mpsc::sync_channel(1);
        let (output, updates) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let worker = Worker {
            http: self.http.clone(),
            simulated: self.simulated,
            gate: self.gates.entry(key.clone()).or_default().clone(),
            key: key.clone(),
            generation: self.generation,
            demand: demand.clone(),
            commands,
            output,
            wake,
            cancel: cancel.clone(),
        };
        let view = worker.snapshot(Status::Inactive);
        let store = self.store.clone();
        let fake = matches!(
            key,
            AdapterBinding::Spotify(_) | AdapterBinding::YouTubeMusic(_)
        )
        .then(|| self.fake.clone())
        .flatten();
        self.slots.insert(
            key,
            Slot {
                demand,
                view,
                commands: tx,
                updates,
                cancel,
            },
        );
        std::thread::spawn(move || worker.run(store, fake));
    }
    fn poll(
        &mut self,
        requests: HashMap<AdapterBinding, Demand>,
        attention: &mut Attention,
        tx: &mut Tx,
        notice: &mut Option<String>,
    ) -> bool {
        let now = Instant::now();
        let before = self.slots.len();
        self.slots.retain(|key, slot| {
            let keep = requests.get(key) == Some(&slot.demand);
            if !keep {
                attention.remove(slot.view.provider, &slot.view.binding_id);
            }
            keep
        });
        let wall = crate::catalog::now();
        let second_tick = self.second != wall;
        self.second = wall;
        let minute = wall / 60;
        let countdown = wall >= self.countdown_due;
        self.countdown_due = u64::MAX;
        let tick = minute != self.minute;
        self.minute = minute;
        let mut dirty = self.slots.len() != before;
        for (key, demand) in requests {
            if !self.slots.contains_key(&key)
                && let Some(wake) = self.wake.clone()
            {
                self.subscribe(key, demand, wake);
            }
        }
        for slot in self.slots.values_mut() {
            let view = &mut slot.view;
            while let Ok(update) = slot.updates.try_recv() {
                dirty = true;
                match update {
                    Update::Replace(new) => {
                        if new.provider == "ToDo" {
                            todo::publish(&new, attention);
                        }
                        if let Some(account) = &new.account {
                            use crate::attention::{AttentionRecord, AttentionState};
                            let state = match new.payload {
                                LivePayload::Mail(0) => AttentionState::Clear,
                                LivePayload::Mail(n) => AttentionState::Count(n),
                                _ => AttentionState::Unknown,
                            };
                            attention.inbox(
                                &new.binding_id,
                                account,
                                AttentionRecord {
                                    state,
                                    checked_at: if state == AttentionState::Unknown {
                                        Instant::now()
                                    } else {
                                        new.checked_at
                                    },
                                    expires_at: new.expires_at,
                                    disclosure_allowed: true,
                                },
                            );
                        }
                        *view = new
                    }
                    Update::SignIn => *notice = Some("Sign in again for Spotify Save".into()),
                    Update::Playback(mut new) => {
                        if let (
                            LivePayload::Spotify {
                                title,
                                artist,
                                album,
                                source_app,
                                ..
                            },
                            LivePayload::Spotify {
                                title: t,
                                artist: a,
                                album: al,
                                source_app: sa,
                                ..
                            },
                        ) = (&mut new.payload, &view.payload)
                        {
                            *title = t.clone();
                            *artist = a.clone();
                            *album = al.clone();
                            if source_app.is_empty() {
                                *source_app = sa.clone();
                            }
                            new.artwork = view.artwork.clone();
                        }
                        *view = new;
                    }
                    Update::Validated(at) => {
                        if view.status == Status::Active {
                            view.checked_at = at;
                            view.expires_at = at + Duration::from_secs(40);
                            if view.provider == "ToDo" {
                                todo::publish(view, attention);
                            }
                        }
                    }
                    Update::Failed { transient } => view.fail(now, transient),
                    Update::ActionFailed => {
                        *notice = Some("Couldn’t complete the tile action".into())
                    }
                }
            }
            if view.expire(now) {
                dirty = true;
                if view.provider == "ToDo" {
                    todo::publish(view, attention);
                }
            }
            if let LivePayload::Spotify {
                playing: true,
                duration_ms,
                position_ms,
                ..
            } = &view.payload
                && duration_ms > position_ms
            {
                dirty |= second_tick;
                tx.wake_after(Duration::from_secs(1));
            }
            if let LivePayload::Calendar(events) = &view.payload {
                dirty |= countdown;
                if let Some(at) = graph::next_display(events, wall) {
                    self.countdown_due = self.countdown_due.min(at);
                    tx.wake_after(Duration::from_secs(at - wall));
                }
            }
            if matches!(view.provider, "Weather" | "Calendar" | "Mail" | "ToDo") {
                dirty |= tick;
            }
            if view.status != Status::Active && !matches!(view.provider, "Mail" | "ToDo") {
                attention.remove(view.provider, &view.binding_id)
            }
            if !matches!(view.payload, LivePayload::Empty) {
                tx.wake_after(view.expires_at.saturating_duration_since(now))
            }
        }
        dirty
    }
}
impl State {
    pub fn on_session_lock(&mut self) {
        self.live.scrub = None;
        self.live.hover_seek = None;
        self.live.locked = true;
        self.shell.dismiss();
        self.shell.right.reset();
        self.phone = Default::default();
        self.fold = Default::default();
        self.fly = Default::default();
        self.editor.setup = None;
        self.live.slots.clear();
        self.live.picker = None;
        self.panel = None;
        self.attention = Attention::default();
    }
    pub fn on_session_unlock(&mut self) {
        self.live.locked = false;
        self.start_phone();
    }
    fn requests(&self) -> HashMap<AdapterBinding, Demand> {
        let mut requests = HashMap::new();
        if self.live.locked || self.loading || !self.home() || self.live.wake.is_none() {
            return requests;
        }
        let [vx, vy, vw, vh] = self.editor.viewport.get();
        for parent in [None, self.editor.open.as_deref()]
            .into_iter()
            .take(1 + usize::from(self.editor.open.is_some()))
        {
            let [x, y, _, _] = if parent.is_some() {
                self.editor.children.get()
            } else {
                self.editor.root.get()
            };
            let cells: Vec<_> = if parent.is_some() {
                self.prefs
                    .grid(parent, self.cols())
                    .into_iter()
                    .map(|p| {
                        let top = crate::board::STEP * f32::from(p.anchor.1);
                        (p, top)
                    })
                    .collect()
            } else {
                self.sections(self.cols())
                    .iter()
                    .flat_map(|r| r.grid.iter().map(|p| (p.clone(), r.y(p.anchor.1))))
                    .collect()
            };
            for (p, offset) in cells {
                let folder = self.prefs.folder(&p.instance_id);
                if folder.is_some() && self.editor.open.as_deref() == Some(&p.instance_id) {
                    continue;
                }
                let tiles = if let Some(f) = folder {
                    f.children.as_slice()
                } else if let Some(a) = self.prefs.app(&p.instance_id) {
                    std::slice::from_ref(a)
                } else {
                    continue;
                };
                for tile in tiles {
                    if folder.is_some()
                        && (!matches!(
                            tile.adapter,
                            AdapterBinding::Mail(_) | AdapterBinding::ToDo(_)
                        ) || tile.badge_mode == crate::board::BadgeMode::Hidden)
                    {
                        continue;
                    }
                    let Some((provider, _)) = tile.adapter.parts() else {
                        continue;
                    };
                    if tile.live_disabled || self.live.blocked.contains(&tile.adapter) {
                        continue;
                    }
                    let Some(i) = self.app_index(&tile.key) else {
                        continue;
                    };
                    if !supports(&self.apps[i].source, provider) {
                        continue;
                    }
                    let (w, h) = p.size.pixels();
                    let left =
                        x + if parent.is_some() {
                            0.
                        } else {
                            crate::board::inset(vw)
                        } + crate::board::STEP * f32::from(p.anchor.0);
                    let top = y + offset;
                    if vw <= 0.
                        || vh <= 0.
                        || left + w <= vx
                        || top + h <= vy
                        || left >= vx + vw
                        || top >= vy + vh
                    {
                        continue;
                    }
                    let detail = if folder.is_some() {
                        Detail::Still
                    } else {
                        match p.size {
                            TileSize::Small
                                if matches!(provider, "Mail" | "ToDo")
                                    && tile.badge_mode != crate::board::BadgeMode::Hidden =>
                            {
                                Detail::Still
                            }
                            TileSize::Small
                                if matches!(
                                    provider,
                                    "Photos" | "Spotify" | "YouTubeMusic" | "ToDo"
                                ) =>
                            {
                                Detail::Still
                            }
                            TileSize::Small => continue,
                            TileSize::Medium => Detail::Compact,
                            _ => Detail::Full,
                        }
                    };
                    let demand = requests
                        .entry(tile.adapter.clone())
                        .or_insert_with(|| Demand {
                            calendar_range: None,
                            detail,
                            reduced: self.live.reduced.get(),
                            views: Vec::new(),
                        });
                    demand.detail = demand.detail.max(detail);
                    if folder.is_none() {
                        demand.views.push((p.instance_id.clone(), p.size));
                    }
                }
            }
        }
        requests
    }
    pub fn poll_live(&mut self, tx: &mut Tx) -> bool {
        let mut dirty = self.poll_picker(tx) | self.poll_setup(tx);
        let taskbar_music = self.shell.enabled
            && !self.live.locked
            && !self.loading
            && self.live.wake.is_some()
            && self
                .prefs
                .taskbar
                .layout
                .contains(crate::taskbar::TaskbarModule::NowPlaying);
        if self.live.slots.is_empty()
            && !taskbar_music
            && !self.prefs.apps().any(|a| a.adapter.parts().is_some())
        {
            return dirty;
        }
        let mut requests = if tx.window_visible() {
            self.requests()
        } else {
            HashMap::new()
        };
        // Keep taskbar sources alive even while Start is hidden or the tile is offscreen.
        if self.shell.enabled && !self.live.locked && !self.loading && self.live.wake.is_some() {
            use crate::taskbar::TaskbarModule::*;
            if self.prefs.taskbar.layout.contains(NowPlaying) {
                requests
                    .entry(AdapterBinding::NowPlaying("taskbar".into()))
                    .or_insert_with(|| Demand {
                        calendar_range: None,
                        detail: Detail::Compact,
                        reduced: true,
                        views: vec![],
                    });
            }
            for (enabled, provider) in [
                (self.prefs.taskbar.layout.contains(Weather), "Weather"),
                (self.prefs.taskbar.layout.contains(NowPlaying), "Spotify"),
                (
                    self.prefs.taskbar.layout.contains(NowPlaying),
                    "YouTubeMusic",
                ),
                (
                    self.shell
                        .popup
                        .as_ref()
                        .is_some_and(|p| p.kind == crate::taskbar::Surface::Calendar),
                    "Calendar",
                ),
            ] {
                if enabled
                    && let Some(tile) = self.prefs.apps().find(|tile| {
                        tile.adapter
                            .parts()
                            .is_some_and(|(name, _)| name == provider)
                            && !tile.live_disabled
                            && !self.live.blocked.contains(&tile.adapter)
                            && self
                                .app_index(&tile.key)
                                .is_some_and(|i| supports(&self.apps[i].source, provider))
                    })
                {
                    let d = requests
                        .entry(tile.adapter.clone())
                        .or_insert_with(|| Demand {
                            calendar_range: None,
                            detail: Detail::Compact,
                            reduced: true,
                            views: vec![],
                        });
                    if provider == "Calendar" {
                        // UTC padding covers local offsets and DST on both edges.
                        let first = self
                            .shell
                            .right
                            .selected
                            .unwrap_or_else(|| self.today())
                            .grid()[0];
                        let start = http::timestamp(&format!(
                            "{:04}-{:02}-{:02}T00:00:00Z",
                            first.0, first.1, first.2
                        ));
                        d.calendar_range = start.map(|v| (v.saturating_sub(86400), v + 43 * 86400));
                    }
                    d.detail = d.detail.max(Detail::Compact);
                    let view = (tile.instance_id.clone(), tile.size);
                    if !d.views.contains(&view) {
                        d.views.push(view)
                    }
                }
            }
        }
        if self.home() && !self.live.locked && tx.window_visible() {
            // Layout and scrolling publish their drawn rectangles after poll.
            tx.wake_after(Duration::from_millis(300));
        }
        dirty |= self
            .live
            .poll(requests, &mut self.attention, tx, &mut self.notice);
        dirty
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn active() -> TileSnapshot {
        let mut v = TileSnapshot::empty(&AdapterBinding::Spotify("x".into()), 1, Status::Active);
        v.artwork = Some(Pixels::default());
        v.payload = LivePayload::Spotify {
            source: MediaSource::Spotify,
            source_app: SPOTIFY.into(),
            playing: true,
            title: "test".into(),
            artist: String::new(),
            album: String::new(),
            saved: None,
            can_seek: false,
            duration_ms: 0,
            position_ms: 0,
            track: Instant::now(),
        };
        v.actions.push(TileAction::SpotifyPause);
        v
    }
    #[test]
    fn lock_revokes_queued_results_actions_and_marks() {
        use crate::attention::{AttentionKey, AttentionRecord, AttentionState};
        let mut s = State::new(crate::Prefs::default(), true);
        let mut a = AppTile::plain("0123456789abcdef".into(), 0);
        a.size = TileSize::Wide;
        a.adapter = AdapterBinding::Spotify("x".into());
        let (commands, _) = mpsc::sync_channel(1);
        let (output, updates) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        s.live.slots.insert(
            a.adapter.clone(),
            Slot {
                demand: Demand {
                    calendar_range: None,
                    detail: Detail::Full,
                    reduced: false,
                    views: vec![(a.instance_id.clone(), a.size)],
                },
                view: active(),
                commands,
                updates,
                cancel: cancel.clone(),
            },
        );
        let now = Instant::now();
        s.attention.publish(
            AttentionKey {
                provider: "Spotify".into(),
                binding_id: "x".into(),
                subject_id: "sample".into(),
            },
            AttentionRecord {
                state: AttentionState::Attention,
                checked_at: now,
                expires_at: now + Duration::from_secs(60),
                disclosure_allowed: true,
            },
        );
        assert!(s.attention.mark(&a, now).is_some());
        assert!(s.live.view(&a).unwrap().artwork.is_some());
        output.send(Update::Replace(active())).unwrap();
        s.on_session_lock();
        assert!(s.live.slots.is_empty() && s.live.locked && cancel.load(Ordering::Acquire));
        assert!(output.send(Update::Replace(active())).is_err());
        assert!(s.attention.mark(&a, now).is_none());
        s.on_session_unlock();
        assert!(s.live.view(&a).is_none());
        assert!(!s.live.invoke(&a.adapter, 1, now, TileAction::SpotifyPause));
    }
    #[test]
    fn transient_error_retains_only_permitted_view_until_deadline() {
        let mut v = active();
        v.fail(Instant::now(), true);
        assert!(
            v.actions.is_empty()
                && v.artwork.is_some()
                && v.warning().unwrap().contains("Update failed")
        );
        assert!(v.expire(v.expires_at));
        assert!(matches!(v.payload, LivePayload::Empty) && v.artwork.is_none());
        let mut v = active();
        v.fail(Instant::now(), false);
        assert!(v.artwork.is_none() && v.actions.is_empty());
    }
    #[test]
    fn shared_demand_tracks_size_and_visibility() {
        let mut s = State::new(crate::Prefs::default(), true);
        s.loading = false;
        s.live.wake = Some(Arc::new(|| {}));
        s.editor.viewport.set([0., 0., 690., 260.]);
        s.editor.root.set([0., 0., 690., 260.]);
        let key = AdapterBinding::Spotify("shared".into());
        for (i, size) in [TileSize::Small, TileSize::Medium, TileSize::Wide]
            .into_iter()
            .enumerate()
        {
            let mut app = crate::App::new(Entry {
                aliases: vec![],
                kind: 2,
                name: "Sample".into(),
                identity: SPOTIFY.into(),
                path: SPOTIFY.into(),
            });
            app.key = format!("{i:016x}");
            let mut a = AppTile::plain(app.key.clone(), i);
            a.size = size;
            a.adapter = key.clone();
            s.prefs
                .first_items_mut()
                .push(crate::board::BoardItem::App(a));
            s.apps.push(app);
        }
        let requests = s.requests();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[&key].views.len(), 3);
        assert!(requests[&key].detail == Detail::Full);
        s.editor.viewport.set([0., 0., 226., 110.]);
        assert!(s.requests()[&key].detail == Detail::Compact);
        s.editor.viewport.set([0., 0., 52., 52.]);
        assert!(s.requests()[&key].detail == Detail::Still);
        s.editor.viewport.set([0., 0., 690., 260.]);
        s.editor.root.set([0., -300., 690., 260.]);
        assert!(s.requests().is_empty());
    }
    #[test]
    fn no_name_based_opt_in() {
        let mut a = Entry {
            aliases: vec![],
            kind: 2,
            name: "Spotify".into(),
            identity: "Other".into(),
            path: "Other".into(),
        };
        assert!(supported(&a).is_none());
        a.identity = SPOTIFY.into();
        assert!(supported(&a).is_none());
        a.path = SPOTIFY.into();
        assert_eq!(supported(&a), Some("Spotify"));
    }
}

#[cfg(test)]
mod capability_tests {
    use super::*;
    use crate::{
        App,
        board::{BoardItem, BoardState},
    };
    fn app(id: &str) -> App {
        App::new(Entry {
            aliases: vec![],
            kind: if id.contains('\n') { 0 } else { 2 },
            identity: id.into(),
            path: id.into(),
            name: "Weather".into(),
        })
    }
    #[test]
    fn exact_provider_matrix_ignores_labels() {
        for (identity, allowed) in [
            (OUTLOOK, "Mail Calendar"),
            ("C:\\Office\\OUTLOOK.EXE\n/profile", "Mail Calendar"),
            (MAIL, "Mail"),
            (CALENDAR, "Calendar"),
            (WEATHER, "Weather"),
            (PHOTOS, "Photos"),
            (SPOTIFY, "Spotify"),
            (
                "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge_proxy.exe\n--app-id=cinhimbnkkaeohfgghhklpknlkffjgod",
                "YouTubeMusic",
            ),
            ("C:\\Apps\\youtube-music.exe\n", "YouTubeMusic"),
            ("C:\\Tasks\\todo-desktop.exe\n", "ToDo"),
            ("MSTeams_8wekyb3d8bbwe!MSTeams", ""),
            ("C:\\Teams\\ms-teams.exe\n", ""),
            ("generic", ""),
            ("C:\\Other.exe\nC:\\todo-desktop.exe", ""),
        ] {
            let entry = app(identity).source;
            for p in [
                "Weather",
                "Spotify",
                "YouTubeMusic",
                "Photos",
                "Mail",
                "Calendar",
                "ToDo",
                "Outlook",
                "Teams",
            ] {
                assert_eq!(
                    supports(&entry, p),
                    allowed.split_whitespace().any(|v| v == p)
                );
            }
        }
    }
    #[test]
    fn v2_sanitizes_wrong_binding_and_legacy_size_without_resetting_valid_pins() {
        let apps = [
            app(OUTLOOK),
            app(WEATHER),
            app("Generic"),
            app("MSTeams_8wekyb3d8bbwe!MSTeams"),
        ];
        let mut b = BoardState::default();
        for (i, app) in apps.iter().enumerate() {
            let mut tile = AppTile::plain(app.key.clone(), i);
            tile.adapter = AdapterBinding::Weather(format!("binding-{i}"));
            tile.size = TileSize::Large;
            b.first_items_mut().push(BoardItem::App(tile));
        }
        b.pack_in_order().unwrap();
        b.additional_pin(&apps[0].key).unwrap();
        let mut prefs = crate::Prefs::default();
        prefs.board = BoardState::parse(&b.json()).unwrap();
        assert!(prefs.prepare_catalog(&apps, false));
        let tiles: Vec<_> = prefs.apps().collect();
        assert_eq!(tiles[0].adapter, AdapterBinding::None);
        assert_eq!(tiles[0].size, TileSize::Large);
        assert_eq!(
            tiles[1].adapter,
            AdapterBinding::Weather("binding-1".into())
        );
        assert!(
            tiles[2..]
                .iter()
                .all(|t| t.adapter == AdapterBinding::None && t.size == TileSize::Medium)
        );
        let mut invalid = prefs.board.clone();
        invalid.all_apps_mut().last().unwrap().size = TileSize::Wide;
        assert!(!prefs.valid(&invalid));
    }
    #[test]
    fn zero_setup_and_opt_out_roundtrip() {
        let apps = [
            app(SPOTIFY),
            app(WEATHER),
            app(PHOTOS),
            app("C:\\Tasks\\todo-desktop.exe\n"),
        ];
        let mut b = BoardState::default();
        for app in &apps {
            b.pin(&app.key).unwrap();
        }
        assert!(!b.json().to_string().contains("live_disabled"));
        reconcile(&mut b, &apps);
        for (tile, p) in b.apps().zip(["Spotify", "Weather", "Photos", "ToDo"]) {
            let g = options(&store::Store(None), &tile.adapter).unwrap();
            assert_eq!(g["provider"], p);
            if p == "ToDo" {
                assert!(g["view_id"] == "my_day" && g["show_titles"] == true);
            }
        }
        for tile in b.all_apps_mut() {
            tile.adapter = AdapterBinding::None;
            tile.live_disabled = true;
        }
        let mut restart = BoardState::parse(&b.json()).unwrap();
        reconcile(&mut restart, &apps);
        assert_eq!(b, restart);
        let ids: Vec<_> = restart.apps().map(|t| t.instance_id.clone()).collect();
        let f = restart.create(&ids[0], &ids[1]).unwrap();
        for size in TileSize::ALL {
            for id in [&f, &ids[0], &ids[2]] {
                restart.resize(id, size, &apps).unwrap();
                assert_eq!(restart.layout(id).unwrap().size, size);
            }
        }
    }
    #[test]
    fn media_source_display_labels_distinguish_youtube_and_browsers() {
        assert_eq!(MediaSource::Spotify.display_label(SPOTIFY), "Spotify");
        assert_eq!(
            MediaSource::YouTubeMusic.display_label("MSEdge"),
            "YouTube Music"
        );
        assert_eq!(MediaSource::YouTube.display_label("MSEdge"), "YouTube");
        assert_eq!(
            MediaSource::Browser.display_label("MSEdge"),
            "Microsoft Edge"
        );
        assert_eq!(MediaSource::Browser.display_label("Chrome"), "Chrome");
        assert_eq!(MediaSource::Browser.display_label("Firefox"), "Firefox");
        assert_eq!(MediaSource::Browser.display_label("Unknown"), "Browser");
    }
}
