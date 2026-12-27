use super::*;
use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, SystemTime};

#[derive(Clone, PartialEq, Eq)]
struct FileStamp {
    modified: Option<SystemTime>,
    len: u64,
}

struct CachedRow {
    path: String,
    identity: String,
    aumid: Option<String>,
    icon: Option<catalog::Icon>,
    color: u32,
    art_missing: bool,
    link_stamp: Option<FileStamp>,
    target_stamp: Option<FileStamp>,
    stale: bool,
}

fn file_stamp(path: &str) -> Option<FileStamp> {
    if path.is_empty() {
        return None;
    }
    let meta = std::fs::metadata(path).ok()?;
    Some(FileStamp {
        modified: meta.modified().ok(),
        len: meta.len(),
    })
}

fn entry_stamps(e: &Entry) -> (Option<FileStamp>, Option<FileStamp>) {
    if e.kind == 2 || e.kind >= 1000 {
        return (None, None);
    }
    let target = e
        .identity
        .lines()
        .next()
        .map(|s| s.trim().trim_matches('"'))
        .unwrap_or("");
    let target_stamp = (!target.is_empty() && !target.starts_with("url:"))
        .then(|| file_stamp(target))
        .flatten();
    (file_stamp(&e.path), target_stamp)
}

fn stamp_newer(stamp: &Option<FileStamp>, since: SystemTime) -> bool {
    stamp
        .as_ref()
        .and_then(|s| s.modified)
        .is_some_and(|m| m > since)
}

fn refresh_incremental<F, G>(
    apps: Vec<Entry>,
    interactive: bool,
    cached: &mut HashMap<String, CachedRow>,
    live_entries: &mut Vec<Entry>,
    mut fetch_aumid: F,
    mut fetch_icon: G,
) -> (Vec<App>, bool)
where
    F: FnMut(&str) -> Option<String>,
    G: FnMut(&Entry) -> Option<windows::Bitmap>,
{
    let mut rows = Vec::with_capacity(apps.len());
    let mut next_cache = HashMap::with_capacity(apps.len());
    let mut icons_or_meta_changed = false;

    for e in apps {
        let mut a = App::new(e);
        let (link_stamp, target_stamp) = if interactive {
            entry_stamps(&a.source)
        } else {
            (None, None)
        };
        let previous = cached.remove(&a.key);
        let can_reuse = previous.as_ref().is_some_and(|prev| {
            !prev.stale
                && prev.path == a.source.path
                && prev.identity == a.source.identity
                && prev.icon.is_some()
                && prev.link_stamp == link_stamp
                && prev.target_stamp == target_stamp
        });
        if can_reuse && let Some(prev) = previous {
            if a.aumid.is_none() {
                a.aumid = prev.aumid;
            }
            a.icon = prev.icon;
            a.color = prev.color;
            a.art_missing = false;
        } else {
            if interactive && (a.source.kind == 0 || a.source.kind == 1) {
                if let Some(id) = fetch_aumid(&a.source.path) {
                    a.aumid = Some(id);
                }
            }
            let fresh = fetch_icon(&a.source);
            match (previous, fresh) {
                (Some(prev), fresh) => {
                    let same_art = prev.icon.as_ref().is_some_and(|icon| {
                        fresh.as_ref().is_none_or(|b| {
                            icon.source.size() == (b.w, b.h) && icon.source.rgba() == b.rgba
                        })
                    });
                    if same_art {
                        a.icon = prev.icon;
                        a.color = prev.color;
                        a.art_missing = false;
                    } else if let Some(b) = fresh {
                        a.set_icon(b);
                        icons_or_meta_changed = true;
                    } else {
                        a.art_missing = true;
                        if !prev.art_missing || prev.icon.is_some() {
                            icons_or_meta_changed = true;
                        }
                    }
                    if a.aumid != prev.aumid {
                        icons_or_meta_changed = true;
                    }
                }
                (None, Some(b)) => {
                    a.set_icon(b);
                    icons_or_meta_changed = true;
                }
                (None, None) => {
                    a.art_missing = true;
                    icons_or_meta_changed = true;
                }
            }
        }
        next_cache.insert(
            a.key.clone(),
            CachedRow {
                path: a.source.path.clone(),
                identity: a.source.identity.clone(),
                aumid: a.aumid.clone(),
                icon: a.icon.clone(),
                color: a.color,
                art_missing: a.art_missing,
                link_stamp,
                target_stamp,
                stale: false,
            },
        );
        rows.push(a);
    }

    *cached = next_cache;
    let entries_changed = rows.len() != live_entries.len()
        || rows
            .iter()
            .zip(live_entries.iter())
            .any(|(a, prev)| a.source != *prev);
    let changed = icons_or_meta_changed || entries_changed;
    if changed {
        *live_entries = rows.iter().map(|a| a.source.clone()).collect();
    }
    (rows, changed)
}

pub enum Event {
    Catalog(
        Vec<Entry>,
        std::collections::HashMap<String, String>,
        [usize; 3],
        i32,
    ),
    Complete,
    Icons(Vec<(usize, Option<catalog::Icon>, u32)>),
    Refreshed(Vec<App>, [usize; 3], i32),
    Profile(String, Option<Pixels>),
    BoardReady,
    Commands(Vec<search::CommandEntry>),
    Files(u64, Result<Vec<FileHit>, i32>),
    Activated(Option<String>, bool),
}
#[derive(Clone)]
pub enum Target {
    App(Entry),
    AdminApp(Entry),
    Reveal(Entry),
    System(SystemAction),
    Companion(std::sync::Weak<phone_card::PhoneCard>, phone_card::Link),
    File(FileHit, bool),
    Setting(search::SettingAction),
    Command {
        path: String,
        args: Option<String>,
        mode: u8,
    },
    Run {
        command: String,
        mode: u8,
    },
    LocalPath(String, bool),
    Copy(String),
}
pub struct Workers {
    pub events: Receiver<Event>,
    pub queries: Sender<(u64, String)>,
    pub launch: Sender<Target>,
    import: Option<Receiver<import_start::Layout>>,
    wake: rune::Waker,
}
impl Workers {
    pub fn export_start(&mut self) -> bool {
        let (tx, rx) = mpsc::channel();
        let wake = self.wake.clone();
        if std::thread::Builder::new()
            .spawn(move || {
                let _ = tx.send(import_start::run_export_start_layout());
                wake();
            })
            .is_err()
        {
            return false;
        }
        self.import = Some(rx);
        true
    }
}
fn send(events: &Sender<Event>, wake: &rune::Waker, event: Event) -> bool {
    if events.send(event).is_err() {
        return false;
    }
    wake();
    true
}
fn query_loop(
    interactive: bool,
    channel: Receiver<(u64, String)>,
    events: Sender<Event>,
    wake: rune::Waker,
) {
    // Coalesce bursts before calling COM. A clear also invalidates a request already in flight.
    while let Ok(mut request) = channel.recv() {
        loop {
            match channel.recv_timeout(Duration::from_millis(180)) {
                Ok(newer) => request = newer,
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
                Err(mpsc::RecvTimeoutError::Timeout) => break,
            }
        }
        let (generation, q) = request;
        if q.is_empty() {
            continue;
        }
        let result = if interactive && !cfg!(test) {
            windows::search(&q)
        } else {
            Ok(vec![FileHit {
                path: r"C:\Samples\views.rs.txt".into(),
                folder: false,
            }]
            .into_iter()
            .filter(|hit| hit.name().contains(&q))
            .collect())
        };
        if !send(&events, &wake, Event::Files(generation, result)) {
            return;
        }
    }
}
pub fn start(s: &mut State, wake: rune::Waker) {
    if s.private_test || s.probe_phone {
        return;
    }
    if s.interactive && !cfg!(test) {
        s.shell
            .start(wake.clone(), s.prefs.taskbar.taskbar_pins.clone());
    }
    s.live.wake = Some(wake.clone());
    s.start_phone();
    let (events, rx) = mpsc::channel();
    let (queries, requests) = mpsc::channel();
    let warm = !s.loading;
    let interactive = s.interactive && !cfg!(test);
    let visible: std::collections::HashMap<_, _> = s
        .apps
        .iter()
        .filter_map(|a| Some((a.key.clone(), a.icon.clone()?)))
        .collect();
    let cache_dir = s.interactive.then(|| cache::dir(&s.prefs)).flatten();
    if s.interactive {
        let (tx, w) = (events.clone(), wake.clone());
        std::thread::spawn(move || {
            let (name, picture) = windows::user_info();
            send(&tx, &w, Event::Profile(name, picture));
        });
        let (tx, w) = (events.clone(), wake.clone());
        std::thread::spawn(move || {
            windows::background();
            search::load_settings_language();
            let cmds = search::scan_commands();
            send(&tx, &w, Event::Commands(cmds));
        });
    }
    let (launch, activations) = mpsc::channel();
    s.workers = Some(Workers {
        events: rx,
        queries,
        launch,
        import: None,
        wake: wake.clone(),
    });
    let (tx, w) = (events.clone(), wake.clone());
    std::thread::spawn(move || query_loop(interactive, requests, tx, w));
    let (tx, w) = (events.clone(), wake.clone());
    std::thread::spawn(move || {
        while let Ok(target) = activations.recv() {
            if !interactive {
                continue;
            }
            let (key, success) = match target {
                Target::System(action) => (None, action.execute()),
                Target::Companion(snapshot, link) => {
                    let Some(card) = snapshot.upgrade() else {
                        continue;
                    };
                    (None, card.url(link).is_some_and(windows::open_companion))
                }
                Target::Reveal(a) => (None, a.reveal()),
                Target::App(a) => (Some(a.key()), a.launch()),
                Target::AdminApp(a) => (Some(a.key()), a.launch_with_admin(true)),
                Target::File(f, location) => (None, f.open(location)),
                Target::Setting(action) => (
                    None,
                    match action {
                        search::SettingAction::Uri(uri) => windows::open_settings_uri(uri),
                        search::SettingAction::SystemTool(exe, args) => {
                            windows::run_command(exe, args, 0)
                        }
                    },
                ),
                Target::Command { path, args, mode } => (
                    None,
                    windows::run_command(&path, args.as_deref().unwrap_or(""), mode),
                ),
                Target::Run { command, mode } => (None, windows::run_raw(&command, mode)),
                Target::LocalPath(path, reveal) => (None, windows::open_local_path(&path, reveal)),
                Target::Copy(text) => (None, windows::copy_text(&text)),
            };
            if !send(&tx, &w, Event::Activated(key, success)) {
                return;
            }
        }
    });
    let mut pinned = s.prefs.keys();
    pinned.extend(
        s.prefs
            .recovery
            .iter()
            .flat_map(|r| r.item.apps().iter().map(|a| a.key.clone())),
    );
    let recent = s.prefs.recent.clone();
    let warm_entries: Vec<_> = s.apps.iter().map(|a| a.source.clone()).collect();
    std::thread::spawn(move || {
        windows::background();
        // Open Start Menu / AppModel change notifications before the initial scan
        // so any app installed during startup is never missed.
        let mut watch = interactive.then(windows::CatalogWatch::open).flatten();
        let mut cached = HashMap::<String, CachedRow>::new();
        let mut live_entries = warm_entries;
        let initial_ok = windows::in_apartment(|| {
            // Populate the rest of All from disk before waiting on COM. Keep
            // identical pixel handles when Windows returns the same artwork.
            if warm && let Some(dir) = &cache_dir {
                let cache_mtime = std::fs::metadata(dir.join("catalog-v2.bin"))
                    .ok()
                    .and_then(|m| m.modified().ok());
                let mut p = Prefs::default();
                p.initialized = true;
                if let Some(full) = cache::read(dir, &p, true)
                    && full.len() == live_entries.len()
                    && full
                        .iter()
                        .zip(&live_entries)
                        .all(|(a, e)| a.key == e.key())
                {
                    let mut batch = vec![];
                    for (i, a) in full.into_iter().enumerate() {
                        if i >= 48
                            && !pinned.contains(&a.key)
                            && !recent.iter().any(|r| r.0 == a.key)
                        {
                            batch.push((i, a.icon.clone(), a.color));
                        }
                        let icon = visible.get(&a.key).cloned().or(a.icon);
                        let (link_stamp, target_stamp) = if interactive {
                            entry_stamps(&a.source)
                        } else {
                            (None, None)
                        };
                        let stale = cache_mtime.is_some_and(|t| {
                            stamp_newer(&link_stamp, t) || stamp_newer(&target_stamp, t)
                        });
                        cached.insert(
                            a.key.clone(),
                            CachedRow {
                                path: a.source.path,
                                identity: a.source.identity,
                                aumid: a.aumid,
                                icon,
                                color: a.color,
                                art_missing: a.art_missing,
                                link_stamp,
                                target_stamp,
                                stale,
                            },
                        );
                    }
                    if !batch.is_empty() && !send(&events, &wake, Event::Icons(batch)) {
                        return false;
                    }
                }
            }
            let (apps, counts, status) = if interactive {
                windows::catalog()
            } else {
                crate::smoke::verification_catalog()
            };
            if warm {
                let (rows, changed) = refresh_incremental(
                    apps,
                    interactive,
                    &mut cached,
                    &mut live_entries,
                    windows::link_aumid,
                    |e| e.icon(),
                );
                if status == 0 && !rows.is_empty() {
                    if changed {
                        if let Some(dir) = &cache_dir {
                            let _ = cache::save(dir, &rows);
                        }
                        if !send(&events, &wake, Event::Refreshed(rows, counts, status)) {
                            return false;
                        }
                    } else if !send(&events, &wake, Event::Refreshed(Vec::new(), counts, status)) {
                        return false;
                    }
                } else if !send(&events, &wake, Event::Refreshed(rows, counts, status)) {
                    return false;
                }
                return send(&events, &wake, Event::Complete);
            }
            let mut aumids = HashMap::new();
            if interactive {
                for e in &apps {
                    if e.kind == 0 || e.kind == 1 {
                        if let Some(id) = windows::link_aumid(&e.path) {
                            aumids.insert(e.key(), id);
                        }
                    }
                }
            }
            let priority = if pinned.is_empty() {
                Prefs::seed(&apps.iter().cloned().map(App::new).collect::<Vec<_>>())
            } else {
                pinned
            };
            if !send(
                &events,
                &wake,
                Event::Catalog(apps.clone(), aumids.clone(), counts, status),
            ) {
                return false;
            }
            let mut rows: Vec<_> = apps
                .into_iter()
                .map(|e| {
                    let mut a = App::new(e);
                    if a.aumid.is_none()
                        && let Some(id) = aumids.get(&a.key)
                    {
                        a.aumid = Some(id.clone());
                    }
                    a
                })
                .collect();
            let (priority, mut rest): (Vec<_>, Vec<_>) = (0..rows.len()).partition(|&i| {
                let key = &rows[i].key;
                priority.contains(key) || recent.iter().any(|(k, _)| k == key)
            });
            rest.sort_by_key(|&i| (i >= 48, rows[i].source.kind != 2));
            for (order, first) in [(priority, true), (rest, false)] {
                for slice in order.chunks(48) {
                    let mut batch = vec![];
                    for &i in slice {
                        let a = &mut rows[i];
                        if let Some(b) = a.source.icon() {
                            a.set_icon(b)
                        } else {
                            a.art_missing = true
                        }
                        batch.push((i, a.icon.clone(), a.color))
                    }
                    if !send(&events, &wake, Event::Icons(batch)) {
                        return false;
                    }
                }
                if first && !send(&events, &wake, Event::BoardReady) {
                    return false;
                }
            }
            if status == 0
                && !rows.is_empty()
                && let Some(dir) = &cache_dir
            {
                let _ = cache::save(dir, &rows);
            }
            live_entries = rows.iter().map(|a| a.source.clone()).collect();
            for a in rows {
                let (link_stamp, target_stamp) = if interactive {
                    entry_stamps(&a.source)
                } else {
                    (None, None)
                };
                cached.insert(
                    a.key.clone(),
                    CachedRow {
                        path: a.source.path,
                        identity: a.source.identity,
                        aumid: a.aumid,
                        icon: a.icon,
                        color: a.color,
                        art_missing: a.art_missing,
                        link_stamp,
                        target_stamp,
                        stale: false,
                    },
                );
            }
            send(&events, &wake, Event::Complete)
        });
        if !initial_ok || !interactive {
            return;
        }
        let Some(watch) = watch.as_mut() else {
            return;
        };
        // Sleep passively in the kernel until Start Menu folders or AppModel packages change.
        while watch.wait(600, 2500) {
            let keep_going = windows::in_apartment(|| {
                let (apps, counts, status) = windows::catalog();
                if status != 0 || apps.is_empty() {
                    return true;
                }
                let (rows, changed) = refresh_incremental(
                    apps,
                    true,
                    &mut cached,
                    &mut live_entries,
                    windows::link_aumid,
                    |e| e.icon(),
                );
                if !changed {
                    return true;
                }
                if let Some(dir) = &cache_dir {
                    let _ = cache::save(dir, &rows);
                }
                send(&events, &wake, Event::Refreshed(rows, counts, status))
            });
            if !keep_going {
                break;
            }
        }
    });
}

pub fn poll(s: &mut State, _: f64, tx: &mut Tx) -> bool {
    let mut dirty = s.attention.expire(Instant::now());
    dirty |= s.poll_hotkeys(tx);
    dirty |= s.poll_shell(tx);
    dirty |= s.poll_tooltip(tx);
    if s.shell.reset_search_pending && s.shell.start_closed() {
        s.reset_search(tx);
        dirty = true;
    }
    if s.interactive
        && !s.private_test
        && !cfg!(test)
        && !s.shell.enabled
        && s.resize.poll(&mut s.prefs, s.loading, tx)
    {
        s.save();
        dirty = true;
    }
    if let Some(deadline) = s.attention.deadline() {
        tx.wake_after(deadline.saturating_duration_since(Instant::now()));
    }
    if (s.interactive || s.probe_phone) && (s.prefs.show_phone || s.shell.enabled) && !s.live.locked
    {
        dirty |= s.poll_phone();
        dirty |= s.fold.poll(tx);
    }
    if dirty {
        s.fit_notifications();
    }
    if let Some(n) = &s.notice {
        if s.notice_timer.as_ref().is_none_or(|(prev, _)| prev != n) {
            s.notice_timer = Some((n.clone(), Instant::now()))
        }
        let left =
            Duration::from_secs(6).saturating_sub(s.notice_timer.as_ref().unwrap().1.elapsed());
        if left.is_zero() {
            s.notice = None;
            s.notice_timer = None;
            dirty = true
        } else {
            tx.wake_after(left)
        }
    } else {
        s.notice_timer = None;
    }
    if s.focus_initial {
        s.focus_initial = false;
        tx.focus("search", false);
        dirty = true;
    }
    while let Some(event) = s.workers.as_ref().and_then(|w| w.events.try_recv().ok()) {
        dirty |= s.receive(event);
    }
    // A menu or drag holds indices into the old catalog. Swap at a safe
    // boundary and reuse unchanged pixel handles so a refresh keeps GPU residency.
    if s.panel.is_none()
        && s.editor.category.is_none()
        && s.editor.jump.is_none()
        && s.editor.moving.is_none()
        && s.editor.group_drag.is_none()
        && !s.editor.renaming
        && let Some(rows) = s.pending_apps.take()
    {
        let selected_hit = s.selected_action(tx);
        let selected_app = selected_hit.and_then(|hit| match hit {
            Hit::App(i) => s.apps.get(i).map(|a| a.key.clone()),
            _ => None,
        });
        let focus = tx
            .focused()
            .and_then(|k| k.split_once('-'))
            .map(|(prefix, _)| prefix.to_owned());
        s.apps = rows;
        s.art_revision += 1;
        let before = s.prefs.keys();
        if !s.prefs.prepare(&s.apps) {
            s.save_failed = true;
        }
        if before != s.prefs.keys() {
            s.editor.history.clear()
        }
        if s.searching() {
            let had_app_matches = !s.matches.is_empty();
            s.rank();
            if let Some(key) = selected_app {
                s.selected = s
                    .app_index(&key)
                    .filter(|i| s.matches.contains(i))
                    .map(Hit::App)
                    .or_else(|| s.order().first().copied());
            } else if !had_app_matches && !s.matches.is_empty() {
                s.selected = s.order().first().copied();
            } else if selected_hit.is_some_and(|hit| !s.order().contains(&hit)) {
                s.selected = s.order().first().copied();
            }
            if let Some(prefix) = focus
                && matches!(prefix.as_str(), "app" | "recent" | "pin")
            {
                tx.focus("search", false);
            }
        } else if let Some(key) = selected_app {
            let i = s.app_index(&key);
            s.selected = i.map(Hit::App);
            if let (Some(i), Some(prefix)) = (i, focus)
                && matches!(prefix.as_str(), "app" | "recent" | "pin")
            {
                tx.focus(format!("{prefix}-{i}"), false)
            }
        }
        dirty = true;
    }
    // Wait for artwork availability before matching. The catalog worker keeps running
    // while PowerShell exports and the existing board stays interactive.
    if s.cached
        && s.pending_apps.is_none()
        && let Some(w) = &mut s.workers
        && let Some(rx) = &w.import
    {
        let result = match rx.try_recv() {
            Ok(layout) => Some(layout),
            Err(mpsc::TryRecvError::Disconnected) => Some(Err("Start export interrupted")),
            Err(mpsc::TryRecvError::Empty) => None,
        };
        if let Some(layout) = result {
            w.import = None;
            s.finish_import(layout, tx);
            dirty = true;
        }
    }
    if s.searching() && s.status == Status::Pending {
        let elapsed = s.changed.elapsed();
        if elapsed >= Duration::from_secs(5) {
            s.status = Status::Slow;
            dirty = true;
        } else {
            tx.wake_after(Duration::from_secs(5) - elapsed);
        }
    }
    if !s.prefs.recent.is_empty() {
        let minute = catalog::now() / 60;
        if minute != s.minute {
            s.minute = minute;
            dirty = true;
        }
        tx.wake_after(Duration::from_secs(60 - catalog::now() % 60));
    }
    dirty | s.poll_live(tx) | s.poll_background(tx) | s.poll_motion(tx)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_entry(name: &str, exe: &str, aliases: Vec<&str>) -> Entry {
        Entry {
            aliases: aliases.into_iter().map(str::to_owned).collect(),
            kind: 0,
            name: name.into(),
            path: format!(r"C:\Start\{name}.lnk"),
            identity: exe.into(),
        }
    }

    fn solid_bitmap(r: u8) -> windows::Bitmap {
        windows::Bitmap {
            advertised: false,
            w: 2,
            h: 2,
            rgba: [r, 80, 120, 255].repeat(4),
        }
    }

    #[test]
    fn incremental_refresh_reuses_unchanged_icons_and_tracks_new_or_aliased_apps() {
        let e1 = sample_entry("YDL GUI", r"C:\Apps\yt-dlp-gui.exe", vec![]);
        let mut a1 = App::new(e1.clone());
        a1.set_icon(solid_bitmap(200));

        let mut cached = HashMap::new();
        cached.insert(
            a1.key.clone(),
            CachedRow {
                path: a1.source.path.clone(),
                identity: a1.source.identity.clone(),
                aumid: Some("Test.Ydl".into()),
                icon: a1.icon.clone(),
                color: a1.color,
                art_missing: false,
                link_stamp: None,
                target_stamp: None,
                stale: false,
            },
        );
        let mut live = vec![e1.clone()];

        // 1. No changes: zero icon/aumid lookups, reports unchanged.
        let mut icon_calls = 0;
        let mut aumid_calls = 0;
        let (rows, changed) = refresh_incremental(
            vec![e1.clone()],
            false,
            &mut cached,
            &mut live,
            |_| {
                aumid_calls += 1;
                None
            },
            |_| {
                icon_calls += 1;
                Some(solid_bitmap(10))
            },
        );
        assert!(!changed);
        assert_eq!(icon_calls, 0);
        assert_eq!(aumid_calls, 0);
        assert_eq!(rows[0].aumid.as_deref(), Some("Test.Ydl"));
        assert!(rows[0].icon.is_some());

        // 2. Alias shortcut added to existing app: reports changed without re-extracting icon.
        let e1_aliased = sample_entry(
            "YDL GUI",
            r"C:\Apps\yt-dlp-gui.exe",
            vec![r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs\YT-DLP GUI.lnk"],
        );
        let (rows, changed) = refresh_incremental(
            vec![e1_aliased.clone()],
            false,
            &mut cached,
            &mut live,
            |_| {
                aumid_calls += 1;
                None
            },
            |_| {
                icon_calls += 1;
                Some(solid_bitmap(10))
            },
        );
        assert!(changed);
        assert_eq!(icon_calls, 0);
        assert_eq!(rows[0].alias_folded, vec!["yt-dlp gui"]);

        // 3. New app installed: only the new app extracts an icon.
        let e2 = sample_entry("New Tool", r"C:\Apps\newtool.exe", vec![]);
        let (rows, changed) = refresh_incremental(
            vec![e1_aliased.clone(), e2],
            false,
            &mut cached,
            &mut live,
            |_| None,
            |e| {
                icon_calls += 1;
                assert_eq!(e.name, "New Tool");
                Some(solid_bitmap(50))
            },
        );
        assert!(changed);
        assert_eq!(icon_calls, 1);
        assert_eq!(rows.len(), 2);
        assert!(rows[1].icon.is_some());

        // 4. Stale cached app re-extracts its icon on the next pass.
        cached.get_mut(&a1.key).unwrap().stale = true;
        icon_calls = 0;
        let (rows, changed) = refresh_incremental(
            vec![e1_aliased],
            false,
            &mut cached,
            &mut live,
            |_| None,
            |e| {
                icon_calls += 1;
                assert_eq!(e.name, "YDL GUI");
                Some(solid_bitmap(220))
            },
        );
        assert!(changed);
        assert_eq!(icon_calls, 1);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].icon.as_ref().unwrap().source.rgba()[0], 220);
    }
}
