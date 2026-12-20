use super::*;
use TileAction::*;
use std::ffi::c_void;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MediaFilter {
    Any = 0,
    Spotify = 1,
    YouTubeMusic = 2,
}

#[repr(C)]
struct Reading {
    status: i32,
    flags: i32,
    source: i32,
    start: i64,
    position: i64,
    end: i64,
    art: i32,
    title: [u16; 256],
    artist: [u16; 256],
    album: [u16; 256],
    app_id: [u16; 256],
}
unsafe extern "C" {
    fn fm_media_start(filter: i32) -> *mut c_void;
    fn fm_media_stop(feed: *mut c_void);
    fn fm_media_changes(feed: *mut c_void) -> i32;
    fn fm_media_read(feed: *mut c_void, detail: i32, out: *mut Reading, rgba: *mut u8) -> i32;
    fn fm_media_seek(feed: *mut c_void, position: i64) -> i32;
    fn fm_media_action(feed: *mut c_void, op: i32) -> i32;
}
#[derive(Clone)]
struct Session {
    source: MediaSource,
    source_app: String,
    identity: String,
    playing: bool,
    flags: i32,
    title: String,
    artist: String,
    album: String,
    position_ms: u64,
    duration_ms: u64,
    art: Option<Pixels>,
}
fn operation(action: TileAction) -> i32 {
    match action {
        SpotifyPlay => 1,
        SpotifyPause => 2,
        SpotifyPrevious => 4,
        SpotifyNext => 8,
        SpotifySeek(r) if r.is_finite() => 16,
        _ => 0,
    }
}
impl Session {
    fn valid_identity(&self) -> bool {
        match self.source {
            MediaSource::Spotify => self.identity == SPOTIFY,
            MediaSource::YouTubeMusic => self.identity == "YouTubeMusic",
            MediaSource::YouTube => self.identity == "YouTube",
            MediaSource::Browser => self.identity == "Browser",
        }
    }
    fn allows(&self, action: TileAction) -> bool {
        self.valid_identity()
            && self.flags & operation(action) != 0
            && match action {
                SpotifyPlay => !self.playing,
                SpotifyPause => self.playing,
                SpotifySeek(_) => self.duration_ms > 0,
                _ => true,
            }
    }
}
trait MediaBackend {
    // 1 = transport/timeline only, 2 = metadata or membership invalidated.
    fn changes(&mut self) -> i32;
    fn read(&mut self, detail: i32) -> Result<Option<Session>, ()>;
    fn invoke(&mut self, action: TileAction) -> bool;
}
struct Native(*mut c_void);
impl Drop for Native {
    fn drop(&mut self) {
        unsafe { fm_media_stop(self.0) }
    }
}
impl MediaBackend for Native {
    fn changes(&mut self) -> i32 {
        unsafe { fm_media_changes(self.0) }
    }
    fn read(&mut self, detail: i32) -> Result<Option<Session>, ()> {
        let mut r: Reading = unsafe { std::mem::zeroed() };
        let mut bytes = if detail == 2 {
            vec![0; 512 * 512 * 4]
        } else {
            Vec::new()
        };
        match unsafe { fm_media_read(self.0, detail, &mut r, bytes.as_mut_ptr()) } {
            0 => return Ok(None),
            1 => {}
            _ => return Err(()),
        }
        let text = |v: &[u16]| {
            String::from_utf16_lossy(v.split(|c| *c == 0).next().unwrap_or(&[]))
                .chars()
                .filter(|c| !c.is_control())
                .collect()
        };
        let (source, identity) = match r.source {
            1 => (MediaSource::Spotify, SPOTIFY.into()),
            2 => (MediaSource::YouTubeMusic, "YouTubeMusic".into()),
            3 => (MediaSource::YouTube, "YouTube".into()),
            4 => (MediaSource::Browser, "Browser".into()),
            _ => return Ok(None),
        };
        Ok(Some(Session {
            source,
            source_app: text(&r.app_id),
            identity,
            playing: r.status == 1,
            flags: r.flags,
            title: text(&r.title),
            artist: text(&r.artist),
            album: text(&r.album),
            art: pixels(r.art, bytes),
            duration_ms: r.end.saturating_sub(r.start).max(0) as u64 / 10000,
            position_ms: r.position.saturating_sub(r.start).max(0) as u64 / 10000,
        }))
    }
    fn invoke(&mut self, action: TileAction) -> bool {
        if let SpotifySeek(ratio) = action {
            let mut r: Reading = unsafe { std::mem::zeroed() };
            if unsafe { fm_media_read(self.0, 1, &mut r, std::ptr::null_mut()) } != 1
                || r.flags & 16 == 0
            {
                return false;
            }
            let target = r.start.saturating_add(
                (r.end.saturating_sub(r.start) as f64 * ratio.clamp(0., 1.) as f64).round() as i64,
            );
            return unsafe { fm_media_seek(self.0, target) == 1 };
        }
        unsafe { fm_media_action(self.0, operation(action)) == 1 }
    }
}
fn read(
    backend: &mut dyn MediaBackend,
    detail: i32,
    mut view: TileSnapshot,
) -> Result<TileSnapshot, ()> {
    let Some(s) = backend.read(detail)?.filter(Session::valid_identity) else {
        return Ok(view);
    };
    view.status = Status::Active;
    if detail != 0 {
        view.actions = [SpotifyPrevious, SpotifyPlay, SpotifyPause, SpotifyNext]
            .into_iter()
            .filter(|a| s.allows(*a))
            .collect();
    }
    view.payload = LivePayload::Spotify {
        source: s.source,
        source_app: if detail == 2 {
            s.source_app
        } else {
            String::new()
        },
        playing: s.playing,
        title: if detail == 2 { s.title } else { String::new() },
        artist: if detail == 2 { s.artist } else { String::new() },
        album: if detail == 2 { s.album } else { String::new() },
        saved: None,
        track: view.checked_at,
        can_seek: detail != 0 && s.flags & 16 != 0 && s.duration_ms > 0,
        duration_ms: s.duration_ms,
        position_ms: s.position_ms.min(s.duration_ms),
    };
    if detail == 2 {
        view.artwork = s.art
    }
    Ok(view)
}
fn dispatch(backend: &mut dyn MediaBackend, action: TileAction) -> bool {
    // Never call read here. It can bind a new session. invoke must check the
    // previously displayed session against the live identity and flags.
    operation(action) != 0 && backend.invoke(action)
}
fn on_error(worker: &Worker, store: &store::Store, g: &mut Value, e: http::Error) {
    match e {
        http::Error::Reauth => {
            worker.revoke(store, g);
            worker.publish(Update::SignIn)
        }
        http::Error::Throttle(_) => {
            worker.gate.fail(e);
        }
        _ => {}
    }
}
// The optional network path never owns the Windows media session. Only
// this worker's apartment may revalidate the session or dispatch transport.
enum LibraryRequest {
    Lookup(Instant, String, String),
    Save(Instant, Proof, bool),
}
enum LibraryReply {
    Verified(Instant, Proof, Option<bool>),
    Finished(Instant, bool, bool),
    Check(Instant, Proof, mpsc::Sender<bool>),
}
fn library(
    local: &Worker,
    store: &store::Store,
    mut g: Value,
) -> (
    mpsc::SyncSender<LibraryRequest>,
    mpsc::Receiver<LibraryReply>,
) {
    let (send, requests) = mpsc::sync_channel(2);
    let (reply, read) = mpsc::channel();
    let store = store.clone();
    let worker = Worker {
        http: local.http.clone(),
        gate: local.gate.clone(),
        simulated: local.simulated,
        key: local.key.clone(),
        generation: local.generation,
        demand: local.demand.clone(),
        commands: mpsc::channel().1,
        output: local.output.clone(),
        wake: local.wake.clone(),
        cancel: local.cancel.clone(),
    };
    std::thread::spawn(move || {
        while let Ok(request) = requests.recv() {
            if worker.cancelled() {
                break;
            }
            let result = (|| {
                if worker.gate.remaining().is_some() {
                    return Err(http::Error::Failed);
                }
                worker.authorize(&store, &mut g)?;
                let token = g["access"].as_str().ok_or(http::Error::Reauth)?;
                match &request {
                    LibraryRequest::Lookup(stamp, title, artist) => {
                        let p = proof(&worker, token, title, artist)?;
                        let saved = contains(&worker, token, &p)?;
                        let _ = reply.send(LibraryReply::Verified(*stamp, p, saved));
                    }
                    LibraryRequest::Save(stamp, p, want) => {
                        save(
                            &worker,
                            token,
                            || {
                                let (tx, rx) = mpsc::channel();
                                reply
                                    .send(LibraryReply::Check(*stamp, p.clone(), tx))
                                    .is_ok()
                                    && rx.recv_timeout(Duration::from_secs(2)) == Ok(true)
                            },
                            p,
                            *want,
                        )?;
                        // A confirmed write is authoritative if an older grant cannot read.
                        let state = match contains(&worker, token, p) {
                            Ok(value) => value.unwrap_or(*want),
                            Err(e) => {
                                on_error(&worker, &store, &mut g, e);
                                *want
                            }
                        };
                        let _ = reply.send(LibraryReply::Finished(*stamp, state, true));
                        return Ok(false);
                    }
                }
                Ok(true)
            })();
            if let Err(e) = result {
                if let LibraryRequest::Save(stamp, _, want) = request {
                    let _ = reply.send(LibraryReply::Finished(stamp, want, false));
                    worker.publish(Update::ActionFailed)
                }
                on_error(&worker, &store, &mut g, e);
                if e == http::Error::Reauth {
                    break;
                }
            } else if result == Ok(true) {
                worker.gate.reset();
            }
        }
    });
    (send, read)
}
pub(super) fn run(
    worker: &Worker,
    fake: Option<Fake>,
    store: &store::Store,
    g: Value,
    filter: MediaFilter,
) {
    let library = (filter == MediaFilter::Spotify
        && g["access"].is_string()
        && worker.demand.detail != Detail::Still)
        .then(|| library(worker, store, g));
    let mut verified: Option<Proof> = None;
    let mut saved = None;
    let mut pending = None;
    let mut item = None;
    let mut lookup_due = Instant::now();
    let mut backend: Box<dyn MediaBackend> = if let Some(fake) = fake {
        Box::new(fake)
    } else {
        let feed = unsafe { fm_media_start(filter as i32) };
        if feed.is_null() {
            worker.publish(Update::Failed { transient: false });
            return;
        }
        Box::new(Native(feed))
    };
    let mut due = Instant::now();
    let mut last_item = due;
    let mut active = false;
    let mut action = None;
    while !worker.cancelled() {
        let changes = backend.changes();
        if changes & 2 != 0 {
            active = false;
            item = None;
            verified = None;
            pending = None;
            saved = None;
            worker.publish(Update::Replace(worker.snapshot(Status::Inactive)));
        }
        let mut refresh_actions = false;
        if let Some((_, replies)) = &library {
            while let Ok(reply) = replies.try_recv() {
                match reply {
                    LibraryReply::Verified(stamp, p, state)
                        if active && stamp == last_item && matches_session(&mut *backend, &p) =>
                    {
                        verified = Some(p);
                        saved = state;
                        refresh_actions = true;
                    }
                    LibraryReply::Finished(stamp, want, success) if stamp == last_item => {
                        pending = None;
                        if success {
                            saved = Some(want)
                        } else {
                            verified = None;
                            lookup_due = Instant::now() + Duration::from_secs(15);
                        }
                        refresh_actions = true;
                    }
                    LibraryReply::Check(stamp, p, result) => {
                        let _ = result.send(
                            active
                                && stamp == last_item
                                && !worker.cancelled()
                                && matches_session(&mut *backend, &p),
                        );
                    }
                    _ => {}
                }
            }
        }
        let command = action.take();
        if let Some((cmd, checked_at)) = command {
            let valid = active && checked_at >= last_item && !worker.cancelled();
            if matches!(cmd, SpotifySave | SpotifyUnsave) {
                let want = cmd == SpotifySave;
                if valid
                    && pending.is_none()
                    && want != (saved == Some(true))
                    && let (Some(p), Some((tx, _))) = (&verified, &library)
                    && tx
                        .try_send(LibraryRequest::Save(last_item, p.clone(), want))
                        .is_ok()
                {
                    pending = Some(want)
                } else {
                    worker.publish(Update::ActionFailed)
                }
            } else if !valid || !dispatch(&mut *backend, cmd) {
                worker.publish(Update::ActionFailed);
                if !matches!(cmd, SpotifySeek(_)) {
                    worker.publish(Update::Replace(worker.snapshot(Status::Inactive)));
                    active = false;
                    item = None;
                }
            }
        }
        if refresh_actions || changes != 0 || command.is_some() || Instant::now() >= due {
            let detail = if worker.demand.detail == Detail::Still {
                0
            } else if (refresh_actions || changes == 1 || command.is_some())
                && active
                && !matches!(command, Some((SpotifyNext | SpotifyPrevious, _)))
                && Instant::now() < due
            {
                1
            } else {
                2
            };
            match read(&mut *backend, detail, worker.snapshot(Status::Inactive)) {
                Ok(mut view) => {
                    active = view.status == Status::Active;
                    if let LivePayload::Spotify {
                        source,
                        playing,
                        title,
                        artist,
                        saved: state,
                        track,
                        ..
                    } = &mut view.payload
                    {
                        if detail == 2 {
                            let current = (title.clone(), artist.clone());
                            if item.as_ref() != Some(&current) {
                                item = Some(current);
                                last_item = view.checked_at;
                                verified = None;
                                saved = None;
                                pending = None;
                                lookup_due = Instant::now();
                            }
                        }
                        *track = last_item;
                        if *source == MediaSource::Spotify
                            && *playing
                            && pending.is_none()
                            && verified.is_none()
                            && Instant::now() >= lookup_due
                            && worker.gate.remaining().is_none()
                            && let (Some((tx, _)), Some((title, artist))) = (&library, &item)
                        {
                            let _ = tx.try_send(LibraryRequest::Lookup(
                                last_item,
                                title.clone(),
                                artist.clone(),
                            ));
                            lookup_due = Instant::now() + Duration::from_secs(30);
                        }
                        if *source == MediaSource::Spotify {
                            *state = pending.or(saved);
                            if *playing && verified.is_some() && pending.is_none() {
                                view.actions.push(if saved == Some(true) {
                                    SpotifyUnsave
                                } else {
                                    SpotifySave
                                })
                            }
                        } else {
                            *state = None;
                        }
                    } else {
                        item = None;
                        verified = None;
                        pending = None;
                        saved = None;
                    }
                    worker.publish(if detail == 1 && active {
                        Update::Playback(view)
                    } else {
                        Update::Replace(view)
                    });
                }
                Err(()) => {
                    active = false;
                    item = None;
                    verified = None;
                    saved = None;
                    pending = None;
                    worker.publish(Update::Failed { transient: false })
                }
            }
            if detail != 1 {
                due = Instant::now() + Duration::from_secs(30)
            }
        }
        match worker.commands.recv_timeout(Duration::from_millis(100)) {
            Ok(cmd) => action = Some(cmd),
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            _ => {}
        }
    }
}

// Injected only by the isolated harness. It never acquires the OS manager.
#[derive(Clone)]
pub struct Fake {
    session: Option<Session>,
    switch: bool,
}
impl Fake {
    pub fn playing(art: Pixels) -> Self {
        Self {
            session: Some(Session {
                source: MediaSource::Spotify,
                source_app: SPOTIFY.into(),
                identity: SPOTIFY.into(),
                playing: true,
                flags: 31,
                title: "Paper Planets".into(),
                artist: "Test Ensemble".into(),
                album: String::new(),
                position_ms: 84000,
                duration_ms: 200000,
                art: Some(art),
            }),
            switch: false,
        }
    }
    #[cfg(test)]
    pub fn playing_youtube_music(art: Pixels) -> Self {
        Self {
            session: Some(Session {
                source: MediaSource::YouTubeMusic,
                source_app: "MSEdge".into(),
                identity: "YouTubeMusic".into(),
                playing: true,
                flags: 31,
                title: "Starlight".into(),
                artist: "Muse".into(),
                album: "Black Holes and Revelations".into(),
                position_ms: 42000,
                duration_ms: 240000,
                art: Some(art),
            }),
            switch: false,
        }
    }
    #[cfg(test)]
    pub fn playing_youtube(art: Pixels) -> Self {
        Self {
            session: Some(Session {
                source: MediaSource::YouTube,
                source_app: "MSEdge".into(),
                identity: "YouTube".into(),
                playing: true,
                flags: 31,
                title: "Starship - Don't Panic".into(),
                artist: "SpaceX".into(),
                album: String::new(),
                position_ms: 15000,
                duration_ms: 180000,
                art: Some(art),
            }),
            switch: false,
        }
    }
}
impl MediaBackend for Fake {
    fn changes(&mut self) -> i32 {
        0
    }
    fn read(&mut self, _: i32) -> Result<Option<Session>, ()> {
        Ok(self.session.clone())
    }
    fn invoke(&mut self, action: TileAction) -> bool {
        let Some(s) = &mut self.session else {
            return false;
        };
        if self.switch {
            s.identity = "unrelated".into()
        }
        if !s.allows(action) {
            return false;
        }
        match action {
            SpotifySeek(r) => {
                s.position_ms = (s.duration_ms as f64 * r.clamp(0., 1.) as f64).round() as u64
            }
            SpotifyPlay => s.playing = true,
            SpotifyPause => s.playing = false,
            SpotifyNext | SpotifyPrevious => s.title = "Second Track".into(),
            _ => return false,
        }
        true
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn get(fake: &mut Fake) -> TileSnapshot {
        read(
            fake,
            2,
            TileSnapshot::empty(&AdapterBinding::Spotify("test".into()), 1, Status::Inactive),
        )
        .unwrap()
    }
    #[test]
    fn transport_update_preserves_timeline_capabilities() {
        let mut f = Fake::playing(Pixels::default());
        assert!(dispatch(&mut f, SpotifySeek(0.25)));
        let v = read(
            &mut f,
            1,
            TileSnapshot::empty(&AdapterBinding::Spotify("test".into()), 1, Status::Inactive),
        )
        .unwrap();
        assert!(matches!(
            v.payload,
            LivePayload::Spotify {
                source: MediaSource::Spotify,
                can_seek: true,
                position_ms: 50000,
                duration_ms: 200000,
                ..
            }
        ));
        assert!(v.artwork.is_none());

        let mut yt = Fake::playing_youtube_music(Pixels::default());
        assert!(dispatch(&mut yt, SpotifySeek(0.5)));
        let yv = read(
            &mut yt,
            2,
            TileSnapshot::empty(
                &AdapterBinding::YouTubeMusic("ytm".into()),
                1,
                Status::Inactive,
            ),
        )
        .unwrap();
        assert!(matches!(
            yv.payload,
            LivePayload::Spotify {
                source: MediaSource::YouTubeMusic,
                playing: true,
                can_seek: true,
                position_ms: 120000,
                duration_ms: 240000,
                ..
            }
        ));

        let mut video = Fake::playing_youtube(Pixels::default());
        assert!(dispatch(&mut video, SpotifySeek(0.5)));
        let vv = read(
            &mut video,
            2,
            TileSnapshot::empty(
                &AdapterBinding::NowPlaying("now".into()),
                1,
                Status::Inactive,
            ),
        )
        .unwrap();
        assert!(matches!(
            vv.payload,
            LivePayload::Spotify {
                source: MediaSource::YouTube,
                playing: true,
                can_seek: true,
                position_ms: 90000,
                duration_ms: 180000,
                ..
            }
        ));
    }
    #[test]
    fn seek_clamps_and_requires_same_capable_session() {
        let mut f = Fake::playing(Pixels::default());
        for (ratio, ms) in [(-0.2, 0), (0.5, 100000), (1.2, 200000)] {
            assert!(dispatch(&mut f, SpotifySeek(ratio)));
            assert_eq!(f.session.as_ref().unwrap().position_ms, ms)
        }
        assert!(!dispatch(&mut f, SpotifySeek(f32::NAN)));
        f.session.as_mut().unwrap().flags = 15;
        assert!(!dispatch(&mut f, SpotifySeek(0.5)));
        f.session.as_mut().unwrap().flags = 31;
        f.switch = true;
        assert!(!dispatch(&mut f, SpotifySeek(0.5)));
    }
    #[test]
    fn playback_capabilities_and_loss() {
        let mut fake = Fake::playing(Pixels::default());
        let v = get(&mut fake);
        assert!(v.artwork.is_some());
        assert_eq!(v.actions, [SpotifyPrevious, SpotifyPause, SpotifyNext]);
        assert!(dispatch(&mut fake, SpotifyPause));
        assert!(matches!(
            get(&mut fake).payload,
            LivePayload::Spotify { playing: false, .. }
        ));
        fake.session.as_mut().unwrap().flags = 1;
        fake.session.as_mut().unwrap().art = None;
        let v = get(&mut fake);
        assert_eq!(v.actions, [SpotifyPlay]);
        assert!(v.artwork.is_none());
        assert!(!dispatch(&mut fake, SpotifyNext));
        assert!(dispatch(&mut fake, SpotifyPlay));
        fake.session = None;
        let v = get(&mut fake);
        assert!(v.status == Status::Inactive && v.artwork.is_none() && v.actions.is_empty());
    }
    #[test]
    fn switch_during_command() {
        let mut fake = Fake::playing(Pixels::default());
        fake.switch = true;
        assert!(!dispatch(&mut fake, SpotifyPause));
        assert!(fake.session.as_ref().unwrap().playing);
        let v = get(&mut fake);
        assert!(
            matches!(v.payload, LivePayload::Empty) && v.artwork.is_none() && v.actions.is_empty()
        );
    }
}

const PLAYING: &str = "https://api.spotify.com/v1/me/player/currently-playing";
fn normalize(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}
#[derive(PartialEq, Eq, Clone)]
struct Proof {
    title: String,
    artist: String,
    uri: String,
}
fn matches_session(backend: &mut dyn MediaBackend, p: &Proof) -> bool {
    // Native detail 3 reads metadata without rebinding or fetching art.
    backend.read(3).ok().flatten().is_some_and(|s| {
        s.identity == SPOTIFY
            && s.playing
            && normalize(&s.title) == p.title
            && normalize(&s.artist) == p.artist
    })
}
fn proof(
    client: &dyn http::HttpClient,
    token: &str,
    title: &str,
    artist: &str,
) -> http::Result<Proof> {
    use http::Error::Failed;
    let title = normalize(title);
    let artist = normalize(artist);
    if title.is_empty() || artist.is_empty() {
        return Err(Failed);
    }
    let data = http::json(client, PLAYING, Some(token))?;
    let item = &data["item"];
    if data["currently_playing_type"] != "track"
        || data["is_playing"] != true
        || item["is_local"] != false
        || data["device"]["is_active"] == false
        || data["device"]["type"]
            .as_str()
            .is_some_and(|s| !s.eq_ignore_ascii_case("computer"))
        || normalize(item["name"].as_str().ok_or(Failed)?) != title
    {
        return Err(Failed);
    }
    let names = item["artists"]
        .as_array()
        .ok_or(Failed)?
        .iter()
        .map(|a| a["name"].as_str())
        .collect::<Option<Vec<_>>>()
        .ok_or(Failed)?;
    if normalize(&names.join(", ")) != artist {
        return Err(Failed);
    }
    let uri = item["uri"].as_str().ok_or(Failed)?;
    if !uri.strip_prefix("spotify:track:").is_some_and(|id| {
        !id.is_empty() && id.len() <= 128 && id.bytes().all(|c| c.is_ascii_alphanumeric())
    }) {
        return Err(Failed);
    }
    Ok(Proof {
        title,
        artist,
        uri: uri.into(),
    })
}
fn save(
    client: &dyn http::HttpClient,
    token: &str,
    mut session_matches: impl FnMut() -> bool,
    p: &Proof,
    want: bool,
) -> http::Result<()> {
    if !session_matches() || proof(client, token, &p.title, &p.artist)? != *p || !session_matches()
    {
        return Err(http::Error::Failed);
    }
    http::check(library_call(
        client,
        token,
        p,
        if want { "PUT" } else { "DELETE" },
    )?)?;
    Ok(())
}
// Use Spotify's current URI API. Only a definitive missing route permits
// falling back to the older track ID API. Never replay ambiguous writes.
fn library_call(
    client: &dyn http::HttpClient,
    token: &str,
    p: &Proof,
    method: &'static str,
) -> http::Result<http::Response> {
    let suffix = if method == "GET" { "/contains" } else { "" };
    let send = |url: &str| {
        client.send(http::Request {
            method,
            url,
            token: Some(token),
            form: "",
        })
    };
    let response = send(&format!(
        "https://api.spotify.com/v1/me/library{suffix}?uris={}",
        http::encode(&p.uri)
    ))?;
    if matches!(response.status, 404 | 405) {
        let id = p
            .uri
            .strip_prefix("spotify:track:")
            .ok_or(http::Error::Failed)?;
        return send(&format!(
            "https://api.spotify.com/v1/me/tracks{suffix}?ids={id}"
        ));
    }
    Ok(response)
}
fn contains(client: &dyn http::HttpClient, token: &str, p: &Proof) -> http::Result<Option<bool>> {
    let response = library_call(client, token, p, "GET")?;
    if response.status == 403 {
        return Ok(None);
    }
    let data: Vec<bool> =
        serde_json::from_str(&http::check(response)?).map_err(|_| http::Error::Failed)?;
    match data.as_slice() {
        [value] => Ok(Some(*value)),
        _ => Err(http::Error::Failed),
    }
}
#[cfg(test)]
mod library_tests {
    use super::*;
    use http::*;
    use serde_json::json;
    fn track() -> Value {
        json!({"currently_playing_type":"track","is_playing":true,"item":{"is_local":false,"uri":"spotify:track:aB12","name":"Paper Planets","artists":[{"name":"Test Ensemble"}]}})
    }
    #[test]
    fn unproven() {
        for field in [
            "/item",
            "/item/uri",
            "/item/name",
            "/item/artists",
            "/item/is_local",
            "/is_playing",
            "/currently_playing_type",
        ] {
            let mut v = track();
            *v.pointer_mut(field).unwrap() = Value::Null;
            assert!(
                proof(
                    &http::tests::Fake::new(&[(200, &v.to_string())]),
                    "",
                    "Paper Planets",
                    "Test Ensemble"
                )
                .is_err()
            )
        }
        for (field, val) in [
            ("/item/name", json!("Different")),
            ("/item/is_local", json!(true)),
            ("/item/uri", json!("spotify:track:a?x")),
            ("/currently_playing_type", json!("ad")),
            ("/currently_playing_type", json!("episode")),
            ("/is_playing", json!(false)),
        ] {
            let mut v = track();
            *v.pointer_mut(field).unwrap() = val;
            assert!(
                proof(
                    &http::tests::Fake::new(&[(200, &v.to_string())]),
                    "",
                    "Paper Planets",
                    "Test Ensemble"
                )
                .is_err()
            )
        }
        let mut v = track();
        v["device"] = json!({"type":"Smartphone"});
        assert!(
            proof(
                &http::tests::Fake::new(&[(200, &v.to_string())]),
                "",
                "Paper Planets",
                "Test Ensemble"
            )
            .is_err()
        );
        assert!(proof(&http::tests::Fake::new(&[(204, "")]), "", "a", "b").is_err())
    }
    struct Api(std::sync::atomic::AtomicU32, u32, bool);
    impl HttpClient for Api {
        fn send(&self, r: Request<'_>) -> http::Result<Response> {
            let mut v = track();
            let status = if r.method == "PUT" {
                assert_eq!(
                    r.url,
                    "https://api.spotify.com/v1/me/library?uris=spotify%3Atrack%3AaB12"
                );
                self.0.fetch_add(1, Ordering::Relaxed);
                self.1
            } else {
                assert_eq!(r.url, PLAYING);
                if self.2 {
                    v["item"]["uri"] = json!("spotify:track:other")
                }
                200
            };
            Ok(Response {
                status,
                body: v.to_string(),
                retry: String::new(),
            })
        }
    }
    #[test]
    fn revalidate_before_single_write() {
        let api = Api(0.into(), 204, false);
        let p = proof(&api, "", "PAPER  PLANETS", "Test ensemble").unwrap();
        for (status, changed) in [(204, true), (204, false), (503, false)] {
            let mut backend = Fake::playing(Pixels::default());
            let api = Api(0.into(), status, changed);
            assert_eq!(
                save(&api, "", || matches_session(&mut backend, &p), &p, true).is_ok(),
                !changed && status == 204
            );
            assert_eq!(api.0.load(Ordering::Relaxed), u32::from(!changed));
        }
        let mut backend = Fake::playing(Pixels::default());
        backend.invoke(SpotifyNext);
        assert!(save(&api, "", || matches_session(&mut backend, &p), &p, true).is_err());
        assert_eq!(api.0.load(Ordering::Relaxed), 0);
    }
}

#[test]
fn legacy_library_routes_and_missing_scope() {
    use http::*;
    struct Legacy(u32, &'static str);
    impl HttpClient for Legacy {
        fn send(&self, r: Request<'_>) -> http::Result<Response> {
            let suffix = if r.method == "GET" { "/contains" } else { "" };
            let status = if r.url.contains("/library") {
                404
            } else {
                assert_eq!(
                    r.url,
                    format!("https://api.spotify.com/v1/me/tracks{suffix}?ids=abc")
                );
                self.0
            };
            Ok(Response {
                status,
                body: self.1.into(),
                retry: String::new(),
            })
        }
    }
    let p = Proof {
        title: String::new(),
        artist: String::new(),
        uri: "spotify:track:abc".into(),
    };
    for (code, body, state) in [
        (200, "[true]", Some(true)),
        (200, "[false]", Some(false)),
        (403, "", None),
    ] {
        assert_eq!(contains(&Legacy(code, body), "", &p).unwrap(), state)
    }
    for method in ["PUT", "DELETE"] {
        assert_eq!(
            library_call(&Legacy(204, ""), "", &p, method)
                .unwrap()
                .status,
            204
        )
    }
}
