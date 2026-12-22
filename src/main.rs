#![windows_subsystem = "windows"]
#![deny(unsafe_op_in_unsafe_fn)]
mod adapters;
mod attention;
mod background;
mod board;
mod catalog;
mod editor;
mod import_start;
use editor::{Command, Editor, Panel};
mod cache;
mod fold;
mod phone_card;
mod search;
mod smoke;
mod taskbar;
mod ui;
mod windows;
mod workers;

use catalog::{App, Prefs};
use rune::{AppSpec, Key, KeyEvent, Pixels, TextEdit, Tx};
use std::path::PathBuf;
use std::time::Instant;
#[cfg(test)]
use windows::Bitmap;
use windows::{Entry, FileHit, SystemAction};
use workers::{Event, Target, Workers};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Hit {
    App(usize),
    Setting(usize),
    Command(usize),
    Quick(usize),
    File(usize),
}
impl Hit {
    fn key(self) -> String {
        match self {
            Self::App(i) => format!("app-{i}"),
            Self::Setting(i) => format!("setting-{i}"),
            Self::Command(i) => format!("cmd-{i}"),
            Self::Quick(i) => format!("quick-{i}"),
            Self::File(i) => format!("file-{i}"),
        }
    }
    fn from_focus(key: &str) -> Option<Self> {
        let (prefix, n) = key.split_once('-')?;
        match prefix {
            "app" | "detail" | "recent" | "pin" => Some(Self::App(n.parse().ok()?)),
            "setting" => Some(Self::Setting(n.parse().ok()?)),
            "cmd" => Some(Self::Command(n.parse().ok()?)),
            "quick" => Some(Self::Quick(n.parse().ok()?)),
            "file" => Some(Self::File(n.parse().ok()?)),
            _ => None,
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Status {
    Idle,
    Pending,
    Slow,
    Ready,
    Unavailable,
    Long,
}
struct State {
    scrollbar: ui::scrollbar::Overlay,
    shell: taskbar::Shell,
    phone: phone_card::Companion,
    fold: fold::Feed,
    probe_phone: bool,
    interactive: bool,
    resize: windows::Resize,
    profile: (String, Option<Pixels>),
    system_log: Vec<SystemAction>,
    fly: editor::Flyout,
    fly_hit: rune::Live<[f32; 4]>,
    focus_bounds: rune::Live<[f32; 4]>,
    collapsed: bool,
    recent_all: bool,
    pending_apps: Option<Vec<App>>,
    notice_timer: Option<(String, Instant)>,
    apps: Vec<App>,
    art_revision: u64,
    prefs: Prefs,
    field: TextEdit,
    search_extras: bool,
    commands_index: Vec<search::CommandEntry>,
    matches: Vec<usize>,
    settings_hits: Vec<search::SettingHit>,
    command_hits: Vec<search::CommandHit>,
    quick_hits: Vec<search::QuickHit>,
    quick_promoted: usize,
    search_sections: Vec<search::SearchSection>,
    files: Vec<FileHit>,
    status: Status,
    generation: u64,
    selected: Option<Hit>,
    panel: Option<Panel>,
    editor: Editor,
    attention: attention::Attention,
    live: adapters::Live,
    action: usize,

    sources: [usize; 3],
    cached: bool,
    focus_initial: bool,
    loading: bool,
    partial: bool,
    launching: bool,
    importing: bool,
    test_layout: Option<String>,
    notice: Option<String>,
    save_failed: bool,
    changed: Instant,
    minute: u64,
    workers: Option<Workers>,
    background: background::Background,
    system_accent: u32,
    /// Accent fills for light and dark mode.
    accents: [u32; 2],
    silk: Pixels,
    private_test: bool,
    // Only the isolated input harness records an action instead of dispatching it.
    test_actions: Vec<(Hit, bool)>,
    #[cfg(test)]
    last_launch_mode: Option<u8>,
}
fn migrate_legacy_dir(old: &std::path::Path, new: &std::path::Path) {
    if new.join("state.json").exists() || !old.join("state.json").exists() {
        return;
    }
    let _ = std::fs::create_dir_all(new);
    for name in ["state.json", "grants.bin", "grants.lock", "oauth.json"] {
        let src = old.join(name);
        let dst = new.join(name);
        if src.is_file() && !dst.exists() {
            let _ = std::fs::copy(&src, &dst);
        }
    }
    let old_cache = old.join("cache");
    let new_cache = new.join("cache");
    if old_cache.is_dir() && std::fs::create_dir_all(&new_cache).is_ok() {
        for name in ["catalog-v2.bin", "icons-v2.bin"] {
            let src = old_cache.join(name);
            let dst = new_cache.join(name);
            if src.is_file() && !dst.exists() {
                let _ = std::fs::copy(&src, &dst);
            }
        }
    }
}
fn state_path() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from)?;
    let dir = base.join("WindowSill");
    migrate_legacy_dir(&base.join("FluentMetro"), &dir);
    Some(dir.join("state.json"))
}
#[derive(PartialEq, Debug, Clone, Copy)]
enum DesktopMode {
    ReplaceAllowed,
    SideBySide,
    StartOnly,
    RestoreTaskbar,
    Guard(u32),
}

fn desktop_mode(args: &[std::ffi::OsString]) -> Option<DesktopMode> {
    use DesktopMode::*;
    match args {
        [] => Some(ReplaceAllowed),
        [flag] if flag == "--no-replace" => Some(SideBySide),
        [flag] if flag == "--start-only" => Some(StartOnly),
        [flag] if flag == "--restore-taskbar" => Some(RestoreTaskbar),
        [flag, pid] if flag == "--restore-guard" => {
            let text = pid.to_str()?;
            if !text.bytes().all(|c| c.is_ascii_digit()) {
                return None;
            }
            text.parse::<u32>()
                .ok()
                .filter(|n| *n != 0 && *n != std::process::id())
                .map(Guard)
        }
        _ => None,
    }
}

fn initial() -> State {
    let mode = desktop_mode(&std::env::args_os().skip(1).collect::<Vec<_>>());
    if cfg!(test)
        || matches!(
            mode,
            None | Some(DesktopMode::Guard(_) | DesktopMode::RestoreTaskbar)
        )
    {
        return State::new(Prefs::default(), true);
    }
    let mut state = State::new(Prefs::load(state_path()), false);
    state.interactive = true;
    state.shell.no_replace = mode != Some(DesktopMode::ReplaceAllowed);
    state.system_accent = background::accent();
    state.accents = background::accents();
    state.load_cache();
    state.load_background(false);
    state
}
impl State {
    fn new(prefs: Prefs, private_test: bool) -> Self {
        let im = image::load_from_memory(include_bytes!("../assets/silk.png"))
            .expect("wallpaper")
            .to_rgba8();
        let silk = Pixels::from_rgba(im.width(), im.height(), im.into_raw());
        Self {
            scrollbar: Default::default(),
            shell: {
                let mut shell = taskbar::Shell::default();
                if private_test || cfg!(test) {
                    shell.usage = taskbar::ai_usage::Usage::fixture();
                }
                shell
            },
            phone: Default::default(),
            fold: if private_test {
                fold::Feed::mock()
            } else {
                fold::Feed::default()
            },
            probe_phone: false,
            interactive: false,
            resize: Default::default(),
            system_log: vec![],
            profile: (
                if private_test {
                    "Sample User"
                } else {
                    "Account"
                }
                .into(),
                None,
            ),
            collapsed: false,
            recent_all: false,
            fly: editor::Flyout::default(),
            fly_hit: rune::Live::new([0.; 4]),
            focus_bounds: rune::Live::new([0.; 4]),
            pending_apps: None,
            notice_timer: None,
            apps: Vec::new(),
            art_revision: 0,
            live: {
                let mut data = adapters::Live::new(prefs.path.clone());
                data.simulated = private_test;
                if private_test || cfg!(test) {
                    data.http = std::sync::Arc::new(adapters::http::Offline);
                }
                data
            },
            prefs,
            field: TextEdit::new(""),
            search_extras: !private_test,
            commands_index: vec![],
            matches: vec![],
            settings_hits: vec![],
            command_hits: vec![],
            quick_hits: vec![],
            quick_promoted: 0,
            search_sections: vec![],
            files: vec![],
            status: Status::Idle,
            generation: 0,
            selected: None,
            panel: None,
            editor: Editor::default(),
            attention: attention::Attention::default(),
            action: 0,

            sources: [0; 3],
            cached: false,
            focus_initial: true,
            loading: true,
            partial: false,
            launching: false,
            importing: false,
            test_layout: None,
            notice: None,
            save_failed: false,
            changed: Instant::now(),
            minute: catalog::now() / 60,
            workers: None,
            background: Default::default(),
            system_accent: 0x0078d4,
            accents: ui::ACCENTS,
            silk,
            private_test,
            test_actions: vec![],
            #[cfg(test)]
            last_launch_mode: None,
        }
    }
    fn load_cache(&mut self) {
        if let Some(dir) = cache::dir(&self.prefs)
            && let Some(apps) = cache::load(&dir, &self.prefs)
            && self.prefs.prepare_catalog(&apps, false)
        {
            self.apps = apps;
            self.loading = false;
        }
    }
    fn hide_after_launch(&mut self) {
        if self.shell.enabled {
            self.shell.hide_start();
        }
    }
    fn system(&mut self, action: SystemAction) {
        // Isolated local verification exercises the catalog worker with private_test=false.
        // Only initial() in the interactive desktop process authorizes dispatch.
        if self.private_test || cfg!(test) || !self.interactive {
            self.system_log.push(action);
        } else if !self
            .workers
            .as_ref()
            .is_some_and(|w| w.launch.send(Target::System(action)).is_ok())
        {
            self.notice = Some("Action unavailable".into());
            return;
        }
        self.hide_after_launch();
    }
    fn query(&self) -> &str {
        self.field.text.trim()
    }
    fn searching(&self) -> bool {
        !self.query().is_empty()
    }
    pub(crate) fn reset_search(&mut self, tx: &mut Tx) {
        self.shell.reset_search_pending = false;
        if self.field.text.is_empty() {
            return;
        }
        self.field.clear();
        self.refresh(tx);
        self.restore(tx);
    }
    fn can_pin(&self, i: usize) -> bool {
        !self.loading && !self.prefs.damaged && self.apps[i].icon.is_some()
    }
    fn resize_phone(&mut self) {
        if self.interactive && !self.private_test && !cfg!(test) {
            if let Some(id) = self.shell.open {
                self.shell
                    .position_start(id, self.prefs.window_size(), self.prefs.show_phone);
            } else {
                self.resize.phone(self.prefs.show_phone);
            }
        }
    }
    fn save(&mut self) {
        self.save_failed = self.loading || !self.prefs.save();
        if !self.save_failed {
            self.editor.focus_dirty = false;
        }
    }
    fn order(&self) -> Vec<Hit> {
        if self.searching() {
            let mut hits = Vec::new();
            for &sec in &self.search_sections {
                match sec {
                    search::SearchSection::Promoted => {
                        hits.extend((0..self.quick_promoted).map(Hit::Quick));
                    }
                    search::SearchSection::Apps => {
                        hits.extend(self.matches.iter().copied().map(Hit::App));
                    }
                    search::SearchSection::Settings => {
                        hits.extend((0..self.settings_hits.len()).map(Hit::Setting));
                    }
                    search::SearchSection::Commands => {
                        hits.extend((0..self.command_hits.len()).map(Hit::Command));
                    }
                    search::SearchSection::FallbackRun => {
                        hits.extend((self.quick_promoted..self.quick_hits.len()).map(Hit::Quick));
                    }
                }
            }
            hits.extend((0..self.files.len()).map(Hit::File));
            return hits;
        }
        if self.prefs.app_view == board::AppView::Category {
            return catalog::category_groups(&self.apps)
                .into_iter()
                .filter(|(name, _)| {
                    self.editor
                        .category
                        .as_ref()
                        .is_none_or(|cat| cat.name == *name)
                })
                .flat_map(|(_, mut ids)| {
                    if self.editor.category.is_none() {
                        ids.truncate(catalog::category_slots(&ids).0.len());
                    }
                    ids.into_iter().map(Hit::App)
                })
                .collect();
        }
        catalog::sections(&self.apps)
            .into_values()
            .flatten()
            .map(Hit::App)
            .collect()
    }
    fn home(&self) -> bool {
        !self.searching()
    }
    fn visible_key(&self, hit: Hit) -> String {
        if let Hit::App(i) = hit
            && self.editor.category.is_some()
        {
            return format!("detail-{i}");
        }
        hit.key()
    }
    fn rank(&mut self) {
        let outcome = search::evaluate(
            &self.apps,
            &self.commands_index,
            self.query(),
            self.search_extras,
        );
        self.matches = outcome.matches;
        self.settings_hits = outcome.settings;
        self.command_hits = outcome.commands;
        self.quick_hits = outcome.quick;
        self.quick_promoted = outcome.promoted_len;
        self.search_sections = outcome.sections;
    }
    fn refresh(&mut self, tx: &mut Tx) {
        if !self.home() {
            self.editor
                .search_scroll
                .get_or_insert(self.editor.scroll.get());
            self.editor.renaming = false;
            self.editor.editing_group = None;
            self.set_editing(false);
        }
        self.generation = self.generation.wrapping_add(1);
        self.changed = Instant::now();
        self.files.clear();
        self.notice = None;
        self.panel = None;

        self.rank();
        self.selected = self.order().first().copied();
        let q = self.query().to_owned();
        self.status = if q.is_empty() {
            Status::Idle
        } else if q.encode_utf16().count() > 256 {
            Status::Long
        } else {
            Status::Pending
        };
        if let Some(w) = &self.workers {
            let request = if self.status == Status::Pending {
                q
            } else {
                String::new()
            };
            if w.queries.send((self.generation, request)).is_err() {
                self.status = Status::Unavailable;
            }
        }
        tx.scroll_to_instant("results", 0., 0.);
        if self.home()
            && let Some([x, y]) = self.editor.search_scroll.take()
        {
            self.restore(tx);
            tx.scroll_to_instant("home", x, y);
        }
        tx.instant();
    }
    fn receive(&mut self, event: Event) -> bool {
        match event {
            Event::Profile(name, picture) => self.profile = (name, picture),
            Event::Refreshed(apps, counts, status) => {
                self.sources = counts;
                self.partial = status != 0;
                if !self.partial && !apps.is_empty() {
                    self.pending_apps = Some(apps);
                }
            }
            Event::Complete => self.cached = true,
            Event::Catalog(rows, aumids, counts, status) => {
                self.sources = counts;
                self.partial = status != 0;
                self.apps = rows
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

                self.rank();
                if self.selected.is_none() && self.panel.is_none() && self.searching() {
                    self.selected = self.order().first().copied();
                }
            }
            Event::BoardReady => {
                self.loading = false;
                let pending = self.save_failed;
                self.save_failed = !self.prefs.prepare(&self.apps);
                if pending && !self.save_failed {
                    self.save()
                }
            }
            Event::Commands(cmds) => {
                self.commands_index = cmds;
                if self.searching() {
                    self.rank();
                    if self.panel.is_none() {
                        self.selected = self.order().first().copied();
                    }
                }
            }
            Event::Icons(icons) => {
                self.art_revision += 1;
                for (id, icon, color) in icons {
                    let app = &mut self.apps[id];
                    app.art_missing = icon.is_none();
                    app.icon = icon;
                    app.color = color;
                }
            }
            Event::Files(rev, result) => {
                if rev != self.generation
                    || !self.searching()
                    || !matches!(self.status, Status::Pending | Status::Slow)
                {
                    return false;
                }
                match result {
                    Ok(hits) => {
                        let mut seen = std::collections::HashSet::new();
                        self.files = hits
                            .into_iter()
                            .filter(|h| seen.insert(h.path.to_lowercase()))
                            .take(8)
                            .collect();
                        self.status = Status::Ready;
                    }
                    Err(_) => self.status = Status::Unavailable,
                }
                if self.selected.is_none() {
                    self.selected = self.order().first().copied();
                }
            }
            Event::Activated(key, ok) => {
                self.launching = false;
                if ok {
                    if let Some(k) = key {
                        self.prefs.opened(&k);
                        self.save();
                    }
                    if !self
                        .notice
                        .as_deref()
                        .is_some_and(|n| n.starts_with("Copied "))
                    {
                        self.notice = Some("Opened".into());
                    }
                } else {
                    self.notice =
                        Some("Couldn’t open this item. It may have moved or been removed.".into());
                }
            }
        }
        true
    }
    fn activate(&mut self, hit: Hit, location: bool, tx: &mut Tx) {
        let mode = if location { 1 } else { launch_mode(tx.mods()) };
        self.activate_mode(hit, mode, tx);
    }
    fn activate_mode(&mut self, hit: Hit, mode: u8, tx: &mut Tx) {
        if self.launching {
            return;
        }
        self.editor.category = None;
        self.dismiss(tx);
        self.notice = None;
        let location = mode == 1;
        let mut hide_after = true;
        let mut copied_notice: Option<String> = None;
        let target = match hit {
            Hit::App(i) if location => Target::Reveal(self.apps[i].source.clone()),
            Hit::App(i) if mode == 2 => Target::AdminApp(self.apps[i].source.clone()),
            Hit::App(i) => Target::App(self.apps[i].source.clone()),
            Hit::File(i) if mode == 2 && runnable_path(&self.files[i].path) => Target::Command {
                path: self.files[i].path.clone(),
                args: None,
                mode,
            },
            Hit::File(i) => Target::File(self.files[i].clone(), location),
            Hit::Setting(i) => match search::SETTINGS[self.settings_hits[i].index].action {
                search::SettingAction::SystemTool(exe, args) if mode == 2 => Target::Command {
                    path: exe.into(),
                    args: Some(args.into()),
                    mode,
                },
                action => Target::Setting(action),
            },
            Hit::Command(i) => {
                let c = &self.command_hits[i];
                Target::Command {
                    path: c.path.clone(),
                    args: c.args.clone(),
                    mode,
                }
            }
            Hit::Quick(i) => match &self.quick_hits[i] {
                search::QuickHit::Calc { value, .. } => {
                    hide_after = false;
                    copied_notice = Some(format!("Copied {value}"));
                    Target::Copy(value.clone())
                }
                search::QuickHit::Path {
                    path,
                    folder: false,
                    ..
                } if mode == 2 && runnable_path(path) => Target::Command {
                    path: path.clone(),
                    args: None,
                    mode,
                },
                search::QuickHit::Path { path, .. } => Target::LocalPath(path.clone(), location),
                search::QuickHit::Run {
                    command,
                    resolved_path,
                    resolved_args,
                    ..
                } => {
                    if let Some(path) = resolved_path {
                        Target::Command {
                            path: path.clone(),
                            args: resolved_args.clone(),
                            mode,
                        }
                    } else {
                        Target::Run {
                            command: command.clone(),
                            mode,
                        }
                    }
                }
            },
        };
        if self.private_test || !self.interactive || cfg!(test) {
            self.test_actions.push((hit, location));
            #[cfg(test)]
            {
                self.last_launch_mode = Some(match target {
                    Target::AdminApp(_) => 2,
                    Target::Command { mode, .. } | Target::Run { mode, .. } => mode,
                    _ => 0,
                });
            }
            let key = if let Hit::App(i) = hit
                && !location
            {
                Some(self.apps[i].key.clone())
            } else {
                None
            };
            self.receive(Event::Activated(key, true));
            if let Some(msg) = copied_notice {
                self.notice = Some(msg);
            }
        } else if self
            .workers
            .as_ref()
            .is_some_and(|w| w.launch.send(target).is_ok())
        {
            self.launching = true;
            if let Some(msg) = copied_notice {
                self.notice = Some(msg);
            }
        } else {
            self.notice = Some("Couldn’t start the selected item.".into());
            return;
        }
        if hide_after {
            self.hide_after_launch();
        }
    }
    fn selected_action(&self, tx: &Tx) -> Option<Hit> {
        tx.focused().and_then(Hit::from_focus).or(self.selected)
    }
    fn recent_columns(width: f32) -> usize {
        ((width / 200.).floor() as usize).max(1)
    }
    fn navigate_home(&mut self, down: bool, tx: &mut Tx) {
        if down && matches!(tx.focused(), None | Some("search")) && self.enter_pins(true, tx) {
            return;
        }
        let limit = if self.recent_all {
            usize::MAX
        } else {
            Self::recent_columns(self.editor.viewport.get()[2])
        };
        let keys: Vec<_> = self
            .prefs
            .recent_ids(&self.apps)
            .into_iter()
            .take(limit)
            .map(|i| format!("recent-{i}"))
            .chain(self.order().into_iter().map(Hit::key))
            .collect();
        let current = keys.iter().position(|k| Some(k.as_str()) == tx.focused());
        if !down && current == Some(0) {
            if !self.enter_pins(false, tx) {
                tx.focus("search", true);
            }
            return;
        }
        if keys.is_empty() {
            return;
        }
        let index = match current {
            Some(i) if down => (i + 1) % keys.len(),
            Some(i) => i - 1,
            None if down => 0,
            None => keys.len() - 1,
        };
        self.editor.active = None;
        self.selected = None;
        self.notice = None;
        tx.focus(&keys[index], true);
        tx.scroll_into_view(&keys[index]);
    }
    fn navigate(&mut self, down: bool, tx: &mut Tx) {
        let items = self.order();
        if items.is_empty() {
            return;
        }
        let current = self.selected_action(tx);
        let n = items.len();
        let index = match current.and_then(|hit| items.iter().position(|v| *v == hit)) {
            Some(i) if down => (i + 1) % n,
            Some(i) => (i + n - 1) % n,
            None if down => 0,
            None => n - 1,
        };
        let hit = items[index];
        self.notice = None;
        self.selected = Some(hit);
        let key = self.visible_key(hit);
        if self.editor.category.is_some() {
            tx.focus(&key, true);
        } else {
            tx.focus("search", false);
        }
        tx.scroll_into_view(key);
    }
}
fn launch_mode(mods: rune::Mods) -> u8 {
    if mods.ctrl && mods.shift && !mods.alt && !mods.logo {
        2
    } else {
        0
    }
}

fn runnable_path(path: &str) -> bool {
    std::path::Path::new(path)
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "exe" | "cmd" | "bat" | "com" | "msc" | "lnk"
            )
        })
}

fn keys(s: &mut State, e: &KeyEvent, tx: &mut Tx) -> bool {
    if e.key == Key::Escape && s.shell.edit_mode {
        s.shell.editing(false);
        return true;
    }
    s.editor.keyboard_focus = true;
    if s.panel.is_none()
        && matches!(e.key, Key::Up | Key::Down)
        && s.navigate_phone(e.key == Key::Down, tx)
    {
        return true;
    }
    if s.editor.jump.is_some() {
        return s.jump_key(e, tx);
    }
    if let Some(handled) = s.edit_key(e, tx) {
        return handled;
    }
    if e.key == Key::Enter && launch_mode(e.mods) == 2 && s.panel.is_none() {
        let hit = match tx.focused() {
            None | Some("search") => s.selected,
            Some(key) => Hit::from_focus(key),
        };
        if let Some(hit) = hit {
            s.activate_mode(hit, 2, tx);
            return true;
        }
    }
    if e.is_command('k') || e.key == Key::ContextMenu || e.key == Key::Function(10) && e.mods.shift
    {
        if let Some(hit) = s.selected_action(tx) {
            s.actions(hit, tx);
        }
        return true;
    }
    if e.is_command('p') {
        if let Some(Hit::App(i)) = s.selected_action(tx) {
            s.pin(i, tx);
        }
        return true;
    }
    if e.is_command('f') {
        tx.focus("search", true);
        return true;
    }
    match &e.key {
        Key::Escape => {
            if !s.field.text.is_empty() {
                s.field.clear();
            } else if s.editor.active.take().is_some() {
                tx.focus("search", false);
                return true;
            } else if s.selected.is_none() && !s.private_test {
                tx.minimize();
                return true;
            }
            s.refresh(tx);
            s.restore(tx);
        }
        Key::Down | Key::Up if s.home() => s.navigate_home(e.key == Key::Down, tx),
        Key::Down | Key::Up => s.navigate(e.key == Key::Down, tx),
        Key::Enter if tx.focused().is_none() || tx.focused() == Some("search") => {
            if let Some(hit) = s.selected {
                s.activate(hit, false, tx);
            }
        }
        Key::Text(t)
            if tx.focused() != Some("search") && !e.is_command_chord() && !t.trim().is_empty() =>
        {
            s.field.insert(t);
            s.refresh(tx);
            tx.focus("search", false);
        }
        _ => return false,
    }
    true
}
fn spec() -> AppSpec<State> {
    AppSpec {
        min_size: Some((
            board::launcher_client_width(board::MIN_MEDIUM),
            board::MIN_HEIGHT,
        )),
        on_key: Some(keys),
        poll: Some(workers::poll),
        setup: Some(workers::start),
        ..AppSpec::new(
            "WindowSill",
            (
                board::window_client_width(board::DEFAULT_MEDIUM, true),
                board::DEFAULT_HEIGHT,
            ),
            initial,
            ui::view,
        )
    }
}
fn main() {
    // SAFETY: Windows process only, before Rune or any worker has been initialized.
    unsafe {
        std::env::set_var("RUNE_PERF", "0");
    }
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    if let Some(mode) = desktop_mode(&args) {
        if mode == DesktopMode::RestoreTaskbar {
            #[cfg(not(test))]
            unsafe {
                unsafe extern "C" {
                    fn tb_restore_taskbar();
                }
                tb_restore_taskbar();
            }
            return;
        }
        if let DesktopMode::Guard(pid) = mode {
            unsafe extern "C" {
                fn tb_restore_guard(pid: u32) -> bool;
            }
            if cfg!(test) || !unsafe { tb_restore_guard(pid) } {
                std::process::exit(2);
            }
            return;
        }
        let unified = mode != DesktopMode::StartOnly;
        // Production diagnostics must never include panic payloads from live providers.
        std::panic::set_hook(Box::new(|_| taskbar::cleanup()));
        #[cfg(not(test))]
        windows::desktop_session();
        let mut state = initial();
        state.shell.enabled = unified && state.interactive;
        let mut launcher = spec();
        launcher.size = state.prefs.window_size();
        if state.shell.enabled {
            launcher.min_size = Some((1., 1.));
        }
        let strip_h = state.prefs.taskbar.size.metrics().strip_h;
        let app = launcher
            .with_state(state)
            .font_smoothing(rune::FontSmoothing::ClearType)
            .on_power(|s, event, tx| {
                use rune::PowerEvent::*;
                match event {
                    ScreenLocked | SessionInactive => s.on_session_lock(),
                    DidWake { .. } => {
                        for t in s
                            .prefs
                            .apps()
                            .filter(|t| matches!(t.adapter, board::AdapterBinding::ToDo(_)))
                        {
                            s.live.invalidate(&t.adapter);
                        }
                    }
                    ScreenUnlocked | SessionActive => s.on_session_unlock(),
                    _ => return,
                }
                tx.instant();
            });
        if unified && !cfg!(test) {
            taskbar::run(app, strip_h)
        } else {
            app.run()
        }
        return;
    }
    let mut args = args.into_iter();
    let mode = args.next().unwrap();
    if mode == "--activation-check" {
        std::process::exit(43);
    }
    if mode == "--import-start" {
        std::panic::set_hook(Box::new(|_| {}));
        let Some(path) = args.next().map(PathBuf::from).or_else(state_path) else {
            std::process::exit(2)
        };
        if args.next().is_some() {
            std::process::exit(2)
        }
        std::process::exit(import_start::cli(path));
    }
    if mode != "--smoke"
        && mode != "--verify-local"
        && !(cfg!(feature = "fold-status") && mode == "--verify-fold")
    {
        std::process::exit(2);
    }
    let Some(dir) = args.next().map(PathBuf::from).or_else(|| {
        (mode == "--verify-local")
            .then(|| std::env::temp_dir().join(format!("WindowSill-verify-{}", std::process::id())))
    }) else {
        std::process::exit(2)
    };
    if args.next().is_some() || std::fs::create_dir(&dir).is_err() {
        std::process::exit(2);
    }
    let Ok(out) = std::path::absolute(dir) else {
        std::process::exit(2);
    };
    // Never inherit a real To-do profile in either verification mode.
    let fixture = out.join("synthetic-profile");
    smoke::install_profile(&fixture);
    // SAFETY: single-threaded Windows startup, before any workers.
    unsafe {
        std::env::set_var("TODO_DESKTOP_HOME", &fixture);
    }
    let error = out.join("failure.txt");
    std::panic::set_hook(Box::new(move |p| {
        // Keep local names, queries and file paths out of test output.
        let line = p.location().map_or(0, |l| l.line());
        let _ = std::fs::write(&error, format!("Verification failed on line {line}"));
    }));
    #[cfg(feature = "fold-status")]
    if mode == "--verify-fold" {
        fold::verify(&out);
        return;
    }
    if mode == "--verify-local" {
        if !windows::verify(&out) {
            std::process::exit(1);
        }
    } else {
        smoke::run(&out);
    }
}

#[test]
fn restore_taskbar_is_a_standalone_command() {
    let flag = std::ffi::OsString::from("--restore-taskbar");
    assert_eq!(
        desktop_mode(std::slice::from_ref(&flag)),
        Some(DesktopMode::RestoreTaskbar)
    );
    for other in [
        "extra",
        "123",
        "--smoke",
        "--verify-local",
        "--no-replace",
        "--restore-guard",
    ] {
        assert_eq!(desktop_mode(&[flag.clone(), other.into()]), None);
        assert_eq!(desktop_mode(&[other.into(), flag.clone()]), None);
    }
}

#[test]
fn desktop_flags_are_exclusive_and_validate_pid() {
    use DesktopMode::*;
    let parse =
        |a: &[&str]| desktop_mode(&a.iter().map(std::ffi::OsString::from).collect::<Vec<_>>());
    assert_eq!(parse(&[]), Some(ReplaceAllowed));
    assert_eq!(parse(&["--no-replace"]), Some(SideBySide));
    assert_eq!(parse(&["--start-only"]), Some(StartOnly));
    assert_eq!(parse(&["--restore-guard", "123"]), Some(Guard(123)));
    for pid in ["0", "-1", "+2", "4294967296", "abc", ""] {
        assert_eq!(parse(&["--restore-guard", pid]), None);
    }
    for flag in [
        "--smoke",
        "--verify-local",
        "--activation-check",
        "--verify-fold",
        "--import-start",
        "--restore-guard",
    ] {
        assert_eq!(parse(&[flag]), None);
    }
    assert_eq!(parse(&["--no-replace", "--start-only"]), None);
    assert_eq!(parse(&["--restore-guard", "123", "extra"]), None);
}
