//! Session-only editing, navigation and drag previews. Commands operate on a
//! candidate board. Only a validated candidate enters history and persistence.
use super::*;
mod setup;
use board::{BoardItem, BoardState, Placement, Point, STEP, TileSize, TileSurface};
use rune::{Drag, Live, Phase};
pub use setup::{Setup, Step};
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    EditLayout,
    DoneEditing,
    GroupSelection,
    UnpinSelection,
    Launch(Hit, bool),
    RunAdmin(Hit),
    RunTerminal(Hit),
    Front,
    Groups,
    ToGroup(String),
    NewGroup,
    RenameGroup,
    ShiftGroup(i8),
    NewBelow,
    SplitWith(String),
    MergeAbove,
    System(SystemAction),
    Customize,
    Import,
    View(board::AppView),
    RefreshPhone,
    PhoneAction(usize, char, bool),
    ToggleFolder(usize),
    Pin(usize),
    Locate(String),
    Open,
    Live,
    Setup(Step),
    ToggleLive,
    PickPhotos,
    Still,
    Rotate,
    Disconnect,
    RetryLive,
    Resize,
    Size(TileSize),
    Organize,
    Move,
    Styles,
    Style(board::TileStyle),
    Accents,
    AccentColor(Option<u32>),
    PickBackground,
    ResetBackground,
    FolderColors,
    ColorFolder(board::FolderColor),
    Paint(TileSurface),
    New,
    Pair(String),
    Into(String),
    Add,
    Choose(String),
    Insert(String, String, usize),
    Out,
    Rename,
    Ungroup,
    Confirm,
    Unpin,
}
#[derive(Default)]
pub struct Flyout {
    pub anchor: [f32; 2],
    pub above: bool,
    pub sub: Option<Panel>,
    pub palette: Option<Panel>,
    pub swatch: usize,
    pub index: usize,
}
impl Command {
    pub fn cascades(&self) -> bool {
        matches!(
            self,
            Self::Styles
                | Self::Accents
                | Self::FolderColors
                | Self::Resize
                | Self::Groups
                | Self::Organize
                | Self::Live
        )
    }
}
pub const FOLDERS: [(&str, char); 9] = [
    ("Settings", '\u{e713}'),
    ("File Explorer", '\u{e8b7}'),
    ("Documents", '\u{e8a5}'),
    ("Downloads", '\u{e896}'),
    ("Music", '\u{e8d6}'),
    ("Pictures", '\u{eb9f}'),
    ("Videos", '\u{e714}'),
    ("Network", '\u{e968}'),
    ("Personal folder", '\u{e77b}'),
];
pub struct Panel {
    pub title: String,
    pub choices: Vec<(String, Command)>,
    pub id: Option<String>,
}
pub struct History {
    layout: board::LayoutSnapshot,
    active: Option<String>,
    open: Option<String>,
}
pub struct Marquee {
    pub group: usize,
    pub parent: Option<String>,
    pub start: [f32; 2],
    pub end: [f32; 2],
    previous: Vec<String>,
}
impl Marquee {
    pub fn rect(&self) -> [f32; 4] {
        let [x, y] = self.start;
        let [u, v] = self.end;
        [x.min(u), y.min(v), (x - u).abs(), (y - v).abs()]
    }
}
pub struct Move {
    pub block: board::Block,
    before: BoardState,
    pub id: String,
    pub parent: Option<String>,
    pub point: Point,
    pub origin: Point,
    pub group: usize,
    pub insert: Option<usize>,
    pub cursor: [f32; 2],
    pub grab: [f32; 2],
    origin_sections: Vec<Section>,
    origin_children: Vec<Placement>,
    cols: u16,
    pub preview: Option<BoardState>,
    pub size: TileSize,
    pub hover: Option<(String, f64)>,
    pub combine: Option<String>,
    pub index: Option<usize>,
    pub drag: bool,
    pub valid: bool,
}
impl Move {
    pub fn collisions(&self) -> usize {
        let grid = if self.parent.is_some() {
            &self.origin_children
        } else {
            &self.origin_sections[self.group].grid
        };
        grid.iter()
            .filter(|p| {
                !self.block.contains(&p.instance_id)
                    && self.block.at(self.point).any(|q| p.overlaps(&q))
            })
            .count()
    }
    pub fn source(&self, id: &str) -> Option<Placement> {
        self.block.at(self.origin).find(|p| p.instance_id == id)
    }
}
pub struct Jump {
    pub from: char,
    pub letters: Vec<(char, bool)>,
    scroll: [f32; 2],
}
pub struct Category {
    pub name: &'static str,
    pub trigger: String,
}

pub struct Editor {
    pub editing: bool,
    pub selected_tiles: Vec<String>,
    pub marquee: Option<Marquee>,
    pub hot_tile: Option<String>,
    hold_start: Option<f64>,
    suppress_click: bool,
    pub setup: Option<Setup>,
    pub active: Option<String>,
    pub keyboard_focus: bool,
    sticky_x: Option<f32>,
    sticky_y: Option<f32>,
    pub focus_dirty: bool,
    pub open: Option<String>,
    pub renaming: bool,
    pub editing_group: Option<String>,
    pub hot_group: Option<String>,
    pub group_drag: Option<(usize, usize)>,
    pub name_edit: TextEdit,
    pub moving: Option<Move>,
    pub history: Vec<History>,
    pub category: Option<Category>,
    pub jump: Option<Jump>,
    pub tray: Live<[f32; 4]>,
    pub root: Live<[f32; 4]>,
    pub children: Live<[f32; 4]>,
    pub viewport: Live<[f32; 4]>,
    pub scroll: Live<[f32; 2]>,
    pub closed_scroll: [f32; 2],
    pub search_scroll: Option<[f32; 2]>,
}
impl Default for Editor {
    fn default() -> Self {
        Self {
            editing: false,
            selected_tiles: vec![],
            marquee: None,
            hot_tile: None,
            hold_start: None,
            suppress_click: false,
            setup: None,
            active: None,
            keyboard_focus: false,
            sticky_x: None,
            sticky_y: None,
            focus_dirty: false,
            open: None,
            renaming: false,
            editing_group: None,
            hot_group: None,
            group_drag: None,
            name_edit: TextEdit::new(""),
            moving: None,
            history: vec![],
            category: None,
            jump: None,
            tray: Live::new([0.; 4]),
            root: Live::new([0.; 4]),
            children: Live::new([0.; 4]),
            viewport: Live::new([0.; 4]),
            scroll: Live::new([0.; 2]),
            closed_scroll: [0.; 2],
            search_scroll: None,
        }
    }
}
pub const HEADER: f32 = 34.;
pub const CONTENT: f32 = HEADER + board::GAP;
pub const GROUP_HEADER: f32 = 26.;
pub const GROUP_CONTENT: f32 = GROUP_HEADER + 4.;
pub const GROUP_GAP: f32 = 12.;
// Board-local DIPs shared by pointer targeting, paint, flyouts and live visibility.
pub struct Section {
    pub index: usize,
    pub header: f32,
    pub top: f32,
    pub grid: Vec<Placement>,
    pub cut: Option<u16>,
    pub tray: f32,
    pub bottom: f32,
}
impl Section {
    pub fn y(&self, row: u16) -> f32 {
        self.top
            + STEP * f32::from(row)
            + if self.cut.is_some_and(|cut| row >= cut) {
                self.tray + board::GAP
            } else {
                0.
            }
    }
    pub fn local_y(&self, y: f32) -> f32 {
        let local = y - self.top;
        if self
            .cut
            .is_some_and(|cut| local >= STEP * f32::from(cut) + self.tray)
        {
            local - self.tray - board::GAP
        } else {
            local
        }
    }
}
fn rows(grid: &[Placement]) -> u16 {
    grid.iter()
        .map(|p| p.anchor.1 + p.size.units().1)
        .max()
        .unwrap_or(0)
}
const HYSTERESIS: f32 = 10.;
fn snap(span: Point, cols: u16, [x, y]: [f32; 2], previous: Option<Point>) -> Point {
    let axis = |v: f32, max: u16, old: Option<u16>| {
        if let Some(n) =
            old.filter(|&n| n <= max && (v - f32::from(n) * STEP).abs() <= STEP / 2. + HYSTERESIS)
        {
            n
        } else {
            ((v / STEP).round() as u16).min(max)
        }
    };
    (
        axis(x, cols.saturating_sub(span.0), previous.map(|p| p.0)),
        axis(y, u16::MAX - span.1, previous.map(|p| p.1)),
    )
}
impl State {
    pub fn set_editing(&mut self, on: bool) {
        self.editor.editing = on;
        self.editor.selected_tiles.clear();
        self.editor.marquee = None;
        self.editor.moving = None;
        self.editor.hold_start = None;
        self.editor.suppress_click = false;
        if on {
            self.collapsed = false;
        }
    }
    fn toggle_tile(&mut self, id: &str) {
        if self.editor.selected_tiles.first().is_some_and(|other| {
            self.parent(other) != self.parent(id) || self.prefs.owner(other) != self.prefs.owner(id)
        }) {
            self.editor.selected_tiles.clear();
        }
        let ids = &mut self.editor.selected_tiles;
        if let Some(i) = ids.iter().position(|k| k == id) {
            ids.remove(i);
        } else {
            ids.push(id.into());
        }
        self.remember(id);
    }
    pub fn marquee_drag(&mut self, group: usize, parent: Option<&str>, d: &mut Drag, tx: &mut Tx) {
        if !self.editor.editing {
            return;
        }
        if d.cancelled() {
            if let Some(m) = self.editor.marquee.take() {
                self.editor.selected_tiles = m.previous;
            }
            return;
        }
        if d.phase == Phase::Down {
            self.editor.marquee = Some(Marquee {
                group,
                parent: parent.map(str::to_owned),
                start: [d.x, d.y],
                end: [d.x, d.y],
                previous: std::mem::take(&mut self.editor.selected_tiles),
            });
            return;
        }
        let Some(m) = &mut self.editor.marquee else {
            return;
        };
        m.end = [d.x.clamp(0., d.w), d.y.clamp(0., d.h)];
        let [x, y, w, h] = m.rect();
        let cols = self.cols();
        let sections = self.sections(cols);
        let Some(r) = sections.get(group) else { return };
        let grid = if parent.is_some() {
            self.prefs.grid(parent, cols)
        } else {
            r.grid.clone()
        };
        self.editor.selected_tiles = grid
            .iter()
            .filter(|p| {
                let left = board::inset(d.w) + f32::from(p.anchor.0) * STEP;
                let top = if parent.is_some() {
                    f32::from(p.anchor.1) * STEP
                } else {
                    r.y(p.anchor.1) - r.top
                };
                let (pw, ph) = p.size.pixels();
                w > 0. && h > 0. && left < x + w && left + pw > x && top < y + h && top + ph > y
            })
            .map(|p| p.instance_id.clone())
            .collect();
        if d.phase == Phase::Up {
            self.editor.marquee = None;
            if let Some(id) = self.editor.selected_tiles.first().cloned() {
                self.remember(&id);
                tx.focus(format!("tile-{id}"), false);
            }
        } else {
            self.scroll_drag(d.window_point()[1], tx);
        }
    }
    pub fn dimmed(&self, id: &str) -> bool {
        if self
            .editor
            .moving
            .as_ref()
            .is_some_and(|m| m.drag && m.parent.is_none())
        {
            return false;
        }
        self.editor
            .open
            .as_deref()
            .is_some_and(|f| f != id && self.prefs.root(id).is_some())
    }
    fn show_group_header(&self, group: &board::TileGroup) -> bool {
        !group.label.trim().is_empty()
            || self.editor.editing
            || self.editor.editing_group.as_ref() == Some(&group.id)
            || self.editor.group_drag.is_some()
            || self.editor.moving.is_some()
    }
    pub fn sections(&self, cols: u16) -> Vec<Section> {
        let mut sections = vec![];
        let mut header = 0.;
        let mut remaining = 6u16;
        let moving = self.editor.moving.as_ref();
        for (index, g) in self.prefs.groups.iter().enumerate() {
            let top = header
                + if self.show_group_header(g) {
                    GROUP_CONTENT
                } else {
                    0.
                };
            let mut grid = g.grid(cols);
            if self.collapsed && moving.is_none() {
                let height = rows(&grid);
                grid.retain(|p| p.anchor.1 + p.size.units().1 <= remaining);
                remaining = remaining.saturating_sub(height);
                if grid.is_empty() {
                    break;
                }
            }
            let mut captured = None;
            // Project the same candidate used for the drop. Keep the source node
            // alive until pointer-up, even if its group or folder would dissolve.
            if let Some(m) = moving
                && let Some(b) = &m.preview
                && m.parent.is_none()
            {
                let source = grid.iter().find(|p| p.instance_id == m.id).cloned();
                grid = b
                    .groups
                    .iter()
                    .find(|candidate| candidate.id == g.id)
                    .map(|g| g.grid(cols))
                    .unwrap_or_default();
                if let Some(p) = source
                    && !grid.iter().any(|q| q.instance_id == p.instance_id)
                {
                    captured = Some(p);
                }
            }
            let mut cut = None;
            let mut tray = 0.;
            let fixed = moving
                .filter(|m| m.drag && self.parent(&m.id).is_some() && m.parent.is_none())
                .and_then(|m| {
                    let row = m.origin_sections.get(index)?.cut?;
                    // Never split the destination block across the tray. Other
                    // straddling neighbours use the ordinary expanded projection.
                    let moved = grid.iter().filter(|p| m.block.contains(&p.instance_id));
                    if moved.clone().any(|p| p.anchor.1 < row) {
                        Some(moved.fold(row, |end, p| end.max(p.anchor.1 + p.size.units().1)))
                    } else {
                        Some(row)
                    }
                });
            if let Some(id) = &self.editor.open
                && let Some(row) = board::tray_row(&mut grid, id, cols, fixed)
            {
                cut = Some(row);
                let children = moving
                    .filter(|m| m.parent.is_some())
                    .and_then(|m| m.preview.as_ref())
                    .unwrap_or(&self.prefs.board);
                let height = rows(&children.grid(Some(id), cols)).max(1);
                tray = CONTENT + board::span_px(height);
                if let Some(m) = moving.filter(|m| m.parent.is_some() && !m.drag) {
                    tray = tray.max(CONTENT + STEP * f32::from(m.point.1) + m.size.pixels().1)
                        + 2. * STEP;
                }
            }
            let mut bottom = top + board::span_px(rows(&grid).max(cut.unwrap_or(0))).max(0.);
            // The captured node is only an event target. It must not reserve a row.
            if let Some(p) = captured {
                grid.push(p);
            }
            if cut.is_some() {
                bottom += tray + board::GAP;
            }
            if let Some(m) = moving.filter(|m| m.parent.is_none() && !m.drag && m.group == index) {
                bottom =
                    bottom.max(top + STEP * f32::from(m.point.1) + m.size.pixels().1) + 2. * STEP;
            }
            sections.push(Section {
                index,
                header,
                top,
                grid,
                cut,
                tray,
                bottom,
            });
            header = bottom + GROUP_GAP;
        }
        sections
    }
    pub fn group_menu(&mut self, id: &str, at: [f32; 2], tx: &mut Tx) {
        use Command::*;
        let Some(i) = self.prefs.group_index(id) else {
            return;
        };
        if self.editor.moving.is_some() {
            return;
        }
        self.fly = Flyout {
            anchor: at,
            ..Default::default()
        };
        let mut choices = vec![("Rename group".into(), RenameGroup)];
        if i > 0 {
            choices.push(("Move group up".into(), ShiftGroup(-1)));
        }
        if i + 1 < self.prefs.groups.len() {
            choices.push(("Move group down".into(), ShiftGroup(1)));
        }
        choices.push(("New group below".into(), NewBelow));
        if i > 0 {
            choices.push(("Merge with group above".into(), MergeAbove));
        }
        choices.push(if self.editor.editing {
            ("Done editing".into(), DoneEditing)
        } else {
            ("Edit layout".into(), EditLayout)
        });
        self.menu(Some(id.into()), "Tile group".into(), choices, tx);
    }
    pub fn edit_group(&mut self, id: &str, tx: &mut Tx) {
        let Some(i) = self.prefs.group_index(id) else {
            return;
        };
        self.close_folder(tx);
        self.collapsed = false;
        self.editor.renaming = true;
        self.editor.editing_group = Some(id.into());
        self.editor.name_edit = TextEdit::new(&self.prefs.groups[i].label);
        tx.focus("rename-field", self.editor.keyboard_focus);
        tx.scroll_into_view("rename-field");
    }
    fn focus_group(&mut self, id: &str, tx: &mut Tx) {
        self.collapsed = false;
        if let Some(i) = self.prefs.group_index(id)
            && !self.show_group_header(&self.prefs.groups[i])
            && let Some(tile) = self.prefs.groups[i].items.first()
        {
            self.focus_tile(&tile.instance_id.clone(), tx);
            return;
        }
        let key = format!("group-{id}");
        tx.focus(&key, self.editor.keyboard_focus);
        tx.scroll_into_view(key);
    }
    fn reorder_group(&mut self, id: &str, to: usize, tx: &mut Tx) {
        let mut next = self.prefs.board.clone();
        if next.reorder_group(id, to).is_some() && self.commit(next, "Group moved", tx) {
            self.focus_group(id, tx);
        }
    }
    pub fn drag_group(&mut self, id: &str, d: &mut Drag, tx: &mut Tx) {
        if d.cancelled() {
            self.editor.group_drag = None;
            return;
        }
        if matches!(d.phase, Phase::Down)
            || self.editor.group_drag.is_none() && (d.dy.abs() < 5. || matches!(d.phase, Phase::Up))
        {
            return;
        }
        let Some(i) = self.prefs.group_index(id) else {
            return;
        };
        let [x, y] = d.window_point();
        let [vx, vy, vw, vh] = self.editor.viewport.get();
        let local = y - self.editor.root.get()[1];
        // Include newly revealed headings on the first drag frame too.
        self.editor.group_drag = Some((i, i));
        let sections = self.sections(self.cols());
        // Crossing the adjacent heading is enough, even for a very tall group.
        let to = sections
            .iter()
            .rev()
            .find(|r| local >= r.header - board::GAP)
            .map_or(0, |r| r.index);
        let slot = to + usize::from(to > i);
        if x < vx || x >= vx + vw || y < vy || y >= vy + vh {
            self.editor.group_drag = None;
        } else if matches!(d.phase, Phase::Up) {
            self.editor.group_drag = None;
            if to != i {
                self.reorder_group(id, to, tx);
            }
        } else {
            self.editor.group_drag = Some((i, slot));
            self.scroll_drag(y, tx);
        }
    }
    fn scroll_drag(&self, y: f32, tx: &mut Tx) {
        let [_, vy, _, vh] = self.editor.viewport.get();
        if y < vy + 26. || y > vy + vh - 26. {
            let [sx, sy] = self.editor.scroll.get();
            let step = if y < vy + 26. { -10. } else { 10. };
            tx.scroll_to_instant("home", sx, (sy + step).max(0.));
            tx.drag_repeat_next_frame()
        }
    }

    pub fn cols(&self) -> u16 {
        board::columns(self.editor.viewport.get()[2])
    }
    pub fn app_index(&self, key: &str) -> Option<usize> {
        self.apps.iter().position(|a| a.key == key)
    }
    pub fn title(&self, id: &str) -> String {
        if let Some(f) = self.prefs.folder(id) {
            return if f.label.is_empty() {
                "Folder".into()
            } else {
                f.label.clone()
            };
        }
        self.prefs
            .app(id)
            .and_then(|a| self.app_index(&a.key))
            .map(|i| self.apps[i].source.name.clone())
            .unwrap_or_default()
    }
    pub fn parent(&self, id: &str) -> Option<String> {
        self.prefs
            .child(id)
            .map(|((g, i), _)| self.prefs.groups[g].items[i].instance_id.clone())
    }
    fn focus_rects(&self, parent: Option<&str>) -> Vec<board::FocusRect> {
        let cols = self.cols();
        let mut rects = Vec::new();
        for r in self.sections(cols) {
            if let Some(id) = parent {
                if let Some(cut) = r.cut
                    && self.editor.open.as_deref() == Some(id)
                {
                    let top = r.top + f32::from(cut) * STEP + CONTENT;
                    for p in self.prefs.grid(Some(id), cols) {
                        rects.push(board::FocusRect::new(
                            &p,
                            top + f32::from(p.anchor.1) * STEP,
                        ));
                    }
                }
            } else {
                for p in &r.grid {
                    rects.push(board::FocusRect::new(p, r.y(p.anchor.1)));
                }
            }
        }
        rects.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
        rects
    }
    fn reset_axes(&mut self, id: &str) {
        let rects = self.focus_rects(self.parent(id).as_deref());
        let center = rects
            .iter()
            .find(|r| r.id == id)
            .map(board::FocusRect::center);
        self.editor.sticky_x = center.map(|c| c.0);
        self.editor.sticky_y = center.map(|c| c.1);
    }
    pub fn remember(&mut self, id: &str) {
        if self.editor.active.as_deref() != Some(id) {
            self.reset_axes(id);
        }
        self.editor.active = Some(id.into());
        self.selected = None;
        if let Some(parent) = self.parent(id)
            && let Some(f) = self.prefs.folder_mut(&parent)
            && f.last_focused_child.as_deref() != Some(id)
        {
            f.last_focused_child = Some(id.into());
            self.editor.focus_dirty = true;
        }
    }
    pub fn focus_tile(&mut self, id: &str, tx: &mut Tx) {
        if self.prefs.layout(id).is_none() {
            return;
        }
        if self.collapsed
            && !self
                .focus_rects(None)
                .iter()
                .any(|r| r.id == id || Some(&r.id) == self.editor.open.as_ref())
        {
            self.collapsed = false;
        }
        if self.editor.active.as_deref() == Some(id) {
            self.reset_axes(id);
        }
        self.remember(id);
        tx.focus(format!("tile-{id}"), self.editor.keyboard_focus);
        tx.scroll_into_view(format!("tile-{id}"));
    }
    pub fn enter_pins(&mut self, down: bool, tx: &mut Tx) -> bool {
        self.editor.keyboard_focus = true;
        if let Some(folder) = self.editor.open.clone() {
            self.open_folder(&folder, tx);
            return true;
        }
        let rects = self.focus_rects(None);
        let Some(p) = (if down { rects.first() } else { rects.last() }) else {
            return false;
        };
        self.focus_tile(&p.id, tx);
        true
    }
    fn arrow_tile(&mut self, id: &str, delta: (i16, i16), tx: &mut Tx) {
        let parent = if self.editor.editing && self.prefs.root(id).is_some() {
            None
        } else {
            self.editor.open.clone()
        };
        if parent.as_deref() == Some(id) {
            if delta.1 > 0 {
                self.open_folder(id, tx);
            }
            return;
        }
        let rects = self.focus_rects(parent.as_deref());
        let Some(from) = rects.iter().find(|p| p.id == id) else {
            return;
        };
        let vertical = delta.1 != 0;
        let (x, y) = from.center();
        let sticky = if vertical {
            self.editor.sticky_x.unwrap_or(x)
        } else {
            self.editor.sticky_y.unwrap_or(y)
        };
        if let Some(next) = from.neighbor(&rects, delta, sticky) {
            self.focus_tile(&next.id, tx);
            if vertical {
                self.editor.sticky_x = Some(sticky);
            } else {
                self.editor.sticky_y = Some(sticky);
            }
        } else if delta.1 < 0 {
            if let Some(folder) = parent {
                self.focus_tile(&folder, tx);
            } else {
                self.editor.active = None;
                self.selected = None;
                tx.focus("search", true);
                tx.scroll_to("home", 0., 0.);
            }
        } else if delta.1 > 0 && parent.is_none() {
            self.navigate_home(true, tx);
        }
    }
    pub fn restore(&mut self, tx: &mut Tx) {
        if self.home()
            && let Some(id) = self.editor.active.clone()
            && self.prefs.layout(&id).is_some()
        {
            self.focus_tile(&id, tx);
        } else {
            tx.focus("search", false)
        }
    }
    pub fn close_folder(&mut self, tx: &mut Tx) {
        self.editor.renaming = false;
        self.editor.editing_group = None;
        if let Some(id) = self.editor.open.take() {
            if self.editor.focus_dirty {
                self.save();
            }
            self.focus_tile(&id, tx);
            let [x, y] = self.editor.closed_scroll;
            tx.scroll_to_instant("home", x, y);
        }
    }
    pub fn open_folder(&mut self, id: &str, tx: &mut Tx) {
        let Some(f) = self.prefs.folder(id) else {
            return;
        };
        if self.editor.open.is_none() {
            self.editor.closed_scroll = self.editor.scroll.get()
        }
        self.editor.open = Some(id.into());
        self.editor.renaming = false;
        self.editor.editing_group = None;
        let child = f
            .last_focused_child
            .clone()
            .unwrap_or_else(|| f.children[0].instance_id.clone());
        self.focus_tile(&child, tx);
    }
    pub fn begin_rename(&mut self, id: &str, tx: &mut Tx) {
        if self.editor.open.as_deref() != Some(id) {
            self.open_folder(id, tx)
        }
        if let Some(f) = self.prefs.folder(id) {
            self.editor.renaming = true;
            self.editor.editing_group = None;
            self.editor.name_edit = TextEdit::new(&f.label);
            tx.focus("rename-field", self.editor.keyboard_focus);
            tx.scroll_into_view("rename-field");
        }
    }
    pub fn finish_rename(&mut self, tx: &mut Tx) {
        if !self.editor.renaming {
            return;
        }
        self.editor.renaming = false;
        let mut next = self.prefs.board.clone();
        let text = &self.editor.name_edit.text;
        if let Some(id) = self.editor.editing_group.take() {
            if next.rename_group(&id, text).is_some() {
                self.commit(next, "Group renamed", tx);
            }
            self.focus_group(&id, tx);
        } else if let Some(id) = self.editor.open.clone() {
            if next.rename(&id, text).is_some() {
                self.commit(next, "Folder renamed", tx);
            }
            self.open_folder(&id, tx);
        }
    }
    pub fn activate_tile(&mut self, id: &str, tx: &mut Tx) {
        self.activate_tile_mode(id, crate::launch_mode(tx.mods()), tx);
    }
    fn activate_tile_mode(&mut self, id: &str, mode: u8, tx: &mut Tx) {
        if self.editor.moving.is_some() {
            return;
        }
        if self.editor.editing {
            if !std::mem::take(&mut self.editor.suppress_click) {
                self.toggle_tile(id);
            }
            return;
        }
        if self.dimmed(id) {
            self.close_folder(tx);
            return;
        }
        if self.prefs.folder(id).is_some() {
            if self.editor.open.as_deref() == Some(id) {
                self.close_folder(tx)
            } else {
                self.open_folder(id, tx)
            }
        } else if let Some(i) = self.prefs.app(id).and_then(|a| self.app_index(&a.key)) {
            self.remember(id);
            if let Some(tile) = self.prefs.app(id)
                && let Some(view) = self.live.view(tile)
                && view.actions.contains(&adapters::TileAction::OpenWeb)
            {
                if !self.live.invoke(
                    &tile.adapter,
                    view.generation,
                    view.checked_at,
                    adapters::TileAction::OpenWeb,
                ) {
                    self.notice = Some("Tile changed · Try again".into());
                } else if self.editor.focus_dirty {
                    self.save();
                }
                return;
            }
            // The discontinued Mail and Calendar packages supply their artwork only.
            let i = if self.prefs.app(id).is_some_and(|a| {
                matches!(
                    a.adapter,
                    board::AdapterBinding::Mail(_) | board::AdapterBinding::Calendar(_)
                )
            }) && adapters::supported(&self.apps[i].source) != Some("Outlook")
            {
                if let Some(outlook) = self
                    .apps
                    .iter()
                    .position(|a| adapters::supported(&a.source) == Some("Outlook"))
                {
                    outlook
                } else {
                    self.notice =
                        Some("Outlook unavailable · confirm a web handoff in Live tile".into());
                    return;
                }
            } else {
                i
            };
            self.activate_mode(Hit::App(i), mode, tx);
        }
    }
    pub fn can_import(&self) -> bool {
        !self.loading
            && !self.partial
            && !self.prefs.damaged
            && !self.save_failed
            && !self.importing
            && self.editor.moving.is_none()
            && !self.editor.renaming
    }
    pub fn import_start(&mut self, tx: &mut Tx) {
        if !self.can_import() {
            return;
        }
        self.importing = true;
        self.notice = None;
        if self.private_test {
            let result = self
                .test_layout
                .take()
                .ok_or("Missing sample layout")
                .and_then(|json| import_start::parse_start_layout(&json));
            self.finish_import(result, tx);
        } else if !self.workers.as_mut().is_some_and(Workers::export_start) {
            self.finish_import(Err("Couldn’t start export"), tx);
        }
    }
    pub fn finish_import(&mut self, result: import_start::Layout, tx: &mut Tx) {
        self.importing = false;
        let pins = match result {
            Ok(pins) => pins,
            Err(error) => {
                self.notice = Some(error.into());
                return;
            }
        };
        if !self.can_import() || self.panel.is_some() {
            self.notice = Some("Finish editing and retry import".into());
            return;
        }
        let mut next = self.prefs.board.clone();
        let result = import_start::apply_import(&mut next, &self.apps, &pins);
        if !result.valid {
            self.notice = Some("No valid Start layout · Pins unchanged".into());
            return;
        }
        if next == self.prefs.board {
            self.notice = Some("Start pins already match".into());
            return;
        }
        let Some(old) = self.prefs.save_import(next) else {
            self.notice = Some("Couldn’t back up or save · Pins unchanged".into());
            return;
        };
        self.remember_layout(old);
        self.editor.open = None;
        self.editor.active = None;
        self.editor.search_scroll = None;
        if self.home() {
            tx.scroll_to_instant("home", 0., 0.);
            tx.focus("account", false);
        }
        self.notice = Some(format!(
            "Imported {} pins from Windows Start",
            result.imported
        ));
        tx.instant();
    }
    fn remember_layout(&mut self, old: BoardState) {
        self.live.picker = None;
        self.editor.history.push(History {
            layout: board::LayoutSnapshot::from_board(old),
            active: self.editor.active.clone(),
            open: self.editor.open.clone(),
        });
    }
    pub fn commit(&mut self, mut next: BoardState, notice: &'static str, tx: &mut Tx) -> bool {
        adapters::reconcile(&mut next, &self.apps);
        if self.prefs.damaged || !self.prefs.valid(&next) {
            self.notice = Some("Layout change rejected".into());
            return false;
        }
        if next != self.prefs.board {
            let old = std::mem::replace(&mut self.prefs.board, next);
            self.remember_layout(old);
            self.save();
        }
        if self
            .editor
            .open
            .as_ref()
            .is_some_and(|id| self.prefs.folder(id).is_none())
        {
            self.editor.open = None;
            self.editor.renaming = false
        }
        if self
            .editor
            .active
            .as_ref()
            .is_some_and(|id| self.prefs.layout(id).is_none())
        {
            self.editor.active = None
        }
        self.editor
            .selected_tiles
            .retain(|id| self.prefs.layout(id).is_some());
        self.notice = Some(notice.into());
        tx.animated();
        true
    }
    pub fn undo(&mut self, tx: &mut Tx) {
        let Some(old) = self.editor.history.pop() else {
            return;
        };
        old.layout.restore(&mut self.prefs.board);
        self.editor.editing_group = None;
        self.editor.selected_tiles.clear();
        self.editor.open = old.open;
        self.editor.active = old.active;
        self.editor.moving = None;
        self.editor.renaming = false;
        self.panel = None;
        self.notice = Some("Change undone".into());
        self.save();
        self.restore(tx);
        tx.animated();
    }
    pub fn pin(&mut self, i: usize, tx: &mut Tx) {
        if !self.can_pin(i) {
            return;
        }
        self.panel = None;
        self.editor.category = None;
        let key = &self.apps[i].key;
        if let Some(a) = self.prefs.pin_for(key) {
            let id = a.instance_id.clone();
            self.unpin(&id, tx);
        } else {
            let mut next = self.prefs.board.clone();
            next.columns = next.columns.max(self.cols());
            if let Some(id) = next.pin(key)
                && self.commit(next, "Pinned", tx)
                && self.home()
            {
                self.focus_tile(&id, tx)
            }
        }
        if !self.home() {
            tx.focus("search", false)
        }
    }
    fn unpin(&mut self, id: &str, tx: &mut Tx) {
        let mut next = self.prefs.board.clone();
        let fallback = if let Some(((g, i), j)) = next.child(id) {
            let children = next.groups[g].items[i].apps();
            children
                .get(j + 1)
                .or_else(|| j.checked_sub(1).map(|k| &children[k]))
                .map(|a| a.instance_id.clone())
        } else {
            None
        };
        let index = next
            .roots()
            .position(|p| p.instance_id == id || p.apps().iter().any(|a| a.instance_id == id))
            .unwrap_or(0);
        if next.unpin(id).is_some() && self.commit(next, "Unpinned", tx) {
            if self.home() || self.editor.active.is_none() {
                let id = fallback
                    .filter(|child| self.parent(child) == self.editor.open)
                    .or_else(|| {
                        self.prefs
                            .roots()
                            .nth(index)
                            .or_else(|| self.prefs.roots().next_back())
                            .map(|p| p.instance_id.clone())
                    });
                if !self.home() {
                    self.editor.active = id;
                    tx.focus("search", false)
                } else if let Some(id) = id {
                    self.focus_tile(&id, tx)
                } else {
                    tx.focus("search", false)
                }
            } else {
                tx.focus("search", false)
            }
        }
    }
    pub fn pointer_press(&mut self) {
        self.shell.hide_tooltip();
        self.editor.keyboard_focus = false;
        self.phone.focus = None;
        self.editor.active = None;
        if self.editor.moving.as_ref().is_some_and(|m| !m.drag) {
            self.editor.moving = None;
        }
    }
    pub fn dismiss(&mut self, tx: &mut Tx) {
        self.fly.palette = None;
        self.fly.sub = None;
        self.editor.setup = None;
        let panel = self.panel.take();
        if let Some((_, cmd)) = panel.as_ref().and_then(|p| p.choices.first()) {
            match cmd {
                Command::RenameGroup => {
                    if let Some(id) = panel.as_ref().and_then(|p| p.id.as_deref()) {
                        return self.focus_group(id, tx);
                    }
                }
                Command::View(_) => return tx.focus("view", false),
                Command::System(SystemAction::Phone(_))
                | Command::PhoneAction(..)
                | Command::RefreshPhone => return tx.focus("phone-more", false),
                _ => {}
            }
        }
        let tile = panel.is_some_and(|p| p.id.is_some());
        if tile {
            self.restore(tx)
        } else {
            tx.focus("search", false)
        }
    }
    fn menu(
        &mut self,
        id: Option<String>,
        title: String,
        choices: Vec<(String, Command)>,
        tx: &mut Tx,
    ) {
        if choices.is_empty() {
            return;
        }
        self.fly.palette = None;
        self.fly.sub = None;
        self.panel = Some(Panel { id, title, choices });
        self.action = 0;
        tx.focus("action-0", self.editor.keyboard_focus);
        tx.scroll_to_instant("choices", 0., 0.);
    }
    pub fn open_category(&mut self, name: &'static str, trigger: String, tx: &mut Tx) {
        self.editor.category = Some(Category { name, trigger });
        self.selected = None;
        tx.stop_scroll("home");
        tx.scroll_to_instant("category-apps", 0., 0.);
        tx.focus("category-back", false);
        tx.animated();
    }
    pub fn close_category(&mut self, tx: &mut Tx) {
        if let Some(category) = self.editor.category.take() {
            self.selected = None;
            tx.focus(category.trigger, false);
            tx.animated();
        }
    }
    pub fn open_jump(&mut self, from: char, tx: &mut Tx) {
        self.editor.jump = Some(Jump {
            from,
            letters: catalog::letter_index(&self.apps),
            scroll: self.editor.scroll.get(),
        });
        self.selected = None;
        tx.focus(format!("jump-{from}"), self.editor.keyboard_focus);
        tx.instant();
    }
    pub fn close_jump(&mut self, target: Option<char>, tx: &mut Tx) {
        let Some(jump) = self.editor.jump.as_ref() else {
            return;
        };
        if let Some(c) = target
            && !jump.letters.contains(&(c, true))
        {
            return;
        }
        let section = format!("all-section-{}", target.unwrap_or(jump.from));
        if target.is_some() {
            tx.scroll_key_to(&section, 0.);
        } else {
            tx.scroll_to_instant("home", jump.scroll[0], jump.scroll[1]);
        }
        self.editor.jump = None;
        tx.focus(section, target.is_some() && self.editor.keyboard_focus);
        tx.instant();
    }
    pub fn jump_key(&mut self, e: &KeyEvent, tx: &mut Tx) -> bool {
        let Some(jump) = self.editor.jump.as_ref() else {
            return false;
        };
        let current = tx
            .focused()
            .and_then(|k| k.strip_prefix("jump-")?.chars().next());
        match &e.key {
            Key::Escape | Key::BrowserBack => self.close_jump(None, tx),
            Key::Text(text) if !e.is_command_chord() => {
                if let Some(c) = text.chars().next() {
                    self.close_jump(Some(c.to_ascii_uppercase()), tx);
                }
            }
            Key::Enter if tx.focused() == Some("index-back") => self.close_jump(None, tx),
            Key::Enter => self.close_jump(current, tx),
            Key::Left | Key::Right | Key::Up | Key::Down | Key::Home | Key::End => {
                let letters = &jump.letters;
                let at = letters
                    .iter()
                    .position(|&(c, _)| Some(c) == current)
                    .unwrap_or(0);
                let len = letters.len() as isize;
                let (start, step) = match e.key {
                    Key::Home => (-1, 1),
                    Key::Down if current.is_none() => (-1, 1),
                    Key::End => (len, -1),
                    Key::Left => (at as isize, -1),
                    Key::Right => (at as isize, 1),
                    Key::Up => (at as isize, -4),
                    _ => (at as isize, 4),
                };
                let mut i = start + step;
                while (0..len).contains(&i) {
                    let (c, active) = letters[i as usize];
                    if active {
                        let key = format!("jump-{c}");
                        tx.focus(&key, self.editor.keyboard_focus);
                        tx.scroll_into_view(key);
                        return true;
                    }
                    i += step;
                }
                if e.key == Key::Up {
                    tx.focus("index-back", true);
                }
            }
            _ => return false,
        }
        true
    }
    pub fn view_menu(&mut self, rect: [f32; 4], tx: &mut Tx) {
        use board::AppView::*;
        let [x, y, w, h] = rect;
        let [_, vy, _, vh] = self.editor.viewport.get();
        let overflow = (y + h + 4. + 110. - (vy + vh)).max(0.);
        if overflow > 0. {
            let [sx, sy] = self.editor.scroll.get();
            tx.scroll_to_instant("home", sx, sy + overflow);
        }
        self.fly = Flyout {
            anchor: [x + w - 174., y + h + 4. - overflow],
            ..Default::default()
        };
        let choices = [Category, Grid, List]
            .into_iter()
            .map(|view| {
                let check = if view == self.prefs.app_view {
                    "✓ "
                } else {
                    ""
                };
                (format!("{check}{view:?}"), Command::View(view))
            })
            .collect();
        self.menu(None, "All apps view".into(), choices, tx);
    }
    pub fn bottom_menu(&mut self, kind: &str, x: f32, y: f32, tx: &mut Tx) {
        use Command::*;
        let power = |n| System(SystemAction::Power(n));
        let choices = match kind {
            "Power" => vec![
                ("Lock".into(), power(0)),
                ("Sleep".into(), power(1)),
                ("Shut down".into(), power(2)),
                ("Restart".into(), power(3)),
            ],
            "Phone Link" if self.phone.card.is_some() => self
                .phone
                .card
                .iter()
                .flat_map(|c| c.overflow_actions.iter())
                .enumerate()
                .map(|(i, a)| (a.title.clone(), PhoneAction(i, a.glyph, a.settings)))
                .chain([("Refresh".into(), RefreshPhone)])
                .collect(),
            "Phone Link" => vec![
                ("Open Phone Link".into(), System(SystemAction::Phone(0))),
                (
                    "Mobile device settings".into(),
                    System(SystemAction::Phone(3)),
                ),
                ("Refresh status".into(), RefreshPhone),
            ],
            "Start personalization" => vec![("Tile style".into(), Styles)],
            "Account" => vec![
                ("Account settings".into(), System(SystemAction::Settings(1))),
                ("Customize Start folders…".into(), Customize),
                ("Import Windows Start pins".into(), Import),
                ("Tile style".into(), Styles),
                ("Lock".into(), power(0)),
            ],
            _ => FOLDERS
                .iter()
                .enumerate()
                .map(|(i, (name, _))| ((*name).into(), ToggleFolder(i)))
                .collect(),
        };
        self.fly = Flyout {
            anchor: [x, y],
            above: kind != "Start personalization",
            ..Default::default()
        };
        self.menu(None, kind.into(), choices, tx);
    }
    pub fn actions(&mut self, hit: Hit, tx: &mut Tx) {
        let [x, y, w, _] =
            if tx.focused().and_then(Hit::from_focus).is_some() && self.selected != Some(hit) {
                self.focus_bounds.get()
            } else {
                self.fly_hit.get()
            };
        self.fly = Flyout {
            anchor: [x + w * 0.55, y + 12.],
            ..Default::default()
        };
        let (title, choices) = self.hit_choices(hit);
        self.selected = Some(hit);
        self.menu(None, title, choices, tx)
    }
    fn hit_choices(&self, hit: Hit) -> (String, Vec<(String, Command)>) {
        use Command::*;
        let mut choices = vec![("Open".into(), Launch(hit, false))];
        let title = match hit {
            Hit::App(i) => {
                let a = &self.apps[i];
                if matches!(a.source.kind, 0 | 1) {
                    choices.push(("Open file location".into(), Launch(hit, true)));
                }
                if self.can_pin(i) {
                    if let Some(pin) = self.prefs.pin_for(&a.key) {
                        choices.push(("Unpin from Start".into(), Pin(i)));
                        choices.push(("Locate on board".into(), Locate(pin.instance_id.clone())));
                    } else {
                        choices.push(("Pin to Start".into(), Pin(i)))
                    }
                }
                a.source.name.clone()
            }
            Hit::File(i) => {
                choices.push(("Open file location".into(), Launch(hit, true)));
                self.files[i].name().to_owned()
            }
            Hit::Setting(i) => search::SETTINGS[self.settings_hits[i].index].title.to_owned(),
            Hit::Command(i) => {
                choices[0].0 = "Run".into();
                choices.push(("Run as administrator".into(), RunAdmin(hit)));
                choices.push(("Run in terminal".into(), RunTerminal(hit)));
                choices.push(("Open file location".into(), Launch(hit, true)));
                self.command_hits[i].name.clone()
            }
            Hit::Quick(i) => match &self.quick_hits[i] {
                search::QuickHit::Calc { formatted, .. } => {
                    choices[0].0 = "Copy result".into();
                    format!("= {formatted}")
                }
                search::QuickHit::Path { display, .. } => {
                    choices.push(("Open file location".into(), Launch(hit, true)));
                    display.clone()
                }
                search::QuickHit::Run {
                    display,
                    resolved_path,
                    ..
                } => {
                    choices[0].0 = "Run".into();
                    choices.push(("Run as administrator".into(), RunAdmin(hit)));
                    choices.push(("Run in terminal".into(), RunTerminal(hit)));
                    if resolved_path.is_some() {
                        choices.push(("Open file location".into(), Launch(hit, true)));
                    }
                    display.clone()
                }
            },
        };
        (title, choices)
    }
    pub fn tile_menu(&mut self, id: &str, tx: &mut Tx) {
        use Command::*;
        if self.editor.moving.is_some() {
            return;
        }
        self.editor.renaming = false;
        self.editor.editing_group = None;
        self.remember(id);
        let folder = self.prefs.folder(id).is_some();
        let parent = self.parent(id);
        let [x, y, w, _] = if parent.is_some() {
            self.editor.children.get()
        } else {
            self.editor.root.get()
        };
        let cols = self.cols();
        let Some((p, top)) = (if let Some(parent) = &parent {
            self.prefs
                .grid(Some(parent), cols)
                .into_iter()
                .find(|p| p.instance_id == id)
                .map(|p| {
                    let top = STEP * f32::from(p.anchor.1);
                    (p, top)
                })
        } else {
            self.sections(cols).into_iter().find_map(|r| {
                let p = r.grid.iter().find(|p| p.instance_id == id)?;
                Some((p.clone(), r.y(p.anchor.1)))
            })
        }) else {
            return;
        };
        self.fly = Flyout {
            anchor: [
                x + board::inset(w) + STEP * f32::from(p.anchor.0 + p.size.units().0),
                y + top,
            ],
            ..Default::default()
        };
        if self.editor.editing && self.editor.selected_tiles.len() > 1 {
            let ids = &self.editor.selected_tiles;
            let mut bulk = vec![
                ("Resize selected".into(), Resize),
                ("Move to group".into(), Groups),
            ];
            if ids
                .iter()
                .all(|k| self.prefs.root(k).is_some() && self.prefs.app(k).is_some())
            {
                bulk.push(("Group into new folder".into(), GroupSelection));
            }
            if ids.iter().all(|id| self.prefs.folder(id).is_some()) {
                bulk.push(("Folder color".into(), FolderColors));
            }
            bulk.push((format!("Unpin selected ({})", ids.len()), UnpinSelection));
            bulk.push(("Done editing".into(), DoneEditing));
            self.menu(Some(ids[0].clone()), "Selected tiles".into(), bulk, tx);
            return;
        }
        let mut choices = Vec::new();
        if folder {
            choices.push(("Open folder".into(), Open));
            choices.push(("Rename".into(), Rename));
            choices.push(("Ungroup folder".into(), Ungroup));
            if !self.editor.editing {
                choices.push(("Unpin folder".into(), Unpin));
            }
            choices.push(("Resize".into(), Resize));
            choices.push(("Folder color".into(), FolderColors));
            choices.push(("Organize".into(), Organize));
            if self.editor.editing {
                choices.push(("Unpin folder".into(), Unpin));
                choices.push(("Done editing".into(), DoneEditing));
            } else {
                choices.push(("Edit layout".into(), EditLayout));
            }
        } else {
            if !self.editor.editing {
                choices.push(("Open".into(), Open));
                if let Some(i) = self.prefs.app(id).and_then(|a| self.app_index(&a.key))
                    && matches!(self.apps[i].source.kind, 0 | 1)
                {
                    choices.push(("Open file location".into(), Launch(Hit::App(i), true)));
                }
                choices.push(("Unpin from Start".into(), Unpin));
            }
            choices.push(("Resize".into(), Resize));
            if !self.live.locked && self.live_provider(id).is_some() {
                choices.push(("Live tile".into(), Live));
            }
            choices.push(("Appearance".into(), Styles));
            choices.push(("Organize".into(), Organize));
            if self.editor.editing {
                choices.push(("Unpin from Start".into(), Unpin));
                choices.push(("Done editing".into(), DoneEditing));
            } else {
                choices.push(("Edit layout".into(), EditLayout));
            }
        }
        self.menu(Some(id.into()), self.title(id), choices, tx)
    }
    pub fn has_other(&self, id: &str) -> bool {
        self.prefs
            .roots()
            .any(|p| matches!(p, BoardItem::App(_)) && p.instance_id != id)
    }
    pub fn cascade(&mut self, n: usize, focus: bool, tx: &mut Tx) {
        let Some(panel) = &self.panel else { return };
        let Some((_, cmd)) = panel.choices.get(n) else {
            return;
        };
        if self.action != n || !cmd.cascades() {
            self.fly.palette = None;
        }
        if !cmd.cascades() {
            self.fly.sub = None;
            return;
        }
        if self.action != n || self.fly.sub.is_none() {
            let id = panel.id.clone().unwrap_or_default();
            let cmd = cmd.clone();
            let root = self.panel.take();
            self.run_command(&id, cmd, tx);
            self.fly.sub = self.panel.take();
            self.panel = root;
            self.action = n;
            self.fly.index = 0;
        }
        if focus {
            tx.focus("sub-0", self.editor.keyboard_focus)
        } else {
            tx.focus(format!("action-{n}"), false)
        }
    }
    pub fn palette(&mut self, focus: bool, tx: &mut Tx) {
        if self.fly.palette.is_none() {
            let mut choices = vec![("Windows accent".to_owned(), Acc(None))];
            use Command::AccentColor as Acc;
            use board::FolderColor::*;
            choices.extend(
                [
                    Blue, Teal, Green, Amber, Red, Purple, Magenta, Slate, Charcoal,
                ]
                .into_iter()
                .map(|c| (format!("{c:?}"), Acc(c.rgb()))),
            );
            for (name, cmd) in &mut choices {
                if *cmd == Acc(self.prefs.tile_accent) {
                    name.insert_str(0, "✓  ")
                }
            }
            self.fly.palette = Some(Panel {
                title: "Accent color".into(),
                choices,
                id: None,
            });
            self.fly.swatch = 0;
        }
        if focus {
            tx.focus("swatch-0", self.editor.keyboard_focus);
        }
    }
    pub fn perform_swatch(&mut self, n: usize, tx: &mut Tx) {
        if let Some((_, cmd)) = self
            .fly
            .palette
            .take()
            .and_then(|p| p.choices.into_iter().nth(n))
        {
            self.fly.sub = None;
            self.panel = None;
            self.run_command("", cmd, tx);
        }
    }
    pub fn perform_sub(&mut self, n: usize, tx: &mut Tx) {
        if matches!(
            self.fly.sub.as_ref().and_then(|p| p.choices.get(n)),
            Some((_, Command::Accents))
        ) {
            self.fly.index = n;
            self.palette(true, tx);
            return;
        }
        self.fly.palette = None;
        let Some(p) = self.fly.sub.take() else { return };
        if let Some((_, cmd)) = p.choices.get(n) {
            self.panel = None;
            self.run_command(p.id.as_deref().unwrap_or(""), cmd.clone(), tx)
        }
    }
    pub fn perform(&mut self, n: usize, tx: &mut Tx) {
        if let Some((_, cmd)) = self.panel.as_ref().and_then(|p| p.choices.get(n)) {
            if cmd.cascades() {
                self.cascade(n, true, tx);
                return;
            }
            if let Command::ToggleFolder(i) = *cmd {
                self.prefs.bottom_folders[i] = !self.prefs.bottom_folders[i];
                self.save();
                self.action = i;
                tx.focus(format!("action-{i}"), self.editor.keyboard_focus);
                return;
            }
        }
        self.fly.sub = None;
        let Some(panel) = self.panel.take() else {
            return;
        };
        let Some((_, cmd)) = panel.choices.get(n) else {
            return;
        };
        self.run_command(panel.id.as_deref().unwrap_or(""), cmd.clone(), tx)
    }
    pub fn run_command(&mut self, id: &str, cmd: Command, tx: &mut Tx) {
        use Command::*;
        let mut next = self.prefs.board.clone();
        let sub = |s: &mut Self, title: &str, choices, tx: &mut Tx| {
            s.menu(Some(id.to_owned()), title.into(), choices, tx)
        };
        let check = |yes| if yes { "✓  " } else { "     " };
        let bulk = self.editor.editing
            && self.editor.selected_tiles.len() > 1
            && self.editor.selected_tiles.iter().any(|k| k == id);
        match cmd {
            FolderColors => {
                let ids = if bulk {
                    self.editor.selected_tiles.clone()
                } else {
                    vec![id.to_owned()]
                };
                let choices = board::FolderColor::ALL
                    .into_iter()
                    .map(|color| {
                        let active = ids
                            .iter()
                            .all(|id| next.folder(id).is_some_and(|f| f.color == color));
                        (format!("{}{color:?}", check(active)), ColorFolder(color))
                    })
                    .collect();
                sub(self, "Folder color", choices, tx);
            }
            ColorFolder(color) => {
                let ids = if bulk {
                    self.editor.selected_tiles.clone()
                } else {
                    vec![id.to_owned()]
                };
                for key in ids {
                    let Some(f) = next.folder_mut(&key) else {
                        return;
                    };
                    f.color = color;
                }
                if next != self.prefs.board {
                    self.commit(next, "Folder color changed", tx);
                }
                self.focus_tile(id, tx);
            }
            Styles => {
                use board::TileStyle::*;
                let mut choices = Vec::new();
                if let Some(a) = next.app(id) {
                    for v in [TileSurface::Accent, TileSurface::Light] {
                        choices.push((
                            format!(
                                "{}{}",
                                check(v == a.surface),
                                if v == TileSurface::Accent {
                                    "App color"
                                } else {
                                    "Light surface"
                                }
                            ),
                            Paint(v),
                        ));
                    }
                }
                choices.extend(
                    [
                        (IconColor, "Icon colors"),
                        (Accent, "Single accent color"),
                        (Transparent, "Transparent"),
                        (BackgroundImage, "Background image (WP 8.1)"),
                    ]
                    .into_iter()
                    .map(|(style, name)| {
                        (
                            format!("{}{name}", check(self.prefs.tile_style == style)),
                            Style(style),
                        )
                    }),
                );
                choices.extend([
                    ("Accent color".into(), Accents),
                    ("Choose background image…".into(), PickBackground),
                    ("Reset to default image".into(), ResetBackground),
                ]);
                sub(
                    self,
                    if next.app(id).is_some() {
                        "Appearance"
                    } else {
                        "Tile style"
                    },
                    choices,
                    tx,
                );
            }
            Organize => {
                let folder = next.folder(id).is_some();
                let parent = self.parent(id);
                let mut choices = vec![
                    ("Move to front".into(), Front),
                    ("Move with keyboard".into(), Move),
                ];
                for (i, g) in next.groups.iter().enumerate() {
                    let name = if g.label.is_empty() {
                        format!("Group {}", i + 1)
                    } else {
                        g.label.clone()
                    };
                    choices.push((
                        format!(
                            "{}{name}",
                            check(next.root(id).is_some_and(|(gi, _)| gi == i))
                        ),
                        ToGroup(g.id.clone()),
                    ));
                }
                choices.push(("New group".into(), NewGroup));
                if folder {
                    choices.push(("Add existing pin…".into(), Add));
                } else if parent.is_some() {
                    choices.push(("Move out of folder".into(), Out));
                } else {
                    if self.has_other(id) {
                        choices.push(("New folder with…".into(), New));
                    }
                    for item in next.roots() {
                        if let BoardItem::Folder(f) = item
                            && f.instance_id != id
                        {
                            let title = self.title(&f.instance_id);
                            choices.push((
                                format!("Move to {title}"),
                                Into(f.instance_id.clone()),
                            ));
                        }
                    }
                }
                sub(self, "Organize", choices, tx);
            }
            Accents => self.palette(true, tx),
            PickBackground => {
                self.load_background(true);
                self.restore(tx);
            }
            Style(_) | AccentColor(_) | ResetBackground => {
                match cmd {
                    Style(style) => self.prefs.tile_style = style,
                    AccentColor(accent) => {
                        self.prefs.tile_accent = accent;
                        self.prefs.tile_style = board::TileStyle::Accent;
                        self.system_accent = background::accent();
                    }
                    ResetBackground => {
                        self.prefs.tile_image = None;
                        self.background = Default::default();
                        self.prefs.tile_style = board::TileStyle::BackgroundImage;
                    }
                    _ => unreachable!(),
                }
                self.save();
                self.restore(tx);
            }
            EditLayout => {
                self.set_editing(true);
                if self.prefs.layout(id).is_some() {
                    self.toggle_tile(id);
                    self.focus_tile(id, tx);
                } else {
                    self.focus_group(id, tx);
                }
            }
            DoneEditing => {
                self.set_editing(false);
                self.restore(tx);
            }
            GroupSelection | UnpinSelection | Size(_) | ToGroup(_) | NewGroup if bulk => {
                self.bulk_action(cmd, tx);
            }
            GroupSelection | UnpinSelection => {}
            Groups => {
                let mut choices: Vec<_> = next
                    .groups
                    .iter()
                    .enumerate()
                    .map(|(i, g)| {
                        let name = if g.label.is_empty() {
                            format!("Group {}", i + 1)
                        } else {
                            g.label.clone()
                        };
                        (
                            format!(
                                "{}{name}",
                                check(next.root(id).is_some_and(|(g, _)| g == i))
                            ),
                            ToGroup(g.id.clone()),
                        )
                    })
                    .collect();
                choices.push(("New group".into(), NewGroup));
                sub(self, "Move to group", choices, tx)
            }
            ToGroup(group) => {
                if next.root(id).map(|p| p.0) == next.group_index(&group) {
                    self.restore(tx);
                    return;
                }
                if next.move_to_group(id, &group).is_some()
                    && self.commit(next, "Moved to group", tx)
                {
                    self.editor.open = None;
                    self.focus_tile(id, tx);
                }
            }
            NewGroup => {
                if let Some(i) = next.owner(id) {
                    self.create_group(id, i + 1, tx);
                }
            }
            RenameGroup => self.edit_group(id, tx),
            ShiftGroup(by) => {
                if let Some(to) = next
                    .group_index(id)
                    .and_then(|i| i.checked_add_signed(by as isize))
                {
                    self.reorder_group(id, to, tx)
                }
            }
            NewBelow => {
                let choices = next
                    .roots()
                    .map(|item| {
                        (
                            self.title(&item.instance_id),
                            SplitWith(item.instance_id.clone()),
                        )
                    })
                    .collect();
                sub(self, "Choose first tile", choices, tx)
            }
            SplitWith(tile) => {
                if let Some(i) = next.group_index(id) {
                    self.create_group(&tile, i + 1, tx);
                }
            }
            MergeAbove => {
                if let Some(dest) = next.merge_above(id)
                    && self.commit(next, "Groups merged", tx)
                {
                    self.focus_group(&dest, tx);
                }
            }
            Front => {
                if let Some(size) = next.layout(id).map(|p| p.size)
                    && next.position(id, (0, 0), size).is_some()
                    && self.commit(next, "Moved to front", tx)
                {
                    self.focus_tile(id, tx)
                }
            }
            System(a) => {
                self.system(a);
                tx.focus("search", false)
            }
            Customize => {
                self.bottom_menu("Start folders", self.fly.anchor[0], self.fly.anchor[1], tx)
            }
            Import => self.import_start(tx),
            View(mode) => {
                self.prefs.app_view = mode;
                self.editor.category = None;
                self.selected = None;
                self.save();
                tx.focus("view", false);
                tx.instant();
            }
            PhoneAction(i, ..) => {
                self.open_phone(phone_card::Link::Overflow(i));
                tx.focus("phone-more", false)
            }
            RefreshPhone => {
                if self.private_test {
                    self.fold = fold::Feed::mock()
                } else if self.interactive {
                    self.refresh_phone();
                    self.fold.refresh(tx)
                }
                tx.focus("phone-more", false)
            }
            ToggleFolder(_) => {}
            Setup(step) => self.step(id, step, tx),
            Live | ToggleLive | PickPhotos | Still | Rotate | Disconnect | RetryLive => {
                self.configure(id, cmd, tx)
            }
            Launch(hit, location) => self.activate(hit, location, tx),
            RunAdmin(hit) => self.activate_mode(hit, 2, tx),
            RunTerminal(hit) => self.activate_mode(hit, 3, tx),
            Pin(i) => self.pin(i, tx),
            Locate(id) => {
                self.editor.category = None;
                self.field.clear();
                self.collapsed = false;
                self.refresh(tx);
                if let Some(parent) = self.parent(&id) {
                    self.open_folder(&parent, tx)
                } else {
                    self.editor.open = None
                }
                self.focus_tile(&id, tx)
            }
            Open => {
                if next.folder(id).is_some() {
                    self.open_folder(id, tx)
                } else {
                    self.activate_tile(id, tx)
                }
            }
            Rename => self.begin_rename(id, tx),
            Move => self.start_move(id, false, tx),
            Resize => {
                if let Some(p) = next.layout(id) {
                    sub(
                        self,
                        "Resize",
                        TileSize::ALL
                            .into_iter()
                            .filter(|size| {
                                matches!(size, TileSize::Small | TileSize::Medium)
                                    || if bulk {
                                        self.editor
                                            .selected_tiles
                                            .iter()
                                            .any(|k| next.can_expand(k, &self.apps))
                                    } else {
                                        next.can_expand(id, &self.apps)
                                    }
                            })
                            .map(|size| {
                                (
                                    format!(
                                        "{}{}",
                                        check(
                                            size == p.size
                                                && (!bulk
                                                    || self.editor.selected_tiles.iter().all(
                                                        |k| next
                                                            .layout(k)
                                                            .is_some_and(|q| q.size == size)
                                                    ))
                                        ),
                                        size.caption()
                                    ),
                                    Size(size),
                                )
                            })
                            .collect(),
                        tx,
                    )
                }
            }
            Size(size) => {
                if matches!(size, TileSize::Wide | TileSize::Large)
                    && !next.can_expand(id, &self.apps)
                {
                    return;
                }
                if next.resize(id, size, &self.apps).is_some() {
                    self.commit(
                        next,
                        match size {
                            TileSize::Small => "Resized to Small",
                            TileSize::Medium => "Resized to Medium",
                            TileSize::Wide => "Resized to Wide",
                            TileSize::Large => "Resized to Large",
                        },
                        tx,
                    );
                    self.focus_tile(id, tx)
                }
            }
            Paint(v) => {
                if next.surface(id, v).is_some() {
                    self.commit(next, "Surface changed", tx);
                    self.focus_tile(id, tx)
                }
            }
            New | Add => {
                let choices = next
                    .roots()
                    .filter(|p| p.instance_id != id && matches!(p, BoardItem::App(_)))
                    .map(|p| {
                        let target = p.instance_id.clone();
                        (
                            self.title(&target),
                            if cmd == New {
                                Pair(target)
                            } else {
                                Choose(target)
                            },
                        )
                    })
                    .collect();
                sub(
                    self,
                    if cmd == New {
                        "New folder with"
                    } else {
                        "Add existing pin"
                    },
                    choices,
                    tx,
                )
            }
            Pair(target) => {
                if let Some(folder) = next.create(id, &target)
                    && self.commit(next, "Folder created", tx)
                {
                    self.begin_rename(&folder, tx)
                }
            }
            Into(folder) => {
                if let Some(count) = next.folder(&folder).map(|f| f.children.len()) {
                    self.run_command(id, Insert(id.into(), folder, count), tx)
                }
            }
            Choose(_) => {
                let (app, folder) = match cmd {
                    Choose(a) => (a, id.to_owned()),
                    _ => unreachable!(),
                };
                if let Some(f) = next.folder(&folder) {
                    let count = f.children.len();
                    sub(
                        self,
                        "Choose position",
                        (0..=count)
                            .map(|i| {
                                (
                                    if i == count {
                                        "At end".into()
                                    } else {
                                        format!("Position {}", i + 1)
                                    },
                                    Insert(app.clone(), folder.clone(), i),
                                )
                            })
                            .collect(),
                        tx,
                    )
                }
            }
            Insert(app, folder, i) => {
                if next.add(&app, &folder, i).is_some() && self.commit(next, "Added to folder", tx)
                {
                    if self.editor.open.as_ref() == Some(&folder) {
                        self.focus_tile(&app, tx)
                    } else {
                        self.focus_tile(&folder, tx)
                    }
                }
            }
            Out => {
                if next.move_out(id, None).is_some() && self.commit(next, "Moved to board", tx) {
                    self.focus_tile(id, tx)
                }
            }
            Ungroup => {
                if let Some(f) = next.folder(id) {
                    sub(
                        self,
                        "Ungroup folder",
                        vec![(
                            format!("Restore {} apps to the board", f.children.len()),
                            Confirm,
                        )],
                        tx,
                    )
                }
            }
            Confirm => {
                if let Some(first) = next.ungroup(id)
                    && self.commit(next, "Folder ungrouped", tx)
                {
                    self.focus_tile(&first, tx)
                }
            }
            Unpin => self.unpin(id, tx),
        }
    }

    fn bulk_action(&mut self, cmd: Command, tx: &mut Tx) {
        let ids = &self.editor.selected_tiles;
        let Some(first) = ids.first() else { return };
        let mut next = self.prefs.board.clone();
        let cols = self.cols();
        let Some(group) = next.owner(first) else {
            return;
        };
        let parent = self.parent(first);
        let grid = if parent.is_some() {
            next.grid(parent.as_deref(), cols)
        } else {
            next.groups[group].grid(cols)
        };
        let Some(block) = board::Block::from_grid(&grid, ids) else {
            return;
        };
        let mut focus = Some(first.clone());
        let mut close = false;
        let result = (|| -> Option<&'static str> {
            match cmd {
                Command::Size(size) => {
                    for p in &block.cells {
                        let id = &p.instance_id;
                        next.resize(id, size, &self.apps)?;
                    }
                    Some("Selection resized")
                }
                Command::ToGroup(ref target) => {
                    let dest = next.group_index(target)?;
                    if dest != group || parent.is_some() {
                        let bottom = rows(&next.groups[dest].grid(cols));
                        next.shift_block_to(&block, None, dest, (0, bottom), cols)?;
                    }
                    close = true;
                    Some("Moved to group")
                }
                Command::NewGroup => {
                    next.new_block_group(&block, group + 1, 0, cols)?;
                    close = true;
                    Some("Group created")
                }
                Command::GroupSelection => {
                    let folder = next.create(
                        &block.cells.get(1)?.instance_id,
                        &block.cells[0].instance_id,
                    )?;
                    for (i, p) in block.cells.iter().enumerate().skip(2) {
                        next.add(&p.instance_id, &folder, i)?;
                    }
                    focus = Some(folder);
                    close = true;
                    Some("Folder created")
                }
                Command::UnpinSelection => {
                    for id in ids {
                        next.unpin(id)?;
                    }
                    focus = None;
                    Some("Selection unpinned")
                }
                _ => None,
            }
        })();
        if let Some(message) = result
            && self.commit(next, message, tx)
        {
            if close {
                self.editor.open = None;
            }
            if let Some(id) = focus {
                if cmd == Command::GroupSelection {
                    self.editor.selected_tiles = vec![id.clone()];
                }
                self.focus_tile(&id, tx);
            } else {
                self.restore(tx);
            }
        }
    }
    fn create_group(&mut self, id: &str, slot: usize, tx: &mut Tx) {
        let mut next = self.prefs.board.clone();
        if let Some(group) = next.new_group(id, slot)
            && self.commit(next, "Group created", tx)
        {
            self.edit_group(&group, tx)
        }
    }
    pub fn start_move(&mut self, id: &str, drag: bool, tx: &mut Tx) {
        let parent = self.parent(id);
        let Some(group) = self.prefs.owner(id) else {
            return;
        };
        let cols = self.cols();
        let origin_sections = self.sections(cols);
        let origin_children = self
            .editor
            .open
            .as_deref()
            .map(|id| self.prefs.grid(Some(id), cols))
            .unwrap_or_default();
        let grid = if parent.is_some() {
            &origin_children
        } else if let Some(section) = origin_sections.get(group) {
            &section.grid
        } else {
            return;
        };
        let single = [id.to_owned()];
        let ids = if self.editor.editing && self.editor.selected_tiles.contains(&single[0]) {
            self.editor.selected_tiles.as_slice()
        } else {
            &single
        };
        let Some(block) = board::Block::from_grid(grid, ids) else {
            return;
        };
        if let Some(p) = grid.iter().find(|p| p.instance_id == id) {
            self.editor.moving = Some(Move {
                id: id.into(),
                point: block.origin,
                origin: block.origin,
                block,
                before: self.prefs.board.clone(),
                group,
                insert: None,
                cursor: [0.; 2],
                grab: [0.; 2],
                cols,
                preview: None,
                size: p.size,
                origin_sections,
                origin_children,
                parent,
                hover: None,
                combine: None,
                index: None,
                drag,
                valid: true,
            });
            if !drag {
                self.focus_tile(id, tx)
            }
        }
    }
    fn shifted(&self, m: &Move) -> Option<BoardState> {
        if !m.valid
            || m.hover.is_some()
            || m.insert.is_some()
            || m.point == m.origin
                && m.parent == self.parent(&m.id)
                && m.before.owner(&m.id) == Some(m.group)
        {
            return None;
        }
        let mut next = m.before.clone();
        next.shift_block_to(&m.block, m.parent.as_deref(), m.group, m.point, m.cols)?;
        Some(next)
    }
    pub fn commit_move(&mut self, tx: &mut Tx) {
        let Some(m) = self.editor.moving.take() else {
            return;
        };
        if !m.valid || m.cols != self.cols() || m.before.groups != self.prefs.groups {
            tx.animated();
            self.restore(tx);
            return;
        }
        let mut next = self.prefs.board.clone();
        if let Some(slot) = m.insert {
            if let Some(group) = next.new_block_group(&m.block, slot, m.point.0, m.cols)
                && self.commit(next, "Group created", tx)
            {
                self.editor.open = None;
                self.edit_group(&group, tx);
            }
            return;
        }
        if let Some((target, _)) = m.hover {
            if let Some(folder) = next.folder(&target) {
                let n = folder.children.len();
                for (i, p) in m.block.cells.iter().enumerate() {
                    if next.add(&p.instance_id, &target, n + i).is_none() {
                        return;
                    }
                }
                if self.commit(next, "Added to folder", tx) {
                    self.editor.selected_tiles.clear();
                    self.focus_tile(&target, tx);
                }
            } else if let Some(folder) = next.create(&m.id, &target)
                && self.commit(next, "Folder created", tx)
            {
                self.editor.selected_tiles.clear();
                self.begin_rename(&folder, tx);
            }
            return;
        }
        if let Some(i) = m.index {
            if next.reorder(&m.id, i).is_none() {
                return;
            }
        } else if let Some(candidate) = m.preview.as_ref().cloned().or_else(|| self.shifted(&m)) {
            next.columns = candidate.columns;
            next.groups = candidate.groups;
            next.recovery = candidate.recovery;
        } else {
            tx.animated();
            self.restore(tx);
            return;
        }
        if self.commit(next, "Moved", tx) {
            self.focus_tile(&m.id, tx);
        }
    }
    pub fn drag(&mut self, id: &str, d: &mut Drag, tx: &mut Tx) {
        self.editor.keyboard_focus = false;
        if d.cancelled() {
            self.editor.moving = None;
            self.editor.hold_start = None;
            self.editor.suppress_click = false;
            tx.animated();
            return;
        }
        if d.phase == Phase::Down {
            // A press on an already focused tile may not send another focus event.
            if self.editor.editing {
                self.remember(id);
            }
            self.reset_axes(id);
            self.editor.suppress_click = false;
            d.set_data_xy([d.x.clamp(0., d.w), d.y.clamp(0., d.h)]);
            if !self.editor.editing {
                self.editor.hold_start = Some(d.time());
                tx.drag_repeat_after(Duration::from_millis(350));
            }
            return;
        }
        let travel = d.dx.hypot(d.dy);
        if !self.editor.editing {
            let Some(start) = self.editor.hold_start else {
                return;
            };
            let remaining = 0.350 - (d.time() - start);
            if remaining > 0.00001 {
                if travel >= 5. || d.phase == Phase::Up {
                    self.editor.hold_start = None;
                } else {
                    tx.drag_repeat_after(Duration::from_secs_f64(remaining));
                }
                return;
            }
            self.set_editing(true);
            self.toggle_tile(id);
            self.editor.suppress_click = true;
        }
        if self.editor.moving.as_ref().is_some_and(|m| !m.drag) {
            return;
        }
        if self.editor.moving.is_none() {
            if travel < 5. || d.phase == Phase::Up {
                return;
            }
            if !self.editor.selected_tiles.iter().any(|k| k == id) {
                self.editor.selected_tiles = vec![id.into()];
            }
            self.editor.suppress_click = false;
            self.start_move(id, true, tx);
        }
        let Some(mut m) = self.editor.moving.take() else {
            return;
        };
        let previous = (
            m.parent.clone(),
            m.group,
            m.point,
            m.valid,
            m.insert,
            m.hover.is_some(),
        );
        m.cursor = d.window_point();
        let Some(gripped) = m.block.cells.iter().find(|p| p.instance_id == id) else {
            return;
        };
        let [gx, gy] = d.data_xy();
        m.grab = [
            gx + STEP * f32::from(gripped.anchor.0),
            gy + STEP * f32::from(gripped.anchor.1),
        ];
        let [x, y] = m.cursor;
        let [vx, vy, vw, vh] = self.editor.viewport.get();
        let inside = (vx..vx + vw).contains(&x) && (vy..vy + vh).contains(&y);
        // Hit-test only the original sections. Scrolling changes their window
        // translation, but reflow cannot move a folder target or a tray boundary.
        let [left, top, width, _] = self.editor.root.get();
        let local = y - top;
        let x0 = x - left - board::inset(width);
        let sections = &m.origin_sections;
        m.valid =
            inside && (left..left + width).contains(&x) && local >= 0. && self.cols() == m.cols;
        m.insert = None;
        m.parent = None;
        m.combine = None;
        let mut center = None;
        let apps = m
            .block
            .cells
            .iter()
            .all(|p| m.before.app(&p.instance_id).is_some());
        if let Some(r) = sections
            .iter()
            .find(|r| local >= r.header && local < r.bottom)
        {
            m.group = r.index;
            let mut y0 = r.local_y(local);
            if let Some(cut) = r.cut {
                let tray = r.top + STEP * f32::from(cut);
                if (tray..tray + r.tray).contains(&local) {
                    y0 = local - tray - CONTENT;
                    m.valid &= y0 >= 0. && (0. ..board::span_px(m.cols)).contains(&x0) && apps;
                    m.parent = self.editor.open.clone();
                }
            }
            if m.valid {
                let last = (previous.3
                    && previous.4.is_none()
                    && previous.0 == m.parent
                    && previous.1 == m.group)
                    .then_some(previous.2);
                m.point = snap(m.block.span, m.cols, [x0 - m.grab[0], y0 - m.grab[1]], last);
                if m.parent.is_none() && apps && m.before.root(id).is_some() {
                    for p in &r.grid {
                        let key = &p.instance_id;
                        if m.block.contains(key)
                            || self.editor.open.as_ref() == Some(key)
                            || m.block.cells.len() > 1 && m.before.folder(key).is_none()
                        {
                            continue;
                        }
                        let (w, h) = p.size.pixels();
                        let dx = x0 - f32::from(p.anchor.0) * STEP;
                        let dy = y0 - f32::from(p.anchor.1) * STEP;
                        if (dx / w - 0.5).abs() < 0.28 && (dy / h - 0.5).abs() < 0.28 {
                            center = Some(key.clone());
                            break;
                        }
                    }
                }
            }
        } else if m.valid
            && let Some(r) = sections.iter().rev().find(|r| {
                local >= r.bottom
                    && local
                        < r.bottom
                            + if r.index + 1 == sections.len() {
                                2. * STEP
                            } else {
                                GROUP_GAP
                            }
            })
        {
            m.insert = Some(r.index + 1);
            m.point = snap(m.block.span, m.cols, [x0 - m.grab[0], 0.], None);
        } else {
            m.valid = false;
        }
        if let Some(target) = center {
            let since = m
                .hover
                .take()
                .filter(|(k, _)| *k == target)
                .map_or(d.time(), |v| v.1);
            let remaining = 0.220 - (d.time() - since);
            if remaining <= 0.00001 {
                m.combine = Some(target.clone());
            } else {
                tx.drag_repeat_after(Duration::from_secs_f64(remaining));
            }
            m.hover = Some((target, since));
        } else {
            m.hover = None;
        }
        if previous
            != (
                m.parent.clone(),
                m.group,
                m.point,
                m.valid,
                m.insert,
                m.hover.is_some(),
            )
        {
            m.preview = self.shifted(&m);
            tx.animated();
        }
        if d.phase == Phase::Move && inside {
            self.scroll_drag(y, tx);
        }
        self.editor.moving = Some(m);
        if d.phase == Phase::Up {
            self.commit_move(tx);
        }
    }
    pub fn edit_key(&mut self, e: &KeyEvent, tx: &mut Tx) -> Option<bool> {
        if let Some(panel) = &self.panel {
            if let Some(palette) = &self.fly.palette {
                let len = palette.choices.len();
                match e.key {
                    Key::Left | Key::Escape => {
                        self.fly.palette = None;
                        tx.focus(format!("sub-{}", self.fly.index), true);
                        return Some(true);
                    }
                    Key::Down | Key::Tab => self.fly.swatch = (self.fly.swatch + 1) % len,
                    Key::Up => self.fly.swatch = (self.fly.swatch + len - 1) % len,
                    Key::Home => self.fly.swatch = 0,
                    Key::End => self.fly.swatch = len - 1,
                    Key::Enter => {
                        self.perform_swatch(self.fly.swatch, tx);
                        return Some(true);
                    }
                    _ => return Some(false),
                }
                let key = format!("swatch-{}", self.fly.swatch);
                tx.focus(&key, true);
                tx.scroll_into_view(key);
                return Some(true);
            }
            if let Some(sub) = &self.fly.sub {
                let len = sub.choices.len();
                match e.key {
                    Key::Left | Key::Escape => {
                        self.fly.sub = None;
                        tx.focus(format!("action-{}", self.action), true);
                        return Some(true);
                    }
                    Key::Down | Key::Tab => self.fly.index = (self.fly.index + 1) % len,
                    Key::Up => self.fly.index = (self.fly.index + len - 1) % len,
                    Key::Home => self.fly.index = 0,
                    Key::End => self.fly.index = len - 1,
                    Key::Right => {
                        if matches!(sub.choices[self.fly.index].1, Command::Accents) {
                            self.palette(true, tx);
                        }
                        return Some(true);
                    }
                    Key::Enter => {
                        self.perform_sub(self.fly.index, tx);
                        return Some(true);
                    }
                    _ => return Some(false),
                }
                let key = format!("sub-{}", self.fly.index);
                tx.focus(&key, self.editor.keyboard_focus);
                tx.scroll_into_view(key);
                return Some(true);
            }
            let len = panel.choices.len();
            if e.key == Key::Left && tx.focused() != Some("setup-input")
                || e.key == Key::Escape
                || e.is_command('k')
            {
                self.dismiss(tx);
                return Some(true);
            }
            if tx.focused() == Some("setup-input") {
                if e.key == Key::Enter {
                    self.perform(0, tx);
                    return Some(true);
                }
                if !matches!(e.key, Key::Up | Key::Down) {
                    return Some(false);
                }
            }
            let focused = tx
                .focused()
                .and_then(|k| k.strip_prefix("action-")?.parse::<usize>().ok())
                .unwrap_or(self.action);
            match e.key {
                Key::Right => {
                    self.cascade(focused, true, tx);
                    return Some(true);
                }
                Key::Down | Key::Tab => self.action = (focused + 1) % len,
                Key::Up => self.action = (focused + len - 1) % len,
                Key::Home => self.action = 0,
                Key::End => self.action = len - 1,
                Key::Enter if tx.focused() != Some("cancel") => {
                    self.perform(focused, tx);
                    return Some(true);
                }
                _ => return Some(false),
            }
            let key = format!("action-{}", self.action);
            tx.focus(&key, self.editor.keyboard_focus);
            tx.scroll_into_view(key);
            return Some(true);
        }
        if self.editor.category.is_some() {
            match e.key {
                Key::Escape | Key::BrowserBack => self.close_category(tx),
                Key::Up | Key::Down | Key::Left | Key::Right => {
                    self.navigate(matches!(e.key, Key::Right | Key::Down), tx)
                }
                Key::Text(_) => return Some(true),
                _ if e.is_command('f') || e.is_command('z') => return Some(true),
                _ => return None,
            }
            return Some(true);
        }
        if e.is_command('e') && self.home() && !self.editor.renaming {
            tx.cancel_pointer();
            self.set_editing(!self.editor.editing);
            return Some(true);
        }
        if self.editor.marquee.is_some() {
            if e.key == Key::Escape {
                tx.cancel_pointer();
            }
            return Some(true);
        }
        if self.editor.group_drag.is_some() {
            if e.key == Key::Escape {
                self.editor.group_drag = None;
                tx.cancel_pointer();
            }
            return Some(true);
        }
        if self.editor.renaming {
            if e.is_command('z')
                && self.editor.name_edit.text.is_empty()
                && self.editor.editing_group.is_some()
                && !self.editor.history.is_empty()
            {
                self.editor.editing_group = None;
                self.undo(tx);
                return Some(true);
            }
            if e.key == Key::Escape {
                self.editor.renaming = false;
                self.notice = None;
                if let Some(id) = self.editor.editing_group.take() {
                    self.focus_group(&id, tx);
                } else {
                    self.restore(tx);
                }
                return Some(true);
            }
            if e.key == Key::Enter && tx.focused() == Some("rename-field") {
                self.finish_rename(tx);
                return Some(true);
            }
            return Some(false);
        }
        let delta = match e.key {
            Key::Up => (0, -1),
            Key::Down => (0, 1),
            Key::Left => (-1, 0),
            Key::Right => (1, 0),
            _ => (0, 0),
        };
        let cols = self.cols();
        if let Some(m) = &mut self.editor.moving {
            if e.key == Key::Escape || m.cols != cols {
                self.editor.moving = None;
                tx.cancel_pointer();
                tx.animated();
                self.restore(tx)
            } else if !m.drag {
                if e.key == Key::Enter {
                    self.commit_move(tx)
                } else if delta != (0, 0) {
                    m.index = None;
                    m.point.0 = m
                        .point
                        .0
                        .saturating_add_signed(delta.0)
                        .min(cols.saturating_sub(m.block.span.0));
                    m.point.1 = m
                        .point
                        .1
                        .saturating_add_signed(delta.1)
                        .min(u16::MAX - m.block.span.1);
                    tx.scroll_into_view("outline");
                } else if let Some(parent) = &m.parent
                    && matches!(e.key, Key::Home | Key::End)
                {
                    let grid = self.prefs.grid(Some(parent), cols);
                    let i = if e.key == Key::Home {
                        0
                    } else {
                        grid.len() - 1
                    };
                    m.index = Some(i);
                    m.point = grid[i].anchor;
                    tx.scroll_into_view("outline");
                }
            }
            return Some(true);
        }
        if self.editor.editing && e.key == Key::Escape {
            self.set_editing(false);
            return Some(true);
        }
        if self.editor.editing
            && e.mods.shift
            && delta != (0, 0)
            && let Some(id) = self.editor.selected_tiles.first().cloned()
        {
            self.start_move(&id, false, tx);
            if let Some(m) = &mut self.editor.moving {
                m.point.0 = m
                    .point
                    .0
                    .saturating_add_signed(delta.0)
                    .min(cols.saturating_sub(m.block.span.0));
                m.point.1 = m
                    .point
                    .1
                    .saturating_add_signed(delta.1)
                    .min(u16::MAX - m.block.span.1);
                self.commit_move(tx);
            }
            return Some(true);
        }
        if e.is_command('z') && !self.editor.history.is_empty() {
            self.undo(tx);
            return Some(true);
        }
        if !self.home() {
            return None;
        }
        if delta.1 != 0
            && let Some(section) = tx
                .focused()
                .and_then(|k| k.strip_prefix("all-section-")?.chars().next())
        {
            let groups = catalog::sections(&self.apps);
            let target = if delta.1 > 0 {
                groups.get(&section).and_then(|ids| ids.first())
            } else {
                groups
                    .range(..section)
                    .next_back()
                    .and_then(|(_, ids)| ids.last())
            };
            let key = target.map_or_else(|| "view".to_owned(), |i| format!("app-{i}"));
            tx.focus(&key, self.editor.keyboard_focus);
            tx.scroll_into_view(key);
            return Some(true);
        }
        if let Some(id) = tx
            .focused()
            .and_then(|k| k.strip_prefix("group-"))
            .map(str::to_owned)
        {
            if e.key == Key::Function(2) {
                self.edit_group(&id, tx);
                return Some(true);
            }
            if e.is_command('k')
                || e.key == Key::ContextMenu
                || e.key == Key::Function(10) && e.mods.shift
            {
                let [x, y, w, _] = self.editor.root.get();
                if let Some(r) = self
                    .prefs
                    .group_index(&id)
                    .and_then(|i| self.sections(cols).into_iter().nth(i))
                {
                    self.group_menu(&id, [x + board::inset(w), y + r.top], tx)
                }
                return Some(true);
            }
        }
        let tile = tx
            .focused()
            .and_then(|k| {
                k.strip_prefix("tile-")
                    .or_else(|| k.strip_prefix("more-"))
                    .or_else(|| k.strip_prefix("inline-")?.split_once('-').map(|(_, id)| id))
            })
            .map(str::to_owned);
        if matches!(e.key, Key::Escape | Key::BrowserBack) && self.editor.open.is_some() {
            self.close_folder(tx);
            return Some(true);
        }
        if e.key == Key::Function(2)
            && let Some(id) = tile
                .clone()
                .filter(|id| self.prefs.folder(id).is_some())
                .or_else(|| self.editor.open.clone())
        {
            self.begin_rename(&id, tx);
            return Some(true);
        }
        let context = e.is_command('k')
            || e.key == Key::ContextMenu
            || e.key == Key::Function(10) && e.mods.shift;
        if let Some(id) = tile.or_else(|| {
            (self.selected_action(tx).is_none() && (context || e.is_command('p')))
                .then(|| self.editor.active.clone())
                .flatten()
        }) {
            if self.editor.editing
                && (matches!(&e.key,Key::Text(t) if t==" ") || e.key == Key::Enter)
            {
                self.editor.suppress_click = false;
                self.toggle_tile(&id);
                return Some(true);
            }
            if e.key == Key::Enter && crate::launch_mode(e.mods) == 2 {
                self.activate_tile_mode(&id, 2, tx);
                return Some(true);
            }
            if context {
                self.tile_menu(&id, tx);
                return Some(true);
            }
            if e.is_command('p') {
                self.unpin(&id, tx);
                return Some(true);
            }
            if delta != (0, 0) {
                self.arrow_tile(&id, delta, tx);
                return Some(true);
            }
        }
        None
    }
}

impl State {
    fn live_provider(&self, id: &str) -> Option<&'static str> {
        let a = self.prefs.app(id)?;
        let entry = &self.apps[self.app_index(&a.key)?].source;
        if let Some((p, _)) = a.adapter.parts() {
            return adapters::supports(entry, p).then_some(p);
        }
        adapters::supported(entry)
    }
    fn configure(&mut self, id: &str, cmd: Command, tx: &mut Tx) {
        use Command::*;
        use board::AdapterBinding;
        let Some(tile) = self.prefs.app(id) else {
            return;
        };
        let key = tile.adapter.clone();
        let bound = key.parts();
        self.editor.setup = None;
        if cmd == Disconnect {
            let Some((provider, binding)) = bound else {
                return;
            };
            self.live.disconnect(&key);
            self.attention.remove(provider, binding);
            self.live.picker = None;
            if self.live.store.disconnect(binding).is_none() {
                self.live.blocked.insert(key);
                self.notice = Some("Couldn’t remove grant · Retry disconnect".into());
            } else {
                self.live.blocked.remove(&key);
                let redundant = self
                    .prefs
                    .apps()
                    .any(|a| a.key == tile.key && a.adapter == AdapterBinding::None);
                if redundant {
                    self.prefs.board.unpin(id);
                }
                for a in self.prefs.board.all_apps_mut().filter(|a| a.adapter == key) {
                    a.live_disabled = matches!(provider, "ToDo" | "Weather" | "Spotify" | "Photos");
                    a.adapter = AdapterBinding::None
                }
                // Layout undo must never reinstate a deleted grant.
                self.editor.history.clear();
                self.save();
                self.notice = Some("Live data disconnected".into());
            }
            self.restore(tx);
            tx.instant();
            return;
        }
        let Some(provider) = self.live_provider(id) else {
            return;
        };
        if self.live.locked {
            return;
        }
        match cmd {
            Live => {
                let mut choices = vec![];
                let local = matches!(provider, "Weather" | "Spotify" | "Photos" | "ToDo");
                let grant = adapters::options(&self.live.store, &key).unwrap_or_default();
                let flag = |field: &str| if grant[field] == true { "✓  " } else { "" };
                let title = format!("{provider} · Live tile");
                if tile.live_disabled && local {
                    choices.push(("Turn on live tile".into(), ToggleLive));
                } else {
                    match provider {
                        "Spotify" => {
                            choices.push(if grant["access"].is_string() {
                                ("Disconnect Spotify Save".into(), Setup(Step::NoSave))
                            } else {
                                (
                                    "Connect Spotify for Save".into(),
                                    Setup(Step::SignIn("Spotify", "Personal")),
                                )
                            });
                        }
                        "Weather" => {
                            choices.push((
                                "Change city…".into(),
                                Setup(Step::Begin("Weather", false)),
                            ));
                            choices.push((
                                format!(
                                    "Units: {}",
                                    if grant["fahrenheit"] == true {
                                        "°F / °C"
                                    } else {
                                        "°C / °F"
                                    }
                                ),
                                Setup(Step::Toggle("fahrenheit")),
                            ));
                            choices.push(("Refresh now".into(), RetryLive));
                            choices.push(("Open forecast on web".into(), Setup(Step::Forecast)));
                        }
                        "ToDo" => {
                            if self
                                .live
                                .todo_views(tile)
                                .is_some_and(|v| !v.views.is_empty())
                            {
                                choices.push(("View  ›".into(), Setup(Step::Views)));
                            }
                            choices.push((
                                (if grant["show_titles"] == true {
                                    "Hide task titles"
                                } else {
                                    "Show task titles"
                                })
                                .into(),
                                Setup(Step::Toggle("show_titles")),
                            ));
                            choices.push(("Refresh now".into(), RetryLive));
                            if grant["path"].is_string() {
                                choices
                                    .push(("Use automatic source".into(), Setup(Step::Automatic)));
                                choices.push((
                                    "Add separate view tile…".into(),
                                    Setup(Step::Begin("ToDo", true)),
                                ));
                            }
                            choices.push((
                                "Choose summary file…".into(),
                                Setup(Step::Begin("ToDo", false)),
                            ));
                        }
                        "Photos" => {
                            choices.push(("Change folder…".into(), PickPhotos));
                            choices.push((format!("{}Still frame", flag("still")), Still));
                            if !self.live.reduced.get() {
                                choices.push((format!("{}Auto-rotate", flag("rotate")), Rotate));
                            }
                        }
                        "Outlook" | "Mail" | "Calendar" => {
                            let outlook = self.app_index(&tile.key).is_some_and(|i| {
                                adapters::supported(&self.apps[i].source) == Some("Outlook")
                            });
                            if bound.is_some()
                                && (grant["access"].is_string() || grant["refresh"].is_string())
                            {
                                choices.push(("Refresh now".into(), RetryLive));
                                let name = match (provider, grant["titles"] == true) {
                                    ("Mail", true) => "Hide subjects",
                                    ("Mail", false) => "Show subjects",
                                    (_, true) => "Hide titles",
                                    (_, false) => "Show titles",
                                };
                                choices.push((name.into(), Setup(Step::Toggle("titles"))));
                                if outlook {
                                    let other = if provider == "Mail" {
                                        "Calendar"
                                    } else {
                                        "Mail"
                                    };
                                    let category = if grant["category"] == "Work" {
                                        "Work"
                                    } else {
                                        "Personal"
                                    };
                                    choices.push((
                                        format!("Switch to {other}"),
                                        Setup(Step::SignIn(other, category)),
                                    ));
                                }
                                choices.push((
                                    (if grant["web"] == true {
                                        "Disable web handoff"
                                    } else {
                                        "Confirm web handoff…"
                                    })
                                    .into(),
                                    Setup(Step::Web),
                                ));
                            } else {
                                for p in ["Mail", "Calendar"] {
                                    if outlook || provider == p {
                                        let prefix = if outlook {
                                            format!("{p} · ")
                                        } else {
                                            String::new()
                                        };
                                        for (label, category) in
                                            [("Personal", "Personal"), ("Work or school", "Work")]
                                        {
                                            choices.push((
                                                format!("{prefix}Sign in ({label})"),
                                                Setup(Step::SignIn(p, category)),
                                            ));
                                        }
                                    }
                                }
                            }
                        }
                        _ => return,
                    }
                    if bound.is_some() && matches!(provider, "Mail" | "ToDo") {
                        for mode in [
                            board::BadgeMode::Dot,
                            board::BadgeMode::Count,
                            board::BadgeMode::Hidden,
                        ] {
                            choices.push((
                                format!(
                                    "{}Badge · {mode:?}",
                                    if tile.badge_mode == mode { "✓  " } else { "" }
                                ),
                                Setup(Step::Badge(mode)),
                            ));
                        }
                    }
                    if local {
                        choices.push(("Turn off live tile".into(), ToggleLive));
                        if grant["path"].is_string() {
                            choices.push(("Disconnect summary".into(), Disconnect));
                        }
                    } else if bound.is_some() {
                        choices.push(("Sign out".into(), Disconnect));
                    }
                }
                self.menu(Some(id.into()), title, choices, tx);
                return;
            }
            ToggleLive if matches!(provider, "Weather" | "Spotify" | "Photos" | "ToDo") => {
                let disabled = !tile.live_disabled;
                self.live.invalidate(&key);
                if let Some((p, b)) = bound {
                    self.attention.remove(p, b);
                }
                self.live.picker = None;
                self.prefs
                    .all_apps_mut()
                    .find(|t| t.instance_id == id)
                    .unwrap()
                    .live_disabled = disabled;
                adapters::reconcile(&mut self.prefs.board, &self.apps);
                self.editor.history.clear();
                self.save();
            }
            PickPhotos if provider == "Photos" && !self.private_test => {
                if let Some(wake) = self.live.wake.clone()
                    && self.live.picker.is_none()
                {
                    let (send, recv) = std::sync::mpsc::channel();
                    self.live.picker = Some((id.to_owned(), recv));
                    std::thread::spawn(move || {
                        let _ = send.send(adapters::photos::pick());
                        wake();
                    });
                    self.notice = Some("Choose and confirm a local folder".into());
                }
            }
            Still | Rotate if provider == "Photos" => {
                let Some((_, binding)) = bound else { return };
                if cmd == Rotate && self.live.reduced.get() {
                    return;
                }
                let field = if cmd == Still { "still" } else { "rotate" };
                if let Some(mut g) = adapters::options(&self.live.store, &key) {
                    g[field] = serde_json::json!(g[field] != true);
                    if g[field] == true {
                        g[if field == "rotate" { "still" } else { "rotate" }] =
                            serde_json::json!(false);
                    }
                    if self.live.store.put(binding, g).is_some() {
                        self.live.invalidate(&key);
                        self.configure(id, Live, tx);
                        tx.instant();
                        return;
                    }
                }
                self.notice = Some("Couldn’t update live preferences".into());
            }
            RetryLive => {
                if !self.live.view(tile).is_some_and(|v| {
                    self.live.invoke(
                        &key,
                        v.generation,
                        v.checked_at,
                        adapters::TileAction::RefreshTile,
                    )
                }) {
                    self.live.invalidate(&key);
                }
            }
            _ => return,
        }
        self.restore(tx);
        tx.instant();
    }
    pub fn bind_live(&mut self, id: &str, grant: serde_json::Value, tx: &mut Tx) {
        if self.live.locked {
            return;
        }
        let Some(tile) = self.prefs.app(id) else {
            return;
        };
        let Some(provider) = grant["provider"].as_str().map(str::to_string) else {
            return;
        };
        if !self
            .app_index(&tile.key)
            .is_some_and(|i| adapters::supports(&self.apps[i].source, &provider))
        {
            return;
        }
        let old = self.prefs.app(id).unwrap().adapter.clone();
        let Some(binding) = old
            .parts()
            .filter(|(_, b)| !b.starts_with("auto-"))
            .map(|(_, b)| b.to_owned())
            .or_else(adapters::store::new_id)
        else {
            self.notice = Some("Couldn’t create a live binding".into());
            return;
        };
        if self.live.store.put(&binding, grant).is_none() {
            self.notice = Some("Couldn’t save protected access".into());
            return;
        }
        self.live.invalidate(&old);
        if let Some((p, b)) = old.parts() {
            self.attention.remove(p, b)
        }
        self.live.blocked.remove(&old);
        let tile = self
            .prefs
            .board
            .all_apps_mut()
            .find(|a| a.instance_id == id)
            .unwrap();
        tile.live_disabled = false;
        tile.adapter = match provider.as_str() {
            "Spotify" => board::AdapterBinding::Spotify(binding),
            "YouTubeMusic" => board::AdapterBinding::YouTubeMusic(binding),
            "Mail" => board::AdapterBinding::Mail(binding),
            "Calendar" => board::AdapterBinding::Calendar(binding),
            "Weather" => board::AdapterBinding::Weather(binding),
            "ToDo" => board::AdapterBinding::ToDo(binding),
            "Photos" => board::AdapterBinding::Photos(binding),
            _ => unreachable!(),
        };
        self.editor.history.clear();
        self.save();
        self.notice = None;
        tx.instant()
    }
    pub fn poll_picker(&mut self, tx: &mut Tx) -> bool {
        let Some((_, rx)) = &self.live.picker else {
            return false;
        };
        let result = match rx.try_recv() {
            Ok(v) => v,
            Err(std::sync::mpsc::TryRecvError::Empty) => return false,
            Err(_) => Err(()),
        };
        let (id, _) = self.live.picker.take().unwrap();
        self.notice = None;
        match result {
            Ok(Some(grant)) => self.bind_live(&id, grant, tx),
            Err(()) => self.notice = Some("Choose an available local folder".into()),
            _ => {}
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edit_hold_marquee_rigid_drag_bulk_and_undo() {
        let dir = std::env::temp_dir().join(adapters::store::new_id().unwrap());
        std::fs::create_dir(&dir).unwrap();
        smoke::layout_editing(&dir);
        for file in ["selection.json", "flush.json"] {
            std::fs::remove_file(dir.join(file)).unwrap();
        }
        std::fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn rigid_group_gap_and_closed_folder_transfers() {
        let dir = std::env::temp_dir().join(adapters::store::new_id().unwrap());
        std::fs::create_dir(&dir).unwrap();
        smoke::block_transfers(&dir);
        std::fs::remove_file(dir.join("block-transfer.json")).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn frozen_merge_and_open_folder_transfers() {
        let dir = std::env::temp_dir().join(adapters::store::new_id().unwrap());
        std::fs::create_dir(&dir).unwrap();
        smoke::folder_transfers(&dir);
        std::fs::remove_file(dir.join("transfer.json")).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn sticky_mixed_groups_search_and_pixel_drag() {
        let dir = std::env::temp_dir().join(adapters::store::new_id().unwrap());
        std::fs::create_dir(&dir).unwrap();
        smoke::mixed_navigation(&dir);
        std::fs::remove_file(dir.join("mixed.json")).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn folder_arrows_defer_all_writes_until_close() {
        let dir = std::env::temp_dir().join(adapters::store::new_id().unwrap());
        std::fs::create_dir(&dir).unwrap();
        smoke::tall_folder(&dir);
        std::fs::remove_file(dir.join("tall.json")).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn snap_deadzone_and_small_neighbors() {
        for size in TileSize::ALL {
            for y in 78..=96 {
                for prior in [1, 2] {
                    assert_eq!(
                        snap(size.units(), 12, [5. * STEP, y as f32], Some((5, prior))),
                        (5, prior)
                    );
                }
            }
            assert_eq!(
                snap(size.units(), 12, [5.2 * STEP, 3. * STEP], None),
                (5, 3)
            );
            assert_eq!(
                snap(size.units(), 12, [99. * STEP, -4.], None),
                (12 - size.units().0, 0)
            );
        }
    }
    #[test]
    fn grouped_pointer_keyboard_commands_and_undo() {
        let dir = std::env::temp_dir().join(adapters::store::new_id().unwrap());
        std::fs::create_dir(&dir).unwrap();
        smoke::tile_groups(&dir);
        std::fs::remove_file(dir.join("groups.json")).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn unnamed_group_header_visibility() {
        let mut s = State::new(Prefs::default(), true);
        s.prefs.pin("0000000000000001").unwrap();
        let second = s.prefs.pin("0000000000000002").unwrap();
        s.prefs.new_group(&second, 1).unwrap();
        s.prefs.groups[0].label = "   ".into();
        let tops = |s: &State| {
            let r = s.sections(12);
            assert_eq!(r[1].header - r[0].bottom, 12.);
            [r[0].top, r[1].top - r[1].header]
        };
        assert_eq!(tops(&s), [0., 0.]);
        s.editor.editing_group = Some(s.prefs.groups[1].id.clone());
        assert_eq!(tops(&s), [0., 30.]);
        s.editor.editing_group = None;
        s.editor.group_drag = Some((1, 0));
        assert_eq!(tops(&s), [30., 30.]);
        s.editor.group_drag = None;
        s.set_editing(true);
        assert_eq!(tops(&s), [30., 30.]);
        s.set_editing(false);
        assert_eq!(tops(&s), [0., 0.]);
    }
    #[test]
    fn inline_geometry_and_dimming_across_groups() {
        let mut s = State::new(Prefs::default(), true);
        let ids: Vec<_> = (0..10)
            .map(|i| s.prefs.pin(&format!("{i:016x}")).unwrap())
            .collect();
        let folder = s.prefs.create(&ids[1], &ids[0]).unwrap();
        s.prefs.new_group(&ids[9], 1).unwrap();
        let before = s.sections(12);
        s.editor.open = Some(folder.clone());
        let after = s.sections(12);
        assert_eq!(after[0].top, before[0].top);
        assert_eq!(after[0].cut, Some(2));
        assert_eq!(after[0].tray, HEADER + board::GAP + 110.);
        assert_eq!(after[1].top - before[1].top, after[0].tray + board::GAP);
        assert_eq!(after[0].y(2) - before[0].y(2), after[0].tray + board::GAP);
        assert!(s.dimmed(&ids[2]) && s.dimmed(&ids[9]));
        assert!(!s.dimmed(&folder) && !s.dimmed(&ids[1]));
    }
}
