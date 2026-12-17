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
    );
    fn tb_brightness(value: i32) -> i32;
    fn tb_notifications(emit: NoticeFn, ctx: *mut c_void, remove: *const u32, count: usize);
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
}
fn controls(batch: Vec<Command>) -> Controls {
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
        }
    }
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
        )
    }
    state.volume = r.volume.try_into().ok();
    state.muted = r.mute != 0;
    state.network = r.network;
    state.bluetooth = (r.bluetooth >= 0).then_some(r.bluetooth != 0);
    state.battery = r.battery.try_into().ok();
    state.charging = r.charging != 0;
    state.minutes = r.minutes.try_into().ok();
    state.touch = r.touch != 0;
    state.pen = r.pen != 0;
    state.saver = r.saver != 0;
    state
}
fn notifications(batch: Vec<Vec<u32>>) -> Vec<Notice> {
    let ids: Vec<_> = batch.into_iter().flatten().collect();
    let mut list = Vec::<Notice>::new();
    unsafe {
        tb_notifications(
            toast,
            ptr::from_mut(&mut list).cast(),
            ids.as_ptr(),
            ids.len(),
        )
    }
    list.sort_by_key(|n| std::cmp::Reverse(n.epoch));
    list
}
fn scan(
    batch: Vec<TrayItem>,
    cache: &mut HashMap<String, Option<Pixels>>,
) -> (Vec<TrayItem>, HashMap<String, attention::Mark>) {
    let mut scan = TrayScan::default();
    let mut badges = HashMap::<String, attention::Mark>::new();
    let ctx = ptr::from_mut(&mut scan).cast();
    unsafe {
        for item in batch {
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
    windows::in_apartment(|| {
        for item in &mut list {
            item.match_metadata(scan.entries());
            if let Some(path) = &item.exe_path {
                item.icon = cache
                    .entry(path.clone())
                    .or_insert_with(|| desktop::tray_icon(path))
                    .clone();
            }
        }
    });
    list.retain(|item| !systray::language_button(item));
    cache.retain(|path, _| list.iter().any(|i| i.exe_path.as_ref() == Some(path)));
    (list, badges)
}
struct Feed<C, T> {
    commands: mpsc::Sender<(u64, C)>,
    results: mpsc::Receiver<(u64, T)>,
    revision: std::cell::Cell<u64>,
}
impl<C: Send + 'static, T: Send + PartialEq + 'static> Feed<C, T> {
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
            loop {
                for (id, c) in rx.try_iter() {
                    rev = id;
                    batch.push(c)
                }
                let snapshot = read(std::mem::take(&mut batch));
                if tx.send((rev, snapshot)).is_err() {
                    break;
                }
                wake();
                match rx.recv_timeout(Duration::from_secs(secs)) {
                    Ok((id, c)) => {
                        rev = id;
                        batch.push(c)
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    Err(_) => {}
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
    display: Feed<u8, Option<u8>>,
    notices: Feed<Vec<u32>, Vec<Notice>>,
    icons: Feed<TrayItem, (Vec<TrayItem>, HashMap<String, attention::Mark>)>,
}
impl Workers {
    pub fn start(wake: &rune::Waker) -> Self {
        assert!(!cfg!(test));
        Self {
            system: Feed::spawn(wake, 1, controls),
            display: Feed::spawn(wake, 5, |batch| {
                unsafe { tb_brightness(batch.last().map_or(-1, |v| i32::from(*v))) }
                    .try_into()
                    .ok()
            }),
            notices: Feed::spawn(wake, 3, notifications),
            icons: {
                let mut cache = HashMap::new();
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
        self.display.send(v)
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
        self.notices.send(ids)
    }
    pub fn tray(&self, item: TrayItem) {
        self.icons.send(item)
    }
}
