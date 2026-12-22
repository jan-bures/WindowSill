use super::*;
use serde_json::{Map, Value, json};

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskbarMonitorMode {
    #[default]
    AllMonitors,
    ActiveMonitorOnly,
}
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotificationBadgeColor {
    #[default]
    Red,
    SystemAccent,
    Blue,
    Orange,
    Green,
    Purple,
    Neutral,
}
impl NotificationBadgeColor {
    pub const ALL: [Self; 7] = [
        Self::Red,
        Self::SystemAccent,
        Self::Blue,
        Self::Orange,
        Self::Green,
        Self::Purple,
        Self::Neutral,
    ];
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| format!("{c:?}") == name)
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Red => "Red (default)",
            Self::SystemAccent => "System accent",
            Self::Blue => "Blue",
            Self::Orange => "Orange",
            Self::Green => "Green",
            Self::Purple => "Purple",
            Self::Neutral => "Neutral",
        }
    }
    pub fn rgb_hex(self, dark: bool, system_accent: u32) -> u32 {
        match self {
            Self::Red => {
                if dark {
                    0xd13438
                } else {
                    0xc42b1c
                }
            }
            Self::SystemAccent => system_accent & 0xffffff,
            Self::Blue => {
                if dark {
                    0x2563eb
                } else {
                    0x0067c0
                }
            }
            Self::Orange => {
                if dark {
                    0xc2410c
                } else {
                    0xb45309
                }
            }
            Self::Green => {
                if dark {
                    0x15803d
                } else {
                    0x0f7b0f
                }
            }
            Self::Purple => {
                if dark {
                    0x7e22ce
                } else {
                    0x6d28d9
                }
            }
            Self::Neutral => {
                if dark {
                    0x5c5c5c
                } else {
                    0x4a4a4a
                }
            }
        }
    }
    pub fn use_dark_text(self, dark: bool, system_accent: u32) -> bool {
        let hex = self.rgb_hex(dark, system_accent);
        let chan = |shift: u32| {
            let v = ((hex >> shift) & 0xff) as f32 / 255.;
            if v <= 0.03928 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        let lum = 0.2126 * chan(16) + 0.7152 * chan(8) + 0.0722 * chan(0);
        // Compare exact WCAG 2.1 contrast against WHITE (L=1.0) vs #111111 (L≈0.005605).
        let dark_ink_lum = 0.0056053917;
        let contrast_white = 1.05 / (lum + 0.05);
        let contrast_dark = (lum + 0.05) / (dark_ink_lum + 0.05);
        contrast_dark > contrast_white
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TaskbarModule {
    Weather,
    Phone,
    AiUsage,
    NowPlaying,
    Apps,
    Overflow,
    Input,
    QuickStatus,
    Clock,
    Notifications,
}
impl TaskbarModule {
    pub const ALL: [Self; 10] = {
        use TaskbarModule::*;
        [
            Weather,
            AiUsage,
            NowPlaying,
            Apps,
            Overflow,
            Input,
            QuickStatus,
            Clock,
            Phone,
            Notifications,
        ]
    };
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| format!("{m:?}") == name)
    }
    pub fn home(self) -> Section {
        use TaskbarModule::*;
        match self {
            Weather | AiUsage | NowPlaying => Section::Left,
            Apps => Section::Center,
            _ => Section::Right,
        }
    }
    pub fn is_widget(self) -> bool {
        use TaskbarModule::*;
        matches!(self, Weather | Phone | AiUsage | NowPlaying)
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Left,
    Center,
    Right,
}
impl Section {
    pub const ALL: [Self; 3] = [Self::Left, Self::Center, Self::Right];
    fn key(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Center => "center",
            Self::Right => "right",
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskbarLayout {
    pub left: Vec<Vec<TaskbarModule>>,
    pub center: Vec<Vec<TaskbarModule>>,
    pub right: Vec<Vec<TaskbarModule>>,
}
impl Default for TaskbarLayout {
    fn default() -> Self {
        let mut layout = Self {
            left: vec![],
            center: vec![],
            right: vec![],
        };
        for m in TaskbarModule::ALL {
            layout.insert(m, m.home(), usize::MAX);
        }
        layout
    }
}
impl TaskbarLayout {
    pub fn zone(&self, z: Section) -> &[Vec<TaskbarModule>] {
        match z {
            Section::Left => &self.left,
            Section::Center => &self.center,
            Section::Right => &self.right,
        }
    }
    fn zone_mut(&mut self, z: Section) -> &mut Vec<Vec<TaskbarModule>> {
        match z {
            Section::Left => &mut self.left,
            Section::Center => &mut self.center,
            Section::Right => &mut self.right,
        }
    }

    pub fn locate(&self, m: TaskbarModule) -> Option<(Section, usize, usize)> {
        Section::ALL.into_iter().find_map(|z| {
            self.zone(z)
                .iter()
                .enumerate()
                .find_map(|(p, a)| a.iter().position(|&x| x == m).map(|i| (z, p, i)))
        })
    }
    pub fn contains(&self, m: TaskbarModule) -> bool {
        self.locate(m).is_some()
    }
    pub fn hide(&mut self, m: TaskbarModule) {
        if let Some((z, p, i)) = self.locate(m) {
            let pills = self.zone_mut(z);
            pills[p].remove(i);
            if pills[p].is_empty() {
                pills.remove(p);
            }
        }
    }
    // Drag targets refer to gaps before removal, including monitor-filtered slots.
    pub fn insert_into_pill(&mut self, m: TaskbarModule, z: Section, mut p: usize, mut i: usize) {
        if let Some((old, q, j)) = self.locate(m)
            && old == z
        {
            if p == q {
                let pill = &mut self.zone_mut(z)[p];
                pill.remove(j);
                i -= usize::from(j < i);
                pill.insert(i.min(pill.len()), m);
                return;
            }
            if q < p && self.zone(z)[q].len() == 1 {
                p -= 1
            }
        }
        self.hide(m);
        let pills = self.zone_mut(z);
        if let Some(a) = pills.get_mut(p) {
            a.insert(i.min(a.len()), m)
        } else {
            pills.push(vec![m])
        }
    }
    pub fn insert_new_pill(&mut self, m: TaskbarModule, z: Section, mut p: usize) {
        if let Some((old, q, _)) = self.locate(m)
            && old == z
            && q < p
            && self.zone(z)[q].len() == 1
        {
            p -= 1
        }
        self.hide(m);
        let a = self.zone_mut(z);
        a.insert(p.min(a.len()), vec![m]);
    }
    pub fn insert(&mut self, m: TaskbarModule, z: Section, i: usize) {
        let p = if i == usize::MAX {
            self.zone(z).len().saturating_sub(1)
        } else {
            0
        };
        self.insert_into_pill(m, z, p, i)
    }
    pub fn split_pill(&mut self, m: TaskbarModule) {
        if let Some((z, p, _)) = self.locate(m)
            && self.zone(z)[p].len() > 1
        {
            self.insert_new_pill(m, z, p + 1)
        }
    }
    fn join(&mut self, z: Section, p: usize) {
        let a = self.zone_mut(z);
        if p + 1 < a.len() {
            let next = a.remove(p + 1);
            a[p].extend(next)
        }
    }
    pub fn merge_with_prev(&mut self, m: TaskbarModule) {
        if let Some((z, p, _)) = self.locate(m)
            && p > 0
        {
            self.join(z, p - 1)
        }
    }
    pub fn merge_with_next(&mut self, m: TaskbarModule) {
        if let Some((z, p, _)) = self.locate(m) {
            self.join(z, p)
        }
    }
    pub fn set_grouped_preset(&mut self) {
        for z in Section::ALL {
            let a = self.zone_mut(z);
            let all: Vec<_> = a.drain(..).flatten().collect();
            if !all.is_empty() {
                a.push(all)
            }
        }
    }
    pub fn set_separate_preset(&mut self) {
        for z in Section::ALL {
            let a = self.zone_mut(z);
            *a = a.iter().flatten().map(|&m| vec![m]).collect()
        }
    }
    pub fn grouping_mode(&self) -> PillGrouping {
        if Section::ALL.iter().all(|&z| self.zone(z).len() <= 1) {
            PillGrouping::Grouped
        } else if Section::ALL
            .iter()
            .all(|&z| self.zone(z).iter().all(|a| a.len() == 1))
        {
            PillGrouping::Separate
        } else {
            PillGrouping::Custom
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PillGrouping {
    Grouped,
    Separate,
    Custom,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ModuleVisibility {
    #[default]
    AllMonitors,
    PrimaryOnly,
    Monitors(Vec<u64>),
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InputAccessoryMode {
    #[default]
    Auto,
    Always,
    Never,
}
impl InputAccessoryMode {
    pub fn visible(self, signal: bool) -> bool {
        self == Self::Always || self == Self::Auto && signal
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClockPrefs {
    pub show_seconds: bool,
    pub show_year: bool,
    pub show_date: bool,
    pub use_24h: bool,
}
impl Default for ClockPrefs {
    fn default() -> Self {
        Self {
            show_seconds: false,
            show_year: true,
            show_date: true,
            use_24h: true,
        }
    }
}
impl ClockPrefs {
    pub fn interval(self, calendar: bool) -> u64 {
        if calendar || self.show_seconds { 1 } else { 60 }
    }
    pub fn lines(self, [h, m, d, mo, y]: [u16; 5], sec: u16) -> (String, Option<String>) {
        let mut time = if self.use_24h {
            format!("{h:02}:{m:02}")
        } else {
            format!("{}:{m:02}", (h + 11) % 12 + 1)
        };
        if self.show_seconds {
            time.push_str(&format!(":{sec:02}"))
        }
        if !self.use_24h {
            time.push_str(if h < 12 { " AM" } else { " PM" })
        }
        let date = self.show_date.then(|| {
            if self.show_year {
                format!("{d:02}.{mo:02}.{y}")
            } else {
                format!("{d:02}.{mo:02}.")
            }
        });
        (time, date)
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TaskbarSize {
    #[default]
    Normal,
    Compact,
}

#[derive(Clone, Copy, Debug)]
pub struct TaskbarMetrics {
    pub strip_h: f32,
    pub pill_h: f32,
    pub pill_y: f32,
    pub pill_radius: f32,
    pub slot: f32,
    pub pitch: f32,
    pub slot_radius: f32,
    pub icon: f32,
    pub start_icon: f32,
    pub ind_active_w: f32,
    pub ind_idle_w: f32,
    pub ind_h: f32,
    pub stack_edge: f32,
}

impl TaskbarMetrics {
    pub fn at(t: f32) -> Self {
        let blend = |a: f32, b: f32| a + (b - a) * t;
        Self {
            strip_h: blend(54., 44.),
            pill_h: blend(44., 36.),
            pill_y: 4.,
            pill_radius: 8.,
            slot: blend(40., 32.),
            pitch: blend(44., 35.),
            slot_radius: blend(5., 4.),
            icon: blend(24., 18.),
            start_icon: blend(22., 18.),
            ind_active_w: blend(16., 12.),
            ind_idle_w: blend(6., 5.),
            ind_h: blend(3., 2.5),
            stack_edge: 2.5,
        }
    }
}
impl TaskbarSize {
    pub fn metrics(self) -> TaskbarMetrics {
        TaskbarMetrics::at(self.pick(0., 1.))
    }
    pub fn pick(self, normal: f32, compact: f32) -> f32 {
        match self {
            Self::Normal => normal,
            Self::Compact => compact,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AiPillStyle {
    #[default]
    Rings,
    ConcentricRings,
    CompactText,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskbarPrefs {
    pub ai_pill_style: AiPillStyle,
    pub ai_usage_show_left: bool,
    pub ai_usage_selected: std::collections::BTreeMap<String, String>,
    pub size: TaskbarSize,
    pub replace_shell: bool,
    pub quick_settings_native: bool,
    pub notifications_native: bool,
    pub notification_badge_color: NotificationBadgeColor,
    pub systray_native: bool,
    pub input_switcher_native: bool,
    pub tray_promoted: Vec<String>,
    pub tray_demoted: Vec<String>,
    pub taskbar_pins: Vec<String>,
    pub taskbar_monitor_mode: TaskbarMonitorMode,
    pub layout: TaskbarLayout,
    pub module_visibility: HashMap<TaskbarModule, ModuleVisibility>,
    pub clock: ClockPrefs,
    pub touch_keyboard: InputAccessoryMode,
    pub pen_ink: InputAccessoryMode,
}
impl Default for TaskbarPrefs {
    fn default() -> Self {
        Self {
            ai_pill_style: Default::default(),
            ai_usage_show_left: false,
            ai_usage_selected: Default::default(),
            size: TaskbarSize::default(),
            replace_shell: true,
            quick_settings_native: true,
            notifications_native: true,
            notification_badge_color: NotificationBadgeColor::default(),
            systray_native: true,
            input_switcher_native: false,
            tray_promoted: vec![],
            tray_demoted: vec![],
            taskbar_pins: vec![],
            taskbar_monitor_mode: Default::default(),
            layout: Default::default(),
            module_visibility: Default::default(),
            clock: Default::default(),
            touch_keyboard: Default::default(),
            pen_ink: Default::default(),
        }
    }
}
impl TaskbarPrefs {
    pub fn set_promoted(&mut self, key: &str, promoted: bool) {
        self.tray_promoted.retain(|k| k != key);
        self.tray_demoted.retain(|k| k != key);
        let list = if promoted {
            &mut self.tray_promoted
        } else {
            &mut self.tray_demoted
        };
        list.push(key.to_owned());
    }

    pub fn is_visible_on(&self, module: TaskbarModule, monitor: &Monitor) -> bool {
        match self.module_visibility.get(&module) {
            None | Some(ModuleVisibility::AllMonitors) => true,
            Some(ModuleVisibility::PrimaryOnly) => monitor.primary != 0,
            Some(ModuleVisibility::Monitors(ids)) => ids.contains(&monitor.id),
        }
    }
    pub fn reset_layout(&mut self) {
        self.layout = TaskbarLayout::default();
        self.module_visibility.clear();
    }
    pub fn reset_defaults(&mut self) {
        self.reset_layout();
        let defaults = Self::default();
        self.size = defaults.size;
        self.ai_pill_style = defaults.ai_pill_style;
        self.ai_usage_show_left = defaults.ai_usage_show_left;
        self.ai_usage_selected.clear();
        self.quick_settings_native = defaults.quick_settings_native;
        self.notifications_native = defaults.notifications_native;
        self.notification_badge_color = defaults.notification_badge_color;
        self.systray_native = defaults.systray_native;
        self.input_switcher_native = defaults.input_switcher_native;
    }
    pub fn toggle_widget(&mut self, w: TaskbarModule) {
        if self.layout.contains(w) {
            self.layout.hide(w)
        } else if self.layout.grouping_mode() == PillGrouping::Separate {
            self.layout.insert_new_pill(w, w.home(), usize::MAX)
        } else {
            self.layout.insert(w, w.home(), usize::MAX)
        }
    }
    pub fn move_widget(&mut self, w: TaskbarModule, delta: isize) {
        if let Some((z, p, i)) = self.layout.locate(w) {
            let pills = self.layout.zone_mut(z);
            if let Some(j) = i.checked_add_signed(delta).filter(|&j| j < pills[p].len()) {
                pills[p].swap(i, j)
            } else if let Some(q) = p.checked_add_signed(delta).filter(|&q| q < pills.len()) {
                if pills[p].len() == 1 {
                    pills.swap(p, q)
                } else {
                    self.layout
                        .insert_into_pill(w, z, q, if delta < 0 { usize::MAX } else { 0 })
                }
            }
        }
    }
    // Match the board's serde_json codec. Missing fields inherit defaults independently.
    pub fn read(fields: &mut Map<String, Value>) -> Option<Self> {
        let mut prefs = Self::default();
        if let Some(v) = fields.remove("ai_pill_style") {
            prefs.ai_pill_style = match v.as_str()? {
                "Rings" => AiPillStyle::Rings,
                "ConcentricRings" => AiPillStyle::ConcentricRings,
                "CompactText" => AiPillStyle::CompactText,
                _ => return None,
            };
        }
        if let Some(v) = fields.remove("ai_usage_selected") {
            for (k, val) in v.as_object()? {
                let window = val.as_str()?;
                if !k.is_empty() && !window.is_empty() {
                    prefs.ai_usage_selected.insert(k.clone(), window.to_owned());
                }
            }
        }
        if let Some(v) = fields.remove("taskbar_size") {
            prefs.size = match v.as_str()? {
                "Normal" => TaskbarSize::Normal,
                "Compact" => TaskbarSize::Compact,
                _ => return None,
            };
        }
        if let Some(v) = fields.remove("notification_badge_color") {
            prefs.notification_badge_color = NotificationBadgeColor::parse(v.as_str()?)?;
        }
        if let Some(v) = fields.remove("taskbar_pins") {
            for id in v.as_array()? {
                let key = id.as_str()?;
                if !pinnable_key(key) {
                    return None;
                }
                if !prefs.taskbar_pins.iter().any(|k| k == key) {
                    prefs.taskbar_pins.push(key.to_owned());
                }
            }
        }
        if let Some(v) = fields.remove("taskbar_monitor_mode") {
            prefs.taskbar_monitor_mode = match v.as_str()? {
                "AllMonitors" => TaskbarMonitorMode::AllMonitors,
                "ActiveMonitorOnly" => TaskbarMonitorMode::ActiveMonitorOnly,
                _ => return None,
            };
        }

        let legacy = fields.remove("taskbar_widgets");

        let layout = fields.remove("taskbar_layout").or(fields.remove("layout"));
        if let Some(v) = &layout {
            v.as_object()?;
        }
        let separate = match fields.remove("left_pill_separate") {
            Some(v) => v.as_bool()?,
            None => false,
        };
        let mut seen = HashSet::new();
        let mut missing = Vec::new();
        for z in Section::ALL {
            let source = if let Some(v) = &layout {
                v.get(z.key())
            } else if z == Section::Left {
                legacy.as_ref()
            } else {
                None
            };
            let Some(list) = source else {
                missing.push(z);
                continue;
            };
            let list = list.as_array()?;
            let flat = !list.first().is_some_and(Value::is_array);
            let target = prefs.layout.zone_mut(z);
            target.clear();
            let mut add = |items: &[Value]| -> Option<()> {
                let mut pill = vec![];
                for item in items {
                    let m = TaskbarModule::parse(item.as_str()?)?;
                    if seen.insert(m) {
                        pill.push(m)
                    }
                }
                if !pill.is_empty() {
                    target.push(pill)
                }
                Some(())
            };
            if flat && !separate {
                add(list)?
            } else {
                for item in list {
                    add(if flat {
                        std::slice::from_ref(item)
                    } else {
                        item.as_array()?
                    })?
                }
            }
        }
        for z in missing {
            let pills = prefs.layout.zone_mut(z);
            for pill in pills.iter_mut() {
                pill.retain(|m| !seen.contains(m))
            }
            pills.retain(|a| !a.is_empty());
            if separate {
                *pills = pills.iter().flatten().map(|&m| vec![m]).collect()
            }
        }
        if let Some(v) = fields.remove("module_visibility") {
            use ModuleVisibility::*;
            for (name, value) in v.as_object()? {
                let mode = match value.as_str() {
                    Some("AllMonitors") => AllMonitors,
                    Some("PrimaryOnly") => PrimaryOnly,
                    _ => Monitors(
                        value
                            .get("Monitors")?
                            .as_array()?
                            .iter()
                            .map(Value::as_u64)
                            .collect::<Option<_>>()?,
                    ),
                };
                prefs
                    .module_visibility
                    .insert(TaskbarModule::parse(name)?, mode);
            }
        }
        if let Some(v) = fields.remove("clock") {
            let c = &mut prefs.clock;
            let obj = v.as_object()?;
            for (key, field) in [
                ("show_year", &mut c.show_year),
                ("show_date", &mut c.show_date),
                ("show_seconds", &mut c.show_seconds),
                ("use_24h", &mut c.use_24h),
            ] {
                if let Some(v) = obj.get(key) {
                    *field = v.as_bool()?;
                }
            }
        }
        for (key, field) in [
            ("touch_keyboard", &mut prefs.touch_keyboard),
            ("pen_ink", &mut prefs.pen_ink),
        ] {
            if let Some(v) = fields.remove(key) {
                use InputAccessoryMode::*;
                *field = match v.as_str()? {
                    "Auto" => Auto,
                    "Always" => Always,
                    "Never" => Never,
                    _ => return None,
                };
            }
        }
        for (key, field) in [
            ("ai_usage_show_left", &mut prefs.ai_usage_show_left),
            ("replace_shell", &mut prefs.replace_shell),
            ("quick_settings_native", &mut prefs.quick_settings_native),
            ("notifications_native", &mut prefs.notifications_native),
            ("systray_native", &mut prefs.systray_native),
            ("input_switcher_native", &mut prefs.input_switcher_native),
        ] {
            if let Some(v) = fields.remove(key) {
                *field = v.as_bool()?;
            }
        }
        for (key, list) in [
            ("tray_promoted", &mut prefs.tray_promoted),
            ("tray_demoted", &mut prefs.tray_demoted),
        ] {
            if let Some(v) = fields.remove(key) {
                *list = v
                    .as_array()?
                    .iter()
                    .map(|k| k.as_str().map(str::to_owned))
                    .collect::<Option<_>>()?;
            }
        }
        Some(prefs)
    }
    pub fn write(&self, v: &mut Value) {
        v["ai_pill_style"] = json!(format!("{:?}", self.ai_pill_style));
        v["ai_usage_show_left"] = json!(self.ai_usage_show_left);
        if !self.ai_usage_selected.is_empty() {
            v["ai_usage_selected"] = json!(self.ai_usage_selected);
        }
        v["taskbar_size"] = json!(format!("{:?}", self.size));
        v["replace_shell"] = json!(self.replace_shell);
        v["quick_settings_native"] = json!(self.quick_settings_native);
        v["notifications_native"] = json!(self.notifications_native);
        v["notification_badge_color"] = json!(format!("{:?}", self.notification_badge_color));
        v["systray_native"] = json!(self.systray_native);
        v["input_switcher_native"] = json!(self.input_switcher_native);
        v["tray_promoted"] = json!(self.tray_promoted);
        v["tray_demoted"] = json!(self.tray_demoted);
        v["left_pill_separate"] = json!(self.layout.grouping_mode() == PillGrouping::Separate);
        v["taskbar_pins"] = json!(self.taskbar_pins);
        v["taskbar_monitor_mode"] = json!(format!("{:?}", self.taskbar_monitor_mode));

        for z in Section::ALL {
            v["layout"][z.key()] = json!(
                self.layout
                    .zone(z)
                    .iter()
                    .map(|a| a.iter().map(|m| format!("{m:?}")).collect::<Vec<_>>())
                    .collect::<Vec<_>>()
            );
        }
        v["taskbar_widgets"] = json!(
            self.layout
                .left
                .iter()
                .flatten()
                .filter(|m| m.is_widget())
                .map(|m| format!("{m:?}"))
                .collect::<Vec<_>>()
        );
        v["module_visibility"] = json!({});
        for (m, mode) in &self.module_visibility {
            v["module_visibility"][format!("{m:?}")] = match mode {
                ModuleVisibility::Monitors(ids) => json!({"Monitors":ids}),
                _ => json!(format!("{mode:?}")),
            };
        }
        let c = self.clock;
        v["clock"] = json!({"show_seconds":c.show_seconds,"show_year":c.show_year,"show_date":c.show_date,"use_24h":c.use_24h});
        v["touch_keyboard"] = json!(format!("{:?}", self.touch_keyboard));
        v["pen_ink"] = json!(format!("{:?}", self.pen_ink));
    }
    pub fn toggle(&mut self, key: &str) {
        if let Some(i) = self
            .taskbar_pins
            .iter()
            .position(|k| k.eq_ignore_ascii_case(key))
        {
            self.taskbar_pins.remove(i);
        } else if pinnable_key(key) {
            self.taskbar_pins.push(key.to_owned())
        }
    }
}
pub fn local_exe(p: &str) -> bool {
    p.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
        && p.get(1..3) == Some(":\\")
        && p.to_ascii_lowercase().ends_with(".exe")
        && !p[3..].contains([':', '"', '\0', '/'])
        && !p.split('\\').any(|s| s == "..")
}
pub fn shell_aumid(p: &str) -> bool {
    if p.is_empty() || p.len() > 260 || p.starts_with("window:") || p.contains("..") {
        return false;
    }
    let Some((family, app)) = p.split_once('!') else {
        return false;
    };
    !family.is_empty()
        && !app.is_empty()
        && !p
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || matches!(c, '"' | '/' | '\\'))
}
pub fn pinnable_key(key: &str) -> bool {
    board::catalog_key(key) || local_exe(key) || shell_aumid(key)
}
#[derive(Clone, Default)]
pub struct Window {
    pub hwnd: u64,
    pub pid: u32,
    pub title: String,
    pub exe_path: String,
    pub aumid: Option<String>,
    pub monitor_id: u64,
    pub is_foreground: bool,
    pub is_minimized: bool,
    pub is_maximized: bool,
    pub is_flashing: bool,
    pub frame: Rect,
    pub icon: Option<Pixels>,
}
#[derive(Clone, Default)]
pub struct Group {
    pub key: String,
    pub app: Option<usize>,
    pub windows: Vec<Window>,
    pub pinned: bool,
}
impl Group {
    pub fn name(&self, s: &State) -> String {
        if let Some(i) = self.app {
            return s.apps[i].source.name.clone();
        }
        if let Some(name) = s.shell.pin_names.get(&self.key.to_ascii_lowercase()) {
            return name.clone();
        }
        let path = self
            .windows
            .first()
            .map_or(self.key.as_str(), |w| &w.exe_path);
        if path.is_empty() || path.starts_with("window:") {
            return "Application".into();
        }
        if shell_aumid(path) {
            return path
                .split_once('!')
                .map_or(path, |(_, app)| app.split(':').next().unwrap_or(app))
                .to_owned();
        }
        stem(path).to_owned()
    }
    pub fn icon(&self, s: &State, size: f32) -> Option<Pixels> {
        self.app
            .and_then(|i| s.apps[i].icon.as_ref().map(|p| p.at(size)))
            .or_else(|| self.windows.iter().find_map(|w| w.icon.clone()))
            .or_else(|| {
                s.shell.pin_icons.get(&self.key).cloned().or_else(|| {
                    s.shell
                        .pin_icons
                        .iter()
                        .find(|(k, _)| k.eq_ignore_ascii_case(&self.key))
                        .map(|(_, im)| im.clone())
                })
            })
    }
}
fn stem(p: &str) -> &str {
    let name = p.rsplit(['\\', '/']).next().unwrap_or(p);
    name.rsplit_once('.').map_or(name, |(s, _)| s)
}
pub fn groups(
    apps: &[App],
    windows: &[Window],
    prefs: &TaskbarPrefs,
    order: &[String],
    monitor: u64,
) -> Vec<Group> {
    let mut list = Vec::new();
    for key in &prefs.taskbar_pins {
        list.push(Group {
            key: key.clone(),
            app: apps.iter().position(|a| &a.key == key),
            pinned: true,
            ..Default::default()
        });
    }
    for w in windows {
        if monitor != 0
            && prefs.taskbar_monitor_mode == TaskbarMonitorMode::ActiveMonitorOnly
            && w.monitor_id != monitor
        {
            continue;
        }
        let exe = &w.exe_path;
        let win_aumid = w.aumid.as_deref().filter(|id| !id.is_empty());
        let app = apps
            .iter()
            .enumerate()
            .filter_map(|(i, a)| {
                let (target, args) = a
                    .source
                    .identity
                    .split_once('\n')
                    .map_or((a.source.identity.as_str(), ""), |(t, r)| (t, r.trim()));
                let app_aumid = a.aumid.as_deref().filter(|id| !id.is_empty());
                let generic_host = matches!(
                    stem(target).to_ascii_lowercase().as_str(),
                    "explorer"
                        | "cmd"
                        | "powershell"
                        | "pwsh"
                        | "mmc"
                        | "rundll32"
                        | "mshta"
                        | "wscript"
                        | "cscript"
                );
                let score = if let Some(id) = win_aumid
                    && (app_aumid.is_some_and(|a_id| a_id.eq_ignore_ascii_case(id))
                        || target.eq_ignore_ascii_case(id))
                {
                    8
                } else if win_aumid.is_some() && app_aumid.is_some() {
                    // Canonical Windows taskbar grouping: never collapse a window
                    // with a distinct PKEY_AppUserModel_ID (e.g. a second Edge
                    // profile or PWA) onto a shortcut stamped with a different AUMID.
                    return None;
                } else if generic_host && !args.is_empty() {
                    return None;
                } else if !exe.is_empty() && target.eq_ignore_ascii_case(exe) {
                    4 + usize::from(args.is_empty())
                } else if !exe.is_empty()
                    && target
                        .as_bytes()
                        .last_chunk::<4>()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case(b".exe"))
                    && stem(target).eq_ignore_ascii_case(stem(exe))
                {
                    2 + usize::from(args.is_empty())
                } else {
                    return None;
                };
                Some((
                    score + usize::from(prefs.taskbar_pins.contains(&a.key)),
                    std::cmp::Reverse(i),
                ))
            })
            .max()
            .map(|(_, i)| i.0);
        let key = if let Some(i) = app {
            apps[i].key.clone()
        } else if let Some(id) = win_aumid {
            prefs
                .taskbar_pins
                .iter()
                .find(|k| k.eq_ignore_ascii_case(id))
                .cloned()
                .unwrap_or_else(|| id.to_owned())
        } else if let Some(pin) = prefs
            .taskbar_pins
            .iter()
            .find(|k| !exe.is_empty() && k.eq_ignore_ascii_case(exe))
        {
            pin.clone()
        } else if !exe.is_empty() {
            exe.clone()
        } else {
            format!("window:{}", w.pid)
        };
        let same = |g: &Group| {
            let conflicting_aumid = win_aumid.is_some_and(|id| {
                g.windows.iter().any(|old| {
                    old.aumid
                        .as_deref()
                        .is_some_and(|o| !o.is_empty() && !o.eq_ignore_ascii_case(id))
                })
            });
            if conflicting_aumid {
                return false;
            }
            g.key.eq_ignore_ascii_case(&key)
                || (app.is_none()
                    && g.app.is_none()
                    && g.windows.first().is_some_and(|old| {
                        let old_aumid = old.aumid.as_deref().filter(|s| !s.is_empty());
                        (win_aumid.is_some()
                            && old_aumid
                                .is_some_and(|o| o.eq_ignore_ascii_case(win_aumid.unwrap())))
                            || (win_aumid.is_none()
                                && old_aumid.is_none()
                                && !exe.is_empty()
                                && stem(exe).eq_ignore_ascii_case(stem(&old.exe_path)))
                    }))
        };
        if let Some(g) = list.iter_mut().find(|g| same(g)) {
            g.windows.push(w.clone())
        } else {
            list.push(Group {
                key,
                app,
                windows: vec![w.clone()],
                pinned: false,
            })
        }
    }
    let count = prefs.taskbar_pins.len();
    list[count..].sort_by_key(|g| order.iter().position(|k| k == &g.key).unwrap_or(usize::MAX));
    list
}
pub fn reorder(
    p: &mut TaskbarPrefs,
    order: &mut Vec<String>,
    mut slots: Vec<Group>,
    from: usize,
    to: usize,
) {
    if from == to || from >= slots.len() || to >= slots.len() {
        return;
    }
    let mut item = slots.remove(from);
    if to < p.taskbar_pins.len() && !item.pinned && (pinnable_key(&item.key) || item.app.is_some())
    {
        item.pinned = true;
    }
    slots.insert(to, item);
    p.taskbar_pins = slots
        .iter()
        .filter(|g| g.pinned)
        .map(|g| g.key.clone())
        .collect();
    *order = slots.into_iter().map(|g| g.key).collect();
}
#[repr(C)]
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub right: i32,
    pub bottom: i32,
}
impl Rect {
    pub fn width(self) -> i32 {
        self.right - self.x
    }
    pub fn height(self) -> i32 {
        self.bottom - self.y
    }
    pub fn contains(self, [x, y]: [i32; 2]) -> bool {
        (self.x..self.right).contains(&x) && (self.y..self.bottom).contains(&y)
    }
}
#[repr(C)]
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Monitor {
    pub id: u64,
    pub bounds: Rect,
    pub work: Rect,
    pub dpi: u32,
    pub primary: u32,
}
impl Monitor {
    pub fn px(self, dip: f32) -> i32 {
        (dip * self.dpi as f32 / 96.).round() as i32
    }
    pub fn strip(self, strip_h: f32) -> Rect {
        Rect {
            y: self.bounds.bottom - self.px(strip_h),
            ..self.bounds
        }
    }
    pub fn above(self, bar: Rect, center: i32, size: (f32, f32)) -> Rect {
        self.above_with_gap(bar, center, size, 4., 12.)
    }
    pub fn start_bounds(self, bar: Rect, size: (f32, f32)) -> Rect {
        self.above_with_gap(bar, bar.x + bar.width() / 2, size, 8., 0.)
    }
    pub fn start_cards(self, bar: Rect, size: (f32, f32), phone: bool) -> (Rect, Option<Rect>) {
        let mut r = self.start_bounds(
            bar,
            (size.0 - board::FRAME_MARGIN, size.1 - board::FRAME_MARGIN),
        );
        let show = phone
            && r.width()
                >= self
                    .px(board::window_client_width(board::MIN_MEDIUM, true) - board::FRAME_MARGIN);
        let companion = if show {
            let card = Rect {
                x: r.right - self.px(board::PHONE_PANEL_W),
                ..r
            };
            r.right = card.x - self.px(board::PHONE_GAP);
            Some(card)
        } else {
            None
        };

        (r, companion)
    }
    fn above_with_gap(
        self,
        bar: Rect,
        center: i32,
        size: (f32, f32),
        gap: f32,
        margin: f32,
    ) -> Rect {
        let bottom = bar.y - self.px(gap);
        let left = self.work.x + self.px(margin);
        let right = self.work.right - self.px(margin);
        let width = self.px(size.0).min(right - left).max(1);
        let height = self.px(size.1).min(bottom - self.work.y).max(1);
        let x = (center - width / 2).clamp(left, (right - width).max(left));
        Rect {
            x,
            y: bottom - height,
            right: x + width,
            bottom,
        }
    }
}
