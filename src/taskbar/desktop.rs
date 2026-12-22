use super::*;
use std::sync::mpsc::{self, Receiver, SyncSender};

pub(super) fn card_presented(hwnd: u64) -> bool {
    unsafe extern "system" {
        fn IsWindowVisible(hwnd: usize) -> i32;
        fn DwmGetWindowAttribute(hwnd: usize, attr: u32, value: *mut u32, size: u32) -> i32;
    }
    const DWMWA_CLOAKED: u32 = 14;
    let mut cloaked = 0;
    // Rune shows Windows handles cloaked until the first frame is presented.
    unsafe {
        hwnd != 0
            && IsWindowVisible(hwnd as usize) != 0
            && (DwmGetWindowAttribute(hwnd as usize, DWMWA_CLOAKED, &mut cloaked, 4) < 0
                || cloaked == 0)
    }
}

type Emit = unsafe extern "C" fn(
    *mut std::ffi::c_void,
    u64,
    u32,
    u64,
    u32,
    *const Rect,
    *const u16,
    *const u16,
    *const u16,
);
unsafe extern "C" {
    fn tb_native_quick_settings() -> bool;
    pub fn tb_no_activate(hwnd: u64);
    pub fn tb_click_through(hwnd: u64);
    pub fn tb_attach_companion(owner: u64, companion: u64);
    pub fn tb_is_foreground(hwnd: u64) -> bool;
    pub fn tb_is_iconic(hwnd: u64) -> bool;
    pub fn tb_foreground_window() -> u64;
    pub fn tb_start_is_foreground() -> bool;
    pub fn tb_apply_acrylic(hwnd: u64, dark: bool, pref: i32, enabled: bool) -> bool;
    pub fn tb_transparency() -> bool;
    pub fn tb_sync_pills(
        id: u64,
        rects: *const Rect,
        count: usize,
        dark: bool,
        acrylic: bool,
        click_through: bool,
    );
    pub fn tb_set_active_monitors(monitors: *const u64, count: usize);

    pub fn tb_start_window(bounds: *const Rect) -> u64;
    pub fn tb_animate() -> bool;
    pub fn tb_end_task(pid: u32, hwnd: u64);
    fn tb_native_overflow() -> u64;
    fn tb_native_menu(kind: i32, center: i32, bottom: i32) -> bool;
    fn tb_native_notifications() -> bool;
    pub fn tb_enable();
    pub fn tb_set_strip_height(dip: i32);
    pub fn tb_focus_bar(monitor: u64);
    pub fn tb_remember_input();
    pub fn tb_cleanup();
    fn tb_monitors(dest: *mut Monitor, cap: i32) -> i32;
    pub fn tb_changed() -> bool;
    pub fn tb_dock(hwnd: u64, id: u64);
    fn tb_rect(id: u64, m: *mut Monitor, bar: *mut Rect) -> bool;
    fn tb_clock(out: *mut u16);
    fn tb_cursor(p: *mut i32) -> bool;
    fn tb_windows(emit: Emit, dest: *mut std::ffi::c_void);
    fn tb_hooks(start: bool);
    fn tb_wait() -> bool;
    fn tb_icon(hwnd: u64, pid: u32, path: *const u16, dest: *mut u8) -> bool;
    pub fn tb_action(hwnd: u64, pid: u32, action: i32);
    pub fn tb_action_group(hwnds: *const u64, pids: *const u32, count: usize, action: i32);
    pub fn tb_focus_media_tab(
        hwnds: *const u64,
        pids: *const u32,
        count: usize,
        source: i32,
        playing: bool,
        title: *const u16,
        artist: *const u16,
        album: *const u16,
    ) -> bool;
}
/// Shows Explorer's menu and waits for it to close. Runs on a worker thread.
pub(super) fn native_menu(menu: NativeMenu, center: i32, bottom: i32) -> bool {
    unsafe { tb_native_menu(menu as i32, center, bottom) }
}
pub(super) fn open_native_quick_settings() -> bool {
    !cfg!(test) && unsafe { tb_native_quick_settings() }
}
pub(super) fn open_native_notifications() -> bool {
    !cfg!(test) && unsafe { tb_native_notifications() }
}
pub(super) fn open_native_systray_overflow() -> u64 {
    if cfg!(test) {
        return 0;
    }
    unsafe { tb_native_overflow() }
}
pub(super) fn tray_icon(path: &str) -> Option<Pixels> {
    if cfg!(test) || !local_exe(path) || !std::path::Path::new(path).is_file() {
        return None;
    }
    let mut data = vec![0; 48 * 48 * 4];
    let path: Vec<_> = path.encode_utf16().chain([0]).collect();
    if !unsafe { tb_icon(0, 0, path.as_ptr(), data.as_mut_ptr()) }
        || !data.chunks_exact(4).any(|p| p[3] != 0)
    {
        return None;
    }
    let rgba = rune::downsample_rgba(48, 48, &data, 24, 24).ok()?;
    Some(Pixels::from_rgba(24, 24, rgba))
}
pub fn monitors() -> Vec<Monitor> {
    let mut list = vec![Monitor::default(); 64];
    let len = unsafe { tb_monitors(list.as_mut_ptr(), list.len() as i32) };
    list.truncate(len as usize);
    list
}
pub fn placement(id: u64) -> Option<(Monitor, Rect)> {
    let (mut m, mut r) = (Monitor::default(), Rect::default());
    unsafe { tb_rect(id, &mut m, &mut r) }.then_some((m, r))
}
pub fn cursor() -> Option<[i32; 2]> {
    let mut p = [0; 2];
    unsafe { tb_cursor(p.as_mut_ptr()) }.then_some(p)
}
pub fn clock() -> [u16; 5] {
    let mut t = [0; 5];
    unsafe { tb_clock(t.as_mut_ptr()) };
    t
}
// The C++ callback is synchronous. The borrowed UTF-16 buffers never leave visit().
unsafe extern "C" fn emit(
    dest: *mut std::ffi::c_void,
    hwnd: u64,
    pid: u32,
    monitor_id: u64,
    flags: u32,
    frame: *const Rect,
    title: *const u16,
    path: *const u16,
    id: *const u16,
) {
    unsafe {
        let id = windows::string(id);
        let frame = if frame.is_null() {
            Rect::default()
        } else {
            *frame
        };
        (*dest.cast::<Vec<Window>>()).push(Window {
            hwnd,
            pid,
            monitor_id,
            is_foreground: flags & 1 != 0,
            is_minimized: flags & 2 != 0,
            is_flashing: flags & 4 != 0,
            is_maximized: flags & 8 != 0,
            frame,
            title: windows::string(title),
            exe_path: windows::string(path),
            aumid: (!id.is_empty()).then_some(id),
            icon: None,
        });
    }
}
type WindowMeta = (
    u64,
    u32,
    u64,
    bool,
    bool,
    bool,
    bool,
    Rect,
    String,
    String,
    Option<String>,
);
fn window_meta(w: &Window) -> WindowMeta {
    (
        w.hwnd,
        w.pid,
        w.monitor_id,
        w.is_foreground,
        w.is_minimized,
        w.is_maximized,
        w.is_flashing,
        w.frame,
        w.title.clone(),
        w.exe_path.clone(),
        w.aumid.clone(),
    )
}
pub enum Update {
    List(Vec<Window>),
    Pin(String, Pixels),
    PinName(String, String),
}
pub struct Tracker {
    pub rx: Receiver<Update>,
}
impl Tracker {
    pub fn spawn(wake: rune::Waker, pins: Vec<String>) -> Self {
        let (send, rx) = mpsc::channel();
        std::thread::spawn(move || {
            windows::in_apartment(|| {
                let icon = |hwnd, pid, path: &str| {
                    let mut data = vec![0; 48 * 48 * 4];
                    let path: Vec<_> = path.encode_utf16().chain([0]).collect();
                    unsafe { tb_icon(hwnd, pid, path.as_ptr(), data.as_mut_ptr()) }
                        .then(|| Pixels::from_rgba(48, 48, data))
                };
                let mut resolved_aumids = std::collections::HashSet::<String>::new();
                let mut resolve_aumid = |id: &str| {
                    if !shell_aumid(id) || !resolved_aumids.insert(id.to_ascii_lowercase()) {
                        return;
                    }
                    let (name, bmp) = windows::aumid_info(id);
                    if let Some(name) = name {
                        let _ = send.send(Update::PinName(id.to_owned(), name));
                    }
                    if let Some(bmp) = bmp {
                        let _ = send.send(Update::Pin(
                            id.to_owned(),
                            Pixels::from_rgba(bmp.w, bmp.h, bmp.rgba),
                        ));
                    }
                };
                for pin in pins {
                    if local_exe(&pin) {
                        if let Some(im) = icon(0, 0, &pin) {
                            let _ = send.send(Update::Pin(pin, im));
                        }
                    } else if shell_aumid(&pin) {
                        resolve_aumid(&pin);
                    }
                }
                unsafe { tb_hooks(true) };
                let mut cache = HashMap::new();
                let mut last_frames = HashMap::<(u64, u32), Rect>::new();
                let mut prev: Option<Vec<WindowMeta>> = None;
                loop {
                    let mut list = Vec::<Window>::new();
                    unsafe { tb_windows(emit, (&mut list as *mut Vec<Window>).cast()) };
                    cache.retain(|pair, _| list.iter().any(|w| *pair == (w.hwnd, w.pid)));
                    last_frames.retain(|pair, _| list.iter().any(|w| *pair == (w.hwnd, w.pid)));
                    for w in &mut list {
                        let key = (w.hwnd, w.pid);
                        if !w.is_minimized && w.frame.width() > 0 && w.frame.height() > 0 {
                            last_frames.insert(key, w.frame);
                        } else if w.is_minimized
                            && let Some(&saved) = last_frames.get(&key)
                        {
                            w.frame = saved;
                        }
                    }
                    let meta: Vec<WindowMeta> = list.iter().map(window_meta).collect();
                    if prev.as_ref() != Some(&meta) {
                        for w in &mut list {
                            w.icon = cache
                                .entry((w.hwnd, w.pid))
                                .or_insert_with(|| icon(w.hwnd, w.pid, &w.exe_path))
                                .clone();
                            if let Some(id) = w.aumid.as_deref() {
                                resolve_aumid(id);
                            }
                        }
                        if send.send(Update::List(list)).is_err() {
                            break;
                        }
                        prev = Some(meta);
                        wake();
                    }
                    let last = Instant::now();
                    while last.elapsed() < Duration::from_secs(10) {
                        if unsafe { tb_wait() } {
                            std::thread::sleep(Duration::from_millis(55));
                            break;
                        }
                    }
                }
                unsafe { tb_hooks(false) };
            })
        });
        Self { rx }
    }
}

use std::ffi::c_void;
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
type JumpEmit = unsafe extern "C" fn(
    *mut c_void,
    *const u16,
    *const u16,
    *const u16,
    *const u16,
    *const u16,
    *const u16,
    i32,
);
unsafe extern "C" {
    fn tb_jump_list(id: *const u16, exe: *const u16, emit: JumpEmit, ctx: *mut c_void);
    fn tb_jump_open(file: *const u16, args: *const u16, dir: *const u16);
    fn tb_media_begin(id: *const u16, exe: *const u16) -> *mut c_void;
    fn tb_media_state(session: *mut c_void, op: i32) -> i32;
    fn tb_media_end(session: *mut c_void);
    pub fn tb_fit_popup(h: u64, r: *const Rect);
}
#[derive(Clone, Default)]
pub struct Jump {
    pub category: String,
    pub title: String,
    pub file: String,
    pub args: String,
    pub dir: String,
    pub icon: String,
    pub index: i32,
    pub artwork: Option<Pixels>,
}
unsafe extern "C" fn jump_emit(
    ctx: *mut c_void,
    category: *const u16,
    title: *const u16,
    file: *const u16,
    args: *const u16,
    dir: *const u16,
    icon: *const u16,
    index: i32,
) {
    unsafe {
        let list = &mut *ctx.cast::<Vec<Jump>>();
        list.push(Jump {
            category: windows::string(category),
            title: windows::string(title),
            file: windows::string(file),
            args: windows::string(args),
            dir: windows::string(dir),
            icon: windows::string(icon),
            index,
            artwork: None,
        });
    }
}
pub fn launch(item: Jump) {
    if cfg!(test) {
        return;
    }
    std::thread::spawn(move || {
        windows::in_apartment(|| unsafe {
            tb_jump_open(
                wide(&item.file).as_ptr(),
                wide(&item.args).as_ptr(),
                wide(&item.dir).as_ptr(),
            )
        })
    });
}
pub enum Details {
    Jumps(Vec<Jump>),
    Media(i32),
}
pub fn details(
    handle: rune::AppHandle<State>,
    serial: u64,
    kind: Surface,
    id: String,
    exe: String,
) -> Option<SyncSender<i32>> {
    if cfg!(test) {
        return None;
    }
    let (tx, rx) = mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let publish = move |details| {
            handle.update(move |s, tx| {
                if !s.interactive_bar() {
                    return;
                }
                if kind == Surface::Preview
                    && s.shell.overflow_serial == serial
                    && let Some(p) = &mut s.shell.overflow_preview
                {
                    if let Details::Media(flags) = details {
                        p.media = flags;
                    }
                    s.fit_overflow_preview();
                    tx.instant();
                    return;
                }
                if s.shell.serial == serial
                    && let Some(p) = &mut s.shell.popup
                    && p.kind == kind
                {
                    match details {
                        Details::Jumps(items) => p.jumps = items,
                        Details::Media(flags) => p.media = flags,
                    }
                    s.fit_popup();
                    tx.instant();
                }
            })
        };
        let exe_path = exe;
        let (id, exe) = (wide(&id), wide(&exe_path));
        if kind == Surface::Menu {
            let mut list = Vec::<Jump>::new();
            windows::in_apartment(|| unsafe {
                tb_jump_list(
                    id.as_ptr(),
                    exe.as_ptr(),
                    jump_emit,
                    std::ptr::from_mut(&mut list).cast(),
                )
            });
            for j in &mut list {
                // Never request an icon for a network target. Use a generic glyph for indexed resources.
                if j.index == 0 && local_exe(&j.icon) && j.icon.eq_ignore_ascii_case(&exe_path) {
                    j.artwork = tray_icon(&j.icon);
                }
            }
            if !list.is_empty() {
                publish(Details::Jumps(list));
            }
        } else {
            let session = unsafe { tb_media_begin(id.as_ptr(), exe.as_ptr()) };
            if session.is_null() {
                return;
            }
            let mut previous = 0;
            let mut op = 0;
            loop {
                let flags = unsafe { tb_media_state(session, op) };
                if previous != flags {
                    publish(Details::Media(flags));
                    previous = flags;
                }
                op = match rx.recv_timeout(Duration::from_millis(650)) {
                    Ok(action) => action,
                    Err(mpsc::RecvTimeoutError::Timeout) => 0,
                    Err(_) => break,
                };
            }
            unsafe { tb_media_end(session) }
        }
    });
    (kind == Surface::Preview).then_some(tx)
}
#[cfg(test)]
mod tests {
    use super::*;
    unsafe extern "C" {
        fn tb_jump_parse(p: *const u8, len: usize, auto: bool) -> i32;
        fn tb_app_hash(p: *const u16) -> u64;
    }
    #[test]
    fn media_identity_without_session_access() {
        unsafe extern "C" {
            fn tb_media_match(source: *const u16, app: *const u16, exe: *const u16) -> i32;
        }
        for (source, app, exe, score) in [
            ("Chrome", "Chrome", r"C:\Fixture\chrome.exe", 4),
            ("MSEdge", "", r"C:\Fixture\msedge.exe", 2),
            (adapters::SPOTIFY, "", "Spotify.exe", 2),
            ("VLC.exe", "", "vlc.EXE", 2),
            ("AppleInc.AppleMusic_example!App", "", "AppleMusic.exe", 2),
            (
                "Microsoft.ZuneMusic_example!App",
                "",
                "Microsoft.Media.Player.exe",
                2,
            ),
            ("SpotifyHelper.exe", "", "Spotify.exe", 0),
            ("chrome.exe", "Edge", "msedge.exe", 0),
        ] {
            assert_eq!(
                unsafe {
                    tb_media_match(
                        wide(source).as_ptr(),
                        wide(app).as_ptr(),
                        wide(exe).as_ptr(),
                    )
                },
                score
            );
        }
    }
    #[test]
    fn synthetic_ole_numbered_link_roundtrip() {
        unsafe extern "C" {
            fn tb_jump_fixture(emit: JumpEmit, ctx: *mut c_void) -> bool;
        }
        let mut items = Vec::<Jump>::new();
        assert!(windows::in_apartment(|| unsafe {
            tb_jump_fixture(jump_emit, std::ptr::from_mut(&mut items).cast())
        }));
        let j = &items[0];
        assert_eq!(j.category, "Pinned");
        assert_eq!(j.title, "Meeting");
        assert_eq!(j.file, r"C:\Fixture\Sample.exe");
        assert_eq!(j.args, "--fixture");
        assert_eq!(j.dir, r"C:\Fixture");
        assert_eq!(j.icon, j.file);
        assert_eq!(j.index, 7);
    }
    #[test]
    fn app_hash_explorer_and_perl() {
        for (key, value) in [
            ("MICROSOFT.WINDOWS.EXPLORER", 0xf01b4d95cf55d32a),
            (r"C:\STRAWBERRY\PERL\BIN\PERL.EXE", 0x1f5c8aa37e9ae027),
        ] {
            assert_eq!(unsafe { tb_app_hash(wide(key).as_ptr()) }, value);
        }
    }
    fn parse(bytes: &[u8], auto: bool) -> i32 {
        unsafe { tb_jump_parse(bytes.as_ptr(), bytes.len(), auto) }
    }
    fn check(bytes: &[u8], auto: bool) {
        assert_eq!(parse(bytes, auto), 1);
        for n in 0..bytes.len() {
            assert_eq!(parse(&bytes[..n], auto), -1, "{n}");
        }
    }
    #[test]
    fn automatic_bounds_and_property_store() {
        for version in [1, 3, 4] {
            let mut b = vec![0; 32 + if version == 1 { 112 } else { 128 }];
            b[0] = version;
            b[4] = 1;
            b[32 + 88] = 17;
            b.extend([1, 0, 65, 0]);
            if version > 1 {
                b.extend([2, 0, 0, 0, 1, 2]);
            }
            check(&b, true);
            b[7] = 255;
            assert_eq!(parse(&b, true), -1);
        }
    }
    #[test]
    fn custom_utf16_categories_tasks_and_link_bounds() {
        let cls = [1, 20, 2, 0, 0, 0, 0, 0, 192, 0, 0, 0, 0, 0, 0, 70];
        for name in ["Recent chats", "Úlohy", ""] {
            let mut b = vec![2, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0];
            if name.is_empty() {
                b.extend(2u32.to_le_bytes());
            } else {
                b.extend([0; 4]);
                b.extend((name.encode_utf16().count() as u16).to_le_bytes());
                b.extend(name.encode_utf16().flat_map(u16::to_le_bytes));
            }
            b.extend(1u32.to_le_bytes());
            b.extend(cls);
            b.extend(76u32.to_le_bytes());
            b.extend(cls);
            b.extend([0; 60]);
            b.extend([0xab, 0xfb, 0xbf, 0xba]);
            check(&b, false);
            let n = b.len();
            b[n - 8] = 255;
            assert_eq!(parse(&b, false), -1);
        }
    }
}
