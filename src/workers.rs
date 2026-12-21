use super::*;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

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
    let warm_keys: Vec<_> = s.apps.iter().map(|a| a.key.clone()).collect();
    std::thread::spawn(move || {
        windows::background();
        windows::in_apartment(|| {
            // Populate the rest of All from disk before waiting on COM. Keep
            // identical pixel handles when Windows returns the same artwork.
            let mut cached = std::collections::HashMap::new();
            if warm && let Some(dir) = &cache_dir {
                let mut p = Prefs::default();
                p.initialized = true;
                if let Some(full) = cache::read(dir, &p, true)
                    && full.iter().map(|a| &a.key).eq(warm_keys.iter())
                {
                    let mut batch = vec![];
                    for (i, a) in full.into_iter().enumerate() {
                        if i >= 48
                            && !pinned.contains(&a.key)
                            && !recent.iter().any(|r| r.0 == a.key)
                        {
                            batch.push((i, a.icon.clone(), a.color));
                        }
                        cached.insert(
                            a.key.clone(),
                            (visible.get(&a.key).cloned().or(a.icon), a.color),
                        );
                    }
                    if !batch.is_empty() && !send(&events, &wake, Event::Icons(batch)) {
                        return;
                    }
                }
            }
            let (apps, counts, status) = if interactive {
                windows::catalog()
            } else {
                crate::smoke::verification_catalog()
            };
            let mut aumids = std::collections::HashMap::new();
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
            if !warm
                && !send(
                    &events,
                    &wake,
                    Event::Catalog(apps.clone(), aumids.clone(), counts, status),
                )
            {
                return;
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
                        let previous = cached.remove(&a.key);
                        let fresh = a.source.icon();
                        if let Some((Some(icon), color)) = previous
                            && fresh.as_ref().is_none_or(|b| {
                                icon.source.size() == (b.w, b.h) && icon.source.rgba() == b.rgba
                            })
                        {
                            a.icon = Some(icon);
                            a.color = color;
                        } else if let Some(b) = fresh {
                            a.set_icon(b)
                        } else {
                            a.art_missing = true
                        }
                        if !warm {
                            batch.push((i, a.icon.clone(), a.color))
                        }
                    }
                    if !warm && !send(&events, &wake, Event::Icons(batch)) {
                        return;
                    }
                }
                if first && !warm && !send(&events, &wake, Event::BoardReady) {
                    return;
                }
            }
            if status == 0
                && !rows.is_empty()
                && let Some(dir) = cache_dir
            {
                let _ = cache::save(&dir, &rows);
            }
            if warm {
                send(&events, &wake, Event::Refreshed(rows, counts, status));
            }
            send(&events, &wake, Event::Complete);
        })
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
    // A menu or query holds indices into the old catalog. Swap only at a safe
    // boundary and reuse unchanged pixel handles so a refresh keeps GPU residency.
    if s.panel.is_none()
        && s.editor.category.is_none()
        && s.editor.jump.is_none()
        && !s.searching()
        && s.editor.moving.is_none()
        && s.editor.group_drag.is_none()
        && !s.editor.renaming
        && let Some(rows) = s.pending_apps.take()
    {
        let selected = s.selected_action(tx).and_then(|hit| match hit {
            Hit::App(i) => Some(s.apps[i].key.clone()),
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
        if let Some(key) = selected {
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
