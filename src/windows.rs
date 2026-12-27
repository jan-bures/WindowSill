//! Windows interfaces are invoked on worker threads. No caller-supplied command lines.
use std::{collections::HashSet, ffi::c_void, io::Write, path::Path};

type Emit = unsafe extern "C" fn(*mut c_void, i32, *const u16, *const u16, *const u16);

/// Read the package app ID from an execution alias without starting its target.
pub fn execution_alias_id(path: &Path) -> Option<String> {
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    unsafe extern "system" {
        fn DeviceIoControl(
            file: *mut c_void,
            code: u32,
            input: *const c_void,
            input_len: u32,
            output: *mut c_void,
            capacity: u32,
            returned: *mut u32,
            overlapped: *mut c_void,
        ) -> i32;
    }
    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x00200000;
    const FSCTL_GET_REPARSE_POINT: u32 = 0x900a8;
    const IO_REPARSE_TAG_APPEXECLINK: u32 = 0x8000001b;
    let file = std::fs::OpenOptions::new()
        .access_mode(0)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .ok()?;
    let mut buf = [0u16; 8192];
    let mut bytes = 0;
    // The synchronous call borrows the open handle and the bounded output buffer.
    let ok = unsafe {
        DeviceIoControl(
            file.as_raw_handle(),
            FSCTL_GET_REPARSE_POINT,
            std::ptr::null(),
            0,
            buf.as_mut_ptr().cast(),
            std::mem::size_of_val(&buf) as u32,
            &mut bytes,
            std::ptr::null_mut(),
        )
    };
    if ok == 0
        || bytes < 12
        || u32::from(buf[0]) | (u32::from(buf[1]) << 16) != IO_REPARSE_TAG_APPEXECLINK
    {
        return None;
    }
    // Eight-byte reparse header, four-byte version, then NUL-terminated UTF-16 strings.
    let data = buf.get(6..bytes as usize / 2)?;
    let mut strings = data.split(|&ch| ch == 0);
    let family = String::from_utf16(strings.next()?).ok()?;
    let id = String::from_utf16(strings.next()?).ok()?;
    strings.next()?;
    (id.split_once('!')?.0 == family).then_some(id)
}
unsafe extern "C" {
    fn fm_install_resize_snap(first: u32, minimum: f32, phone: i32) -> i32;
    fn fm_set_resize_phone(phone: i32, adjust: i32);
    fn fm_current_window_size(width: *mut f32, height: *mut f32) -> i32;
    fn fm_background();
    fn fm_user_info(name: *mut u16, cap: u32, rgba: *mut u8) -> i32;
    fn fm_phone_action(action: i32) -> i32;
    #[cfg(not(test))]
    fn fm_open_companion_uri(uri: *const u16) -> i32;
    fn fm_open_settings(uri: i32) -> i32;
    fn fm_open_known_folder(id: i32) -> i32;
    fn fm_reveal(kind: i32, path: *const u16, expected: *const u16) -> i32;
    #[cfg(not(test))]
    fn fm_desktop_session();
    #[cfg(not(test))]
    fn fm_power_action(kind: i32) -> i32;
    fn fm_begin() -> i32;
    fn fm_end();
    fn fm_link_aumid(path: *const u16, out: *mut u16, cap: i32) -> i32;
    fn fm_catalog(emit: Emit, ctx: *mut c_void) -> i32;
    fn fm_catalog_watch_open() -> *mut c_void;
    fn fm_catalog_watch_wait(watch: *mut c_void, debounce_ms: u32, max_wait_ms: u32) -> i32;
    fn fm_catalog_watch_close(watch: *mut c_void);
    fn fm_check_art(path: *const u16) -> i32;
    fn fm_icon(kind: i32, path: *const u16, rgba: *mut u8, cap: i32, advertised: *mut i32) -> i32;
    fn fm_launch(kind: i32, path: *const u16, expected: *const u16, admin: i32) -> i32;
    fn fm_launch_aumid(value: *const u16) -> i32;
    fn fm_aumid_info(
        value: *const u16,
        name: *mut u16,
        name_cap: i32,
        rgba: *mut u8,
        cap: i32,
    ) -> i32;
    fn fm_search(terms: *const u16, emit: Emit, ctx: *mut c_void) -> i32;
    fn fm_open(path: *const u16, mode: i32) -> i32;
    fn fm_app_paths(emit: Emit, ctx: *mut c_void);
    #[cfg(not(test))]
    fn fm_open_settings_uri(uri: *const u16) -> i32;
    #[cfg(not(test))]
    fn fm_run_command(file: *const u16, args: *const u16, mode: i32) -> i32;
    #[cfg(not(test))]
    fn fm_run_raw(raw: *const u16, mode: i32) -> i32;
    #[cfg(not(test))]
    fn fm_open_local_path(path: *const u16, mode: i32) -> i32;
    #[cfg(not(test))]
    fn fm_copy_text(text: *const u16) -> i32;
}
#[derive(Clone, PartialEq, Eq)]
pub struct Entry {
    // Alternate Start links with the same resolved target and arguments.
    pub aliases: Vec<String>,
    pub kind: i32,
    pub name: String,
    pub path: String,
    pub identity: String,
}
#[derive(Clone, PartialEq, Eq)]
pub struct FileHit {
    pub path: String,
    pub folder: bool,
}
pub struct Bitmap {
    pub advertised: bool,
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
pub fn open_companion(uri: &str) -> bool {
    if !crate::phone_card::allowed(uri) {
        return false;
    }
    #[cfg(not(test))]
    unsafe {
        fm_open_companion_uri(wide(uri).as_ptr()) == 1
    }
    #[cfg(test)]
    false
}
pub fn app_paths() -> Vec<(String, String)> {
    if cfg!(test) {
        return vec![];
    }
    let mut rows = Vec::new();
    unsafe { fm_app_paths(collect, context(&mut rows)) };
    rows.into_iter().map(|r| (r.name, r.path)).collect()
}
pub fn open_settings_uri(uri: &str) -> bool {
    if uri.contains('\0') {
        return false;
    }
    #[cfg(not(test))]
    unsafe {
        fm_open_settings_uri(wide(uri).as_ptr()) == 1
    }
    #[cfg(test)]
    false
}
pub fn run_command(file: &str, args: &str, mode: u8) -> bool {
    if file.is_empty() || file.contains('\0') || args.contains('\0') {
        return false;
    }
    #[cfg(not(test))]
    unsafe {
        fm_run_command(wide(file).as_ptr(), wide(args).as_ptr(), i32::from(mode)) == 1
    }
    #[cfg(test)]
    {
        let _ = (file, args, mode);
        false
    }
}
pub fn run_raw(command: &str, mode: u8) -> bool {
    if command.trim().is_empty() || command.contains('\0') {
        return false;
    }
    #[cfg(not(test))]
    unsafe {
        fm_run_raw(wide(command).as_ptr(), i32::from(mode)) == 1
    }
    #[cfg(test)]
    {
        let _ = (command, mode);
        false
    }
}
pub fn open_local_path(path: &str, reveal: bool) -> bool {
    if path.is_empty() || path.contains('\0') {
        return false;
    }
    #[cfg(not(test))]
    unsafe {
        fm_open_local_path(wide(path).as_ptr(), i32::from(reveal)) == 1
    }
    #[cfg(test)]
    {
        let _ = (path, reveal);
        false
    }
}
pub fn copy_text(text: &str) -> bool {
    if text.contains('\0') {
        return false;
    }
    #[cfg(not(test))]
    unsafe {
        fm_copy_text(wide(text).as_ptr()) == 1
    }
    #[cfg(test)]
    {
        let _ = text;
        false
    }
}
pub(crate) unsafe fn string(p: *const u16) -> String {
    // SAFETY: the C++ adapter provides non-null, NUL-terminated UTF-16 for this callback.
    unsafe {
        let mut len = 0;
        while *p.add(len) != 0 {
            len += 1
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(p, len))
    }
}
unsafe extern "C" fn collect(
    ctx: *mut c_void,
    kind: i32,
    name: *const u16,
    path: *const u16,
    identity: *const u16,
) {
    // SAFETY: native calls synchronously borrow the Vec for the duration of this call only.
    unsafe {
        let rows = &mut *ctx.cast::<Vec<Entry>>();
        rows.push(Entry {
            aliases: vec![],
            kind,
            name: string(name),
            path: string(path),
            identity: string(identity),
        });
    }
}
fn context(rows: &mut Vec<Entry>) -> *mut c_void {
    std::ptr::from_mut(rows).cast()
}
pub fn in_apartment<T>(work: impl FnOnce() -> T) -> T {
    struct Guard(bool);
    impl Drop for Guard {
        fn drop(&mut self) {
            if self.0 {
                unsafe { fm_end() }
            }
        }
    }
    let _guard = Guard(unsafe { fm_begin() == 1 });
    work()
}
pub fn link_aumid(path: &str) -> Option<String> {
    if cfg!(test) || path.is_empty() {
        return None;
    }
    let mut buf = vec![0u16; 512];
    if unsafe { fm_link_aumid(wide(path).as_ptr(), buf.as_mut_ptr(), buf.len() as i32) } == 1 {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let s = String::from_utf16_lossy(&buf[..len]).trim().to_owned();
        if !s.is_empty() {
            return Some(s);
        }
    }
    None
}
pub fn launch_aumid(aumid: &str) -> bool {
    if cfg!(test) || aumid.is_empty() || aumid.contains('\0') {
        return false;
    }
    unsafe { fm_launch_aumid(wide(aumid).as_ptr()) == 1 }
}
pub fn aumid_info(aumid: &str) -> (Option<String>, Option<Bitmap>) {
    if cfg!(test) || aumid.is_empty() || aumid.contains('\0') {
        return (None, None);
    }
    let mut name_buf = vec![0u16; 256];
    let mut rgba = vec![0u8; 256 * 256 * 4];
    let packed = unsafe {
        fm_aumid_info(
            wide(aumid).as_ptr(),
            name_buf.as_mut_ptr(),
            name_buf.len() as i32,
            rgba.as_mut_ptr(),
            rgba.len() as i32,
        )
    };
    if packed == 0 {
        return (None, None);
    }
    let len = name_buf
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(name_buf.len());
    let name = String::from_utf16_lossy(&name_buf[..len]).trim().to_owned();
    let name = (!name.is_empty()).then_some(name);
    let icon = if packed > 0 {
        let p = packed as u32;
        let (w, h) = (p >> 16, p & 0xffff);
        if w > 0 && h > 0 && w <= 256 && h <= 256 {
            rgba.truncate((w * h * 4) as usize);
            Some(Bitmap {
                w,
                h,
                rgba,
                advertised: false,
            })
        } else {
            None
        }
    } else {
        None
    };
    (name, icon)
}
pub fn catalog() -> (Vec<Entry>, [usize; 3], i32) {
    let mut entries = Vec::new();
    let result = unsafe { fm_catalog(collect, context(&mut entries)) };
    let mut counts = [0usize; 3];
    let mut seen = std::collections::HashMap::<String, usize>::new();
    let mut distinct: Vec<Entry> = Vec::new();
    for a in entries {
        counts[a.kind as usize] += 1;
        if a.name.trim().is_empty() {
            continue;
        }
        let key = a.key();
        if let Some(&i) = seen.get(&key) {
            if a.kind != 2 && distinct[i].kind != 2 {
                distinct[i].aliases.push(a.path);
            }
        } else {
            seen.insert(key, distinct.len());
            distinct.push(a);
        }
    }
    distinct.sort_by_cached_key(|a| a.name.to_lowercase());
    (distinct, counts, result)
}

pub struct CatalogWatch(*mut c_void);
impl CatalogWatch {
    pub fn open() -> Option<Self> {
        let ptr = unsafe { fm_catalog_watch_open() };
        (!ptr.is_null()).then_some(Self(ptr))
    }
    pub fn wait(&mut self, debounce_ms: u32, max_wait_ms: u32) -> bool {
        unsafe { fm_catalog_watch_wait(self.0, debounce_ms, max_wait_ms) == 1 }
    }
}
impl Drop for CatalogWatch {
    fn drop(&mut self) {
        unsafe { fm_catalog_watch_close(self.0) }
    }
}
impl Entry {
    // Opaque local persistence key. The only activation target is a fresh catalog entry.
    pub fn key(&self) -> String {
        let mut hash = 0xcbf29ce484222325u64;
        let (target, args) = self
            .identity
            .split_once('\n')
            .unwrap_or((&self.identity, ""));
        for b in target.to_lowercase().bytes().chain([0]).chain(args.bytes()) {
            hash = (hash ^ u64::from(b)).wrapping_mul(0x100000001b3);
        }
        format!("{hash:016x}")
    }
    pub fn launch(&self) -> bool {
        self.launch_with_admin(false)
    }
    pub fn launch_with_admin(&self, admin: bool) -> bool {
        unsafe {
            fm_launch(
                self.kind,
                wide(&self.path).as_ptr(),
                wide(&self.identity).as_ptr(),
                i32::from(admin),
            ) == 1
        }
    }
    pub fn icon(&self) -> Option<Bitmap> {
        if self.kind >= 1000 {
            return Some(crate::smoke::fixture_icon(self.kind - 1000));
        }
        let mut advertised = 0;
        let mut rgba = vec![0u8; 256 * 256 * 4];
        let packed = unsafe {
            fm_icon(
                self.kind,
                wide(&self.path).as_ptr(),
                rgba.as_mut_ptr(),
                rgba.len() as i32,
                &mut advertised,
            )
        } as u32;
        let (w, h) = (packed >> 16, packed & 0xffff);
        if w == 0 || h == 0 || w > 256 || h > 256 {
            return None;
        }
        rgba.truncate((w * h * 4) as usize);
        Some(Bitmap {
            w,
            h,
            rgba,
            advertised: advertised != 0,
        })
    }
}
impl FileHit {
    pub fn name(&self) -> &str {
        self.path.rsplit('\\').next().unwrap_or(&self.path)
    }
    pub fn open(&self, location: bool) -> bool {
        unsafe { fm_open(wide(&self.path).as_ptr(), location as i32) == 1 }
    }
}
pub fn search(q: &str) -> Result<Vec<FileHit>, i32> {
    if q.contains('\0') || q.encode_utf16().count() > 256 {
        return Err(-1);
    }
    let mut rows = Vec::new();
    let hr = unsafe { fm_search(wide(q).as_ptr(), collect, context(&mut rows)) };
    if hr < 0 {
        return Err(hr);
    }
    let mut paths = HashSet::new();
    let mut hits: Vec<_> = rows
        .into_iter()
        .filter(|r| paths.insert(r.name.to_lowercase()))
        .map(|r| FileHit {
            folder: r.kind == 2,
            path: r.name,
        })
        .collect();
    let needle = q.to_lowercase();
    hits.sort_by_key(|r| !r.name().to_lowercase().contains(&needle));
    hits.truncate(8);
    Ok(hits)
}
// Multi-frame ICO with distinct edge-to-edge colours, deliberately putting
// the largest frame in the middle. Run the same WIC path as desktop shortcuts.
pub fn verify_icon(dir: &Path) {
    use image::ImageEncoder;
    let path = dir.join("frames.ico");
    let mut ico = vec![0, 0, 1, 0, 3, 0];
    let mut payload = Vec::new();
    for (edge, red) in [(16u8, 100u8), (48, 230), (32, 30)] {
        let n = u32::from(edge);
        let mut frame = vec![];
        image::codecs::png::PngEncoder::new(&mut frame)
            .write_image(
                &[red, 60, 30, 255].repeat((n * n) as usize),
                n,
                n,
                image::ExtendedColorType::Rgba8,
            )
            .unwrap();
        ico.extend([edge, edge, 0, 0, 1, 0, 32, 0]);
        ico.extend((frame.len() as u32).to_le_bytes());
        ico.extend((54 + payload.len() as u32).to_le_bytes());
        payload.extend(frame);
    }
    ico.extend(payload);
    std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&path)
        .unwrap()
        .write_all(&ico)
        .unwrap();
    let ok = unsafe { fm_check_art(wide(&path.to_string_lossy()).as_ptr()) };
    std::fs::remove_file(path).unwrap();
    assert_eq!(ok, 1);
}
#[test]
fn largest_unframed_icon() {
    let dir = std::env::temp_dir().join(crate::adapters::store::new_id().unwrap());
    std::fs::create_dir(&dir).unwrap();
    verify_icon(&dir);
    std::fs::remove_dir(dir).unwrap();
}
pub fn verify(out: &Path) -> bool {
    let Ok(mut log) = std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(out.join("verification.txt"))
    else {
        return false;
    };
    {
        let card = Some(crate::phone_card::synthetic());
        let (actions, recent, overflow, hero, status, previews) =
            card.as_ref().map_or_else(Default::default, |c| {
                (
                    c.actions.len(),
                    c.recent.len(),
                    c.overflow_actions.len(),
                    c.hero_images.len(),
                    c.status_items.len(),
                    c.recent.iter().filter(|r| r.preview.is_some()).count(),
                )
            });
        let _ = writeln!(
            log,
            "phone_card_loaded={} actions={actions} recent={recent} overflow={overflow} hero={hero} status={status} previews={previews}",
            card.is_some()
        );
    }
    let _ = writeln!(
        log,
        "synthetic_catalog_and_search=true desktop_dispatch=false"
    );
    let mut rt = crate::spec()
        .with_state(crate::State::new(
            crate::Prefs::load(Some(out.join("isolated-pins.json"))),
            false,
        ))
        .headless_runtime((812., 720.), rune::Env::new(false, 1.));
    rt.state.shell.usage = crate::taskbar::ai_usage::Usage::fixture();
    rt.state.live.simulated = true;
    rt.state.live.http = std::sync::Arc::new(crate::adapters::http::Offline);
    crate::smoke::verify_taskbar(out);
    crate::smoke::private_runtime(&mut rt, &mut log)
}

#[test]
fn internet_shortcuts_require_one_exact_launcher_url() {
    unsafe extern "C" {
        fn fm_check_internet(text: *const u16, expected: *const u16) -> i32;
    }
    let accepts = |text: &str, expected: &str| unsafe {
        fm_check_internet(wide(text).as_ptr(), wide(expected).as_ptr()) == 1
    };
    for scheme in [
        "steam",
        "com.epicgames.launcher",
        "uplay",
        "battlenet",
        "xbox",
        "ea",
        "gog",
        "itch",
        "STEAM",
        "file",
        "javascript",
        "data",
        "vbscript",
        "ms-msdt",
        "cmd",
        "http",
        "https",
        "steam.extension",
    ] {
        let text = format!("[InternetShortcut]\r\nURL={scheme}://run/1\r\n");
        assert_eq!(
            accepts(&text, &format!("url:{scheme}://run/1")),
            matches!(
                scheme,
                "steam"
                    | "com.epicgames.launcher"
                    | "uplay"
                    | "battlenet"
                    | "xbox"
                    | "ea"
                    | "gog"
                    | "itch"
                    | "STEAM"
            )
        );
    }
    let text = "[InternetShortcut]\nURL=steam://run/1";
    assert!(!accepts(text, "url:steam://run/2"));
    for suffix in [
        " ",
        "\t",
        "\u{00a0}",
        "\nURL=file:///sample",
        "\n[InternetShortcut]\nURL=steam://run/1",
        "\nIconFile=\\\\server\\bad.ico",
        "\nIconFile=relative.ico",
        "\nIconIndex=1x",
    ] {
        let value = format!("{text}{suffix}");
        assert!(!accepts(
            &value,
            &format!("url:steam://run/1{}", suffix.split('\n').next().unwrap())
        ));
    }
}

pub fn background() {
    unsafe { fm_background() }
}
pub fn user_info() -> (String, Option<rune::Pixels>) {
    let mut name = [0u16; 512];
    let mut bytes = vec![0; 64 * 64 * 4];
    let has = unsafe { fm_user_info(name.as_mut_ptr(), 512, bytes.as_mut_ptr()) };
    let label = String::from_utf16_lossy(&name[..name.iter().position(|&x| x == 0).unwrap_or(512)]);
    (
        if label.trim().is_empty() {
            "Account".into()
        } else {
            label
        },
        (has == 1).then(|| rune::Pixels::from_rgba(64, 64, bytes)),
    )
}
impl Entry {
    pub fn reveal(&self) -> bool {
        unsafe {
            fm_reveal(
                self.kind,
                wide(&self.path).as_ptr(),
                wide(&self.identity).as_ptr(),
            ) == 1
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemAction {
    Folder(usize),
    Settings(i32),
    Power(i32),
    Phone(i32),
}
#[cfg(not(test))]
pub fn desktop_session() {
    unsafe { fm_desktop_session() }
}
impl SystemAction {
    pub fn execute(self) -> bool {
        unsafe {
            match self {
                Self::Folder(0) => fm_open_settings(0) == 1,
                Self::Folder(n @ 1..=8) => fm_open_known_folder(n as i32) == 1,
                Self::Phone(action) => fm_phone_action(action) == 1,
                Self::Settings(uri) => fm_open_settings(uri) == 1,
                #[cfg(not(test))]
                Self::Power(n) => fm_power_action(n) == 1,
                _ => false,
            }
        }
    }
}

#[derive(Default)]
pub struct Resize {
    installed: bool,
    pending: Option<((u16, f32), std::time::Instant)>,
}
impl Resize {
    pub fn phone(&mut self, open: bool) {
        if self.installed {
            unsafe { fm_set_resize_phone(open.into(), 1) };
        }
    }
    pub fn poll(&mut self, prefs: &mut crate::Prefs, loading: bool, tx: &mut crate::Tx) -> bool {
        use crate::board::*;
        use std::time::{Duration, Instant};
        // Setup may precede creation of Rune's top-level window.
        if !self.installed {
            self.installed = unsafe {
                fm_install_resize_snap(MIN_MEDIUM.into(), MIN_HEIGHT, prefs.show_phone.into()) != 0
            };
            if !self.installed {
                tx.wake_after(Duration::from_millis(100));
                return false;
            }
        }
        let (mut width, mut height) = (0., 0.);
        let status = unsafe { fm_current_window_size(&mut width, &mut height) };
        if status <= 0 {
            self.pending = None;
            // A final WM_SIZE can arrive before WM_EXITSIZEMOVE. Check once
            // more after dragging, but leave minimized and maximized windows idle.
            if status < 0 {
                tx.wake_after(Duration::from_millis(250));
            }
            return false;
        }
        let phone = prefs.show_phone && width.round() >= window_client_width(MIN_MEDIUM, true);
        let size = (nearest_medium(width, phone), height);
        if prefs.window_cols.unwrap_or(DEFAULT_MEDIUM) == size.0
            && prefs.window_height.unwrap_or(DEFAULT_HEIGHT) == height
        {
            self.pending = None;
            return false;
        }
        if self.pending.is_none_or(|(last, _)| last != size) {
            self.pending = Some((size, Instant::now()));
        }
        let remaining =
            Duration::from_millis(250).saturating_sub(self.pending.unwrap().1.elapsed());
        if !remaining.is_zero() || loading {
            tx.wake_after(remaining.max(Duration::from_millis(50)));
            return false;
        }
        self.pending = None;
        prefs.window_cols = Some(size.0);
        prefs.window_height = Some(height);
        true
    }
}
#[cfg(test)]
mod resize_tests {
    use crate::board::*;
    unsafe extern "C" {
        fn fm_snap_rect(
            rect: *mut i32,
            edge: u32,
            dpi: u32,
            work_w: i32,
            work_h: i32,
            nc_w: i32,
            nc_h: i32,
            phone: i32,
        );
    }
    #[test]
    fn native_and_logical_snaps_match_on_every_edge() {
        assert_eq!(crate::board::PHONE_DELTA, 270.);
        for dpi in [96, 120, 144, 168, 192] {
            let scale = dpi as f32 / 96.;
            let px = |dip: f32| (dip * scale).round() as i32;
            let (nw, nh) = (px(16.), px(39.));
            for (ww, wh) in [(640, 480), (1920, 1032), (3217, 1971)] {
                for requested in [false, true] {
                    let outer = |k, phone| px(window_client_width(k, phone)) + nw;
                    let phone = requested && outer(3, true) <= ww;
                    let max = (3..=32).rev().find(|&k| outer(k, phone) <= ww).unwrap_or(3);
                    for edge in 1..=8 {
                        for w in [230, 771, 911, 1183, 1600, 4530, outer(5, phone) + px(58.)] {
                            for h in [20, 683, 684, 987, 4000] {
                                let mut r = [-500, 32, w - 500, 32 + h];
                                let k = nearest_medium((w - nw) as f32 / scale, phone).min(max);
                                let width = outer(k, phone).min(ww);
                                let height = h.max(px(440.) + nh).min(wh);
                                let left = if matches!(edge, 1 | 4 | 7) {
                                    r[2] - width
                                } else {
                                    r[0]
                                };
                                let top = if matches!(edge, 3 | 4 | 5) {
                                    r[3] - height
                                } else {
                                    r[1]
                                };
                                for _ in 0..3 {
                                    unsafe {
                                        fm_snap_rect(
                                            r.as_mut_ptr(),
                                            edge,
                                            dpi,
                                            ww,
                                            wh,
                                            nw,
                                            nh,
                                            requested.into(),
                                        )
                                    };
                                    assert_eq!(r, [left, top, left + width, top + height]);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
