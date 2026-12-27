use crate::board::{self, AppTile, BoardItem, BoardState};
use crate::windows::{Bitmap, Entry};
use rune::Pixels;
use serde_json::Value;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use std::{
    collections::HashSet,
    fs,
    io::{self, Write},
    path::Path,
};

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
// Keep original pixels for cache validation. Build a bounded set of filtered
// sizes lazily so scrolling and redraws reuse the same Rune texture handles.
#[derive(Clone)]
pub struct Icon {
    pub source: Pixels,
    variants: std::sync::Arc<std::sync::Mutex<Vec<(u32, Pixels)>>>,
}
impl From<Pixels> for Icon {
    fn from(source: Pixels) -> Self {
        Self {
            source,
            variants: Default::default(),
        }
    }
}
impl Icon {
    pub fn at(&self, pixels: f32) -> Pixels {
        let side = (pixels.round() as u32).max(1);
        let (w, h) = self.source.size();
        let longest = w.max(h);
        if side >= longest {
            return self.source.clone();
        }
        let mut variants = self.variants.lock().unwrap();
        if let Some((_, px)) = variants.iter().find(|(n, _)| *n == side) {
            return px.clone();
        }
        let scaled = |n: u32| ((n * side + longest / 2) / longest).max(1);
        let (dw, dh) = (scaled(w), scaled(h));
        let Ok(bytes) = rune::downsample_rgba(w, h, &self.source.rgba(), dw, dh) else {
            return self.source.clone();
        };
        let px = Pixels::from_rgba(dw, dh, bytes);
        if variants.len() >= 12 {
            variants.remove(0);
        }
        variants.push((side, px.clone()));
        px
    }
}
pub const CATEGORIES: [&str; 7] = [
    "Productivity",
    "Development",
    "Creativity",
    "Games",
    "Social & Media",
    "Utilities",
    "System & Other",
];
pub fn category_groups(apps: &[App]) -> Vec<(&'static str, Vec<usize>)> {
    let mut groups = CATEGORIES.map(|name| (name, Vec::new()));
    for (i, a) in apps.iter().enumerate() {
        groups[a.category].1.push(i)
    }
    groups
        .into_iter()
        .filter(|(_, ids)| !ids.is_empty())
        .collect()
}
/// Direct launch targets and the optional preview of the rest of the category.
pub fn category_slots(ids: &[usize]) -> (&[usize], &[usize]) {
    if ids.len() <= 4 {
        (ids, &[])
    } else {
        (&ids[..3], &ids[3..ids.len().min(7)])
    }
}

pub const LETTERS: &str = "#ABCDEFGHIJKLMNOPQRSTUVWXYZ…";

fn initial(name: &str) -> char {
    let Some(c) = name.trim_start().chars().next() else {
        return '#';
    };
    if c.is_numeric() || !c.is_alphabetic() {
        return '#';
    }
    let c = c.to_uppercase().next().unwrap();
    if c.is_ascii_uppercase() {
        return c;
    }
    // Base letters for precomposed Latin names. Decomposed names already
    // start with their base letter. Keep other scripts out of the A–Z index.
    for group in [
        "AÀÁÂÃÄÅÆĀĂĄǍǞǠǢǺǼẠẢẤẦẨẪẬẮẰẲẴẶ",
        "BḂḄḆ",
        "CÇĆĈĊČḈ",
        "DÐĎĐḊḌḎḐḒ",
        "EÈÉÊËĒĔĖĘĚẸẺẼẾỀỂỄỆ",
        "FḞ",
        "GĜĞĠĢǦǴḠ",
        "HĤĦȞḢḤḦḨḪ",
        "IÌÍÎÏĨĪĬĮİĲǏỈỊ",
        "JĴ",
        "KĶǨḰḲḴ",
        "LĹĻĽĿŁḶḸḺḼ",
        "MḾṀṂ",
        "NÑŃŅŇŊǸṄṆṈṊ",
        "OÒÓÔÕÖØŌŎŐŒƠǑǪǬǾỌỎỐỒỔỖỘỚỜỞỠỢ",
        "PṔṖ",
        "RŔŖŘȐȒṘṚṜṞ",
        "SŚŜŞŠȘẞṠṢṤṦṨ",
        "TŢŤŦȚÞṪṬṮṰ",
        "UÙÚÛÜŨŪŬŮŰŲƯǓǕǗǙǛỤỦỨỪỬỮỰ",
        "VṼṾ",
        "WŴẀẂẄẆẈ",
        "XẊẌ",
        "YÝŶŸȲẎỲỴỶỸ",
        "ZŹŻŽẐẒẔ",
    ] {
        if group.contains(c) {
            return group.as_bytes()[0] as char;
        }
    }
    '…'
}

pub fn sections(apps: &[App]) -> std::collections::BTreeMap<char, Vec<usize>> {
    let mut groups = std::collections::BTreeMap::<_, Vec<_>>::new();
    for (i, app) in apps.iter().enumerate() {
        groups.entry(initial(&app.source.name)).or_default().push(i);
    }
    for ids in groups.values_mut() {
        ids.sort_by_key(|&i| &apps[i].folded);
    }
    groups
}

pub fn letter_index(apps: &[App]) -> Vec<(char, bool)> {
    let active: HashSet<_> = apps.iter().map(|a| initial(&a.source.name)).collect();
    LETTERS
        .chars()
        .filter(|&c| c != '…' || active.contains(&c))
        .map(|c| (c, active.contains(&c)))
        .collect()
}

pub struct App {
    pub source: Entry,
    pub aumid: Option<String>,
    pub key: String,
    pub folded: String,
    pub alias_folded: Vec<String>,
    pub category: usize,
    pub icon: Option<Icon>,
    pub color: u32,
    pub art_missing: bool,
}
fn alias_stem(path: &str) -> Option<String> {
    let leaf = path.rsplit(['\\', '/']).next()?.trim();
    if leaf.is_empty() {
        return None;
    }
    let stem = match leaf.rsplit_once('.') {
        Some((s, ext))
            if ext.eq_ignore_ascii_case("lnk") || ext.eq_ignore_ascii_case("url") =>
        {
            s
        }
        _ => leaf,
    };
    let stem = stem.trim();
    (!stem.is_empty()).then(|| stem.to_lowercase())
}
impl App {
    pub fn new(source: Entry) -> Self {
        let aumid =
            (source.kind == 2 && !source.identity.is_empty()).then(|| source.identity.clone());
        let key = source.key();
        let folded = source.name.to_lowercase();
        let mut alias_folded = Vec::new();
        for alias in &source.aliases {
            if let Some(name) = alias_stem(alias)
                && name != folded
                && !alias_folded.contains(&name)
            {
                alias_folded.push(name);
            }
        }
        let category = Self::classify(&source);
        let color = [0x136197, 0x236859, 0x604383, 0x82436b, 0x3e567d, 0x8c4a29]
            [key.as_bytes()[1] as usize % 6];
        Self {
            source,
            aumid,
            key,
            folded,
            alias_folded,
            category,
            icon: None,
            art_missing: false,
            color,
        }
    }
    fn classify(source: &Entry) -> usize {
        let identity = source.identity.split('\n').next().unwrap_or_default();
        let path = source
            .path
            .rsplit_once("\\Programs\\")
            .map_or(&source.path[..], |(_, p)| p);
        let name = source.name.to_lowercase();
        // Prefer the display name to generic installation directories such as
        // Program Files and vendor names shared by several unrelated tools.
        Self::bucket(&name)
            .or_else(|| {
                let target = identity.rsplit('\\').next().unwrap_or_default();
                Self::bucket(&format!("\\{path} {target}").to_lowercase())
            })
            .unwrap_or(6)
    }
    fn bucket(text: &str) -> Option<usize> {
        let has = |words: &[&str]| words.iter().any(|needle| text.contains(needle));
        let i = if has(&[
            "windows tools",
            "control panel",
            "settings",
            "windows security",
            "device manager",
            "task manager",
            "windows update",
            "system information",
            "management console",
        ]) {
            6
        } else if has(&[
            "acrobat",
            "pdf reader",
            "sticky notes",
            "google drive",
            "obsidian",
            "thunderbird",
            "dropbox",
        ]) {
            0
        } else if has(&[
            "password",
            "bitwarden",
            "keepass",
            "winzip",
            "remote desktop",
            "vpn",
            "disk cleanup",
            "file manager",
        ]) {
            5
        } else if has(&[
            "steam",
            "epic games",
            "solitaire",
            "chess",
            "game pass",
            "games\\",
            "epicgames",
            "battlenet",
            "battle.net",
            "xbox",
            "uplay",
            "ubisoft",
            "\\games\\",
            "gog",
            "minecraft",
            "riot games",
            "itch:",
            "ea:",
        ]) {
            3
        } else if has(&[
            "t3 code",
            "codex",
            "cursor",
            "android studio",
            "intellij",
            "pycharm",
            "notepad++",
            "git extensions",
            "postman",
            "visual studio",
            "visualstudio",
            "vscode",
            "jetbrains",
            "github",
            "git bash",
            "git gui",
            "docker",
            "python",
            "rustup",
            "node.js",
            "unity",
            "unreal",
            "terminal",
            "powershell",
            "developer",
            "sublime",
            "rider",
            "toolchain",
            "code.exe",
        ]) {
            1
        } else if has(&[
            "clipchamp",
            "illustrator",
            "after effects",
            "premiere pro",
            "adobe",
            "figma",
            "designer",
            "photo",
            "paint",
            "blender",
            "affinity",
            "camera",
            "davinci",
            "gimp",
            "inkscape",
            "audacity",
            "krita",
            "autodesk",
            "obs studio",
        ]) {
            2
        } else if has(&[
            "twitch",
            "sound recorder",
            "podcast",
            "teams",
            "whatsapp",
            "discord",
            "skype",
            "signal",
            "messenger",
            "spotify",
            "music",
            "video",
            "vlc",
            "media",
            "netflix",
            "telegram",
            "zoom",
            "slack",
            "youtube",
            "phone link",
            "yourphone",
            "contacts",
        ]) {
            4
        } else if has(&[
            "office",
            "word",
            "excel",
            "powerpoint",
            "outlook",
            "onenote",
            "notion",
            "todo",
            "to do",
            "calendar",
            "mail",
            "workspace",
            "notebook",
            "libreoffice",
            "edge",
            "firefox",
            "chrome",
            "brave",
            "acrobat",
            "onedrive",
        ]) {
            0
        } else if has(&[
            "security",
            "calculator",
            "notepad",
            "snip",
            "archive",
            "7-zip",
            "winrar",
            "utility",
            "utilities",
            "powertoys",
            "print",
            "storage",
            "backup",
            "files",
            "clock",
            "explorer",
        ]) {
            5
        } else {
            return None;
        };
        Some(i)
    }
    pub fn set_icon(&mut self, bitmap: Bitmap) {
        // Derive only the tile color. Do not mask, recolor or draw over the application's icon.
        let mut bins = [[0u64; 4]; 64];
        for p in bitmap.rgba.chunks_exact(4).filter(|p| p[3] > 160) {
            let slot = ((p[0] >> 6) * 16 + (p[1] >> 6) * 4 + (p[2] >> 6)) as usize;
            let c = &p[..3];
            let spread = c.iter().max().unwrap() - c.iter().min().unwrap();
            if spread < 35 {
                continue;
            }
            let b = &mut bins[slot];
            b[3] += 1;
            for k in 0..3 {
                b[k] += p[k] as u64;
            }
        }
        if let Some(b) = bins.iter().filter(|b| b[3] > 3).max_by_key(|b| b[3]) {
            let max = *b[..3].iter().max().unwrap() as f32;
            let mut rgb = [0u8; 3];
            for i in 0..3 {
                rgb[i] = (21. + b[i] as f32 / max * 140.) as u8;
            }
            while luminance(rgb) > 0.178 {
                rgb = rgb.map(|c| (c as f32 * 0.94) as u8);
            }
            self.color = u32::from_be_bytes([0, rgb[0], rgb[1], rgb[2]]);
        }
        self.icon = Some(Pixels::from_rgba(bitmap.w, bitmap.h, bitmap.rgba).into());
    }
}
fn luminance(rgb: [u8; 3]) -> f32 {
    let [r, g, b] = rgb.map(|v| {
        let v = v as f32 / 255.;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    });
    r * 0.2126 + g * 0.7152 + b * 0.0722
}

fn score(name: &str, needle: &str) -> Option<(u8, usize)> {
    if name == needle {
        return Some((0, 0));
    }
    if name.starts_with(needle) {
        return Some((1, name.len()));
    }
    if let Some(at) = name.find(needle) {
        return Some((
            if name[..at].ends_with(|c: char| !c.is_alphanumeric()) {
                2
            } else {
                3
            },
            at,
        ));
    }
    let tokens: Vec<&str> = needle.split_whitespace().collect();
    if tokens.len() > 1 {
        let words: Vec<&str> = name
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .collect();
        if tokens
            .iter()
            .all(|tok| words.iter().any(|w| w.starts_with(tok)))
        {
            return Some((2, 40 + name.len()));
        }
    }
    let initials: String = name
        .split(|c: char| !c.is_alphanumeric())
        .filter_map(|s| s.chars().next())
        .collect();
    if initials.starts_with(needle) {
        return Some((4, name.len()));
    }
    let mut cost = 0;
    for part in needle.split_whitespace() {
        let mut rest = name;
        for c in part.chars() {
            let skipped = rest.find(c)?;
            cost += skipped;
            rest = &rest[skipped + c.len_utf8()..];
        }
    }
    Some((5, cost))
}
fn exe_stem_score(identity: &str, needle: &str) -> Option<(u8, usize)> {
    if needle.contains(char::is_whitespace) {
        return None;
    }
    let target = identity.lines().next()?.trim().trim_matches('"');
    let leaf = target.rsplit(['\\', '/']).next()?;
    if leaf.is_empty() || leaf.contains('!') {
        return None;
    }
    let low = leaf.to_ascii_lowercase();
    let stem = low.strip_suffix(".exe").unwrap_or(&low);
    if stem == needle || low == needle {
        return Some((0, 1));
    }
    if needle.len() >= 2 && (stem.starts_with(needle) || low.starts_with(needle)) {
        return Some((1, 50 + stem.len()));
    }
    None
}
pub fn ranked_scored(apps: &[App], q: &str) -> Vec<(usize, (u8, usize))> {
    let needle = q.trim().to_lowercase();
    if needle.is_empty() {
        return vec![];
    }
    let mut scored: Vec<_> = apps
        .iter()
        .enumerate()
        .filter_map(|(id, a)| {
            let mut best = score(&a.folded, &needle);
            for alias in &a.alias_folded {
                if let Some((tier, sub)) = score(alias, &needle) {
                    let s = (tier, sub.saturating_add(1));
                    best = Some(best.map_or(s, |old| old.min(s)));
                }
            }
            if let Some(exe_s) = exe_stem_score(&a.source.identity, &needle) {
                best = Some(best.map_or(exe_s, |old| old.min(exe_s)));
            }
            Some((best?, id))
        })
        .collect();
    scored.sort_unstable();
    scored.into_iter().map(|(s, i)| (i, s)).collect()
}
pub fn ranked(apps: &[App], q: &str) -> Vec<usize> {
    ranked_scored(apps, q).into_iter().map(|(i, _)| i).collect()
}

pub fn is_teams(identity: &str) -> bool {
    // AppUserModelID or resolved shortcut target. Display names and arbitrary
    // command arguments are not authoritative identities.
    let mut lines = identity.lines();
    let target = lines
        .next()
        .unwrap_or("")
        .trim_matches('"')
        .to_ascii_lowercase();
    let leaf = target.rsplit(['\\', '/']).next().unwrap_or("");
    let teams = |s: &str| {
        matches!(
            s.trim_end_matches(".exe"),
            "msteams" | "ms-teams" | "microsoftteams" | "teams" | "microsoft.teams"
        )
    };
    if leaf == "update.exe"
        && target.ends_with("\\microsoft\\teams\\update.exe")
        && lines
            .next()
            .is_some_and(|args| args.to_ascii_lowercase().contains("teams.exe"))
    {
        return true;
    }
    if let Some((package, app)) = leaf.split_once('!') {
        return teams(package.split('_').next().unwrap_or("")) || teams(app);
    }
    teams(leaf)
}

#[derive(Default)]
pub struct Prefs {
    #[cfg(test)]
    pub save_attempts: usize,
    pub board: BoardState,
    pub taskbar: crate::taskbar::TaskbarPrefs,
    pub tile_style: board::TileStyle,
    pub tile_accent: Option<u32>,
    pub tile_image: Option<String>,
    pub window_cols: Option<u16>,
    pub window_height: Option<f32>,
    pub initialized: bool,
    pub damaged: bool,
    pub(crate) path: Option<PathBuf>,
    disk: Option<Vec<u8>>,
    legacy: bool,
    providers: std::collections::HashMap<String, &'static str>,
    known: HashSet<String>,
    ready: bool,
}
impl std::ops::Deref for Prefs {
    type Target = BoardState;
    fn deref(&self) -> &BoardState {
        &self.board
    }
}
impl std::ops::DerefMut for Prefs {
    fn deref_mut(&mut self) -> &mut BoardState {
        &mut self.board
    }
}
impl Prefs {
    pub fn window_size(&self) -> (f32, f32) {
        (
            board::window_client_width(
                self.window_cols
                    .unwrap_or(board::DEFAULT_MEDIUM)
                    .max(board::MIN_MEDIUM),
                self.show_phone,
            ),
            self.window_height
                .unwrap_or(board::DEFAULT_HEIGHT)
                .max(board::MIN_HEIGHT),
        )
    }
    pub fn load(path: Option<PathBuf>) -> Self {
        let mut s = Self {
            path,
            ..Self::default()
        };
        if let Some(p) = &s.path {
            match fs::read(p) {
                Ok(raw) => {
                    s.damaged = s.decode(raw).is_none();
                }
                Err(e) => s.damaged = e.kind() != io::ErrorKind::NotFound,
            }
        }
        s
    }
    fn decode(&mut self, raw: Vec<u8>) -> Option<()> {
        let mut v: Value = serde_json::from_slice(&raw).ok()?;
        // Window geometry is independent of board edits, import and undo.
        let fields = v.as_object_mut()?;
        self.taskbar = crate::taskbar::TaskbarPrefs::read(fields)?;
        if let Some(v) = fields.remove("tile_style") {
            self.tile_style = board::TileStyle::parse(&v)?;
        }
        if let Some(v) = fields.remove("tile_accent").filter(|v| !v.is_null()) {
            self.tile_accent = Some(v.as_u64().filter(|n| *n <= 0xffffff)? as u32);
        }
        if let Some(v) = fields.remove("tile_image").filter(|v| !v.is_null()) {
            self.tile_image = Some(v.as_str()?.to_owned());
        }
        self.window_cols = fields
            .remove("window_cols")
            .and_then(|v| v.as_u64()?.try_into().ok());
        self.window_height = fields
            .remove("window_height")
            .and_then(|v| v.as_f64())
            .map(|n| n as f32)
            .filter(|n| n.is_finite() && *n > 0.);
        self.board = match v["version"].as_u64()? {
            2 => BoardState::parse(&v)?,
            1 => {
                let mut b = BoardState::default();
                if let Some(dark) = v.get("dark") {
                    b.dark = dark.as_bool()?
                }
                if let Some(recent) = v.get("recent") {
                    b.recent = board::recent(recent)?
                }
                for key in v["pins"].as_array()? {
                    let k = key.as_str()?;
                    if !board::catalog_key(k) {
                        return None;
                    }
                    if b.pin_for(k).is_none() {
                        let items = b.first_items_mut();
                        items.push(BoardItem::App(AppTile::plain(k.into(), items.len())));
                    }
                }
                if !b.valid(|_| true) {
                    return None;
                }
                self.legacy = true;
                b
            }
            _ => return None,
        };
        self.disk = Some(raw);
        self.initialized = true;
        Some(())
    }
    pub fn seed(apps: &[App]) -> Vec<String> {
        let mut pins = vec![];
        // Only seed apps actually found. Never manufacture a link from these preferences.
        for term in [
            "edge",
            "firefox",
            "chrome",
            "outlook",
            "notepad",
            "calculator",
            "photos",
            "terminal",
            "vscode",
            "visual studio code",
            "paint",
            "spotify",
            "clock",
            "camera",
            "word",
            "excel",
            "snipping",
            "settings",
            "windowsstore",
        ] {
            if pins.len() == 12 {
                break;
            }
            if let Some(a) = apps
                .iter()
                .filter(|a| !is_teams(&a.source.identity) && !pins.contains(&a.key))
                .find(|a| {
                    a.folded == term
                        || a.folded.starts_with(&format!("microsoft {term}"))
                        || (a.source.kind == 2 && a.source.identity.to_lowercase().contains(term))
                })
            {
                pins.push(a.key.clone());
            }
        }

        pins
    }
    pub fn same_pins_on_disk(&self) -> bool {
        Self::load(self.path.clone()).board == self.board
    }
    pub fn keys(&self) -> Vec<String> {
        self.apps().map(|a| a.key.clone()).collect()
    }
    pub fn prepare(&mut self, apps: &[App]) -> bool {
        let before = self.board.clone();
        self.prepare_catalog(apps, true) && ((before == self.board && !self.legacy) || self.save())
    }
    // CLI import must reconcile in memory without seeding or migrating the file before backup.
    pub fn prepare_catalog(&mut self, apps: &[App], seed: bool) -> bool {
        if self.damaged {
            return false;
        }
        self.known = apps
            .iter()
            .filter(|a| !a.art_missing)
            .map(|a| a.key.clone())
            .collect();
        self.providers = apps
            .iter()
            .filter_map(|a| Some((a.key.clone(), crate::adapters::supported(&a.source)?)))
            .collect();
        if seed && !self.initialized && !apps.is_empty() {
            for k in Self::seed(apps) {
                self.board.pin(&k);
            }
            self.initialized = true;
        }
        if self.legacy {
            for (i, p) in self
                .board
                .groups
                .iter_mut()
                .flat_map(|g| &mut g.items)
                .enumerate()
            {
                p.order = i;
                p.anchor = ((i % 6 * 2) as u16, (i / 6 * 2) as u16);
            }
        }
        crate::adapters::reconcile(&mut self.board, apps);
        if self
            .board
            .reconcile(|key| self.known.contains(key).then_some(true))
            .and_then(|_| self.board.coalesce_plain_pins())
            .is_none()
            || !self.valid(&self.board)
        {
            self.board = BoardState::default();
            self.damaged = true;
            return false;
        }
        self.ready = true;
        true
    }
    fn backup_import(&self) -> io::Result<()> {
        let Some(raw) = &self.disk else { return Ok(()) };
        let path = self.path.as_ref().ok_or(io::ErrorKind::InvalidInput)?;
        if fs::read(path)? != *raw {
            return Err(io::ErrorKind::InvalidData.into());
        }
        for n in 0..1000 {
            let ext = if n == 0 {
                "pre-import.bak.json".into()
            } else {
                format!("pre-import.{}.{n}.bak.json", now())
            };
            let backup = path.with_extension(ext);
            match atomic_write(&backup, raw, false) {
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                    if fs::read(&backup)? != *raw {
                        continue;
                    }
                }
                other => other?,
            }
            return Ok(());
        }
        Err(io::ErrorKind::AlreadyExists.into())
    }
    pub fn save_import(&mut self, next: BoardState) -> Option<BoardState> {
        if self.damaged || !self.ready || !self.valid(&next) {
            return None;
        }
        self.backup_import().ok()?;
        let old = std::mem::replace(&mut self.board, next);
        if !self.save() {
            self.board = old;
            return None;
        }
        Some(old)
    }
    pub fn valid(&self, b: &BoardState) -> bool {
        b.valid(|_| true)
            && b.apps().all(|a| {
                self.known.contains(&a.key)
                    && match self.providers.get(&a.key).copied() {
                        None => {
                            a.adapter == board::AdapterBinding::None
                                && matches!(
                                    a.size,
                                    board::TileSize::Small | board::TileSize::Medium
                                )
                        }
                        Some(p) => a.adapter.parts().is_none_or(|(kind, _)| {
                            if p == "Outlook" {
                                matches!(kind, "Mail" | "Calendar")
                            } else {
                                kind == p
                            }
                        }),
                    }
            })
    }
    pub fn retry(&mut self, apps: &[App]) -> bool {
        if self.damaged {
            let mut fresh = Self::load(self.path.clone());
            if !fresh.initialized || fresh.damaged {
                return false;
            }
            let saved = fresh.prepare(apps);
            *self = fresh;
            saved
        } else {
            self.save()
        }
    }
    pub fn save(&mut self) -> bool {
        #[cfg(test)]
        {
            self.save_attempts += 1;
        }
        if !self.ready || self.damaged || !self.valid(&self.board) {
            return false;
        }
        let Some(path) = &self.path else { return false };
        // A second instance, an editor or a disk error may have changed the
        // live file since load. Keep the candidate in memory for Retry.
        match fs::read(path) {
            Ok(raw) if Some(&raw) == self.disk.as_ref() => {}
            Err(e) if self.disk.is_none() && e.kind() == io::ErrorKind::NotFound => {}
            _ => return false,
        }
        if self.legacy {
            let Some(raw) = self.disk.as_deref() else {
                return false;
            };
            let backup = path.with_file_name("state.v1.bak.json");
            if (!backup.exists() && atomic_write(&backup, raw, false).is_err())
                || fs::read(&backup).as_deref().ok() != Some(raw)
            {
                return false;
            }
        }
        let mut document = self.board.json();
        self.taskbar.write(&mut document);
        if self.tile_style != board::TileStyle::IconColor {
            document["tile_style"] = Value::String(format!("{:?}", self.tile_style));
        }
        if let Some(rgb) = self.tile_accent {
            document["tile_accent"] = rgb.into();
        }
        if let Some(path) = &self.tile_image {
            document["tile_image"] = path.clone().into();
        }
        if let Some(k) = self.window_cols {
            document["window_cols"] = serde_json::json!(k);
        }
        if let Some(h) = self.window_height {
            document["window_height"] = serde_json::json!(h);
        }
        let bytes = document.to_string().into_bytes();
        if atomic_write(path, &bytes, self.disk.is_some()).is_err() {
            return false;
        }
        self.disk = Some(bytes);
        self.legacy = false;
        self.initialized = true;
        true
    }
    pub fn recent_ids(&self, apps: &[App]) -> Vec<usize> {
        self.recent
            .iter()
            .filter(|(k, _)| {
                !self.roots().any(|item|{
                    matches!(item,BoardItem::Folder(f) if f.children.iter().any(|a|a.key==*k))
                })
            })
            .filter_map(|(k, _)| apps.iter().position(|a| a.key == *k))
            .collect()
    }
    pub fn opened(&mut self, key: &str) {
        self.recent.retain(|(k, _)| k != key);
        self.recent.insert(0, (key.into(), now()));
        self.recent.truncate(6);
    }
    pub fn age(&self, key: &str, clock: u64) -> Option<String> {
        let t = self.recent.iter().find(|r| r.0 == key)?.1;
        Some(match clock.saturating_sub(t) / 60 {
            0 => "Just now".into(),
            n @ 1..60 => format!("{n} min ago"),
            n @ 60..1440 => format!("{} h ago", n / 60),
            n => format!("{} d ago", n / 1440),
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn named(name: &str) -> App {
        App::new(Entry {
            aliases: vec![],
            kind: 0,
            name: name.into(),
            identity: format!(r"C:\Program Files\{name}.exe"),
            path: String::new(),
        })
    }
    #[test]
    fn categories_and_direct_launch_slots() {
        let names = [
            "Adobe Acrobat",
            "Visual Studio Code",
            "Paint",
            "Steam",
            "Spotify",
            "7-Zip",
            "Windows Settings",
        ];
        let apps = names.map(named);
        for (i, a) in apps.iter().enumerate() {
            assert_eq!(a.category, i);
        }
        assert_eq!(category_groups(&apps).len(), 7);
        let ids = [0, 1, 2, 3, 4, 5, 6, 7, 8];
        for n in 0..=ids.len() {
            let (direct, preview) = category_slots(&ids[..n]);
            if n <= 4 {
                assert_eq!(direct, &ids[..n]);
                assert!(preview.is_empty());
            } else {
                assert_eq!(direct, &ids[..3]);
                assert_eq!(preview, &ids[3..n.min(7)]);
            }
        }
    }
    #[test]
    fn folded_sections_and_sparse_index() {
        for (name, c) in [
            ("Čas", 'C'),
            ("šipka", 'S'),
            ("Řád", 'R'),
            ("žlutá", 'Z'),
            ("Álbum", 'A'),
            ("Éditer", 'E'),
            (" Łódź", 'L'),
            ("Öffnen", 'O'),
            ("7-Zip", '#'),
            ("+ Notes", '#'),
            ("🧩", '#'),
            ("日記", '…'),
            ("Блокнот", '…'),
        ] {
            assert_eq!(initial(name), c);
        }
        let apps = ["Čas", "Calendar", "7-Zip", "日記"].map(named);
        assert_eq!(sections(&apps).into_keys().collect::<String>(), "#C…");
        let index = letter_index(&apps[..3]);
        assert_eq!(index.len(), 27);
        for (c, active) in index {
            assert_eq!(active, matches!(c, '#' | 'C'));
        }
        assert_eq!(letter_index(&apps).last(), Some(&('…', true)));
    }
    #[test]
    fn match_priority() {
        let apps = ["Cool Album", "Ca", "Calculator", "Local", "Studio Ca"].map(|name| {
            App::new(Entry {
                aliases: vec![],
                kind: 0,
                name: name.into(),
                identity: name.into(),
                path: String::new(),
            })
        });
        assert_eq!(ranked(&apps, "ca"), [1, 2, 4, 3, 0]);
        assert_eq!(ranked(&apps, "clctr"), [2]);
        assert_eq!(ranked(&apps, "aLb Co"), [0]);
        assert!(ranked(&apps, "nothing here").is_empty());
    }
    #[test]
    fn alias_shortcut_names_match_search_queries() {
        let apps = [
            App::new(Entry {
                aliases: vec![
                    r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs\YT-DLP GUI.lnk".into(),
                    r"C:\Users\me\AppData\Roaming\Microsoft\Windows\Start Menu\Programs\YDL GUI.lnk"
                        .into(),
                ],
                kind: 0,
                name: "YDL GUI".into(),
                identity: r"C:\Users\me\AppData\Local\YDL GUI\yt-dlp-gui.exe".into(),
                path: r"C:\Users\me\AppData\Roaming\Microsoft\Windows\Start Menu\Programs\YDL GUI.lnk"
                    .into(),
            }),
            App::new(Entry {
                aliases: vec![],
                kind: 0,
                name: "YT-DLP GUI".into(),
                identity: r"C:\Apps\other.exe".into(),
                path: r"C:\Start\YT-DLP GUI.lnk".into(),
            }),
        ];
        // Both multi-word and prefix alias queries find the deduplicated app.
        assert_eq!(ranked(&apps[..1], "yt-dlp gui"), [0]);
        assert_eq!(ranked(&apps[..1], "yt-dlp"), [0]);
        assert_eq!(ranked(&apps[..1], "ydl"), [0]);
        // Exact primary display name wins ties over an exact alias match.
        assert_eq!(ranked(&apps, "yt-dlp gui"), [1, 0]);
        // Identical alias name is deduplicated against the primary name.
        assert_eq!(apps[0].alias_folded, vec!["yt-dlp gui"]);
    }
    #[test]
    fn backgrounds_have_contrast() {
        for n in [
            0x136197u32,
            0x236859,
            0x604383,
            0x82436b,
            0x3e567d,
            0x8c4a29,
        ] {
            let [_, r, g, b] = n.to_be_bytes();
            assert!(1.05 / (luminance([r, g, b]) + 0.05) >= 4.5);
        }
    }
}

pub(crate) fn atomic_write(path: &Path, bytes: &[u8], replace: bool) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    fs::create_dir_all(path.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
    let tmp = path.with_extension(format!(
        "{}.{}.tmp",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&tmp)?;
    let result = (|| {
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
        let (from, to) = (wide(&tmp), wide(path));
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn MoveFileExW(from: *const u16, to: *const u16, flags: u32) -> i32;
        }
        // SAFETY: NUL-terminated buffers live through this synchronous same-directory
        // rename. MOVEFILE_WRITE_THROUGH, plus REPLACE_EXISTING only for the live file.
        if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), 8 | u32::from(replace)) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

#[cfg(test)]
mod persistence {
    use super::*;
    use serde_json::json;
    fn app(identity: &str) -> App {
        App::new(Entry {
            aliases: vec![],
            kind: 2,
            identity: identity.into(),
            name: "Sample".into(),
            path: String::new(),
        })
    }
    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let root = std::env::temp_dir().join(format!(
                "fm-{}-{}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            fs::create_dir(&root).unwrap();
            Self(root.join("state.json"))
        }
        fn load(&self) -> Prefs {
            Prefs::load(Some(self.0.clone()))
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
            let _ = fs::remove_file(self.0.with_file_name("state.v1.bak.json"));
            let _ = fs::remove_dir(self.0.parent().unwrap());
        }
    }
    #[test]
    fn identity_not_display_or_substring() {
        for id in [
            "MSTeams_8wekyb3d8bbwe!MSTeams",
            "MicrosoftTeams_x!App",
            "teams",
            "C:\\Apps\\TEAMS.EXE\n--example",
            "ms-teams.exe",
            "msteams",
            "MicrosoftTeams",
        ] {
            assert!(is_teams(id));
            for p in ["Weather", "Mail", "Calendar", "Spotify", "Photos", "ToDo"] {
                assert!(!crate::adapters::supports(&app(id).source, p))
            }
        }
        for id in [
            "Steam",
            "TeamSpeak.exe",
            "TeamsHelper",
            "Other.TeamsTools_x!App",
            "other.exe\nTeams.exe",
        ] {
            let mut a = app(id);
            a.source.name = "Teams".into();
            assert!(!is_teams(&a.source.identity))
        }
        assert!(Prefs::seed(&[app("MSTeams_x!Edge")]).is_empty());
    }
    #[test]
    fn old_null_and_saved_window_sizes() {
        let f = Fixture::new();
        let mut old = BoardState::default().json();
        for nulls in [false, true] {
            if nulls {
                old["window_cols"] = Value::Null;
                old["window_height"] = Value::Null;
            }
            fs::write(&f.0, old.to_string()).unwrap();
            let mut s = f.load();
            assert!(!s.damaged && s.prepare(&[]));
            assert_eq!(s.window_size(), (1044., 760.));
            s.show_phone = false;
            s.window_cols = Some(8);
            s.window_height = Some(613.5);
            assert!(s.save());
            let saved = f.load();
            assert_eq!(saved.window_size(), (1006., 613.5));
            assert_eq!(saved.board, s.board);
        }
    }
    #[test]
    fn start_options_roundtrip() {
        let f = Fixture::new();
        let mut s = f.load();
        assert!(s.prepare(&[app("Edge")]));
        assert!(s.show_phone && s.app_view == board::AppView::Grid);
        assert_eq!(
            s.bottom_folders,
            [true, false, true, true, false, true, true, false, true]
        );
        s.app_view = board::AppView::List;
        s.show_phone = false;
        for i in 0..9 {
            s.bottom_folders[i] = !s.bottom_folders[i];
            assert!(s.save() && s.same_pins_on_disk())
        }
    }
    #[test]
    fn migration_backup_and_exact_recovery() {
        let f = Fixture::new();
        let mut apps = vec![app("first"), app("MSTeams_x!Teams"), app("third")];
        let missing = app("absent");
        let bytes=json!({"version":1,"pins":[apps[0].key,apps[1].key,apps[2].key,missing.key],"recent":[[apps[0].key,123]],"dark":true}).to_string();
        fs::write(&f.0, &bytes).unwrap();
        let mut s = f.load();
        assert!(s.prepare(&apps));
        assert_eq!(
            s.keys(),
            apps.iter().map(|a| a.key.clone()).collect::<Vec<_>>()
        );
        assert_eq!(s.groups[0].items[1].anchor, (2, 0));
        assert!(s.dark);
        assert_eq!(s.recent[0].1, 123);
        assert_eq!(s.recovery.len(), 1);
        assert!(s.same_pins_on_disk());
        let mut invalid = s.board.clone();
        let id = s.groups[0].items[1].instance_id.clone();
        invalid.resize(&id, board::TileSize::Wide, &apps).unwrap();
        invalid
            .create(&id, &s.groups[0].items[0].instance_id)
            .unwrap();
        assert!(s.valid(&invalid));
        invalid
            .all_apps_mut()
            .find(|a| a.instance_id == id)
            .unwrap()
            .adapter = board::AdapterBinding::Mail("blocked".into());
        assert!(!s.valid(&invalid));
        let backup = f.0.with_file_name("state.v1.bak.json");
        assert_eq!(fs::read_to_string(&backup).unwrap(), bytes);
        let mut again = f.load();
        apps.push(missing);
        assert!(again.prepare(&apps));
        assert_eq!(again.groups[0].items[2].anchor, (4, 0));
        assert!(again.recovery.is_empty());
        again.dark = false;
        assert!(again.save());
        assert!(!f.load().dark);
        assert_eq!(fs::read_to_string(backup).unwrap(), bytes);
    }
    #[test]
    fn damaged_never_seeded_or_replaced() {
        let f = Fixture::new();
        for bad in [
            "{",
            r#"{"version":1,"pins":["bad"]}"#,
            r#"{"version":2,"columns":8,"items":[]}"#,
        ] {
            fs::write(&f.0, bad).unwrap();
            let mut s = f.load();
            assert!(s.damaged);
            assert!(!s.prepare(&[app("Edge")]));
            assert!(s.groups.is_empty());
            assert!(!s.save());
            assert!(!s.retry(&[app("Edge")]));
            assert_eq!(fs::read_to_string(&f.0).unwrap(), bad)
        }
    }
    #[test]
    fn missing_art_is_recoverable() {
        let f = Fixture::new();
        let mut apps = [app("Edge")];
        apps[0].art_missing = true;
        let mut s = f.load();
        assert!(s.prepare(&apps));
        assert!(s.groups.is_empty());
        assert_eq!(s.recovery.len(), 1);
        let mut s = f.load();
        apps[0].art_missing = false;
        assert!(s.prepare(&apps));
        assert!(s.pin_for(&apps[0].key).is_some());
        assert!(s.recovery.is_empty());
    }
    #[test]
    fn changed_after_load_is_not_overwritten() {
        let f = Fixture::new();
        let mut s = f.load();
        let apps = [app("Edge")];
        assert!(s.prepare(&apps));
        let original = fs::read(&f.0).unwrap();
        fs::write(&f.0, b"damaged").unwrap();
        s.dark = true;
        assert!(!s.save());
        assert_eq!(fs::read(&f.0).unwrap(), b"damaged");
        fs::write(&f.0, original).unwrap();
        assert!(s.retry(&apps));
        assert!(f.load().dark)
    }
    #[test]
    fn interrupted_save_retries_without_losing_live_file() {
        use std::os::windows::fs::OpenOptionsExt;
        let f = Fixture::new();
        let mut s = f.load();
        let apps = [app("Edge")];
        assert!(s.prepare(&apps));
        let lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&f.0)
            .unwrap();
        s.dark = true;
        assert!(!s.save());
        assert!(!f.load().dark);
        drop(lock);
        assert!(s.retry(&apps));
        assert!(f.load().dark);
    }
}

#[test]
fn filtered_alpha_preserves_edge_colour() {
    let rgba = [[255, 40, 0, 255], [0, 0, 255, 0]]
        .concat()
        .repeat(192 * 96);
    let icon = Icon::from(Pixels::from_rgba(192, 192, rgba));
    for size in [24, 48, 96] {
        let px = icon.at(size as f32);
        assert_eq!(px.size(), (size, size));
        for p in px.rgba().chunks_exact(4) {
            assert!(p[0] >= 254 && p[1].abs_diff(40) <= 1 && p[2] <= 1 && p[3].abs_diff(128) <= 1);
        }
    }
    assert_eq!(icon.at(256.).size(), (192, 192));
}
