//! Deliberately small reader for Phone Link's Start card. No generic card
//! interpreter, network requests, image paths, persistence or diagnostics.
use super::*;
use serde_json::Value;
use std::{
    ffi::c_void,
    sync::{Arc, mpsc},
    time::Duration,
};

const LIMIT: usize = 2 * 1024 * 1024;
unsafe extern "C" {
    fn fm_read_companion(dest: *mut u8, capacity: u32) -> u32;
    fn fm_watch_companion() -> *mut c_void;
    fn fm_photo_changed(h: *mut c_void) -> i32;
    fn fm_photo_unwatch(h: *mut c_void);
    fn fm_decode_image_bytes(
        data: *const u8,
        len: i32,
        rgba: *mut u8,
        capacity: i32,
        max_dim: i32,
    ) -> i32;
}

pub struct PhoneCard {
    pub hero_images: Vec<Pixels>,
    pub hero_url: Option<String>,
    pub hero_tooltip: Option<String>,
    pub device_title: String,
    pub status_items: Vec<StatusBadge>,
    pub actions: Vec<CompanionRow>,
    pub recent_heading: Option<String>,
    pub recent: Vec<RecentItem>,
    pub overflow_actions: Vec<OverflowAction>,
}
pub struct Icon {
    pub pixels: Pixels,
    pub dark_icon: Option<Pixels>,
    pub is_mono: bool,
    pub needs_backing: bool,
}
pub struct StatusBadge {
    pub icon: Option<Icon>,
    pub text: Option<String>,
    pub tooltip: String,
}
pub struct CompanionRow {
    pub icon: Icon,
    pub label: String,
    pub tooltip: String,
    pub url: String,
}
pub struct RecentItem {
    pub icon: Pixels,
    pub title: String,
    pub subtitle: String,
    pub tooltip: String,
    pub url: String,
    pub preview: Option<NotificationPreview>,
}
pub struct NotificationPreview {
    pub heading: String,
    pub body: String,
    pub time: String,
    pub counter: String,
}
pub struct OverflowAction {
    pub title: String,
    pub glyph: char,
    pub settings: bool,
    pub url: String,
}
#[derive(Clone, Copy)]
pub enum Link {
    Hero,
    Action(usize),
    Recent(usize),
    Overflow(usize),
}
impl PhoneCard {
    pub fn notification_count(&self) -> u32 {
        self.recent
            .iter()
            .filter_map(|r| {
                let p = r.preview.as_ref()?;
                let from_counter = p
                    .counter
                    .rsplit_once(" of ")
                    .and_then(|(_, total)| total.trim().parse::<u32>().ok())
                    .filter(|&n| n > 0);
                let from_subtitle = r
                    .subtitle
                    .strip_prefix("New notifications:")
                    .and_then(|rest| rest.split_whitespace().next())
                    .and_then(|tok| tok.parse::<u32>().ok())
                    .filter(|&n| n > 0);
                Some(from_counter.or(from_subtitle).unwrap_or(1))
            })
            .sum()
    }
    pub fn url(&self, link: Link) -> Option<&str> {
        Some(match link {
            Link::Hero => self.hero_url.as_deref()?,
            Link::Action(i) => &self.actions.get(i)?.url,
            Link::Recent(i) => &self.recent.get(i)?.url,
            Link::Overflow(i) => &self.overflow_actions.get(i)?.url,
        })
    }
}
pub fn allowed(uri: &str) -> bool {
    uri.split_once(':').is_some_and(|(scheme, _)| {
        scheme.eq_ignore_ascii_case("ms-phone") || scheme.eq_ignore_ascii_case("ms-settings")
    }) && uri.encode_utf16().count() <= 2048
        && !uri.chars().any(|c| c.is_control() || c.is_whitespace())
}
fn url(action: &Value) -> Option<String> {
    let uri = action["url"].as_str()?;
    (action["type"] == "Action.OpenUrl" && allowed(uri)).then(|| uri.to_owned())
}
fn base64(s: &str) -> Option<Vec<u8>> {
    fn digit(b: u8) -> Option<u8> {
        Some(match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        })
    }
    if s.is_empty() || s.len() > LIMIT || !s.len().is_multiple_of(4) {
        return None;
    }
    let mut bytes = Vec::with_capacity(s.len() / 4 * 3);
    for (i, q) in s.as_bytes().chunks_exact(4).enumerate() {
        let last = (i + 1) * 4 == s.len();
        let (a, b) = (digit(q[0])?, digit(q[1])?);
        bytes.push(a << 2 | b >> 4);
        if last && q[2..] == *b"==" && b & 15 == 0 {
            break;
        }
        let c = digit(q[2])?;
        bytes.push(b << 4 | c >> 2);
        if last && q[3] == b'=' && c & 3 == 0 {
            break;
        }
        bytes.push(c << 6 | digit(q[3])?);
    }
    Some(bytes)
}
fn image(node: &Value, bound: usize) -> Option<Pixels> {
    let (meta, data) = node["url"].as_str()?.split_once(',')?;
    if !meta.starts_with("data:image/") || !meta.ends_with(";base64") {
        return None;
    }
    let bytes = base64(data)?;
    let mut rgba = vec![0; bound * bound * 4];
    // SAFETY: WIC borrows both buffers synchronously with their exact lengths.
    let packed = unsafe {
        fm_decode_image_bytes(
            bytes.as_ptr(),
            bytes.len() as i32,
            rgba.as_mut_ptr(),
            rgba.len() as i32,
            bound as i32,
        )
    } as u32;
    let (w, h) = (packed >> 16, packed & 0xffff);
    if w == 0 || h == 0 || w.max(h) > bound as u32 {
        return None;
    }
    rgba.truncate((w * h * 4) as usize);
    Some(Pixels::from_rgba(w, h, rgba))
}
fn themed(pixels: Pixels) -> Icon {
    // All visible ink must be neutral and dark. Even one saturated pixel
    // disqualifies a badged icon. Never run this on a thumbnail or hero.
    let mut rgba = pixels.rgba();
    let (mut ink, mut other) = (0u32, 0u32);
    for p in rgba.chunks_exact(4).filter(|p| p[3] != 0) {
        let hi = p[0].max(p[1]).max(p[2]);
        if hi > 128 || hi - p[0].min(p[1]).min(p[2]) > 12 {
            other += u32::from(p[3]);
        } else {
            ink += u32::from(p[3]);
        }
    }
    let is_mono = ink > 0 && other == 0;
    let dark_icon = is_mono.then(|| {
        for p in rgba.chunks_exact_mut(4) {
            p[..3].copy_from_slice(&[248, 250, 255]);
        }
        let (w, h) = pixels.size();
        Pixels::from_rgba(w, h, rgba)
    });
    Icon {
        pixels,
        dark_icon,
        is_mono,
        needs_backing: other > 0 && ink > other,
    }
}

fn text(v: &Value, field: &str) -> Option<String> {
    let s = v[field].as_str()?.trim();
    (!s.is_empty()).then(|| s.chars().take(2048).collect())
}
fn tip(v: &Value) -> Option<String> {
    text(v, "tooltip").or_else(|| text(v, "altText"))
}
fn style(v: &Value, name: &str) -> bool {
    v["customStyle"] == name || v["style"] == name
}
// Walk layout children only. In particular a preview has its own scope, and
// cannot supply a parent row's title, link or icon.
fn nodes(v: &Value) -> Option<Vec<&Value>> {
    fn walk<'a>(v: &'a Value, out: &mut Vec<&'a Value>, depth: usize) -> Option<()> {
        if depth > 20 || out.len() >= 4096 {
            return None;
        }
        out.push(v);
        let field = match v["type"].as_str()? {
            "AdaptiveCard" => "body",
            "Container" | "Column" => "items",
            "ColumnSet" => "columns",
            "ImageSet" => "images",
            _ => return Some(()),
        };
        if let Some(children) = v[field].as_array() {
            for c in children {
                walk(c, out, depth + 1)?;
            }
        }
        Some(())
    }
    let mut result = vec![];
    walk(v, &mut result, 0)?;
    Some(result)
}
fn preview(v: &Value) -> Option<NotificationPreview> {
    if v["type"] != "AdaptiveCard" {
        return None;
    }
    let mut blocks = nodes(v)?.into_iter().filter(|n| n["type"] == "TextBlock");
    let heading = text(blocks.find(|n| style(n, "previewHeading"))?, "text")?;
    let body = text(blocks.find(|n| style(n, "previewBody"))?, "text")?;
    let mut footer = blocks.filter_map(|n| text(n, "text"));
    Some(NotificationPreview {
        heading,
        body,
        time: footer.next().unwrap_or_default(),
        counter: footer.next().unwrap_or_default(),
    })
}
fn row(v: &Value) -> Option<(String, String, &Value, Vec<String>)> {
    if v["type"] != "ColumnSet" {
        return None;
    }
    let url = url(&v["selectAction"])?;
    let layout = nodes(v)?;
    let icon = *layout.iter().find(|n| n["type"] == "Image")?;
    let labels: Vec<_> = layout
        .into_iter()
        .filter(|n| n["type"] == "TextBlock")
        .filter_map(|n| text(n, "text"))
        .take(2)
        .collect();
    let tooltip = tip(v).unwrap_or(labels.first()?.clone());
    Some((url, tooltip, icon, labels))
}
fn action_copy(url: &str, label: &str) -> Option<(&'static str, &'static str)> {
    let path = url.to_ascii_lowercase();
    path.strip_prefix("ms-phone:")
        .into_iter()
        .flat_map(|u| u.split(['/', '?', '&', '=']))
        .chain([label])
        .find_map(|s| {
            Some(match s {
                "messages" | "messaging" | "Zprávy" | "Messages" => {
                    ("Messages", "Open Messages in Phone Link")
                }
                "calls" | "calling" | "Volání" | "Calls" => ("Calls", "Open Calls in Phone Link"),
                "photos" | "Fotky" | "Fotografie" | "Photos" => {
                    ("Photos", "Open Photos in Phone Link")
                }
                "filetransfer" | "send-files" | "sendfiles" | "Odeslat soubory"
                | "Poslat soubory" | "Send files" => ("Send files", "Send files to your phone"),
                _ => return None,
            })
        })
}
fn chrome(s: &str) -> String {
    match s {
        "Poslední" => "Recent",
        "Baterie" => "Battery",
        "Úroveň baterie" | "Stav baterie" => "Battery level",
        "Připojeno" => "Connected",
        "Odpojeno" => "Disconnected",
        "Bluetooth zapnuto" | "Bluetooth zapnutý" => "Bluetooth on",
        "Bluetooth vypnuto" | "Bluetooth vypnutý" => "Bluetooth off",
        "Bluetooth připojeno" => "Bluetooth connected",
        "Otevřít obrazovku telefonu" => "Open phone screen",
        "Otevřít Propojení s telefonem" => "Open Phone Link",
        "Odeslat soubory" | "Poslat soubory" => "Send files",
        "Nastavení nabídky Start" => "Start settings",
        "Nastavení" | "Nastavení Propojení s telefonem" => "Phone Link settings",
        "Skrýt mobilní zařízení" => "Hide mobile device",
        "Spravovat mobilní zařízení" => "Manage mobile devices",
        _ => {
            if let Some(level) = s.strip_prefix("Baterie: ") {
                return format!("Battery: {level}");
            }
            s
        }
    }
    .into()
}
fn timestamp(s: &str) -> String {
    if matches!(s, "Právě teď" | "Teď") {
        return "Just now".into();
    }
    for (prefix, day) in [("Dnes v ", "Today"), ("Včera v ", "Yesterday")] {
        if let Some(time) = s.strip_prefix(prefix)
            && time.contains(':')
            && time.bytes().all(|b| b.is_ascii_digit() || b == b':')
        {
            return format!("{day} at {time}");
        }
    }
    if let Some(n) = s.strip_prefix("Před ").and_then(|v| v.strip_suffix(" min"))
        && n.parse::<u32>().is_ok()
    {
        return format!("{n}m ago");
    }
    s.into()
}
fn recent_copy(s: &str) -> String {
    let (label, time) = s.split_once(" · ").map_or((s, None), |(a, b)| (a, Some(b)));
    let copy = match label {
        "Nová fotka" => "New photo".into(),
        "Nové oznámení" => "New notification".into(),
        "Zmeškaný hovor" => "Missed call".into(),
        "Příchozí hovor" => "Incoming call".into(),
        "Odchozí hovor" => "Outgoing call".into(),
        _ => {
            if let Some(("Nová oznámení" | "Nových oznámení", n)) = label.split_once(": ")
                && n.parse::<u32>().is_ok()
            {
                format!("New notifications: {n}")
            } else if let Some((n, rest)) = label.split_once(' ')
                && let Ok(count) = n.parse::<u32>()
                && matches!(rest, "nové oznámení" | "nová oznámení" | "nových oznámení")
            {
                if count == 1 {
                    "1 new notification".into()
                } else {
                    format!("{count} new notifications")
                }
            } else {
                timestamp(label)
            }
        }
    };
    if let Some(t) = time {
        format!("{copy} · {}", timestamp(t))
    } else {
        copy
    }
}
impl PhoneCard {
    fn english(mut self) -> Self {
        if let Some((device, user)) = self
            .device_title
            .strip_prefix("Zařízení ")
            .and_then(|v| v.rsplit_once(" uživatele "))
            && !user.is_empty()
            && !device.is_empty()
        {
            self.device_title = format!("{user}'s {device}");
        }
        self.hero_tooltip = self.hero_tooltip.as_deref().map(chrome);
        for b in &mut self.status_items {
            b.tooltip = chrome(&b.tooltip);
            b.text = b.text.as_deref().map(chrome);
        }
        for a in &mut self.actions {
            if let Some((label, tip)) = action_copy(&a.url, &a.label) {
                a.label = label.into();
                a.tooltip = tip.into();
            }
        }
        self.recent_heading = self.recent_heading.as_deref().map(chrome);
        for r in &mut self.recent {
            // App and contact titles, preview headings and bodies are opaque.
            // Photo rows instead have a generated title.
            let photo = r.url.split('?').next() == Some("ms-phone:photos");
            if r.tooltip != r.title || photo {
                r.tooltip = recent_copy(&r.tooltip);
            }
            if photo {
                r.title = recent_copy(&r.title);
            }
            r.subtitle = recent_copy(&r.subtitle);
            if let Some(p) = &mut r.preview {
                p.time = timestamp(&p.time);
                if let Some((index, total)) = p
                    .counter
                    .split_once(" z(e) ")
                    .or_else(|| p.counter.split_once(" z "))
                    && index.parse::<u32>().is_ok()
                    && total.parse::<u32>().is_ok()
                {
                    p.counter = format!("{index} of {total}");
                }
            }
        }
        for a in &mut self.overflow_actions {
            a.title = chrome(&a.title);
        }
        self
    }
}
fn parse(bytes: &[u8]) -> Option<PhoneCard> {
    if bytes.len() > LIMIT {
        return None;
    }
    let card: Value =
        serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes)).ok()?;
    if card["type"] != "AdaptiveCard" || card["version"] != "1.1" {
        return None;
    }
    let body = card["body"].as_array()?;
    let mut sets = body.iter().filter(|n| n["type"] == "ColumnSet");
    let hero = nodes(sets.next()?)?;
    let images = hero
        .iter()
        .find(|n| n["type"] == "ImageSet" && n["stacked"] == true)?;
    let hero_images: Vec<_> = images["images"]
        .as_array()?
        .iter()
        .take(4)
        .filter_map(|n| image(n, 256))
        .collect();
    if hero_images.is_empty() {
        return None;
    }
    let hero_url = hero.iter().find_map(|n| url(&n["selectAction"]));
    let hero_tooltip = hero.iter().find_map(|n| tip(n));
    let device_title = text(body.iter().find(|n| n["type"] == "TextBlock")?, "text")?;
    let mut status_items = vec![];
    for col in sets.next()?["columns"].as_array()?.iter().take(24) {
        let layout = nodes(col)?;
        let icon = layout
            .iter()
            .find(|n| n["type"] == "Image")
            .and_then(|n| image(n, 64))
            .map(themed);
        let text = layout
            .iter()
            .find(|n| n["type"] == "TextBlock")
            .and_then(|n| text(n, "text"));
        if icon.is_some() || text.is_some() {
            status_items.push(StatusBadge {
                icon,
                text,
                tooltip: layout.iter().find_map(|n| tip(n)).unwrap_or_default(),
            });
        }
    }
    let scroll = nodes(
        body.iter()
            .find(|n| n["type"] == "Container" && style(n, "scroll"))?,
    )?;
    let mut lists = scroll
        .iter()
        .filter(|n| n["type"] == "Container" && style(n, "list"));
    let actions: Vec<_> = lists.next()?["items"]
        .as_array()?
        .iter()
        .take(12)
        .filter_map(|v| {
            let (url, tooltip, icon, labels) = row(v)?;
            Some(CompanionRow {
                url,
                tooltip,
                icon: themed(image(icon, 64)?),
                label: labels[0].clone(),
            })
        })
        .collect();
    if actions.is_empty() {
        return None;
    }
    let recent_heading = scroll
        .iter()
        .find(|n| n["type"] == "TextBlock" && style(n, "heading"))
        .and_then(|n| text(n, "text"));
    let mut recent = vec![];
    if let Some(items) = lists.next().and_then(|n| n["items"].as_array()) {
        for v in items.iter().take(64) {
            if let Some((url, tooltip, icon, labels)) = row(v)
                && let Some(icon) = image(icon, 96)
            {
                recent.push(RecentItem {
                    url,
                    tooltip,
                    icon,
                    title: labels[0].clone(),
                    subtitle: labels.get(1).cloned().unwrap_or_default(),
                    preview: preview(&v["preview"]),
                });
            }
        }
    }
    let mut overflow_actions = vec![];
    for a in card["companionActions"]
        .as_array()
        .into_iter()
        .flatten()
        .take(16)
    {
        if let (Some(url), Some(title), Some(category @ ("actions" | "settings"))) =
            (url(a), text(a, "title"), a["category"].as_str())
        {
            let glyph = a["glyph"]
                .as_str()
                .and_then(|s| s.chars().next())
                .filter(|c| !c.is_control())
                .unwrap_or('\u{e8a7}');
            overflow_actions.push(OverflowAction {
                url,
                title,
                glyph,
                settings: category == "settings",
            });
        }
    }
    overflow_actions.sort_by_key(|a| a.settings);
    Some(
        PhoneCard {
            hero_images,
            hero_url,
            hero_tooltip,
            device_title,
            status_items,
            actions,
            recent_heading,
            recent,
            overflow_actions,
        }
        .english(),
    )
}

fn read() -> Option<Vec<u8>> {
    let mut bytes = vec![0; LIMIT];
    // SAFETY: native code checks the fixed path, file handle and buffer size.
    let len = unsafe { fm_read_companion(bytes.as_mut_ptr(), LIMIT as u32) } as usize;
    if len == 0 || len > LIMIT {
        return None;
    }
    bytes.truncate(len);
    Some(bytes)
}
#[cfg(test)]
pub fn local() -> Option<PhoneCard> {
    windows::in_apartment(|| parse(&read()?))
}

struct Directory(*mut c_void);
impl Drop for Directory {
    fn drop(&mut self) {
        unsafe { fm_photo_unwatch(self.0) }
    }
}
// Each unlocked session owns its channels. Dropping the receiver on lock
// discards queued snapshots and makes any in-flight result undeliverable.
pub struct Watch {
    refresh: mpsc::Sender<()>,
    updates: mpsc::Receiver<Option<PhoneCard>>,
}
impl Watch {
    fn start(wake: rune::Waker) -> Option<Self> {
        let (refresh, requests) = mpsc::channel();
        let (tx, updates) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("Phone card".into())
            .spawn(move || {
                use mpsc::RecvTimeoutError::*;
                use std::hash::{DefaultHasher, Hash, Hasher};
                let mut dir = Directory(unsafe { fm_watch_companion() });
                let mut periodic = Instant::now() + Duration::from_secs(30);
                let mut due = Some(Instant::now());
                let mut retries = 0;
                let mut last = None;
                loop {
                    let now = Instant::now();
                    if now >= periodic {
                        if dir.0.is_null() {
                            dir = Directory(unsafe { fm_watch_companion() });
                        }
                        periodic = now + Duration::from_secs(30);
                        due = Some(now);
                    }
                    if unsafe { fm_photo_changed(dir.0) } != 0 {
                        due = Some(now + Duration::from_millis(150));
                        retries = 0;
                        dir = Directory(unsafe { fm_watch_companion() });
                    }
                    if due.is_some_and(|t| t <= now) {
                        let bytes = read();
                        let fingerprint = bytes.as_ref().map(|b| {
                            let mut hash = DefaultHasher::new();
                            b.hash(&mut hash);
                            hash.finish()
                        });
                        due = None;
                        if last != Some(fingerprint) {
                            let next = bytes.and_then(|b| windows::in_apartment(|| parse(&b)));
                            if next.is_none() && retries < 2 {
                                retries += 1;
                                due = Some(now + Duration::from_millis(200 * retries));
                            } else {
                                if tx.send(next).is_err() {
                                    break;
                                }
                                wake();
                                last = Some(fingerprint);
                                retries = 0;
                            }
                        }
                    }
                    match requests.recv_timeout(Duration::from_millis(500)) {
                        Ok(()) => {
                            last = None;
                            due = Some(Instant::now());
                            retries = 0;
                        }
                        Err(Disconnected) => break,
                        Err(Timeout) => {}
                    }
                }
            })
            .ok()?;
        Some(Self { refresh, updates })
    }
}
#[derive(Default)]
pub struct Companion {
    watch: Option<Watch>,
    pub card: Option<Arc<PhoneCard>>,
    pub hover: Option<usize>,
    pub focus: Option<usize>,
    pub recorded: Vec<String>,
}
impl State {
    pub fn navigate_phone(&self, down: bool, tx: &mut Tx) -> bool {
        let Some(card) = &self.phone.card else {
            return false;
        };
        let Some(current) = tx.focused().filter(|k| k.starts_with("phone-")) else {
            return false;
        };
        let keys: Vec<String> = card
            .hero_url
            .iter()
            .map(|_| "phone-preview".into())
            .chain((0..card.actions.len()).map(|i| format!("phone-action-{i}")))
            .chain((0..card.recent.len()).map(|i| format!("phone-recent-{i}")))
            .chain(["phone-more".into()])
            .collect();
        let Some(index) = keys.iter().position(|k| k == current) else {
            return false;
        };
        let next = if down {
            (index + 1).min(keys.len() - 1)
        } else {
            index.saturating_sub(1)
        };
        tx.focus(&keys[next], true);
        tx.scroll_into_view(&keys[next]);
        true
    }
    pub fn start_phone(&mut self) {
        if self.interactive
            && !self.private_test
            && !self.live.locked
            && (self.prefs.show_phone || self.shell.enabled)
            && self.phone.watch.is_none()
            && let Some(wake) = self.live.wake.clone()
        {
            self.phone.watch = Watch::start(wake);
        }
    }
    pub fn refresh_phone(&mut self) {
        self.start_phone();
        if let Some(w) = &self.phone.watch {
            let _ = w.refresh.send(());
        }
    }
    pub fn poll_phone(&mut self) -> bool {
        if self.live.locked || self.private_test || !self.interactive {
            return false;
        }
        let Some(w) = &self.phone.watch else {
            return false;
        };
        let next = match w.updates.try_recv() {
            Ok(card) => card,
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.phone.watch = None;
                None
            }
        };
        // A menu's indices belong to the snapshot it displayed.
        if self.panel.as_ref().is_some_and(|p| p.title == "Phone Link") {
            self.panel = None;
        }
        self.phone.card = next.map(Arc::new);
        self.phone.hover = None;
        self.phone.focus = None;
        true
    }
    pub fn open_phone(&mut self, link: Link) {
        if self.live.locked {
            return;
        }
        let Some(card) = &self.phone.card else { return };
        let Some(uri) = card.url(link).filter(|s| allowed(s)) else {
            return;
        };
        if self.private_test || !self.interactive || cfg!(test) {
            self.phone.recorded.push(uri.to_owned());
        } else if !self.workers.as_ref().is_some_and(|w| {
            w.launch
                .send(Target::Companion(Arc::downgrade(card), link))
                .is_ok()
        }) {
            self.notice = Some("Phone action unavailable".into());
            return;
        }
        self.hide_after_launch();
    }
}
pub fn synthetic() -> PhoneCard {
    windows::in_apartment(|| parse(include_bytes!("fixtures/phone.json")))
        .expect("synthetic companion")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn watch_missing_replace_locked_refresh_and_delete() {
        use std::{fs, os::windows::fs::OpenOptionsExt, process::Command};
        // Isolate LOCALAPPDATA in a child test process, never change the
        // environment of other tests or touch the installed package.
        const CHILD: &str = "FM_SYNTHETIC_CARD_TEST";
        let Some(root) = std::env::var_os(CHILD) else {
            let root = std::env::temp_dir().join(adapters::store::new_id().unwrap());
            fs::create_dir(&root).unwrap();
            let status = Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "phone_card::tests::watch_missing_replace_locked_refresh_and_delete",
                ])
                .env(CHILD, &root)
                .env("LOCALAPPDATA", &root)
                .status()
                .unwrap();
            assert!(status.success());
            fs::remove_dir(root).unwrap();
            return;
        };
        assert_eq!(std::env::var_os("LOCALAPPDATA"), Some(root.clone()));
        let mut dir = PathBuf::from(root);
        for component in [
            "Packages",
            "Microsoft.YourPhone_8wekyb3d8bbwe",
            "LocalState",
            "StartMenu",
        ] {
            dir.push(component);
            fs::create_dir(&dir).unwrap();
        }
        let file = dir.join("StartMenuCompanion.json");
        let stage = dir.join("staging");
        assert!(local().is_none());
        fs::write(&file, vec![0; LIMIT + 1]).unwrap();
        assert!(read().is_none());
        fs::remove_file(&file).unwrap();
        let watch = Watch::start(Arc::new(|| {})).unwrap();
        let receive = || watch.updates.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(receive().is_none());
        fs::write(&stage, include_bytes!("fixtures/phone.json")).unwrap();
        let start = Instant::now();
        fs::rename(&stage, &file).unwrap();
        assert_eq!(receive().unwrap().actions.len(), 4);
        assert!(start.elapsed() >= Duration::from_millis(145));
        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&file)
            .unwrap();
        watch.refresh.send(()).unwrap();
        std::thread::sleep(Duration::from_millis(260));
        drop(held);
        assert_eq!(receive().unwrap().recent.len(), 3);
        fs::write(
            &stage,
            include_str!("fixtures/phone.json").replace("Studio Fold", "Updated fixture"),
        )
        .unwrap();
        fs::rename(&stage, &file).unwrap();
        assert_eq!(receive().unwrap().device_title, "Updated fixture");
        fs::remove_file(file).unwrap();
        assert!(receive().is_none());
        drop(watch);
        for _ in 0..4 {
            fs::remove_dir(&dir).unwrap();
            dir.pop();
        }
    }
    #[test]
    fn czech_card_chrome_preserves_content() {
        let mut json: Value =
            serde_json::from_slice(include_bytes!("fixtures/phone.json")).unwrap();
        let body = &mut json["body"];
        body[2]["text"] = "Zařízení Galaxy uživatele Alex".into();
        body[3]["columns"][0]["items"][0]["tooltip"] = "Připojeno".into();
        let scroll = &mut body[4]["items"];
        scroll[1]["columns"][0]["items"][0]["text"] = "Poslední".into();
        let rows = &mut scroll[2]["items"][0]["columns"][0]["items"][0]["items"];
        rows[0]["columns"][1]["items"][0]["text"] = "T3 Code".into();
        rows[0]["columns"][1]["items"][1]["text"] = "Nová oznámení: 2 · Dnes v 0:04".into();
        let blocks = &mut rows[0]["preview"]["body"];
        blocks[0]["columns"][0]["items"][0]["text"] = "Volání".into();
        blocks[1]["columns"][0]["items"][0]["text"] = "Nová fotka".into();
        blocks[3]["columns"][0]["items"][0]["text"] = "Před 7 min".into();
        rows[1]["columns"][1]["items"][0]["text"] = "Nové oznámení".into();
        rows[1]["columns"][1]["items"][1]["text"] = "Zmeškaný hovor".into();
        rows[2]["columns"][1]["items"][0]["text"] = "Nová fotka".into();
        rows[2]["columns"][1]["items"][1]["text"] = "Včera v 23:15".into();
        json["companionActions"][0]["title"] = "Nastavení".into();
        let data = json
            .to_string()
            .replace("Messages", "Zprávy")
            .replace("Calls", "Volání")
            .replace("Photos", "Fotky")
            .replace("Send files", "Odeslat soubory");
        let c = windows::in_apartment(|| parse(data.as_bytes())).unwrap();
        assert_eq!(c.device_title, "Alex's Galaxy");
        assert_eq!(c.status_items[0].tooltip, "Connected");
        assert_eq!(c.recent_heading.as_deref(), Some("Recent"));
        assert_eq!(
            c.actions
                .iter()
                .map(|a| a.label.as_str())
                .collect::<Vec<_>>(),
            ["Messages", "Calls", "Photos", "Send files"]
        );
        assert_eq!(c.actions[3].tooltip, "Send files to your phone");
        assert_eq!(c.recent[0].title, "T3 Code");
        assert_eq!(c.recent[0].subtitle, "New notifications: 2 · Today at 0:04");
        assert_eq!(c.recent[1].title, "Nové oznámení");
        assert_eq!(c.recent[1].subtitle, "Missed call");
        assert_eq!(c.recent[2].title, "New photo");
        assert_eq!(c.recent[2].subtitle, "Yesterday at 23:15");
        let p = c.recent[0].preview.as_ref().unwrap();
        assert_eq!(
            (&*p.heading, &*p.body, &*p.time),
            ("Volání", "Nová fotka", "7m ago")
        );
        assert!(
            c.overflow_actions
                .iter()
                .any(|a| a.title == "Phone Link settings")
        );
        assert_eq!(recent_copy("Nových oznámení: 6"), "New notifications: 6");
        assert_eq!(
            recent_copy("Příchozí hovor · Právě teď"),
            "Incoming call · Just now"
        );
        assert_eq!(
            action_copy("ms-phone:home?page=messages", "?").unwrap().0,
            "Messages"
        );
    }
    #[test]
    fn published_layout_and_mislabeled_jpeg() {
        let c = synthetic();
        assert!(include_str!("fixtures/phone.json").contains("data:image/png;base64,/9j/"));
        assert_eq!(c.hero_images.len(), 2);
        assert_eq!(c.hero_images[0].size(), (150, 192));
        assert_eq!(c.hero_tooltip.as_deref(), Some("Open phone screen"));
        assert_eq!(
            c.hero_url.as_deref(),
            Some("ms-phone:remoting?ref=StartMenu")
        );
        assert_eq!(c.device_title, "Studio Fold");
        assert_eq!(c.status_items.len(), 4);
        assert_eq!(c.status_items[3].text.as_deref(), Some("83%"));
        assert_eq!(c.status_items[3].tooltip, "Battery level");
        assert_eq!(
            c.actions
                .iter()
                .map(|a| a.label.as_str())
                .collect::<Vec<_>>(),
            ["Messages", "Calls", "Photos", "Send files"]
        );
        assert_eq!(c.recent_heading.as_deref(), Some("Recent"));
        assert_eq!(c.recent.len(), 3);
        assert_eq!(c.recent[2].url, "ms-phone:photos?mediaid=42");
        assert_eq!(c.recent[2].icon.size(), (96, 96));
        let p = c.recent[0].preview.as_ref().unwrap();
        assert_eq!(p.heading, "Design review");
        assert!(p.body.contains("layouts"));
        assert_eq!(p.time, "2 min ago");
        assert_eq!(p.counter, "1 of 2");
        assert!(c.recent[2].preview.is_none());
        assert_eq!(c.overflow_actions.len(), 4);
        assert_eq!(c.overflow_actions[0].glyph, '\u{e8ea}');
        assert!(c.overflow_actions[3].settings);
    }
    #[test]
    fn open_url_allowlist() {
        for u in [
            "MS-PHONE:",
            "ms-phone:photos?mediaid=42",
            "Ms-Settings:personalization-start",
        ] {
            assert!(allowed(u));
        }
        for u in [
            "file:x",
            "http:x",
            "https:x",
            "cmd:x",
            "javascript:x",
            " ms-phone:",
            "ms-phone:x y",
            "ms-phone:\n",
            "ms-phone:\0",
            "ms-phone:\u{a0}",
            "ms-settings:\u{80}",
            "ms-phone-evil:",
            "x:ms-phone:",
        ] {
            assert!(!allowed(u));
        }
        assert!(allowed(&format!("ms-phone:{}", "a".repeat(2039))));
        assert!(!allowed(&format!("ms-phone:{}", "a".repeat(2040))));
        assert!(!allowed(&format!("ms-phone:{}", "😀".repeat(1020))));
        assert!(url(&serde_json::json!({"type":"Action.Submit","url":"ms-phone:"})).is_none());
        let bad = include_str!("fixtures/phone.json").replace("ms-phone:", "https:");
        assert!(windows::in_apartment(|| parse(bad.as_bytes())).is_none());
    }
    #[test]
    fn dark_preserves_badges_and_alpha() {
        let c = synthetic();
        assert!(!c.status_items[0].icon.as_ref().unwrap().is_mono);
        assert!(!c.actions[0].icon.is_mono);
        assert!(c.actions[1].icon.is_mono);
        let a = themed(Pixels::from_rgba(1, 1, vec![0, 0, 0, 120]));
        assert_eq!(
            a.dark_icon.as_ref().unwrap().rgba().as_slice(),
            &[248, 250, 255, 120]
        );
        assert_eq!(a.pixels.rgba().as_slice(), &[0, 0, 0, 120]);
        for color in [[0, 170, 0, 255], [0, 85, 255, 255]] {
            let a = themed(Pixels::from_rgba(2, 1, [[0, 0, 0, 255], color].concat()));
            assert!(!a.is_mono);
        }
    }
    #[test]
    fn malformed_or_oversized_data() {
        for input in ["", "AQ", "A===", "A0==", "AA==AAAA", "AA!+", "AAB="] {
            assert!(base64(input).is_none());
        }
        assert_eq!(base64("TWE=").unwrap(), b"Ma");
        assert_eq!(base64("TWFu").unwrap(), b"Man");
        assert!(parse(&vec![0; LIMIT + 1]).is_none());
        assert!(parse(b"{}").is_none());
        assert!(parse(b"{").is_none());
        let v = serde_json::json!({"url":"https://example.invalid/icon.png"});
        assert!(image(&v, 64).is_none());
        let jpeg = serde_json::json!({"url":serde_json::from_slice::<Value>(include_bytes!("fixtures/phone.json")).unwrap()["body"][0]["columns"][1]["items"][0]["images"][0]["url"]});
        assert_eq!(
            windows::in_apartment(|| image(&jpeg, 32)).unwrap().size(),
            (25, 32)
        );
    }
    #[test]
    fn lock_revokes_snapshot_and_missing_card_uses_status() {
        let mut s = State::new(Prefs::default(), true);
        s.phone.card = Some(Arc::new(synthetic()));
        let weak = Arc::downgrade(s.phone.card.as_ref().unwrap());
        s.phone.hover = Some(0);
        s.open_phone(Link::Hero);
        assert_eq!(s.phone.recorded.len(), 1);
        s.on_session_lock();
        assert!(weak.upgrade().is_none() && s.phone.hover.is_none() && s.phone.recorded.is_empty());
        s.on_session_unlock();
        s.fold = fold::Feed::mock();
        assert!(s.phone.card.is_none() && s.fold.current().is_some());
    }
}
