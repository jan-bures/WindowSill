//! Independent queues keep slow DDC, WinRT and UIA calls off the audio path.
//! Dropping the receivers at session lock discards any outstanding snapshots.
use super::*;
use std::{ffi::c_void, ptr, sync::mpsc};
#[repr(C)]
struct Reading {
    volume: i32,
    mute: i32,
    network: i32,
    bluetooth: i32,
    battery: i32,
    charging: i32,
    minutes: i32,
    saver: i32,
    touch: i32,
    pen: i32,
}
type ChoiceFn = unsafe extern "C" fn(*mut c_void, i32, *const u16, *const u16, i32);
type NoticeFn =
    unsafe extern "C" fn(*mut c_void, u32, i64, *const u16, *const u16, *const u16, *const u16);
type NoticeRemoveFn = unsafe extern "C" fn(*mut c_void, u32);
type HasExe = unsafe extern "C" fn(*mut c_void, *const u16) -> bool;
type IconFn = unsafe extern "C" fn(*mut c_void, *const u16, *const u16, i32);
type BadgeFn = unsafe extern "C" fn(*mut c_void, *const u16, *const u16);
unsafe extern "C" {
    fn tb_controls(
        out: *mut Reading,
        emit: ChoiceFn,
        ctx: *mut c_void,
        volume: i32,
        mute: i32,
        layout: *const u16,
        settings: i32,
        full: bool,
    );
    fn tb_brightness(value: i32) -> i32;
    fn tb_event_create() -> *mut c_void;
    fn tb_event_set(h: *mut c_void);
    fn tb_event_wait(h: *mut c_void, timeout_ms: u32) -> bool;
    fn tb_event_close(h: *mut c_void);
    fn tb_notifications_open(wake_event: *mut c_void) -> *mut c_void;
    fn tb_notifications_wait(watch: *mut c_void, timeout_ms: u32) -> i32;
    fn tb_notifications_drain_dir(watch: *mut c_void);
    fn tb_notifications_snapshot(watch: *mut c_void, emit: NoticeFn, ctx: *mut c_void) -> bool;
    fn tb_notifications_poll_changes(
        watch: *mut c_void,
        emit: NoticeFn,
        ctx: *mut c_void,
        on_remove: NoticeRemoveFn,
        rctx: *mut c_void,
    ) -> i32;
    fn tb_notifications_remove(watch: *mut c_void, remove: *const u32, count: usize);
    fn tb_notifications_close(watch: *mut c_void);
    fn tb_tray(emit: IconFn, ctx: *mut c_void, key: *const u16, name: *const u16, has_exe: HasExe);
    fn tb_taskbar_badges(emit: BadgeFn, ctx: *mut c_void);
    fn tb_native_input(has_exe: HasExe, ctx: *mut c_void) -> u64;
    fn tb_tray_metadata(emit: IconFn, ctx: *mut c_void);
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
// Native callbacks run synchronously, with borrowed NUL-terminated UTF-16
// strings and exclusive access to the caller's stack-owned result.
unsafe extern "C" fn choice(
    ctx: *mut c_void,
    kind: i32,
    id: *const u16,
    name: *const u16,
    on: i32,
) {
    unsafe {
        let c = &mut *ctx.cast::<Controls>();
        let list = if kind == 0 {
            &mut c.outputs
        } else {
            &mut c.layouts
        };
        list.push(Choice {
            id: windows::string(id),
            name: windows::string(name),
            selected: on != 0,
        });
    }
}
unsafe extern "C" fn toast(
    ctx: *mut c_void,
    id: u32,
    at: i64,
    app: *const u16,
    aumid: *const u16,
    title: *const u16,
    body: *const u16,
) {
    unsafe {
        (*ctx.cast::<Vec<Notice>>()).push(Notice {
            id: Source::Toast(id),
            app: windows::string(app),
            aumid: windows::string(aumid),
            title: windows::string(title),
            body: windows::string(body),
            epoch: at.max(0) as u64,
            time: String::new(),
        })
    }
}
unsafe extern "C" fn toast_removed(ctx: *mut c_void, id: u32) {
    unsafe {
        (*ctx.cast::<Vec<u32>>()).push(id);
    }
}
unsafe extern "C" fn taskbar_badge(ctx: *mut c_void, appid: *const u16, help: *const u16) {
    unsafe {
        let appid = windows::string(appid);
        let help = windows::string(help);
        if let Some(mark) = parse_taskbar_badge_help(&help) {
            (*ctx.cast::<HashMap<String, attention::Mark>>())
                .insert(appid.trim().to_ascii_lowercase(), mark);
        }
    }
}
#[derive(Default)]
struct TrayScan {
    items: Vec<TrayItem>,
    entries: std::cell::OnceCell<Vec<systray::Metadata>>,
}
impl TrayScan {
    fn entries(&self) -> &[systray::Metadata] {
        self.entries.get_or_init(|| {
            let mut entries = Vec::<systray::Metadata>::new();
            unsafe { tb_tray_metadata(metadata, ptr::from_mut(&mut entries).cast()) }
            entries
        })
    }
}
unsafe extern "C" fn has_exe(ctx: *mut c_void, name: *const u16) -> bool {
    let scan = unsafe { &*ctx.cast::<TrayScan>() };
    let mut item = TrayItem::new(&unsafe { windows::string(name) }, true);
    item.match_metadata(scan.entries());
    item.exe_path.is_some() && !systray::language_button(&item)
}
pub(in crate::taskbar) fn native_input() -> u64 {
    let mut scan = TrayScan::default();
    if cfg!(test) {
        return 0;
    }
    unsafe { tb_native_input(has_exe, ptr::from_mut(&mut scan).cast()) }
}
unsafe extern "C" fn icon(ctx: *mut c_void, runtime: *const u16, name: *const u16, main: i32) {
    unsafe {
        let mut item = TrayItem::new(&windows::string(name), main != 0);
        item.runtime = windows::string(runtime);
        (*ctx.cast::<TrayScan>()).items.push(item);
    }
}
unsafe extern "C" fn metadata(ctx: *mut c_void, path: *const u16, tip: *const u16, promoted: i32) {
    unsafe {
        let path = windows::string(path);
        if local_exe(&path) {
            (*ctx.cast::<Vec<systray::Metadata>>()).push(systray::Metadata::new(
                path,
                &windows::string(tip),
                promoted != 0,
            ));
        }
    }
}
#[test]
fn input_chrome_never_reaches_promoted_icons() {
    unsafe extern "C" {
        fn tb_tray_kind(
            aid: *const u16,
            cls: *const u16,
            name: *const u16,
            main: bool,
            matches: HasExe,
            ctx: *mut c_void,
        ) -> i32;
    }
    let mut scan = TrayScan::default();
    // Preload synthetic metadata to keep the callback entirely offline.
    scan.entries
        .set(vec![systray::Metadata::new(
            r"C:\Tools\Client.exe".into(),
            "Audio Input Monitor",
            true,
        )])
        .ok()
        .unwrap();
    let mut kind = |label: &str, main: bool| unsafe {
        tb_tray_kind(
            wide("SystemTrayIcon").as_ptr(),
            wide("SystemTray.NormalButton").as_ptr(),
            wide(label).as_ptr(),
            main,
            has_exe,
            ptr::from_mut(&mut scan).cast(),
        )
    };
    for label in [
        "Show hidden icons",
        "Notification Chevron",
        "Zobrazit skryté ikony",
        "  Zobrazit skryté ikony\r\n",
    ] {
        assert_eq!(kind(label, true), 1);
    }
    for label in ["Indikátor zadávání", "Input Indicator", "Input indicator"] {
        assert_eq!(kind(label, true), 2);
        assert_eq!(kind(label, false), 2);
    }
    for label in ["Jazyk ZADÁVÁNÍ", "System INDICATOR", "Choose input"] {
        assert_eq!(kind(label, true), 2);
        assert_eq!(kind(label, false), 0);
    }
    for label in [
        "CES",
        "ENG",
        "DEU",
        "Input Switcher",
        "Přepínač vstupu",
        "Jazyk: Indikátor zadávání",
    ] {
        assert_eq!(kind(label, true), 2);
    }
    assert_eq!(kind("CES", false), 0);
    assert_eq!(kind("Audio Input Monitor", true), 0);
    for label in [
        "Pen menu",
        "Nabídka pera",
        "Virtual touchpad",
        "Virtuální touchpad",
    ] {
        assert_eq!(kind(label, true), 3);
    }
}
enum Command {
    Audio(Option<u8>, Option<bool>),
    Layout(String),
    Settings(i32),
    Refresh,
}
struct ControlsCache {
    tick: u32,
    outputs: Vec<Choice>,
    bluetooth: Option<bool>,
}
impl Default for ControlsCache {
    fn default() -> Self {
        Self {
            tick: 0,
            outputs: vec![],
            bluetooth: None,
        }
    }
}
fn controls(batch: Vec<Command>, cache: &mut ControlsCache) -> Controls {
    let mut r = Reading {
        volume: -1,
        mute: 0,
        network: 0,
        bluetooth: -1,
        battery: -1,
        charging: 0,
        minutes: -1,
        saver: 0,
        touch: 0,
        pen: 0,
    };
    let mut state = Controls::default();
    let (mut volume, mut mute, mut page, mut layout) = (-1, -1, -1, vec![]);
    let had_command = !batch.is_empty();
    for command in batch {
        match command {
            Command::Audio(v, m) => {
                if let Some(v) = v {
                    volume = v.into()
                }
                if let Some(m) = m {
                    mute = m.into()
                }
            }
            Command::Layout(s) => layout = wide(&s),
            Command::Settings(p) => page = p,
            Command::Refresh => {}
        }
    }
    let full = had_command || cache.tick == 0 || cache.tick % 5 == 0;
    cache.tick = cache.tick.wrapping_add(1);
    unsafe {
        tb_controls(
            &mut r,
            choice,
            ptr::from_mut(&mut state).cast(),
            volume,
            mute,
            if layout.is_empty() {
                ptr::null()
            } else {
                layout.as_ptr()
            },
            page,
            full,
        )
    }
    if full {
        cache.outputs = state.outputs.clone();
        cache.bluetooth = (r.bluetooth >= 0).then_some(r.bluetooth != 0);
    } else {
        state.outputs = cache.outputs.clone();
    }
    state.volume = r.volume.try_into().ok();
    state.muted = r.mute != 0;
    state.network = r.network;
    state.bluetooth = cache.bluetooth;
    state.battery = r.battery.try_into().ok();
    state.charging = r.charging != 0;
    state.minutes = r.minutes.try_into().ok();
    state.touch = r.touch != 0;
    state.pen = r.pen != 0;
    state.saver = r.saver != 0;
    state
}
struct IconScanCache {
    icons: HashMap<String, Option<Pixels>>,
    metadata: Vec<systray::Metadata>,
    metadata_at: Option<Instant>,
}
impl Default for IconScanCache {
    fn default() -> Self {
        Self {
            icons: HashMap::new(),
            metadata: vec![],
            metadata_at: None,
        }
    }
}
fn scan(
    batch: Vec<Option<TrayItem>>,
    cache: &mut IconScanCache,
) -> (Vec<TrayItem>, HashMap<String, attention::Mark>) {
    let mut scan = TrayScan::default();
    if cache
        .metadata_at
        .is_some_and(|at| at.elapsed() < Duration::from_secs(60))
    {
        let _ = scan.entries.set(cache.metadata.clone());
    }
    let mut badges = HashMap::<String, attention::Mark>::new();
    let ctx = ptr::from_mut(&mut scan).cast();
    unsafe {
        for item in batch.into_iter().flatten() {
            tb_tray(
                icon,
                ctx,
                wide(&item.runtime).as_ptr(),
                wide(&item.label).as_ptr(),
                has_exe,
            );
        }
        tb_tray(icon, ctx, ptr::null(), ptr::null(), has_exe);
        tb_taskbar_badges(taskbar_badge, ptr::from_mut(&mut badges).cast());
    }
    let mut list = std::mem::take(&mut scan.items);
    let mut seen = HashSet::new();
    list.retain(|i| !i.key.is_empty() && seen.insert(i.key.clone()));
    let entries = scan.entries();
    if cache
        .metadata_at
        .is_none_or(|at| at.elapsed() >= Duration::from_secs(60))
    {
        cache.metadata = entries.to_vec();
        cache.metadata_at = Some(Instant::now());
    }
    windows::in_apartment(|| {
        for item in &mut list {
            item.match_metadata(entries);
            if let Some(path) = &item.exe_path {
                item.icon = cache
                    .icons
                    .entry(path.clone())
                    .or_insert_with(|| desktop::tray_icon(path))
                    .clone();
            }
        }
    });
    list.retain(|item| !systray::language_button(item));
    cache
        .icons
        .retain(|path, _| list.iter().any(|i| i.exe_path.as_ref() == Some(path)));
    (list, badges)
}
struct Signal(*mut c_void);
// SAFETY: Win32 Event handles are thread-safe kernel objects.
unsafe impl Send for Signal {}
unsafe impl Sync for Signal {}
impl Signal {
    fn new() -> Self {
        Self(unsafe { tb_event_create() })
    }
    fn set(&self) {
        unsafe { tb_event_set(self.0) }
    }
    fn wait(&self, timeout_ms: u32) -> bool {
        unsafe { tb_event_wait(self.0, timeout_ms) }
    }
}
impl Drop for Signal {
    fn drop(&mut self) {
        unsafe { tb_event_close(self.0) }
    }
}
enum NoticeCommand {
    Remove(Vec<u32>),
    Refresh,
}
// Suppresses self-induced WpnUserService WAL flushes (~1-2s after every
// GetNotificationsAsync call) and applies exponential backoff if repeated
// directory events produce no toast-list change, guaranteeing 0 idle I/O.
struct DirSyncGate {
    last_snapshot: Instant,
    suppress_dir_until: Instant,
    unchanged_streak: u32,
}
impl DirSyncGate {
    const SELF_WRITE_SETTLE: Duration = Duration::from_secs(5);
    const MANUAL_COOLDOWN: Duration = Duration::from_secs(2);

    fn new(now: Instant) -> Self {
        Self {
            last_snapshot: now,
            suppress_dir_until: now + Self::SELF_WRITE_SETTLE,
            unchanged_streak: 0,
        }
    }
    fn allow_manual(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.last_snapshot) >= Self::MANUAL_COOLDOWN
    }
    fn allow_dir_event(&self, now: Instant) -> bool {
        now >= self.suppress_dir_until
    }
    fn record_snapshot(&mut self, now: Instant, changed: bool, from_dir: bool) {
        self.last_snapshot = now;
        if changed || !from_dir {
            self.unchanged_streak = 0;
            self.suppress_dir_until = now + Self::SELF_WRITE_SETTLE;
        } else {
            self.unchanged_streak = (self.unchanged_streak + 1).min(4);
            let secs = (5u64 << self.unchanged_streak).min(60);
            self.suppress_dir_until = now + Duration::from_secs(secs);
        }
    }
}
fn apply_notice_delta(current: &mut Vec<Notice>, added: Vec<Notice>, removed: &[u32]) -> bool {
    let before = current.clone();
    if !removed.is_empty() {
        current.retain(|n| !matches!(n.id, Source::Toast(id) if removed.contains(&id)));
    }
    for n in added {
        if let Some(slot) = current.iter_mut().find(|old| old.id == n.id) {
            *slot = n;
        } else {
            current.push(n);
        }
    }
    current.sort_by_key(|n| std::cmp::Reverse(n.epoch));
    *current != before
}
struct NoticeFeed {
    commands: Option<mpsc::Sender<(u64, NoticeCommand)>>,
    results: mpsc::Receiver<(u64, Vec<Notice>)>,
    signal: std::sync::Arc<Signal>,
    revision: std::cell::Cell<u64>,
}
impl Drop for NoticeFeed {
    fn drop(&mut self) {
        self.commands.take();
        self.signal.set();
    }
}
impl NoticeFeed {
    fn spawn(wake: &rune::Waker) -> Self {
        let wake = wake.clone();
        let (commands, rx) = mpsc::channel::<(u64, NoticeCommand)>();
        let (tx, results) = mpsc::sync_channel(1);
        let signal = std::sync::Arc::new(Signal::new());
        let worker_signal = std::sync::Arc::clone(&signal);
        std::thread::Builder::new()
            .name("Notifications".into())
            .spawn(move || {
                let watch = unsafe { tb_notifications_open(worker_signal.0) };
                if watch.is_null() {
                    return;
                }
                let mut current = Vec::<Notice>::new();
                let mut gate = DirSyncGate::new(Instant::now());
                let initial_ok = unsafe {
                    tb_notifications_snapshot(watch, toast, ptr::from_mut(&mut current).cast())
                };
                unsafe { tb_notifications_drain_dir(watch) };
                gate.record_snapshot(Instant::now(), initial_ok, false);
                if initial_ok {
                    current.sort_by_key(|n| std::cmp::Reverse(n.epoch));
                    if tx.send((0, current.clone())).is_err() {
                        unsafe { tb_notifications_close(watch) };
                        return;
                    }
                    wake();
                }
                let mut last_rev = 0u64;
                loop {
                    // Block at 0% CPU and 0 WpnUserService I/O until a WinRT
                    // event, explicit user command, or notification DB write arrives.
                    let woke = unsafe { tb_notifications_wait(watch, u32::MAX) };
                    let mut disconnected = false;
                    let mut rev = last_rev;
                    let mut remove_ids = Vec::<u32>::new();
                    let mut want_refresh = false;
                    loop {
                        match rx.try_recv() {
                            Ok((id, NoticeCommand::Remove(ids))) => {
                                rev = id;
                                remove_ids.extend(ids);
                            }
                            Ok((id, NoticeCommand::Refresh)) => {
                                rev = id;
                                want_refresh = true;
                            }
                            Err(mpsc::TryRecvError::Empty) => break,
                            Err(mpsc::TryRecvError::Disconnected) => {
                                disconnected = true;
                                break;
                            }
                        }
                    }
                    if disconnected {
                        break;
                    }
                    let mut changed = false;
                    if !remove_ids.is_empty() {
                        unsafe {
                            tb_notifications_remove(watch, remove_ids.as_ptr(), remove_ids.len());
                        }
                        changed |= apply_notice_delta(&mut current, vec![], &remove_ids);
                    }
                    let mut added = Vec::<Notice>::new();
                    let mut removed = Vec::<u32>::new();
                    let kind = unsafe {
                        tb_notifications_poll_changes(
                            watch,
                            toast,
                            ptr::from_mut(&mut added).cast(),
                            toast_removed,
                            ptr::from_mut(&mut removed).cast(),
                        )
                    };
                    if kind == 2 {
                        added.sort_by_key(|n| std::cmp::Reverse(n.epoch));
                        if current != added {
                            current = added;
                            changed = true;
                        }
                        unsafe { tb_notifications_drain_dir(watch) };
                        gate.record_snapshot(Instant::now(), changed, false);
                    } else if kind == 1 {
                        changed |= apply_notice_delta(&mut current, added, &removed);
                    }

                    let now = Instant::now();
                    let do_manual = want_refresh && gate.allow_manual(now);
                    let do_dir = woke == 2 && !do_manual && gate.allow_dir_event(now);
                    if woke == 2 && !do_dir && !do_manual {
                        // Absorb self-induced WAL flush without querying WpnUserService.
                        unsafe { tb_notifications_drain_dir(watch) };
                    }
                    if do_manual || do_dir {
                        if do_dir {
                            // Collapse burst writes (e.g. "Clear all") into one snapshot.
                            worker_signal.wait(350);
                            unsafe { tb_notifications_drain_dir(watch) };
                        }
                        let mut fresh = Vec::<Notice>::new();
                        if unsafe {
                            tb_notifications_snapshot(
                                watch,
                                toast,
                                ptr::from_mut(&mut fresh).cast(),
                            )
                        } {
                            fresh.sort_by_key(|n| std::cmp::Reverse(n.epoch));
                            let diff = current != fresh;
                            if diff {
                                current = fresh;
                                changed = true;
                            }
                            unsafe { tb_notifications_drain_dir(watch) };
                            gate.record_snapshot(Instant::now(), diff, do_dir);
                        } else {
                            unsafe { tb_notifications_drain_dir(watch) };
                            gate.record_snapshot(Instant::now(), false, do_dir);
                        }
                    }
                    if changed || rev != last_rev {
                        last_rev = rev;
                        if tx.send((rev, current.clone())).is_err() {
                            break;
                        }
                        wake();
                    }
                }
                unsafe { tb_notifications_close(watch) };
            })
            .ok();
        Self {
            commands: Some(commands),
            results,
            signal,
            revision: 0.into(),
        }
    }
    fn send(&self, cmd: NoticeCommand) {
        let id = self.revision.get() + 1;
        self.revision.set(id);
        if let Some(tx) = &self.commands {
            let _ = tx.send((id, cmd));
            self.signal.set();
        }
    }
    fn drain(&self, out: &mut Vec<Notice>) -> bool {
        let mut dirty = false;
        while let Ok((id, item)) = self.results.try_recv() {
            if id == self.revision.get() && *out != item {
                *out = item;
                dirty = true;
            }
        }
        dirty
    }
}
struct Feed<C, T> {
    commands: mpsc::Sender<(u64, C)>,
    results: mpsc::Receiver<(u64, T)>,
    revision: std::cell::Cell<u64>,
}
impl<C: Send + 'static, T: Send + PartialEq + Clone + 'static> Feed<C, T> {
    fn spawn(
        wake: &rune::Waker,
        secs: u64,
        mut read: impl FnMut(Vec<C>) -> T + Send + 'static,
    ) -> Self {
        let wake = wake.clone();
        let (commands, rx) = mpsc::channel::<(u64, C)>();
        let (tx, results) = mpsc::sync_channel(1);
        std::thread::spawn(move || {
            let mut batch = vec![];
            let mut rev = 0;
            let mut last: Option<T> = None;
            let mut last_rev = 0;
            loop {
                for (id, c) in rx.try_iter() {
                    rev = id;
                    batch.push(c)
                }
                let snapshot = read(std::mem::take(&mut batch));
                if last.as_ref() != Some(&snapshot) || rev != last_rev {
                    last = Some(snapshot.clone());
                    last_rev = rev;
                    if tx.send((rev, snapshot)).is_err() {
                        break;
                    }
                    wake();
                }
                let next = if secs == 0 {
                    rx.recv().map_err(|_| mpsc::RecvTimeoutError::Disconnected)
                } else {
                    rx.recv_timeout(Duration::from_secs(secs))
                };
                match next {
                    Ok((id, c)) => {
                        rev = id;
                        batch.push(c)
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                }
            }
        });
        Self {
            commands,
            results,
            revision: 0.into(),
        }
    }
    fn send(&self, c: C) {
        let id = self.revision.get() + 1;
        self.revision.set(id);
        let _ = self.commands.send((id, c));
    }
    fn drain(&self, out: &mut T) -> bool {
        let mut dirty = false;
        while let Ok((id, item)) = self.results.try_recv() {
            if id == self.revision.get() && *out != item {
                *out = item;
                dirty = true
            }
        }
        dirty
    }
}
pub(super) struct Workers {
    system: Feed<Command, Controls>,
    display: Feed<Option<u8>, Option<u8>>,
    notices: NoticeFeed,
    icons: Feed<Option<TrayItem>, (Vec<TrayItem>, HashMap<String, attention::Mark>)>,
}
impl Workers {
    pub fn start(wake: &rune::Waker) -> Self {
        assert!(!cfg!(test));
        Self {
            system: {
                let mut cache = ControlsCache::default();
                Feed::spawn(wake, 3, move |batch| controls(batch, &mut cache))
            },
            // Read DDC/CI monitor brightness once at startup, then strictly on demand.
            display: Feed::spawn(wake, 0, |batch| {
                let value = batch.into_iter().flatten().last().map_or(-1, i32::from);
                unsafe { tb_brightness(value) }.try_into().ok()
            }),
            notices: NoticeFeed::spawn(wake),
            icons: {
                let mut cache = IconScanCache::default();
                Feed::spawn(wake, 3, move |batch| scan(batch, &mut cache))
            },
        }
    }
    pub fn drain(
        &self,
        c: &mut Controls,
        b: &mut Option<u8>,
        n: &mut Vec<Notice>,
        t: &mut Vec<TrayItem>,
        badges: &mut HashMap<String, attention::Mark>,
    ) -> bool {
        let mut pair = (std::mem::take(t), std::mem::take(badges));
        let icons_dirty = self.icons.drain(&mut pair);
        *t = pair.0;
        *badges = pair.1;
        self.system.drain(c) | self.display.drain(b) | self.notices.drain(n) | icons_dirty
    }
    pub fn light(&self, v: u8) {
        self.display.send(Some(v))
    }
    pub fn refresh_quick(&self) {
        self.system.send(Command::Refresh);
        self.display.send(None);
    }
    pub fn refresh_tray(&self) {
        self.icons.send(None);
    }
    pub fn refresh_notices(&self) {
        self.notices.send(NoticeCommand::Refresh);
    }
    pub fn audio(&self, v: Option<u8>, m: Option<bool>) {
        self.system.send(Command::Audio(v, m))
    }
    pub fn layout(&self, key: &str) {
        self.system.send(Command::Layout(key.into()))
    }
    pub fn settings(&self, p: i32) {
        self.system.send(Command::Settings(p))
    }
    pub fn remove(&self, ids: Vec<u32>) {
        self.notices.send(NoticeCommand::Remove(ids))
    }
    pub fn tray(&self, item: TrayItem) {
        self.icons.send(Some(item))
    }
}

#[cfg(test)]
mod perf_tests {
    use super::*;
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    #[test]
    fn feed_suppresses_spurious_wakeups_and_supports_on_demand_mode() {
        let wakes = Arc::new(AtomicUsize::new(0));
        let polls = Arc::new(AtomicUsize::new(0));
        let w = Arc::clone(&wakes);
        let wake: rune::Waker = Arc::new(move || {
            w.fetch_add(1, Ordering::SeqCst);
        });
        let p = Arc::clone(&polls);
        let feed = Feed::<Option<u8>, u8>::spawn(&wake, 0, move |batch| {
            p.fetch_add(1, Ordering::SeqCst);
            batch.into_iter().flatten().last().unwrap_or(50)
        });
        std::thread::sleep(Duration::from_millis(80));
        // On-demand (secs=0): runs once at startup, never polls while idle.
        assert_eq!(polls.load(Ordering::SeqCst), 1);
        assert_eq!(wakes.load(Ordering::SeqCst), 1);
        let mut out = 0;
        assert!(feed.drain(&mut out));
        assert_eq!(out, 50);

        // Sending an explicit command wakes immediately.
        feed.send(Some(75));
        std::thread::sleep(Duration::from_millis(60));
        assert_eq!(polls.load(Ordering::SeqCst), 2);
        assert_eq!(wakes.load(Ordering::SeqCst), 2);
        assert!(feed.drain(&mut out));
        assert_eq!(out, 75);
    }

    #[test]
    fn notice_delta_updates_incrementally_without_full_refetch() {
        let make = |id, epoch, title: &str| Notice {
            id: Source::Toast(id),
            app: "Mail".into(),
            aumid: "mail".into(),
            title: title.into(),
            body: String::new(),
            time: String::new(),
            epoch,
        };
        let mut list = vec![make(1, 100, "First")];
        assert!(apply_notice_delta(
            &mut list,
            vec![make(2, 200, "Second")],
            &[]
        ));
        assert_eq!(
            list.iter().map(|n| n.id).collect::<Vec<_>>(),
            vec![Source::Toast(2), Source::Toast(1)]
        );
        assert!(apply_notice_delta(&mut list, vec![], &[2]));
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, Source::Toast(1));
        assert!(!apply_notice_delta(&mut list, vec![], &[999]));
    }

    #[test]
    fn dir_sync_gate_suppresses_self_writes_and_backs_off_unchanged_events() {
        let t0 = Instant::now();
        let mut gate = DirSyncGate::new(t0);
        // Self-induced WAL flush at +1s and +2s must be suppressed.
        assert!(!gate.allow_dir_event(t0 + Duration::from_secs(1)));
        assert!(!gate.allow_dir_event(t0 + Duration::from_secs(2)));
        // After 5s settle window, real external DB writes trigger a refresh.
        assert!(gate.allow_dir_event(t0 + Duration::from_secs(5)));

        // Unchanged dir-triggered snapshot backs off exponentially (10s, 20s...).
        let t1 = t0 + Duration::from_secs(6);
        gate.record_snapshot(t1, false, true);
        assert!(!gate.allow_dir_event(t1 + Duration::from_secs(9)));
        assert!(gate.allow_dir_event(t1 + Duration::from_secs(10)));

        // A real toast change resets backoff back to 5s immediately.
        let t2 = t1 + Duration::from_secs(11);
        gate.record_snapshot(t2, true, true);
        assert!(!gate.allow_dir_event(t2 + Duration::from_secs(4)));
        assert!(gate.allow_dir_event(t2 + Duration::from_secs(5)));

        // Explicit manual refresh (opening/closing Notifications) is allowed after 2s.
        assert!(!gate.allow_manual(t2 + Duration::from_secs(1)));
        assert!(gate.allow_manual(t2 + Duration::from_secs(2)));
    }
}
