use super::*;
use std::collections::HashSet;
use std::hash::{DefaultHasher, Hash, Hasher};
mod native;
pub(super) use native::native_input;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Day(pub i32, pub u16, pub u16);
impl Day {
    pub fn days(self) -> u16 {
        let Self(y, m, _) = self;
        match m {
            2 if y % 4 == 0 && (y % 100 != 0 || y % 400 == 0) => 29,
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            _ => 31,
        }
    }
    pub fn month(self, offset: i32) -> Self {
        let idx = self.0 * 12 + self.1 as i32 - 1 + offset;
        Self(idx.div_euclid(12), idx.rem_euclid(12) as u16 + 1, 1)
    }
    fn step(self, forward: bool) -> Self {
        if forward {
            if self.2 == self.days() {
                self.month(1)
            } else {
                Self(self.0, self.1, self.2 + 1)
            }
        } else if self.2 == 1 {
            let prev = self.month(-1);
            Self(prev.0, prev.1, prev.days())
        } else {
            Self(self.0, self.1, self.2 - 1)
        }
    }
    pub fn weekday(self) -> usize {
        // Jan 1 of year 1 was Monday.
        let y = self.0 - 1;
        let before: u16 = (1..self.1).map(|m| Self(self.0, m, 1).days()).sum();
        (365 * y + y / 4 - y / 100 + y / 400 + (before + self.2 - 1) as i32).rem_euclid(7) as usize
    }
    pub fn grid(self) -> [Self; 42] {
        let mut first = self.month(0);
        for _ in 0..first.weekday() {
            first = first.step(false)
        }
        std::array::from_fn(|_| {
            let day = first;
            first = day.step(true);
            day
        })
    }
}
#[derive(Clone)]
pub struct Appointment {
    pub start: Day,
    pub end: Day,
    pub time: String,
    pub title: String,
}
impl Appointment {
    pub fn includes(&self, day: Day) -> bool {
        self.start <= day && day <= self.end
    }
    fn graph(e: &adapters::graph::Event) -> Self {
        let day = |epoch| {
            let [y, m, _, d, ..] = adapters::http::time(epoch, !e.all_day);
            Day(y.into(), m, d)
        };
        Self {
            start: day(e.start),
            end: day(e.end.saturating_sub(1)),
            time: if e.all_day {
                "All day".into()
            } else {
                format!(
                    "{} – {}",
                    adapters::graph::local_clock(e.start),
                    adapters::graph::local_clock(e.end)
                )
            },
            title: e.title.clone().unwrap_or_else(|| "Busy".into()),
        }
    }
}

#[derive(Default, Clone, PartialEq)]
pub struct Choice {
    pub id: String,
    pub name: String,
    pub selected: bool,
}
impl Choice {
    pub fn metadata(&self) -> (&str, &str, &str) {
        let mut lines = self.name.lines().filter(|l| !l.is_empty());
        let code = lines.next().unwrap_or("IME");
        let language = lines.next().unwrap_or(code);
        (code, language, lines.next().unwrap_or(language))
    }
}
#[derive(Default, Clone, PartialEq)]
pub struct Controls {
    pub touch: bool,
    pub pen: bool,
    pub volume: Option<u8>,
    pub muted: bool,
    pub network: i32,
    pub bluetooth: Option<bool>,
    pub battery: Option<u8>,
    pub charging: bool,
    pub minutes: Option<u32>,
    pub saver: bool,
    pub outputs: Vec<Choice>,
    pub layouts: Vec<Choice>,
}
mod systray;
pub use systray::TrayItem;
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Source {
    Toast(u32),
    Phone(u64),
}
pub const NOTICE_WIDTH: f32 = 320.;

// Keep the initial axis for the entire gesture, even if the pointer
// crosses the diagonal later. Source stays stable when a group reorders.
#[derive(Clone, PartialEq)]
pub(super) enum NoticeDrag {
    Swipe(Source, f32),
    SwipeGroup(String, f32),
    Scroll(f32),
}
#[derive(Clone, PartialEq)]
pub struct Notice {
    pub id: Source,
    pub app: String,
    pub aumid: String,
    pub title: String,
    pub body: String,
    pub epoch: u64,
    pub time: String,
}
#[derive(Default)]
pub struct Right {
    pub native_quick_open: bool,
    pub native_overflow_open: bool,
    pub controls: Controls,
    pub brightness: Option<u8>,
    pub tray: Vec<TrayItem>,
    pub app_badges: HashMap<String, attention::Mark>,
    pub tray_drop: Option<(u64, bool)>,
    pub dnd: bool,
    pub picker: bool,
    pub selected: Option<Day>,
    pub hover: Option<Source>,
    pub hover_group: Option<String>,
    pub(super) notice_drag: Option<NoticeDrag>,
    suppress_notice_click: Option<Instant>,
    pub expanded: HashSet<String>,
    pub expanded_cards: HashSet<Source>,
    pub scrollbar: ui::scrollbar::Overlay,
    #[cfg(test)]
    pub last_notice_launch: Option<String>,
    pub seconds: u16,
    toasts: Vec<Notice>,
    hidden: HashSet<u64>,
    fixture: Option<Vec<Appointment>>,
    worker: Option<native::Workers>,
}
impl Right {
    pub fn reset(&mut self) {
        *self = Self {
            dnd: self.dnd,
            ..Default::default()
        };
    }
    pub fn poll(&mut self, wake: &rune::Waker) -> bool {
        let worker = self
            .worker
            .get_or_insert_with(|| native::Workers::start(wake));
        worker.drain(
            &mut self.controls,
            &mut self.brightness,
            &mut self.toasts,
            &mut self.tray,
            &mut self.app_badges,
        )
    }
    pub fn volume(&mut self, value: i32) {
        if self.controls.volume.is_none() {
            return;
        }
        let v = value.clamp(0, 100) as u8;
        self.controls.volume = Some(v);
        if let Some(w) = &self.worker {
            w.audio(Some(v), None)
        }
    }
    pub fn mute(&mut self) {
        if self.controls.volume.is_none() {
            return;
        }
        self.controls.muted = !self.controls.muted;
        if let Some(w) = &self.worker {
            w.audio(None, Some(self.controls.muted))
        }
    }
    pub fn light(&mut self, v: i32) {
        if self.brightness.is_none() {
            return;
        }
        let value = v.clamp(0, 100) as u8;
        self.brightness = Some(value);
        if let Some(w) = &self.worker {
            w.light(value)
        }
    }
    pub fn settings(&self, page: i32) {
        if let Some(w) = &self.worker {
            w.settings(page)
        }
    }
    pub fn choose(&mut self, layout: bool, key: &str) {
        let choices = if layout {
            &mut self.controls.layouts
        } else {
            &mut self.controls.outputs
        };
        if !choices.iter().any(|c| c.id == key) {
            return;
        }
        if let Some(w) = &self.worker {
            if layout { w.layout(key) } else { w.settings(4) }
        }
        if layout || self.worker.is_none() {
            for c in choices {
                c.selected = c.id == key;
            }
        }
    }
    pub fn hidden_count(&self, prefs: &TaskbarPrefs) -> usize {
        self.tray
            .iter()
            .filter(|item| !item.promoted(prefs))
            .count()
    }
    pub fn refresh_on_open(&self, kind: Surface) {
        let Some(w) = &self.worker else { return };
        match kind {
            Surface::QuickSettings => w.refresh_quick(),
            Surface::Overflow => w.refresh_tray(),
            Surface::Notifications => w.refresh_notices(),
            _ => {}
        }
    }
    pub fn activate(&self, key: &str) {
        if let Some(w) = &self.worker
            && let Some(item) = self.tray.iter().find(|i| i.key == key)
        {
            w.tray(item.clone())
        }
    }
    fn phone_notice_id(item: &phone_card::RecentItem) -> Option<u64> {
        let p = item.preview.as_ref()?;
        let mut hash = DefaultHasher::new();
        // Phone Link refreshes relative times and counters independently of content.
        (&item.url, &item.title, &p.heading, &p.body).hash(&mut hash);
        Some(hash.finish())
    }
    fn merged(&self, card: Option<&phone_card::PhoneCard>) -> Vec<Notice> {
        let mut list = self.toasts.clone();
        for item in card.into_iter().flat_map(|c| &c.recent) {
            let (Some(p), Some(id)) = (&item.preview, Self::phone_notice_id(item)) else {
                continue;
            };
            if !self.hidden.contains(&id) && !list.iter().any(|n| n.id == Source::Phone(id)) {
                list.push(Notice {
                    id: Source::Phone(id),
                    app: item.title.clone(),
                    aumid: String::new(),
                    title: p.heading.clone(),
                    body: p.body.clone(),
                    time: p.time.clone(),
                    epoch: 0,
                });
            }
        }
        list
    }
    pub fn notice_offset(&self, id: Source) -> (f32, f32) {
        match &self.notice_drag {
            Some(NoticeDrag::Swipe(key, dx)) if *key == id => {
                (*dx, (1. - dx / NOTICE_WIDTH * 0.85).clamp(0.15, 1.))
            }
            _ => (0., 1.),
        }
    }
    pub fn group_offset(&self, app: &str) -> (f32, f32) {
        match &self.notice_drag {
            Some(NoticeDrag::SwipeGroup(key, dx)) if key == app => {
                (*dx, (1. - dx / NOTICE_WIDTH * 0.85).clamp(0.15, 1.))
            }
            _ => (0., 1.),
        }
    }
    pub fn drag_notice(&mut self, id: Source, dx: f32, dy: f32) -> Option<f32> {
        if self.notice_drag.is_none() {
            if dx > 6. && dx > dy.abs() {
                self.notice_drag = Some(NoticeDrag::Swipe(id, dx));
            } else if dy.abs() > 6. && dy.abs() >= dx.abs() {
                self.notice_drag = Some(NoticeDrag::Scroll(self.scrollbar.offset_y()));
            }
        }
        match &mut self.notice_drag {
            Some(NoticeDrag::Scroll(origin)) => Some((*origin - dy).max(0.)),
            Some(NoticeDrag::Swipe(key, delta)) if *key == id => {
                *delta = dx.max(0.);
                None
            }
            _ => None,
        }
    }
    pub fn finish_notice_drag(&mut self, id: Source) {
        let drag = self.notice_drag.take();
        if drag.is_some() {
            self.suppress_notice_click = Some(Instant::now());
        }
        if let Some(NoticeDrag::Swipe(key, dx)) = drag
            && key == id
            && dx >= NOTICE_WIDTH * 0.35
        {
            self.dismiss(&[id]);
        }
    }
    pub fn consume_notice_click_suppress(&mut self) -> bool {
        if self.notice_drag.is_some() {
            return true;
        }
        self.suppress_notice_click
            .take()
            .is_some_and(|at| at.elapsed() < Duration::from_millis(160))
    }
    pub fn drag_group(&mut self, app: &str, dx: f32, dy: f32) -> Option<f32> {
        if self.notice_drag.is_none() {
            if dx > 6. && dx > dy.abs() {
                self.notice_drag = Some(NoticeDrag::SwipeGroup(app.to_owned(), dx));
            } else if dy.abs() > 6. && dy.abs() >= dx.abs() {
                self.notice_drag = Some(NoticeDrag::Scroll(self.scrollbar.offset_y()));
            }
        }
        match &mut self.notice_drag {
            Some(NoticeDrag::Scroll(origin)) => Some((*origin - dy).max(0.)),
            Some(NoticeDrag::SwipeGroup(key, delta)) if key == app => {
                *delta = dx.max(0.);
                None
            }
            _ => None,
        }
    }
    pub fn finish_group_drag(&mut self, app: &str, ids: &[Source]) {
        if let Some(NoticeDrag::SwipeGroup(key, dx)) = self.notice_drag.take()
            && key == app
            && dx >= NOTICE_WIDTH * 0.35
        {
            self.dismiss(ids);
            self.expanded.remove(app);
        }
    }
    pub fn dismiss(&mut self, ids: &[Source]) {
        self.notice_drag = None;
        let mut remove = vec![];
        for id in ids {
            match *id {
                Source::Toast(n) => remove.push(n),
                Source::Phone(n) => {
                    self.hidden.insert(n);
                }
            }
        }
        self.toasts.retain(|t| !ids.contains(&t.id));
        for id in ids {
            self.expanded_cards.remove(id);
        }
        self.hover = None;
        self.hover_group = None;
        if let Some(w) = &self.worker
            && !remove.is_empty()
        {
            w.remove(remove);
        }
    }
    pub fn toggle_group(&mut self, app: &str) {
        if !self.expanded.remove(app) {
            self.expanded.insert(app.to_owned());
        }
    }
    pub fn toggle_card(&mut self, id: Source) {
        if !self.expanded_cards.remove(&id) {
            self.expanded_cards.insert(id);
        }
    }
    pub fn grouped(items: &[Notice]) -> Vec<Vec<usize>> {
        let mut groups = Vec::<Vec<usize>>::new();
        for (i, n) in items.iter().enumerate() {
            if let Some(group) = groups.iter_mut().find(|g| items[g[0]].app == n.app) {
                group.push(i)
            } else {
                groups.push(vec![i])
            }
        }
        groups
    }
    pub fn grouped_fixture(&mut self) {
        self.toasts.truncate(1);
        self.toasts[0].time = "21:35".into();
        for (i, title) in ["Design review", "Planning notes", "Project schedule"]
            .into_iter()
            .enumerate()
        {
            self.toasts.push(Notice {
                id: Source::Toast(50 + i as u32),
                title: title.into(),
                time: format!("20:3{i}"),
                ..self.toasts[0].clone()
            });
        }
    }
    pub fn badge(&self, count: usize) -> usize {
        if self.dnd { 0 } else { count.min(99) }
    }
    pub fn fixture() -> Self {
        let choice = |id: &str, name: &str, selected| Choice {
            id: id.into(),
            name: name.into(),
            selected,
        };
        let event = |day, time: &str, title: &str| Appointment {
            start: Day(2026, 12, day),
            end: Day(2026, 12, day),
            time: time.into(),
            title: title.into(),
        };
        Self {
            controls: Controls {
                volume: Some(64),
                muted: false,
                network: 2,
                bluetooth: Some(true),
                battery: Some(78),
                charging: false,
                minutes: Some(312),
                saver: false,
                outputs: vec![
                    choice("a", "Speakers · Realtek Audio", true),
                    choice("b", "Studio headphones", false),
                ],
                touch: false,
                pen: false,
                layouts: vec![
                    choice(
                        "en",
                        "ENG\nAngličtina (Spojené státy)\nAnglické (Spojené státy)",
                        true,
                    ),
                    choice("cs", "CES\nČeština\nČeské", false),
                ],
            },
            brightness: Some(72),
            seconds: 22,
            fixture: Some(vec![
                event(16, "10:00 – 10:45", "Design review"),
                event(16, "15:30 – 16:00", "Weekly planning"),
                event(18, "09:30 – 10:00", "Studio check-in"),
                event(22, "12:00 – 13:00", "Team lunch"),
            ]),
            tray: [
                "OneDrive",
                "Windows Security",
                "Bluetooth",
                "Teams",
                "Sound",
                "Power",
                "Cloud sync",
                "Display",
                "Headphones",
                "Mail",
                "Camera",
                "Location",
            ]
            .into_iter()
            .enumerate()
            .map(|(i, name)| TrayItem {
                key: i.to_string(),
                ..TrayItem::new(name, false)
            })
            .collect(),
            toasts: vec![
                Notice {
                    id: Source::Toast(42),
                    app: "Outlook".into(),
                    aumid: String::new(),
                    title: "Project notes".into(),
                    body: "The updated brief is ready for review.".into(),
                    epoch: 0,
                    time: "2m ago".into(),
                },
                Notice {
                    id: Source::Toast(43),
                    app: "OneDrive".into(),
                    aumid: String::new(),
                    title: "Files synced".into(),
                    body: "Your photos are up to date.".into(),
                    epoch: 0,
                    time: "8m ago".into(),
                },
            ],
            ..Default::default()
        }
    }
}
pub fn parse_taskbar_badge_help(help: &str) -> Option<attention::Mark> {
    let trimmed = help.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_lowercase();
    for empty_prefix in [
        "0 ", "no ", "none", "žádné", "žádná", "žádný", "keine", "aucun",
    ] {
        if lower.starts_with(empty_prefix) {
            return None;
        }
    }
    for token in trimmed.split(|c: char| !c.is_ascii_digit() && c != '+') {
        let digits = token.trim_end_matches('+');
        if !digits.is_empty()
            && digits.chars().all(|c| c.is_ascii_digit())
            && let Ok(n) = digits.parse::<u32>()
        {
            if n == 0 {
                return None;
            }
            return Some(attention::Mark::Count(if token.ends_with('+') {
                n.max(100)
            } else {
                n
            }));
        }
    }
    Some(attention::Mark::Dot)
}
fn combine_marks(
    a: Option<attention::Mark>,
    b: Option<attention::Mark>,
) -> Option<attention::Mark> {
    use attention::Mark;
    match (a, b) {
        (Some(Mark::Count(x)), Some(Mark::Count(y))) => Some(Mark::Count(x.max(y))),
        (Some(Mark::Count(n)), _) | (_, Some(Mark::Count(n))) => Some(Mark::Count(n)),
        (Some(Mark::Dot), _) | (_, Some(Mark::Dot)) => Some(Mark::Dot),
        (None, None) => None,
    }
}
fn exe_stem(path: &str) -> &str {
    let name = path.rsplit(['\\', '/']).next().unwrap_or(path);
    name.rsplit_once('.').map_or(name, |(s, _)| s)
}
fn normalize_app_name(name: &str) -> String {
    let mut s = name.trim().to_ascii_lowercase();
    for suffix in [
        " (beta)",
        " (canary)",
        " (preview)",
        " (dev)",
        " (new)",
        " (classic)",
        " (work or school)",
        " (work)",
        " (personal)",
        " (64-bit)",
        " (32-bit)",
    ] {
        if let Some(stripped) = s.strip_suffix(suffix) {
            s = stripped.trim_end().to_owned();
            break;
        }
    }
    s
}
pub fn app_matches_notice(app_name: &str, notice_app: &str) -> bool {
    let a = normalize_app_name(app_name);
    let b = normalize_app_name(notice_app);
    if a.is_empty() || b.is_empty() {
        return false;
    }
    if a == b {
        return true;
    }
    let sa = a.strip_prefix("microsoft ").unwrap_or(&a);
    let sb = b.strip_prefix("microsoft ").unwrap_or(&b);
    sa.len() >= 3 && sa == sb
}
impl State {
    fn lookup_shell_badge(&self, appids: &[&str], exes: &[&str]) -> Option<attention::Mark> {
        let badges = &self.shell.right.app_badges;
        if badges.is_empty() {
            return None;
        }
        let mut best = None;
        for id in appids {
            let key = id.trim().to_ascii_lowercase();
            if !key.is_empty()
                && let Some(&m) = badges.get(&key)
            {
                best = combine_marks(best, Some(m));
            }
        }
        for exe in exes {
            let key = exe.trim().to_ascii_lowercase();
            if key.is_empty() {
                continue;
            }
            if let Some(&m) = badges.get(&key) {
                best = combine_marks(best, Some(m));
            } else if key.ends_with(".exe") {
                let s = exe_stem(&key);
                for (k, &m) in badges {
                    if k.ends_with(".exe") && exe_stem(k).eq_ignore_ascii_case(s) {
                        best = combine_marks(best, Some(m));
                    }
                }
            }
        }
        best
    }
    fn count_notices(&self, appids: &[&str], app_name: &str) -> u32 {
        self.notices()
            .iter()
            .filter(|n| {
                if !n.aumid.is_empty() {
                    appids
                        .iter()
                        .any(|id| !id.is_empty() && id.eq_ignore_ascii_case(&n.aumid))
                        || app_matches_notice(app_name, &n.app)
                } else {
                    app_matches_notice(app_name, &n.app)
                }
            })
            .count()
            .min(u32::MAX as usize) as u32
    }
    pub fn app_badge_for_app(&self, app: &catalog::App) -> Option<attention::Mark> {
        if self.live.locked {
            return None;
        }
        let target = app.source.identity.split('\n').next().unwrap_or_default();
        let mut appids: Vec<&str> = Vec::new();
        let mut exes: Vec<&str> = Vec::new();
        if let Some(id) = app.aumid.as_deref() {
            appids.push(id);
        }
        if app.source.kind == 2 {
            appids.push(target);
        } else if !target.is_empty() {
            exes.push(target);
        }
        // Pull canonical AUMID from any live window belonging to this Start app
        // (e.g. Win32/Electron shortcuts like Discord or T3 Code whose .lnk targets an .exe).
        for w in &self.shell.windows {
            let same_aumid = w
                .aumid
                .as_deref()
                .is_some_and(|id| id.eq_ignore_ascii_case(target));
            let same_exe = !target.is_empty()
                && !w.exe_path.is_empty()
                && (w.exe_path.eq_ignore_ascii_case(target)
                    || (target.to_ascii_lowercase().ends_with(".exe")
                        && exe_stem(target).eq_ignore_ascii_case(exe_stem(&w.exe_path))));
            if same_aumid || same_exe {
                if let Some(id) = w.aumid.as_deref() {
                    appids.push(id);
                }
                if !w.exe_path.is_empty() {
                    exes.push(&w.exe_path);
                }
            }
        }
        let shell_mark = self.lookup_shell_badge(&appids, &exes);
        let notices = self.count_notices(&appids, &app.source.name);
        combine_marks(
            shell_mark,
            (notices > 0).then_some(attention::Mark::Count(notices)),
        )
    }
    pub fn app_badge_for_group(&self, g: &Group) -> Option<attention::Mark> {
        if self.live.locked {
            return None;
        }
        let mut appids: Vec<&str> = Vec::new();
        let mut exes: Vec<&str> = Vec::new();
        let mut name = g.name(self);
        if let Some(i) = g.app
            && let Some(app) = self.apps.get(i)
        {
            name = app.source.name.clone();
            let target = app.source.identity.split('\n').next().unwrap_or_default();
            if let Some(id) = app.aumid.as_deref() {
                appids.push(id);
            }
            if app.source.kind == 2 {
                appids.push(target);
            } else if !target.is_empty() {
                exes.push(target);
            }
        }
        if local_exe(&g.key) {
            exes.push(&g.key);
        } else if g.app.is_none() && !g.key.starts_with("window:") {
            appids.push(&g.key);
        }
        for w in &g.windows {
            if let Some(id) = w.aumid.as_deref() {
                appids.push(id);
            }
            if !w.exe_path.is_empty() {
                exes.push(&w.exe_path);
            }
        }
        let shell_mark = self.lookup_shell_badge(&appids, &exes);
        let notices = self.count_notices(&appids, &name);
        combine_marks(
            shell_mark,
            (notices > 0).then_some(attention::Mark::Count(notices)),
        )
    }
    #[cfg(test)]
    pub fn app_notice_count(&self, app_name: &str) -> u32 {
        if self.live.locked || app_name.trim().is_empty() {
            return 0;
        }
        self.count_notices(&[], app_name)
    }
    pub fn today(&self) -> Day {
        let [_, _, d, m, y] = self.shell.clock;
        Day(y.max(1).into(), m.clamp(1, 12), d.max(1))
    }
    pub fn agenda(&self) -> Option<Vec<Appointment>> {
        if self.live.locked {
            return None;
        }
        if let Some(v) = &self.shell.right.fixture {
            return Some(v.clone());
        }
        self.prefs.apps().find_map(|tile| {
            let v = self.live.widget(tile)?;
            if let adapters::LivePayload::Calendar(events) = &v.payload {
                Some(events.iter().map(Appointment::graph).collect())
            } else {
                None
            }
        })
    }
    pub fn notices(&self) -> Vec<Notice> {
        if self.live.locked {
            return vec![];
        }
        self.shell.right.merged(self.phone.card.as_deref())
    }
    fn match_notice_app(&self, notice: &Notice) -> Option<usize> {
        if !notice.aumid.is_empty()
            && let Some(i) = self.apps.iter().position(|a| {
                a.aumid
                    .as_deref()
                    .is_some_and(|id| id.eq_ignore_ascii_case(&notice.aumid))
                    || (a.source.kind == 2
                        && a.source
                            .identity
                            .split('\n')
                            .next()
                            .is_some_and(|id| id.eq_ignore_ascii_case(&notice.aumid)))
            })
        {
            return Some(i);
        }
        if !notice.app.is_empty() {
            return self
                .apps
                .iter()
                .position(|a| app_matches_notice(&a.source.name, &notice.app));
        }
        None
    }
    fn match_notice_window(&self, notice: &Notice, app_idx: Option<usize>) -> Option<Window> {
        let pick = |iter: Vec<&Window>| -> Option<Window> {
            iter.iter()
                .find(|w| !w.is_minimized)
                .or_else(|| iter.first())
                .map(|w| (*w).clone())
        };
        if !notice.aumid.is_empty() {
            let direct: Vec<&Window> = self
                .shell
                .windows
                .iter()
                .filter(|w| {
                    w.aumid
                        .as_deref()
                        .is_some_and(|id| id.eq_ignore_ascii_case(&notice.aumid))
                })
                .collect();
            if let Some(w) = pick(direct) {
                return Some(w);
            }
        }
        if let Some(app) = app_idx.and_then(|i| self.apps.get(i)) {
            let target = app.source.identity.split('\n').next().unwrap_or_default();
            let by_app: Vec<&Window> = self
                .shell
                .windows
                .iter()
                .filter(|w| {
                    let aumid_match = w.aumid.as_deref().is_some_and(|wid| {
                        app.aumid
                            .as_deref()
                            .is_some_and(|aid| wid.eq_ignore_ascii_case(aid))
                            || (app.source.kind == 2 && wid.eq_ignore_ascii_case(target))
                    });
                    let exe_match = !target.is_empty()
                        && !w.exe_path.is_empty()
                        && (w.exe_path.eq_ignore_ascii_case(target)
                            || (target.to_ascii_lowercase().ends_with(".exe")
                                && exe_stem(target).eq_ignore_ascii_case(exe_stem(&w.exe_path))));
                    aumid_match || exe_match
                })
                .collect();
            if let Some(w) = pick(by_app) {
                return Some(w);
            }
        }
        if !notice.app.is_empty() {
            let by_name: Vec<&Window> = self
                .shell
                .windows
                .iter()
                .filter(|w| {
                    app_matches_notice(exe_stem(&w.exe_path), &notice.app)
                        || app_matches_notice(&w.title, &notice.app)
                })
                .collect();
            if let Some(w) = pick(by_name) {
                return Some(w);
            }
        }
        None
    }
    pub fn activate_notice(&mut self, notice: &Notice) {
        if self.live.locked {
            return;
        }
        self.shell.right.dismiss(&[notice.id]);
        self.shell.dismiss();
        match notice.id {
            Source::Phone(hash) => {
                let link = self
                    .phone
                    .card
                    .as_ref()
                    .and_then(|c| {
                        c.recent
                            .iter()
                            .position(|item| Right::phone_notice_id(item) == Some(hash))
                    })
                    .map_or(phone_card::Link::Hero, phone_card::Link::Recent);
                self.open_phone(link);
            }
            Source::Toast(_) => {
                let app_idx = self.match_notice_app(notice);
                if let Some(w) = self.match_notice_window(notice, app_idx) {
                    self.window_action(&w, 0);
                    return;
                }
                if let Some(app) = app_idx.and_then(|i| self.apps.get(i)) {
                    #[cfg(test)]
                    {
                        self.shell.right.last_notice_launch = Some(app.source.name.clone());
                    }
                    if self.interactive
                        && self.shell.enabled
                        && !self.private_test
                        && !cfg!(test)
                        && let Some(w) = &self.workers
                    {
                        let _ = w.launch.send(Target::App(app.source.clone()));
                    }
                    return;
                }
                if !notice.aumid.is_empty() {
                    #[cfg(test)]
                    {
                        self.shell.right.last_notice_launch = Some(notice.aumid.clone());
                    }
                    if self.interactive && self.shell.enabled && !self.private_test && !cfg!(test) {
                        let aumid = notice.aumid.clone();
                        std::thread::spawn(move || {
                            let _ = windows::launch_aumid(&aumid);
                        });
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn leap_year_february_and_century_exceptions() {
        for (year, n) in [(1900, 28), (2000, 29), (2024, 29), (2026, 28), (2100, 28)] {
            let last = Day(year, 2, n);
            assert_eq!(last.days(), n);
            assert_eq!(last.step(true), Day(year, 3, 1));
            assert_eq!(Day(year, 3, 1).step(false), last);
        }
    }
    #[test]
    fn six_week_monday_grid_and_year_navigation() {
        assert_eq!(Day(2026, 12, 16).month(1), Day(2027, 1, 1));
        assert_eq!(Day(2027, 1, 31).month(-1), Day(2026, 12, 1));
        let grid = Day(2026, 12, 16).grid();
        assert_eq!(grid.len(), 42);
        assert_eq!(grid[0], Day(2026, 11, 30));
        assert_eq!(grid[16], Day(2026, 12, 16));
        assert_eq!(grid[41], Day(2027, 1, 10));
        for month in 1..=12 {
            let grid = Day(2024, month, 1).grid();
            for (i, day) in grid.iter().enumerate() {
                assert_eq!(day.weekday(), i % 7)
            }
        }
    }
    #[test]
    fn agenda_dots_use_exclusive_end_and_redacted_titles() {
        let e = Appointment::graph(&adapters::graph::Event {
            start: adapters::http::timestamp("2024-02-28T00:00:00Z").unwrap(),
            end: adapters::http::timestamp("2024-03-01T00:00:00Z").unwrap(),
            all_day: true,
            title: None,
        });
        assert!(e.includes(Day(2024, 2, 28)) && e.includes(Day(2024, 2, 29)));
        assert!(!e.includes(Day(2024, 3, 1)));
        assert_eq!(e.title, "Busy");
    }
    #[test]
    fn notice_drag_locks_vertical_scroll_and_ignores_jitter() {
        let mut r = Right::fixture();
        let id = r.toasts[0].id;
        for (x, y) in [(-120., 0.), (6., 1.), (1., 6.)] {
            assert_eq!(r.drag_notice(id, x, y), None);
            assert_eq!(r.notice_offset(id), (0., 1.));
        }
        assert_eq!(r.drag_notice(id, 12., -12.), Some(12.));
        assert_eq!(r.drag_notice(id, 170., -25.), Some(25.));
        r.finish_notice_drag(id);
        assert_eq!(r.toasts.len(), 2);
        assert!(r.notice_drag.is_none());
    }
    #[test]
    fn swipe_fades_only_its_card_and_reverses_before_release() {
        let mut r = Right::fixture();
        let id = r.toasts[0].id;
        r.drag_notice(id, 7., 6.);
        assert_eq!(r.notice_offset(id).0, 7.);
        r.drag_notice(id, 160., 8.);
        assert_eq!(r.notice_offset(id), (160., 0.575));
        assert_eq!(r.notice_offset(r.toasts[1].id), (0., 1.));
        r.drag_notice(id, 400., 0.);
        assert_eq!(r.notice_offset(id).1, 0.15);
        r.drag_notice(id, -10., 0.);
        assert_eq!(r.notice_offset(id), (0., 1.));
        r.drag_notice(id, 111.99, 0.);
        r.finish_notice_drag(id);
        assert_eq!(r.notice_offset(id), (0., 1.));
        assert_eq!(r.toasts[0].id, id);
    }
    #[test]
    fn swipe_threshold_dismisses_one_toast_or_phone_preview_by_source() {
        let mut r = Right::fixture();
        let card = phone_card::synthetic();
        let notices = r.merged(Some(&card));
        let phone = notices
            .iter()
            .find(|n| matches!(n.id, Source::Phone(_)))
            .unwrap()
            .id;
        for (id, dx) in [(notices[1].id, 112.), (phone, 160.)] {
            let before = r.merged(Some(&card));
            r.drag_notice(id, dx, 1.);
            r.finish_notice_drag(id);
            assert!(r.notice_drag.is_none());
            assert_eq!(
                r.merged(Some(&card))
                    .iter()
                    .map(|n| n.id)
                    .collect::<Vec<_>>(),
                before
                    .iter()
                    .map(|n| n.id)
                    .filter(|key| *key != id)
                    .collect::<Vec<_>>()
            );
        }
    }
    #[test]
    fn swipe_group_dismisses_entire_app_group_and_keeps_others() {
        let mut r = Right::fixture();
        r.grouped_fixture();
        r.toasts.push(Notice {
            id: Source::Toast(99),
            app: "OneDrive".into(),
            aumid: String::new(),
            title: "Synced".into(),
            body: "Done".into(),
            epoch: 0,
            time: "1m ago".into(),
        });
        let notices = r.merged(None);
        let outlook_ids: Vec<_> = notices
            .iter()
            .filter(|n| n.app == "Outlook")
            .map(|n| n.id)
            .collect();
        assert_eq!(outlook_ids.len(), 4);
        r.toggle_group("Outlook");
        assert_eq!(r.drag_group("Outlook", 40., 2.), None);
        assert_eq!(r.group_offset("Outlook").0, 40.);
        assert_eq!(r.group_offset("OneDrive"), (0., 1.));
        r.finish_group_drag("Outlook", &outlook_ids);
        assert_eq!(r.merged(None).len(), 5);
        r.drag_group("Outlook", 120., 1.);
        r.finish_group_drag("Outlook", &outlook_ids);
        let remaining = r.merged(None);
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].app, "OneDrive");
        assert!(!r.expanded.contains("Outlook"));
    }
    #[test]
    fn grouped_notices_expand_dismiss_and_clear() {
        let mut r = Right::fixture();
        r.grouped_fixture();
        let notices = r.merged(None);
        assert_eq!(Right::grouped(&notices), [vec![0, 1, 2, 3]]);
        r.toggle_group("Outlook");
        assert!(r.expanded.contains("Outlook"));
        r.dismiss(&[notices[0].id]);
        assert_eq!(r.merged(None)[0].id, notices[1].id);
        r.toggle_group("Outlook");
        assert!(r.expanded.is_empty());
        r.dismiss(&notices.iter().map(|n| n.id).collect::<Vec<_>>());
        assert!(r.merged(None).is_empty());
    }
    #[test]
    fn notification_sources_dismissals_badge_and_lock() {
        let mut card = phone_card::synthetic();
        let mut r = Right::fixture();
        let notices = r.merged(Some(&card));
        assert!(notices.len() > 2);
        assert_eq!(r.badge(notices.len()), notices.len());
        let phone = notices
            .iter()
            .find(|n| matches!(n.id, Source::Phone(_)))
            .unwrap()
            .id;
        r.dismiss(&[phone]);
        card.recent[0].preview.as_mut().unwrap().time = "4 min ago".into();
        let remaining = r.merged(Some(&card));
        assert_eq!(remaining.len(), notices.len() - 1);
        assert!(remaining.iter().all(|n| n.id != phone));
        r.dnd = true;
        assert_eq!(r.badge(remaining.len()), 0);
        r.dismiss(&remaining.iter().map(|n| n.id).collect::<Vec<_>>());
        assert!(r.merged(Some(&card)).is_empty());
        r.reset();
        assert!(r.dnd && r.hidden.is_empty() && r.toasts.is_empty());
    }
    #[test]
    fn canonical_taskbar_badges_and_aumid_notifications_match_tiles_and_groups() {
        use attention::Mark;
        assert_eq!(
            parse_taskbar_badge_help("2 nepřečtená oznámení"),
            Some(Mark::Count(2))
        );
        assert_eq!(
            parse_taskbar_badge_help("99+ unread messages"),
            Some(Mark::Count(100))
        );
        assert_eq!(parse_taskbar_badge_help("Unread messages"), Some(Mark::Dot));
        assert_eq!(
            parse_taskbar_badge_help("Žádné položky. Stav: K dispozici."),
            None
        );
        assert_eq!(
            parse_taskbar_badge_help("No items. Status: Available."),
            None
        );
        assert_eq!(parse_taskbar_badge_help(""), None);

        let mut s = State::new(Prefs::default(), true);
        s.shell
            .right
            .app_badges
            .insert("openai.codex_2p2nqsd0c76g0!app".into(), Mark::Count(2));
        s.shell
            .right
            .app_badges
            .insert("com.squirrel.discord.discord".into(), Mark::Dot);
        let codex = catalog::App::new(windows::Entry {
            aliases: vec![],
            kind: 2,
            name: "ChatGPT".into(),
            path: "OpenAI.Codex_2p2nqsd0c76g0!App".into(),
            identity: "OpenAI.Codex_2p2nqsd0c76g0!App".into(),
        });
        let discord = catalog::App::new(windows::Entry {
            aliases: vec![],
            kind: 0,
            name: "Discord".into(),
            path: r"C:\Users\u\Start\Discord.lnk".into(),
            identity: r"C:\Users\u\AppData\Local\Discord\Discord.exe".into(),
        });
        s.shell.windows.push(Window {
            hwnd: 7,
            pid: 70,
            monitor_id: 1,
            title: "Discord".into(),
            exe_path: r"C:\Users\u\AppData\Local\Discord\Discord.exe".into(),
            aumid: Some("com.squirrel.Discord.Discord".into()),
            ..Default::default()
        });
        assert_eq!(s.app_badge_for_app(&codex), Some(Mark::Count(2)));
        assert_eq!(s.app_badge_for_app(&discord), Some(Mark::Dot));
        let group = Group {
            key: discord.key.clone(),
            app: None,
            windows: s.shell.windows.clone(),
            pinned: true,
        };
        assert_eq!(s.app_badge_for_group(&group), Some(Mark::Dot));
    }
    #[test]
    fn app_notice_matching_handles_channel_and_microsoft_prefixes() {
        assert!(app_matches_notice("T3 Code (Beta)", "T3 Code"));
        assert!(app_matches_notice("Microsoft Teams", "Teams"));
        assert!(app_matches_notice("Outlook (new)", "Microsoft Outlook"));
        assert!(app_matches_notice("Discord", "discord"));
        assert!(!app_matches_notice("Visual Studio Code", "T3 Code"));
        assert!(!app_matches_notice("", "Outlook"));
        let mut s = State::new(Prefs::default(), true);
        s.shell.right = Right::fixture();
        assert_eq!(s.app_notice_count("Outlook (new)"), 1);
        assert_eq!(s.app_notice_count("OneDrive"), 1);
        assert_eq!(s.app_notice_count("Discord"), 0);
        s.live.locked = true;
        assert_eq!(s.app_notice_count("Outlook (new)"), 0);
    }
    #[test]
    fn controls_clamp_and_reject_missing_destinations() {
        let mut r = Right::fixture();
        r.volume(101);
        assert_eq!(r.controls.volume, Some(100));
        r.volume(-10);
        assert_eq!(r.controls.volume, Some(0));
        r.mute();
        assert!(r.controls.muted);
        r.mute();
        assert!(!r.controls.muted);
        r.light(130);
        assert_eq!(r.brightness, Some(100));
        r.brightness = None;
        r.light(50);
        assert_eq!(r.brightness, None);
        r.choose(false, "unknown");
        assert!(r.controls.outputs[0].selected);
        r.choose(false, "b");
        assert!(r.controls.outputs[1].selected && !r.controls.outputs[0].selected);
        r.choose(true, "cs");
        assert!(r.controls.layouts[1].selected && !r.controls.layouts[0].selected);
        assert!(r.worker.is_none());
    }
    #[test]
    fn activating_notifications_focuses_windows_launches_apps_and_opens_phone() {
        let mut s = State::new(Prefs::default(), true);
        s.shell.popup = Some(Popup::new(Surface::Notifications, 1, String::new()));
        s.shell.windows.push(Window {
            hwnd: 101,
            pid: 10,
            monitor_id: 1,
            title: "Discord".into(),
            exe_path: r"C:\Users\u\AppData\Local\Discord\Discord.exe".into(),
            aumid: Some("com.squirrel.Discord.Discord".into()),
            is_minimized: true,
            ..Default::default()
        });
        s.shell.windows.push(Window {
            hwnd: 102,
            pid: 10,
            monitor_id: 1,
            title: "Discord - General".into(),
            exe_path: r"C:\Users\u\AppData\Local\Discord\Discord.exe".into(),
            aumid: Some("com.squirrel.Discord.Discord".into()),
            is_minimized: false,
            ..Default::default()
        });
        s.apps.push(catalog::App::new(windows::Entry {
            aliases: vec![],
            kind: 2,
            name: "Outlook (new)".into(),
            path: "Microsoft.OutlookForWindows_8wekyb3d8bbwe!Microsoft.OutlookforWindows".into(),
            identity: "Microsoft.OutlookForWindows_8wekyb3d8bbwe!Microsoft.OutlookforWindows"
                .into(),
        }));
        let running = Notice {
            id: Source::Toast(1),
            app: "Discord".into(),
            aumid: "com.squirrel.Discord.Discord".into(),
            title: "New message".into(),
            body: "Hello".into(),
            epoch: 0,
            time: "Now".into(),
        };
        let catalog_only = Notice {
            id: Source::Toast(2),
            app: "Outlook".into(),
            aumid: "Microsoft.OutlookForWindows_8wekyb3d8bbwe!Microsoft.OutlookforWindows".into(),
            title: "Mail".into(),
            body: "Subject".into(),
            epoch: 0,
            time: "Now".into(),
        };
        let aumid_only = Notice {
            id: Source::Toast(3),
            app: "Unknown App".into(),
            aumid: "Contoso.App_12345!App".into(),
            title: "Alert".into(),
            body: "Body".into(),
            epoch: 0,
            time: "Now".into(),
        };
        s.shell.right.toasts = vec![running.clone(), catalog_only.clone(), aumid_only.clone()];
        s.shell.right.toggle_card(running.id);
        assert!(s.shell.right.expanded_cards.contains(&running.id));

        // Running window match prefers non-minimized window 102, dismisses toast, closes popup.
        s.activate_notice(&running);
        assert_eq!(s.shell.last_window_action, Some((102, 0)));
        assert!(s.shell.popup.is_none());
        assert!(!s.shell.right.toasts.iter().any(|n| n.id == running.id));
        assert!(!s.shell.right.expanded_cards.contains(&running.id));

        // Catalog app fallback when no window is running.
        s.shell.last_window_action = None;
        s.shell.right.last_notice_launch = None;
        s.activate_notice(&catalog_only);
        assert_eq!(s.shell.last_window_action, None);
        assert_eq!(
            s.shell.right.last_notice_launch.as_deref(),
            Some("Outlook (new)")
        );
        assert!(!s.shell.right.toasts.iter().any(|n| n.id == catalog_only.id));

        // AUMID fallback when neither running window nor catalog app exists.
        s.shell.right.last_notice_launch = None;
        s.activate_notice(&aumid_only);
        assert_eq!(
            s.shell.right.last_notice_launch.as_deref(),
            Some("Contoso.App_12345!App")
        );
        assert!(s.shell.right.toasts.is_empty());

        // Phone Link notification dismisses and hides from merged feed.
        let card = phone_card::synthetic();
        s.phone.card = Some(std::sync::Arc::new(card));
        let phone_notice = s
            .notices()
            .into_iter()
            .find(|n| matches!(n.id, Source::Phone(_)))
            .expect("synthetic phone notice");
        s.activate_notice(&phone_notice);
        assert!(!s.notices().iter().any(|n| n.id == phone_notice.id));
    }
    #[test]
    fn notification_card_click_expand_dismiss_and_swipe_work_cleanly() {
        let setup = |toasts: Vec<Notice>| {
            let mut s = State::new(Prefs::default(), true);
            s.shell.popup = Some(Popup::new(Surface::Notifications, 1, String::new()));
            s.shell.windows.push(Window {
                hwnd: 55,
                pid: 5,
                monitor_id: 1,
                title: "Outlook".into(),
                exe_path: r"C:\Apps\olk.exe".into(),
                aumid: Some("Microsoft.Outlook!App".into()),
                ..Default::default()
            });
            s.shell.right.toasts = toasts;
            let mut rt = rune::AppSpec::new(
                "Test",
                (348., 420.),
                || State::new(Prefs::default(), true),
                crate::ui::taskbar::flyout,
            )
            .with_state(s)
            .headless_runtime((348., 420.), rune::Env::new(false, 1.));
            rt.frame(0.);
            rt
        };
        let make = |id: u32| {
            Notice {
            id: Source::Toast(id),
            app: "Outlook".into(),
            aumid: "Microsoft.Outlook!App".into(),
            title: "Quarterly roadmap review and architecture handoff notes".into(),
            body: "Line one of a longer notification body that should expand cleanly when toggled by the chevron button in the top right corner.".into(),
            time: "10:15".into(),
            epoch: 0,
        }
        };

        // 1. Clicking chevron expands card without activating/dismissing.
        let mut rt = setup(vec![make(1)]);
        rt.click("expand-card-0");
        rt.frame(0.032);
        assert!(
            rt.state
                .shell
                .right
                .expanded_cards
                .contains(&Source::Toast(1))
        );
        assert_eq!(rt.state.shell.last_window_action, None);
        assert_eq!(rt.state.shell.right.toasts.len(), 1);

        // 2. Clicking card body activates the matching window, dismisses toast, and closes popup.
        let card = rt
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("notice-Toast(1)"))
            .expect("notice card");
        let (cx, cy) = (card.rect[0] + 80., card.rect[1] + 50.);
        rt.pointer_move(cx, cy);
        rt.pointer_down(cx, cy);
        rt.pointer_up(cx, cy);
        rt.frame(0.064);
        assert_eq!(rt.state.shell.last_window_action, Some((55, 0)));
        assert!(rt.state.shell.right.toasts.is_empty());
        assert!(rt.state.shell.popup.is_none());

        // 3. Clicking dismiss button dismisses without activating the window.
        let mut rt = setup(vec![make(2)]);
        rt.click("dismiss-0");
        rt.frame(0.032);
        assert_eq!(rt.state.shell.last_window_action, None);
        assert!(rt.state.shell.right.toasts.is_empty());

        // 4. Swiping right across the card dismisses without activating the window.
        let mut rt = setup(vec![make(3)]);
        let card = rt
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("notice-Toast(3)"))
            .expect("notice card");
        let (sx, sy) = (card.rect[0] + 40., card.rect[1] + 50.);
        rt.pointer_move(sx, sy);
        rt.pointer_down(sx, sy);
        rt.frame(0.048);
        rt.pointer_move(sx + 160., sy);
        rt.frame(0.080);
        rt.pointer_up(sx + 160., sy);
        rt.frame(0.112);
        assert_eq!(rt.state.shell.last_window_action, None);
        assert!(rt.state.shell.right.toasts.is_empty());
    }
}
