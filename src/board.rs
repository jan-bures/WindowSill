//! Logical coordinates are always canonical on disk. A grid is a disposable view.
use serde_json::{Value, json};
use std::collections::HashSet;
use std::ops::{Deref, DerefMut};

pub const UNIT: f32 = 52.;
pub const GAP: f32 = 6.;
pub const STEP: f32 = UNIT + GAP;
pub const MIN_MEDIUM: u16 = 3;
pub const DEFAULT_MEDIUM: u16 = 6;
pub const MIN_HEIGHT: f32 = 440.;
pub const DEFAULT_HEIGHT: f32 = 760.;
pub const FRAME_MARGIN: f32 = 32.;
pub const LAUNCHER_PAD: f32 = 52.;
pub const PHONE_PANEL_W: f32 = 258.;
pub const PHONE_GAP: f32 = 12.;
pub const PHONE_DELTA: f32 = PHONE_PANEL_W + PHONE_GAP;
pub fn launcher_client_width(medium_cols: u16) -> f32 {
    span_px(medium_cols.min(u16::MAX / 2) * 2) + FRAME_MARGIN + LAUNCHER_PAD
}
pub fn window_client_width(medium_cols: u16, show_phone: bool) -> f32 {
    launcher_client_width(medium_cols) + if show_phone { PHONE_DELTA } else { 0. }
}
pub fn nearest_medium(width: f32, phone: bool) -> u16 {
    (((width - window_client_width(0, phone)) / (2. * STEP)).round() as u16)
        .clamp(MIN_MEDIUM, u16::MAX / 2)
}
pub type Point = (u16, u16);
pub fn span_px(n: u16) -> f32 {
    STEP * f32::from(n) - GAP
}
pub fn columns(width: f32) -> u16 {
    (((width + GAP) / (2. * STEP)) as u16).clamp(2, u16::MAX / 2) * 2
}
pub fn inset(width: f32) -> f32 {
    ((width - span_px(columns(width))) / 2.).round().max(0.)
}

macro_rules! choices {
    ($name:ident, $($v:ident),+) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
        pub enum $name { $($v),+ }
        impl $name {
            pub(crate) fn parse(value:&Value)->Option<Self>{
                match value.as_str()? {$(stringify!($v)=>Some(Self::$v),)+ _=>None}
            }
        }
    };
}
choices!(TileSize, Small, Medium, Wide, Large);
choices!(AppView, Category, Grid, List);
pub const DEFAULT_FOLDERS: [bool; 9] = [true, false, true, true, false, true, true, false, true];
choices!(TileStyle, IconColor, Accent, Transparent, BackgroundImage);
impl Default for TileStyle {
    fn default() -> Self {
        Self::IconColor
    }
}
choices!(TileSurface, Accent, Light);
choices!(
    FolderColor,
    Default,
    Slate,
    Blue,
    Teal,
    Green,
    Amber,
    Red,
    Purple,
    Magenta,
    Charcoal,
    Light
);
impl Default for FolderColor {
    fn default() -> Self {
        Self::Default
    }
}
impl FolderColor {
    pub fn rgb(self) -> Option<u32> {
        Some(match self {
            Self::Default => return None,
            Self::Slate => 0x475569,
            Self::Blue => 0x1d63b8,
            Self::Teal => 0x0f766e,
            Self::Green => 0x15803d,
            Self::Amber => 0xb45309,
            Self::Red => 0xb91c1c,
            Self::Purple => 0x6d28d9,
            Self::Magenta => 0xbe185d,
            Self::Charcoal => 0x27272a,
            Self::Light => 0xfafcff,
        })
    }

    pub const ALL: [Self; 11] = [
        Self::Default,
        Self::Slate,
        Self::Blue,
        Self::Teal,
        Self::Green,
        Self::Amber,
        Self::Red,
        Self::Purple,
        Self::Magenta,
        Self::Charcoal,
        Self::Light,
    ];
}
choices!(BadgeMode, Dot, Count, Hidden);

impl TileSize {
    pub const ALL: [Self; 4] = [Self::Small, Self::Medium, Self::Wide, Self::Large];
    pub fn units(self) -> Point {
        match self {
            Self::Small => (1, 1),
            Self::Medium => (2, 2),
            Self::Wide => (4, 2),
            Self::Large => (4, 4),
        }
    }
    pub fn pixels(self) -> (f32, f32) {
        let (w, h) = self.units();
        (span_px(w), span_px(h))
    }
    pub fn caption(self) -> String {
        let (w, h) = self.units();
        format!("{self:?} ({w}×{h})")
    }
    pub fn capacity(self) -> usize {
        let (w, h) = self.units();
        usize::from(w * h).max(2)
    }
}

// No free-form account settings or snapshots in layout data.
#[derive(Clone, PartialEq, Eq, Debug, Hash)]
pub enum AdapterBinding {
    None,
    Spotify(String),
    YouTubeMusic(String),
    NowPlaying(String),
    Photos(String),
    Weather(String),
    Mail(String),
    Calendar(String),
    ToDo(String),
}
impl AdapterBinding {
    pub fn parts(&self) -> Option<(&'static str, &str)> {
        Some(match self {
            Self::None => return None,
            Self::Spotify(id) => ("Spotify", id),
            Self::YouTubeMusic(id) => ("YouTubeMusic", id),
            Self::NowPlaying(id) => ("NowPlaying", id),
            Self::Photos(id) => ("Photos", id),
            Self::Weather(id) => ("Weather", id),
            Self::Mail(id) => ("Mail", id),
            Self::Calendar(id) => ("Calendar", id),
            Self::ToDo(id) => ("ToDo", id),
        })
    }
    fn parse(v: &Value) -> Option<Self> {
        if v.is_null() {
            return Some(Self::None);
        }
        if v.as_object()?.len() != 2 {
            return None;
        }
        let id = v["binding_id"].as_str()?.to_owned();
        Some(match v["provider"].as_str()? {
            "Spotify" => Self::Spotify(id),
            "YouTubeMusic" => Self::YouTubeMusic(id),
            "Photos" => Self::Photos(id),
            "Weather" => Self::Weather(id),
            "Mail" => Self::Mail(id),
            "Calendar" => Self::Calendar(id),
            "ToDo" => Self::ToDo(id),
            _ => return None,
        })
    }
}
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Placement {
    pub instance_id: String,
    pub anchor: Point,
    pub order: usize,
    pub size: TileSize,
}
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct AppTile {
    pub layout: Placement,
    pub key: String,
    pub surface: TileSurface,
    pub badge_mode: BadgeMode,
    pub adapter: AdapterBinding,
    pub live_disabled: bool,
}
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FolderTile {
    pub color: FolderColor,
    pub layout: Placement,
    pub label: String,
    pub children: Vec<AppTile>,
    pub last_focused_child: Option<String>,
}
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum BoardItem {
    App(AppTile),
    Folder(FolderTile),
}
macro_rules! placement {
    ($name:ident) => {
        impl Deref for $name {
            type Target = Placement;
            fn deref(&self) -> &Placement {
                &self.layout
            }
        }
        impl DerefMut for $name {
            fn deref_mut(&mut self) -> &mut Placement {
                &mut self.layout
            }
        }
    };
}
placement!(AppTile);
placement!(FolderTile);
impl Deref for BoardItem {
    type Target = Placement;
    fn deref(&self) -> &Placement {
        match self {
            Self::App(a) => a,
            Self::Folder(f) => f,
        }
    }
}
impl DerefMut for BoardItem {
    fn deref_mut(&mut self) -> &mut Placement {
        match self {
            Self::App(a) => a,
            Self::Folder(f) => f,
        }
    }
}
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RecoveryEntry {
    pub item: BoardItem,
    pub parent: Option<String>,
}
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TileGroup {
    pub id: String,
    pub label: String,
    pub items: Vec<BoardItem>,
}
impl TileGroup {
    pub fn grid(&self, cols: u16) -> Vec<Placement> {
        grid(self.items.iter().map(|p| &**p), cols)
    }
}
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct BoardState {
    pub version: u16,
    pub columns: u16,
    pub groups: Vec<TileGroup>,
    pub recovery: Vec<RecoveryEntry>,
    pub recent: Vec<(String, u64)>,
    pub dark: bool,
    pub show_phone: bool,
    pub app_view: AppView,
    pub bottom_folders: [bool; 9],
}
impl Default for BoardState {
    fn default() -> Self {
        Self {
            version: 2,
            columns: DEFAULT_MEDIUM * 2,
            groups: vec![],
            recovery: vec![],
            recent: vec![],
            dark: false,
            show_phone: true,
            app_view: AppView::Grid,
            bottom_folders: DEFAULT_FOLDERS,
        }
    }
}

// A layout undo must not roll back theme or launch history.
pub struct LayoutSnapshot {
    columns: u16,
    groups: Vec<TileGroup>,
    recovery: Vec<RecoveryEntry>,
}
impl LayoutSnapshot {
    pub fn from_board(previous: BoardState) -> Self {
        Self {
            columns: previous.columns,
            groups: previous.groups,
            recovery: previous.recovery,
        }
    }
    pub fn restore(self, board: &mut BoardState) {
        board.columns = self.columns;
        board.groups = self.groups;
        board.recovery = self.recovery;
    }
}

impl Placement {
    pub fn overlaps(&self, b: &Self) -> bool {
        let (x, y) = self.anchor;
        let (u, v) = b.anchor;
        let (w, h) = self.size.units();
        let (bw, bh) = b.size.units();
        x < u.saturating_add(bw)
            && u < x.saturating_add(w)
            && y < v.saturating_add(bh)
            && v < y.saturating_add(h)
    }
    fn valid(&self, cols: u16) -> bool {
        let (w, h) = self.size.units();
        self.anchor.0 <= cols - w && self.anchor.1 <= u16::MAX - h && opaque(&self.instance_id)
    }
    fn reading(&self) -> (u16, u16, usize) {
        (self.anchor.1, self.anchor.0, self.order)
    }
    fn fit(&mut self, cols: u16, occupied: &[Placement]) -> Option<()> {
        let (w, h) = self.size.units();
        self.anchor.0 = self.anchor.0.min(cols - w);
        while self.anchor.1 <= u16::MAX - h {
            if let Some(other) = occupied.iter().find(|o| self.overlaps(o)) {
                self.anchor.0 = other.anchor.0 + other.size.units().0;
                if self.anchor.0 > cols - w {
                    self.anchor = (0, self.anchor.1 + 1)
                }
            } else {
                return Some(());
            }
        }
        None
    }
}

// Reserve the requested rectangle first and freeze every unaffected rectangle.
// Only the intersecting subset participates in the forward search.
fn place<T: DerefMut<Target = Placement>>(
    items: &mut [T],
    index: usize,
    anchor: Point,
    size: TileSize,
    cols: u16,
) -> Option<()> {
    let item = items.get_mut(index)?;
    item.anchor = (anchor.0.min(cols - size.units().0), anchor.1);
    item.size = size;
    if !item.valid(cols) {
        return None;
    }
    let request = (**item).clone();
    let mut occupied = vec![request.clone()];
    let mut displaced = vec![];
    for (i, p) in items.iter().enumerate() {
        if i != index {
            if p.overlaps(&request) {
                displaced.push(i)
            } else {
                occupied.push((**p).clone())
            }
        }
    }
    displaced.sort_by_key(|&i| items[i].reading());
    for i in displaced {
        items[i].fit(cols, &occupied)?;
        occupied.push((*items[i]).clone());
    }
    Some(())
}
// Sweep the union of occupied row intervals. Partial rows and horizontal
// gaps survive. Work is independent of the largest persisted coordinate.
fn compact_rows<'a>(items: impl Iterator<Item = &'a mut Placement>) {
    compact_span(items, None)
}
fn compact_span<'a>(items: impl Iterator<Item = &'a mut Placement>, span: Option<(u16, u16)>) {
    let mut sorted: Vec<_> = items.collect();
    sorted.sort_by_key(|p| p.anchor.1);
    let (mut bottom, mut skipped) = (0, 0);
    for p in sorted {
        let y = p.anchor.1;
        skipped += y.saturating_sub(bottom);
        bottom = bottom.max(y + p.size.units().1);
        if let Some((start, end)) = span
            && y == start
        {
            bottom = bottom.max(end);
        }
        p.anchor.1 -= skipped;
    }
}

// A block uses the visible grid at drag start. Its placements are relative
// to the upper-left corner, including any holes in a nonrectangular selection.
#[derive(Clone, Debug)]
pub struct Block {
    pub cells: Vec<Placement>,
    pub origin: Point,
    pub span: Point,
}
impl Block {
    pub fn from_grid(grid: &[Placement], ids: &[String]) -> Option<Self> {
        let mut cells: Vec<_> = grid
            .iter()
            .filter(|p| ids.contains(&p.instance_id))
            .cloned()
            .collect();
        if cells.len() != ids.len() {
            return None;
        }
        cells.sort_by_key(Placement::reading);
        let origin = (
            cells.iter().map(|p| p.anchor.0).min()?,
            cells.iter().map(|p| p.anchor.1).min()?,
        );
        let mut span = (0, 0);
        for p in &mut cells {
            p.anchor.0 -= origin.0;
            p.anchor.1 -= origin.1;
            span.0 = span.0.max(p.anchor.0 + p.size.units().0);
            span.1 = span.1.max(p.anchor.1 + p.size.units().1);
        }
        Some(Self {
            cells,
            origin,
            span,
        })
    }
    pub fn contains(&self, id: &str) -> bool {
        self.cells.iter().any(|p| p.instance_id == id)
    }
    pub fn at(&self, point: Point) -> impl Iterator<Item = Placement> + '_ {
        self.cells.iter().cloned().map(move |mut p| {
            p.anchor.0 += point.0;
            p.anchor.1 += point.1;
            p
        })
    }
}

// Reserve only the moved cells, then let each neighbour keep its own slot
// unless an earlier placement actually intersects it.
fn shift<T: DerefMut<Target = Placement>>(
    items: &mut [T],
    mut grid: Vec<Placement>,
    block: &Block,
    at: Point,
    cols: u16,
    canonical: u16,
) -> Option<()> {
    let point = (
        at.0.min(cols.checked_sub(block.span.0)?),
        at.1.min(u16::MAX - block.span.1),
    );
    let mut placed: Vec<_> = block.at(point).collect();
    grid.sort_by_key(Placement::reading);
    let mut overflow = vec![];
    for mut cell in grid {
        if block.contains(&cell.instance_id) {
            continue;
        }
        // A departing last child can have removed its folder from this grid.
        let Some(item) = items.iter().find(|t| t.instance_id == cell.instance_id) else {
            continue;
        };
        let original = cell.anchor;
        cell.fit(cols, &placed)?;
        if cols < canonical
            && (item.anchor.0 >= cols || original == cell.anchor && item.anchor != original)
        {
            overflow.push((**item).clone());
        }
        placed.push(cell);
    }
    // Preserve the canonical columns of unaffected narrow-view neighbours.
    if !overflow.is_empty() {
        placed.retain(|p| !overflow.iter().any(|o| o.instance_id == p.instance_id));
        for mut p in overflow {
            p.fit(canonical, &placed)?;
            placed.push(p);
        }
    }
    for item in items.iter_mut() {
        item.anchor = placed
            .iter()
            .find(|p| p.instance_id == item.instance_id)?
            .anchor;
    }
    // Protect the vertical span of a sparse selection during compaction.
    compact_span(
        items.iter_mut().map(|p| &mut **p),
        Some((point.1, point.1 + block.span.1)),
    );
    order_items(items);
    Some(())
}
fn normalize<T: DerefMut<Target = Placement>>(v: &mut [T]) {
    compact_rows(v.iter_mut().map(|p| &mut **p));
    order_items(v);
}
fn order_items<T: DerefMut<Target = Placement>>(v: &mut [T]) {
    v.sort_by_key(|p| p.reading());
    for (i, p) in v.iter_mut().enumerate() {
        p.order = i
    }
}
// Insert at the chosen slot. Later items advance only when needed to
// preserve their reading order. Explicit gaps ahead remain untouched.
fn insert_child(
    children: &mut Vec<AppTile>,
    mut child: AppTile,
    index: usize,
    cols: u16,
) -> Option<()> {
    child.anchor = children
        .get(index)
        .or_else(|| children.last())
        .map_or((0, 0), |a| a.anchor);
    children.insert(index, child);
    let mut used: Vec<Placement> = Vec::new();
    for (i, p) in children.iter_mut().enumerate() {
        p.order = i;
        if let Some(last) = used.last()
            && p.reading() < last.reading()
        {
            p.anchor = last.anchor
        }
        p.fit(cols, &used)?;
        used.push(p.layout.clone());
    }
    normalize(children);
    Some(())
}
// Keep every anchor that still fits. Flow only the overflow around those
// anchors. This also makes a destination chosen on a narrow board unambiguous.
pub fn grid<'a>(items: impl Iterator<Item = &'a Placement>, cols: u16) -> Vec<Placement> {
    let mut result: Vec<_> = items.cloned().collect();
    let fits = |p: &Placement| p.anchor.0 + p.size.units().0 <= cols;
    if result.iter().all(fits) {
        return result;
    }
    let mut used: Vec<_> = result.iter().filter(|p| fits(p)).cloned().collect();
    for p in result.iter_mut().filter(|p| !fits(p)) {
        p.anchor.0 = 0;
        if p.fit(cols, &used).is_none() {
            p.anchor = (0, 0);
            p.fit(cols, &used);
        }
        used.push(p.clone());
    }
    compact_rows(result.iter_mut());
    result
}
// A tall neighbour can straddle the cut. In the expanded view alone,
// move it below the tray, preserving the positions of complete earlier rows.
pub fn tray_row(
    grid: &mut [Placement],
    folder: &str,
    cols: u16,
    fixed: Option<u16>,
) -> Option<u16> {
    let cut = fixed.or_else(|| {
        let f = grid.iter().find(|p| p.instance_id == folder)?;
        Some(f.anchor.1 + f.size.units().1)
    })?;
    let crossing = |p: &Placement| p.anchor.1 < cut && p.anchor.1 + p.size.units().1 > cut;
    let mut used: Vec<_> = grid.iter().filter(|p| !crossing(p)).cloned().collect();
    for p in grid.iter_mut().filter(|p| crossing(p)) {
        p.anchor.1 = cut;
        p.fit(cols, &used)?;
        used.push(p.clone());
    }
    Some(cut)
}
// Use rendered DIPs so group headers, tray offsets and gaps are represented.
#[derive(Clone, Debug)]
pub struct FocusRect {
    pub id: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
impl FocusRect {
    pub fn new(p: &Placement, y: f32) -> Self {
        let (w, h) = p.size.pixels();
        Self {
            id: p.instance_id.clone(),
            x: f32::from(p.anchor.0) * STEP,
            y,
            w,
            h,
        }
    }
    pub fn center(&self) -> (f32, f32) {
        (self.x + self.w / 2., self.y + self.h / 2.)
    }
    pub fn neighbor<'a>(
        &self,
        items: &'a [Self],
        delta: (i16, i16),
        sticky: f32,
    ) -> Option<&'a Self> {
        let horizontal = delta.0 != 0;
        let edges = |r: &Self| {
            if horizontal {
                (r.x, r.x + r.w, r.y, r.y + r.h)
            } else {
                (r.y, r.y + r.h, r.x, r.x + r.w)
            }
        };
        let (a, b, c, d) = edges(self);
        items
            .iter()
            .filter_map(|other| {
                let (e, f, g, h) = edges(other);
                let distance = if delta.0 + delta.1 > 0 { e - b } else { a - f };
                if distance < 0. || horizontal && (g >= d || h <= c) {
                    return None;
                }
                let off_axis = (sticky - sticky.clamp(g, h)).abs();
                Some(((distance, off_axis, other.y, other.x), other))
            })
            .min_by(|a, b| a.0.partial_cmp(&b.0).unwrap())
            .map(|v| v.1)
    }
}

impl AppTile {
    pub fn plain(key: String, index: usize) -> Self {
        Self {
            layout: Placement {
                instance_id: format!("a-{key}"),
                anchor: ((index % 6 * 2) as u16, (index / 6 * 2) as u16),
                order: index,
                size: TileSize::Medium,
            },
            key,
            surface: TileSurface::Accent,
            badge_mode: BadgeMode::Dot,
            adapter: AdapterBinding::None,
            live_disabled: false,
        }
    }
}
impl BoardItem {
    pub fn apps_mut(&mut self) -> &mut [AppTile] {
        match self {
            Self::App(a) => std::slice::from_mut(a),
            Self::Folder(f) => &mut f.children,
        }
    }
    pub fn apps(&self) -> &[AppTile] {
        match self {
            Self::App(a) => std::slice::from_ref(a),
            Self::Folder(f) => &f.children,
        }
    }
}
impl BoardState {
    pub fn roots(&self) -> impl DoubleEndedIterator<Item = &BoardItem> {
        self.groups.iter().flat_map(|g| &g.items)
    }
    pub fn first_items_mut(&mut self) -> &mut Vec<BoardItem> {
        if self.groups.is_empty() {
            self.groups.push(TileGroup {
                id: "group-1".into(),
                label: String::new(),
                items: vec![],
            });
        }
        &mut self.groups[0].items
    }
    pub fn group_index(&self, id: &str) -> Option<usize> {
        self.groups.iter().position(|g| g.id == id)
    }
    pub fn owner(&self, id: &str) -> Option<usize> {
        self.root(id)
            .or_else(|| self.child(id).map(|p| p.0))
            .map(|p| p.0)
    }
    pub fn rename_group(&mut self, id: &str, label: &str) -> Option<()> {
        if label.chars().any(char::is_control) {
            return None;
        }
        let g = self.group_index(id)?;
        self.groups[g].label = label.trim().into();
        Some(())
    }
    pub fn reorder_group(&mut self, id: &str, to: usize) -> Option<()> {
        if to >= self.groups.len() {
            return None;
        }
        let group = self.groups.remove(self.group_index(id)?);
        self.groups.insert(to, group);
        Some(())
    }
    pub fn merge_above(&mut self, id: &str) -> Option<String> {
        let i = self.group_index(id)?;
        let above = i.checked_sub(1)?;
        let mut group = self.groups.remove(i);
        let dest = &mut self.groups[above];
        let rows = dest
            .items
            .iter()
            .map(|p| p.anchor.1 + p.size.units().1)
            .max()?;
        for p in &mut group.items {
            p.anchor.1 = p.anchor.1.checked_add(rows)?;
            if !p.valid(self.columns) {
                return None;
            }
        }
        dest.items.append(&mut group.items);
        normalize(&mut dest.items);
        Some(dest.id.clone())
    }
    // Leave the source slot in place until the destination has been resolved.
    fn take_tile(&mut self, id: &str) -> Option<BoardItem> {
        if let Some((g, i)) = self.root(id) {
            let item = self.groups[g].items.remove(i);
            normalize(&mut self.groups[g].items);
            Some(item)
        } else {
            Some(BoardItem::App(self.detach(id)?.0))
        }
    }
    pub fn new_group(&mut self, id: &str, slot: usize) -> Option<String> {
        if slot > self.groups.len() {
            return None;
        }
        let key = (1..)
            .map(|n| format!("group-{n}"))
            .find(|k| self.group_index(k).is_none())?;
        let mut item = self.take_tile(id)?;
        item.anchor = (0, 0);
        item.order = 0;
        self.groups.insert(
            slot,
            TileGroup {
                id: key.clone(),
                label: String::new(),
                items: vec![item],
            },
        );
        self.dissolve();
        Some(key)
    }
    pub fn move_to_group(&mut self, id: &str, group: &str) -> Option<()> {
        let to = self.group_index(group)?;
        if self.root(id).is_some_and(|(g, _)| g == to) {
            return Some(());
        }
        let mut item = self.take_tile(id)?;
        item.anchor = (0, 0);
        item.fit(self.columns, &self.groups[to].grid(self.columns))?;
        self.groups[to].items.push(item);
        normalize(&mut self.groups[to].items);
        self.dissolve();
        Some(())
    }
    fn dissolve(&mut self) {
        self.groups.retain(|g| !g.items.is_empty())
    }
    // Keep source reading order even when a wider tile wraps past a gap.
    pub fn pack_in_order(&mut self) -> Option<()> {
        for group in &mut self.groups {
            let mut occupied = Vec::with_capacity(group.items.len());
            let mut cursor = (0, 0);
            for (i, p) in group.items.iter_mut().enumerate() {
                p.order = i;
                let width = p.size.units().0;
                if cursor.0 > self.columns - width {
                    cursor = (0, cursor.1 + 1);
                }
                p.anchor = cursor;
                p.fit(self.columns, &occupied)?;
                cursor = (p.anchor.0 + width, p.anchor.1);
                occupied.push((**p).clone());
            }
        }
        self.compact();
        Some(())
    }
    fn compact(&mut self) {
        for group in &mut self.groups {
            compact_rows(group.items.iter_mut().map(|p| &mut **p));
            for p in &mut group.items {
                if let BoardItem::Folder(f) = p {
                    compact_rows(f.children.iter_mut().map(|a| &mut a.layout))
                }
            }
        }
    }
    #[cfg(test)]
    pub fn shift_to(
        &mut self,
        id: &str,
        parent: Option<&str>,
        group: usize,
        at: Point,
        cols: u16,
    ) -> Option<()> {
        let block = Block::from_grid(&[self.layout(id)?.clone()], &[id.into()])?;
        self.shift_block_to(&block, parent, group, at, cols)
    }
    pub fn new_block_group(
        &mut self,
        block: &Block,
        slot: usize,
        x: u16,
        cols: u16,
    ) -> Option<String> {
        if slot > self.groups.len() {
            return None;
        }
        let key = (1..)
            .map(|n| format!("group-{n}"))
            .find(|k| self.group_index(k).is_none())?;
        self.groups.insert(
            slot,
            TileGroup {
                id: key.clone(),
                label: String::new(),
                items: vec![],
            },
        );
        self.shift_block_to(block, None, slot, (x, 0), cols)?;
        Some(key)
    }
    // Operate on a disposable candidate. Resolve the target before removing
    // anything so the group indices and the projected neighbours remain stable.
    pub fn shift_block_to(
        &mut self,
        block: &Block,
        parent: Option<&str>,
        group: usize,
        at: Point,
        cols: u16,
    ) -> Option<()> {
        // Only an edit may grow the canonical canvas. Resizing alone never rewrites anchors.
        self.columns = self.columns.max(cols);
        let canonical = self.columns;
        let first = &block.cells.first()?.instance_id;
        let source = self.owner(first)?;
        let from = self
            .child(first)
            .map(|((g, i), _)| self.groups[g].items[i].instance_id.clone());
        let target = if let Some(id) = parent {
            self.folder(id)?;
            self.grid(parent, cols)
        } else {
            self.groups.get(group)?.grid(cols)
        };
        let mut taken = Vec::new();
        for p in &block.cells {
            let id = &p.instance_id;
            if self.owner(id)? != source || self.layout(id)?.size != p.size {
                return None;
            }
            let item = if let Some(folder) = &from {
                let f = self.folder_mut(folder)?;
                let i = f.children.iter().position(|a| a.instance_id == *id)?;
                BoardItem::App(f.children.remove(i))
            } else {
                let (g, i) = self.root(id)?;
                self.groups[g].items.remove(i)
            };
            taken.push(item);
        }
        if let Some(folder) = &from {
            let f = self.folder_mut(folder)?;
            if f.children.is_empty() && parent != Some(folder) {
                let (g, i) = self.root(folder)?;
                self.groups[g].items.remove(i);
                self.orphan(folder);
                if source != group || parent.is_some() {
                    normalize(&mut self.groups[source].items);
                }
            } else if parent != Some(folder) {
                normalize(&mut f.children);
                if f.last_focused_child
                    .as_deref()
                    .is_some_and(|id| block.contains(id))
                {
                    f.last_focused_child = f.children.first().map(|a| a.instance_id.clone());
                }
            }
        } else if source != group || parent.is_some() {
            normalize(&mut self.groups[source].items);
        }
        if let Some(folder) = parent {
            let children = &mut self.folder_mut(folder)?.children;
            for item in taken {
                let BoardItem::App(a) = item else { return None };
                children.push(a);
            }
            shift(children, target, block, at, cols, canonical)?;
        } else {
            let items = &mut self.groups.get_mut(group)?.items;
            items.extend(taken);
            shift(items, target, block, at, cols, canonical)?;
        }
        self.dissolve();
        Some(())
    }
    pub fn all_apps_mut(&mut self) -> impl Iterator<Item = &mut AppTile> {
        self.groups
            .iter_mut()
            .flat_map(|g| &mut g.items)
            .chain(self.recovery.iter_mut().map(|r| &mut r.item))
            .flat_map(BoardItem::apps_mut)
    }
    pub fn apps(&self) -> impl Iterator<Item = &AppTile> {
        self.roots().flat_map(BoardItem::apps)
    }
    pub fn pin_for(&self, key: &str) -> Option<&AppTile> {
        // Prefer a plain pin. With one bound launch target, Locate and
        // Unpin still refer to that tile, including inside a folder.
        let mut matches = self.apps().filter(|a| a.key == key);
        let first = matches.next()?;
        if first.adapter == AdapterBinding::None {
            return Some(first);
        }
        let second = matches.next();
        if second.is_none() {
            return Some(first);
        }
        second
            .into_iter()
            .chain(matches)
            .find(|a| a.adapter == AdapterBinding::None)
    }
    pub fn root(&self, id: &str) -> Option<(usize, usize)> {
        self.groups
            .iter()
            .enumerate()
            .find_map(|(g, group)| Some((g, group.items.iter().position(|p| p.instance_id == id)?)))
    }
    pub fn child(&self, id: &str) -> Option<((usize, usize), usize)> {
        self.groups.iter().enumerate().find_map(|(g, group)| {
            group.items.iter().enumerate().find_map(|(i, p)| match p {
                BoardItem::Folder(f) => {
                    Some(((g, i), f.children.iter().position(|a| a.instance_id == id)?))
                }
                _ => None,
            })
        })
    }
    pub fn folder(&self, id: &str) -> Option<&FolderTile> {
        let (g, i) = self.root(id)?;
        match &self.groups[g].items[i] {
            BoardItem::Folder(f) => Some(f),
            _ => None,
        }
    }
    pub fn folder_mut(&mut self, id: &str) -> Option<&mut FolderTile> {
        let (g, i) = self.root(id)?;
        match &mut self.groups[g].items[i] {
            BoardItem::Folder(f) => Some(f),
            _ => None,
        }
    }
    pub fn app(&self, id: &str) -> Option<&AppTile> {
        self.apps().find(|a| a.instance_id == id)
    }
    pub fn layout(&self, id: &str) -> Option<&Placement> {
        self.root(id)
            .map(|(g, i)| &*self.groups[g].items[i])
            .or_else(|| self.app(id).map(|a| &a.layout))
    }
    pub fn grid(&self, parent: Option<&str>, cols: u16) -> Vec<Placement> {
        if let Some(id) = parent {
            return self
                .folder(id)
                .map(|f| grid(f.children.iter().map(|a| &a.layout), cols))
                .unwrap_or_default();
        }
        // Stack local projections for keyboard navigation and the six-row cutoff.
        let mut rows = 0u16;
        let mut result = vec![];
        for group in &self.groups {
            let mut cells = group.grid(cols);
            let start = rows;
            for p in &mut cells {
                p.anchor.1 = p
                    .anchor
                    .1
                    .saturating_add(start)
                    .min(u16::MAX - p.size.units().1);
                rows = rows.max(p.anchor.1 + p.size.units().1);
            }
            result.extend(cells);
        }
        result
    }
    fn reserved(&self, id: &str) -> bool {
        self.layout(id).is_some()
            || self.recovery.iter().any(|r| {
                r.item.instance_id == id || r.item.apps().iter().any(|a| a.instance_id == id)
            })
    }
    pub fn pin(&mut self, key: &str) -> Option<String> {
        if self.pin_for(key).is_some() {
            return None;
        }
        self.additional_pin(key)
    }
    pub fn additional_pin(&mut self, key: &str) -> Option<String> {
        let mut a = AppTile::plain(key.into(), 0);
        if self.reserved(&a.instance_id) {
            a.instance_id = (1..)
                .map(|i| format!("a-{key}-{i}"))
                .find(|id| !self.reserved(id))?;
        }
        let cols = self.columns;
        let items = self.first_items_mut();
        a.fit(cols, &grid(items.iter().map(|p| &**p), cols))?;
        let id = a.instance_id.clone();
        items.push(BoardItem::App(a));
        normalize(items);
        Some(id)
    }
    pub fn can_expand(&self, id: &str, apps: &[crate::App]) -> bool {
        self.folder(id).is_some()
            || self.app(id).is_some_and(|tile| {
                apps.iter()
                    .any(|a| a.key == tile.key && crate::adapters::supported(&a.source).is_some())
            })
    }
    // Position is the geometry primitive also used before a catalog exists.
    pub fn resize(&mut self, id: &str, size: TileSize, apps: &[crate::App]) -> Option<()> {
        let size = if matches!(size, TileSize::Large | TileSize::Wide) && !self.can_expand(id, apps)
        {
            TileSize::Medium
        } else {
            size
        };
        self.position(id, self.layout(id)?.anchor, size)
    }
    pub fn position(&mut self, id: &str, anchor: Point, size: TileSize) -> Option<()> {
        if let Some((g, i)) = self.root(id) {
            let items = &mut self.groups[g].items;
            place(items, i, anchor, size, self.columns)?;
            normalize(items);
        } else {
            let ((g, i), j) = self.child(id)?;
            let BoardItem::Folder(f) = &mut self.groups[g].items[i] else {
                return None;
            };
            place(&mut f.children, j, anchor, size, self.columns)?;
            normalize(&mut f.children);
        }
        Some(())
    }
    pub fn surface(&mut self, id: &str, surface: TileSurface) -> Option<()> {
        for p in self.groups.iter_mut().flat_map(|g| &mut g.items) {
            let apps = match p {
                BoardItem::App(a) => std::slice::from_mut(a),
                BoardItem::Folder(f) => &mut f.children[..],
            };
            if let Some(a) = apps.iter_mut().find(|a| a.instance_id == id) {
                a.surface = surface;
                return Some(());
            }
        }
        None
    }
    pub fn create(&mut self, source: &str, target: &str) -> Option<String> {
        if source == target || self.folder(source).is_some() || self.folder(target).is_some() {
            return None;
        }
        let id = (1..)
            .map(|n| format!("folder-{n}"))
            .find(|k| !self.reserved(k))?;
        let (src, i) = self.root(source)?;
        self.root(target)?;
        let BoardItem::App(a) = self.groups[src].items.remove(i) else {
            return None;
        };
        let (g, j) = self.root(target)?;
        let BoardItem::App(b) = self.groups[g].items.remove(j) else {
            return None;
        };
        if src != g {
            normalize(&mut self.groups[src].items);
        }
        let anchor = b.anchor;
        let size = if anchor.0 == self.columns - 1 {
            TileSize::Small
        } else {
            TileSize::Medium
        };
        let mut children = vec![];
        insert_child(&mut children, b, 0, self.columns)?;
        insert_child(&mut children, a, 1, self.columns)?;
        self.groups[g].items.push(BoardItem::Folder(FolderTile {
            layout: Placement {
                instance_id: id.clone(),
                anchor,
                size,
                order: j,
            },
            children,
            label: "New folder".into(),
            color: FolderColor::Default,
            last_focused_child: None,
        }));
        self.position(&id, anchor, size)?;
        self.dissolve();
        Some(id)
    }
    pub fn rename(&mut self, id: &str, label: &str) -> Option<()> {
        let label = label.trim();
        if label.chars().any(char::is_control) {
            return None;
        }
        self.folder_mut(id)?.label = label.into();
        Some(())
    }
    pub fn add(&mut self, id: &str, parent: &str, index: usize) -> Option<()> {
        let (g, i) = self.root(id)?;
        if self.folder(id).is_some() || index > self.folder(parent)?.children.len() {
            return None;
        }
        let BoardItem::App(a) = self.groups[g].items.remove(i) else {
            return None;
        };
        normalize(&mut self.groups[g].items);
        self.dissolve();
        let cols = self.columns;
        let f = self.folder_mut(parent)?;
        insert_child(&mut f.children, a, index, cols)
    }
    pub fn reorder(&mut self, id: &str, index: usize) -> Option<()> {
        let ((g, i), j) = self.child(id)?;
        let BoardItem::Folder(f) = &mut self.groups[g].items[i] else {
            return None;
        };
        if index >= f.children.len() {
            return None;
        }
        if j == index {
            return Some(());
        }
        let a = f.children.remove(j);
        insert_child(&mut f.children, a, index, self.columns)
    }
    fn orphan(&mut self, parent: &str) {
        for r in &mut self.recovery {
            if r.parent.as_deref() == Some(parent) {
                r.parent = None
            }
        }
    }
    fn detach(&mut self, id: &str) -> Option<(AppTile, Point)> {
        let ((g, i), j) = self.child(id)?;
        let BoardItem::Folder(f) = &mut self.groups[g].items[i] else {
            return None;
        };
        let anchor = f.anchor;
        let a = f.children.remove(j);
        if f.children.is_empty() {
            let folder = self.groups[g].items.remove(i);
            self.orphan(&folder.instance_id);
            normalize(&mut self.groups[g].items);
        } else {
            normalize(&mut f.children);
            if f.last_focused_child.as_deref() == Some(id) {
                f.last_focused_child =
                    Some(f.children[j.min(f.children.len() - 1)].instance_id.clone())
            }
        }
        Some((a, anchor))
    }
    pub fn unpin(&mut self, id: &str) -> Option<()> {
        if let Some((g, i)) = self.root(id) {
            self.groups[g].items.remove(i);
            self.orphan(id);
            normalize(&mut self.groups[g].items);
        } else {
            self.detach(id)?;
        }
        self.dissolve();
        Some(())
    }
    pub fn move_out(&mut self, id: &str, dest: Option<Point>) -> Option<()> {
        let g = self.owner(id)?;
        let (mut a, anchor) = self.detach(id)?;
        if dest.is_none() {
            a.anchor = anchor;
            a.fit(self.columns, &self.groups[g].grid(self.columns))?;
        }
        let size = a.size;
        self.groups[g].items.push(BoardItem::App(a));
        if let Some(at) = dest {
            self.position(id, at, size)?
        } else {
            normalize(&mut self.groups[g].items)
        }
        Some(())
    }
    pub fn ungroup(&mut self, id: &str) -> Option<String> {
        self.folder(id)?;
        let (g, i) = self.root(id)?;
        let BoardItem::Folder(f) = self.groups[g].items.remove(i) else {
            return None;
        };
        self.orphan(id);
        let mut at = f.anchor;
        let first = f.children.first()?.instance_id.clone();
        for mut a in f.children {
            a.anchor = at;
            a.fit(self.columns, &self.groups[g].grid(self.columns))?;
            at = a.anchor;
            self.groups[g].items.push(BoardItem::App(a));
        }
        normalize(&mut self.groups[g].items);
        Some(first)
    }
}

impl BoardState {
    // Reconcile only after enumeration. A missing catalog entry is never resolved by name.
    pub fn reconcile(&mut self, lookup: impl Fn(&str) -> Option<bool>) -> Option<()> {
        let cols = self.columns;
        let pending = std::mem::take(&mut self.recovery);
        for r in pending {
            if let Some(parent) = &r.parent {
                let BoardItem::App(mut a) = r.item else {
                    return None;
                };
                if let Some(f) = self.folder_mut(parent) {
                    a.fit(cols, &grid(f.children.iter().map(|a| &a.layout), cols))?;
                    f.children.push(a);
                    normalize(&mut f.children);
                    continue;
                }
                return None;
            }
            let mut item = r.item;
            if item.apps().iter().any(|a| lookup(&a.key) == Some(true)) {
                let items = self.first_items_mut();
                item.fit(cols, &grid(items.iter().map(|p| &**p), cols))?;
                self.first_items_mut().push(item);
            } else if item.apps().iter().all(|a| lookup(&a.key).is_none()) {
                self.recovery.push(RecoveryEntry { item, parent: None });
            } else {
                self.first_items_mut().push(item)
            }
        }
        for group in &mut self.groups {
            let mut keep = vec![];
            for mut item in std::mem::take(&mut group.items) {
                match &mut item {
                    BoardItem::App(a) => match lookup(&a.key) {
                        Some(true) => keep.push(item),
                        Some(false) => {}
                        None => self.recovery.push(RecoveryEntry { item, parent: None }),
                    },
                    BoardItem::Folder(f) => {
                        f.children.retain(|a| lookup(&a.key) != Some(false));
                        if f.children.is_empty() {
                            continue;
                        }
                        if !f
                            .children
                            .iter()
                            .any(|a| Some(&a.instance_id) == f.last_focused_child.as_ref())
                        {
                            f.last_focused_child = None
                        }
                        if f.children.iter().all(|a| lookup(&a.key).is_none()) {
                            normalize(&mut f.children);
                            self.recovery.push(RecoveryEntry { item, parent: None });
                            continue;
                        }
                        let parent = f.instance_id.clone();
                        f.children.retain(|a| {
                            if lookup(&a.key).is_some() {
                                true
                            } else {
                                self.recovery.push(RecoveryEntry {
                                    item: BoardItem::App(a.clone()),
                                    parent: Some(parent.clone()),
                                });
                                false
                            }
                        });
                        normalize(&mut f.children);
                        if !f
                            .children
                            .iter()
                            .any(|a| Some(&a.instance_id) == f.last_focused_child.as_ref())
                        {
                            f.last_focused_child = None
                        }
                        keep.push(item);
                    }
                }
            }
            group.items = keep;
            normalize(&mut group.items);
        }
        self.dissolve();
        Some(())
    }

    // Clearing several invalid bindings can produce identical plain pins.
    // Keep the first placement instead of rejecting the whole layout.
    pub fn coalesce_plain_pins(&mut self) -> Option<()> {
        let mut seen = HashSet::new();
        let duplicates: Vec<_> = self
            .apps()
            .filter(|a| a.adapter == AdapterBinding::None && !seen.insert(&a.key))
            .map(|a| a.instance_id.clone())
            .collect();
        for id in duplicates {
            self.unpin(&id)?;
        }
        Some(())
    }
    pub fn valid(&self, allowed: impl Fn(&str) -> bool) -> bool {
        let mut group_ids = HashSet::new();
        if self.version != 2
            || self.columns < 4
            || self.columns % 2 != 0
            || self.groups.iter().any(|g| {
                !opaque(&g.id)
                    || !group_ids.insert(&g.id)
                    || g.label.chars().any(char::is_control)
                    || g.items.is_empty()
                    || !valid_grid(&g.items, self.columns)
            })
            || self.recent.iter().any(|(k, _)| !catalog_key(k))
        {
            return false;
        }
        let mut ids = HashSet::new();
        let mut bindings = HashSet::new();
        for r in &self.recovery {
            if let Some(parent) = &r.parent
                && (self.folder(parent).is_none() || !matches!(r.item, BoardItem::App(_)))
            {
                return false;
            }
        }
        for item in self.roots().chain(self.recovery.iter().map(|r| &r.item)) {
            if let BoardItem::Folder(f) = item
                && (!ids.insert(&f.instance_id)
                    || !f.valid(self.columns)
                    || f.label.chars().any(char::is_control)
                    || f.children.is_empty()
                    || !valid_grid(&f.children, self.columns)
                    || f.last_focused_child
                        .as_ref()
                        .is_some_and(|id| !f.children.iter().any(|a| a.instance_id == *id)))
            {
                return false;
            }
            for a in item.apps() {
                if !a.valid(self.columns)
                    || !ids.insert(&a.instance_id)
                    || !catalog_key(&a.key)
                    || !allowed(&a.key)
                    || !bindings.insert((&a.key, &a.adapter))
                    || a.adapter.parts().is_some_and(|(_, id)| !opaque(id))
                {
                    return false;
                }
            }
        }
        true
    }
    pub fn json(&self) -> Value {
        json!({"version":self.version,"columns":self.columns,"recent":self.recent,"dark":self.dark,"show_phone":self.show_phone,"app_view":format!("{:?}",self.app_view),"bottom_folders":self.bottom_folders,
            "groups":self.groups.iter().map(|g|json!({"id":g.id,"label":g.label,"items":g.items.iter().map(BoardItem::json).collect::<Vec<_>>() })).collect::<Vec<_>>(),
            "recovery":self.recovery.iter().map(|r|json!({"parent":r.parent,"item":r.item.json()})).collect::<Vec<_>>()})
    }
    pub fn parse(v: &Value) -> Option<Self> {
        if v.as_object()?.keys().any(|k| {
            !matches!(
                k.as_str(),
                "version"
                    | "columns"
                    | "recent"
                    | "dark"
                    | "items"
                    | "groups"
                    | "recovery"
                    | "show_phone"
                    | "app_view"
                    | "bottom_folders"
            )
        }) {
            return None;
        }
        let mut b = Self {
            version: number(&v["version"])?,
            columns: number(&v["columns"])?,
            recent: recent(&v["recent"])?,
            dark: v["dark"].as_bool()?,
            show_phone: match v.get("show_phone") {
                Some(x) => x.as_bool()?,
                None => true,
            },
            app_view: match v.get("app_view") {
                Some(x) => AppView::parse(x)?,
                None => AppView::Grid,
            },
            bottom_folders: match v.get("bottom_folders") {
                Some(x) => serde_json::from_value(x.clone()).ok()?,
                None => DEFAULT_FOLDERS,
            },
            groups: match (v.get("groups"), v.get("items")) {
                (Some(groups), None) => groups
                    .as_array()?
                    .iter()
                    .map(|g| {
                        if g.as_object()?.len() != 3 {
                            return None;
                        }
                        Some(TileGroup {
                            id: g["id"].as_str()?.into(),
                            label: g["label"].as_str()?.into(),
                            items: g["items"]
                                .as_array()?
                                .iter()
                                .map(BoardItem::parse)
                                .collect::<Option<_>>()?,
                        })
                    })
                    .collect::<Option<_>>()?,
                (None, Some(items)) => {
                    let items: Vec<_> = items
                        .as_array()?
                        .iter()
                        .map(BoardItem::parse)
                        .collect::<Option<_>>()?;
                    if items.is_empty() {
                        vec![]
                    } else {
                        vec![TileGroup {
                            id: "group-1".into(),
                            label: String::new(),
                            items,
                        }]
                    }
                }
                _ => return None,
            },
            recovery: v["recovery"]
                .as_array()?
                .iter()
                .map(|r| {
                    Some(RecoveryEntry {
                        parent: optional(r.get("parent")?)?,
                        item: BoardItem::parse(&r["item"])?,
                    })
                })
                .collect::<Option<_>>()?,
        };
        if !b.valid(|_| true) {
            return None;
        }
        b.compact();
        Some(b)
    }
}
fn valid_grid<T: Deref<Target = Placement>>(v: &[T], cols: u16) -> bool {
    v.iter()
        .enumerate()
        .all(|(i, p)| p.order == i && p.valid(cols) && !v[..i].iter().any(|a| a.overlaps(p)))
}
fn opaque(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}
pub fn catalog_key(key: &str) -> bool {
    key.len() == 16 && key.bytes().all(|b| b.is_ascii_hexdigit())
}
fn number<N: TryFrom<u64>>(v: &Value) -> Option<N> {
    v.as_u64()?.try_into().ok()
}
fn optional(v: &Value) -> Option<Option<String>> {
    if v.is_null() {
        Some(None)
    } else {
        Some(Some(v.as_str()?.to_owned()))
    }
}
pub fn recent(v: &Value) -> Option<Vec<(String, u64)>> {
    v.as_array()?
        .iter()
        .map(|r| {
            let k = r[0].as_str()?;
            if !catalog_key(k) || r.as_array()?.len() != 2 {
                return None;
            }
            Some((k.into(), r[1].as_u64()?))
        })
        .collect()
}
impl Placement {
    fn json(&self, kind: &str) -> Value {
        json!({"kind":kind,"instance_id":self.instance_id,"anchor":self.anchor,"size":format!("{:?}",self.size),"order":self.order})
    }
    fn parse(v: &Value) -> Option<Self> {
        if v["anchor"].as_array()?.len() != 2 {
            return None;
        }
        Some(Self {
            instance_id: v["instance_id"].as_str()?.into(),
            anchor: (number(&v["anchor"][0])?, number(&v["anchor"][1])?),
            size: TileSize::parse(&v["size"])?,
            order: number(&v["order"])?,
        })
    }
}
impl AppTile {
    fn json(&self) -> Value {
        let mut v = self.layout.json("app");
        v["key"] = json!(self.key);
        if self.live_disabled {
            v["live_disabled"] = json!(true);
        }
        v["surface"] = json!(format!("{:?}", self.surface));
        v["badge_mode"] = json!(format!("{:?}", self.badge_mode));
        v["adapter"] = json!(
            self.adapter
                .parts()
                .map(|(provider, id)| json!({"provider":provider,"binding_id":id}))
        );
        v
    }
    fn parse(v: &Value) -> Option<Self> {
        if v["kind"] != "app"
            || v.as_object()?.len() != 9 + usize::from(v.get("live_disabled").is_some())
        {
            return None;
        }
        Some(Self {
            layout: Placement::parse(v)?,
            key: v["key"].as_str()?.into(),
            surface: TileSurface::parse(&v["surface"])?,
            badge_mode: BadgeMode::parse(&v["badge_mode"])?,
            adapter: AdapterBinding::parse(v.get("adapter")?)?,
            live_disabled: v.get("live_disabled").map_or(Some(false), Value::as_bool)?,
        })
    }
}
impl BoardItem {
    fn json(&self) -> Value {
        match self {
            Self::App(a) => a.json(),
            Self::Folder(f) => {
                let mut v = f.layout.json("folder");
                v["label"] = json!(f.label);
                if f.color != FolderColor::Default {
                    v["color"] = json!(format!("{:?}", f.color));
                }
                v["last_focused_child"] = json!(f.last_focused_child);
                v["children"] = json!(f.children.iter().map(AppTile::json).collect::<Vec<_>>());
                v
            }
        }
    }
    fn parse(v: &Value) -> Option<Self> {
        match v["kind"].as_str()? {
            "app" => Some(Self::App(AppTile::parse(v)?)),
            "folder" if v.as_object()?.len() == 8 + usize::from(v.get("color").is_some()) => {
                Some(Self::Folder(FolderTile {
                    color: if v["color"].is_null() {
                        FolderColor::Default
                    } else {
                        FolderColor::parse(&v["color"])?
                    },
                    layout: Placement::parse(v)?,
                    label: v["label"].as_str()?.into(),
                    children: v["children"]
                        .as_array()?
                        .iter()
                        .map(AppTile::parse)
                        .collect::<Option<_>>()?,
                    last_focused_child: optional(v.get("last_focused_child")?)?,
                }))
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn folder_color_legacy_null_roundtrip_and_strict_fields() {
        let (mut b, ids) = sample(2);
        let id = b.create(&ids[0], &ids[1]).unwrap();
        for color in FolderColor::ALL {
            b.folder_mut(&id).unwrap().color = color;
            assert_eq!(BoardState::parse(&b.json()).as_ref(), Some(&b));
            let item = &b.groups[0].items[0];
            let mut json = item.json();
            if color == FolderColor::Default {
                assert!(json.get("color").is_none());
                json["color"] = Value::Null;
                assert_eq!(BoardItem::parse(&json).as_ref(), Some(item));
            }
            json["color"] = json!("Unknown");
            assert!(BoardItem::parse(&json).is_none());
            json.as_object_mut().unwrap().remove("color");
            json["extra"] = Value::Null;
            assert!(BoardItem::parse(&json).is_none());
        }
    }
    fn sample(n: usize) -> (BoardState, Vec<String>) {
        let mut b = BoardState::default();
        let ids = (0..n)
            .map(|i| b.pin(&format!("{i:016x}")).unwrap())
            .collect();
        (b, ids)
    }
    #[test]
    fn gapless_odd_column_flush() {
        use TileSize::*;
        for layout in [
            vec![
                (Small, 0, 0),
                (Small, 0, 1),
                (Small, 0, 2),
                (Small, 0, 3),
                (Large, 1, 0),
                (Wide, 8, 0),
            ],
            vec![
                (Medium, 0, 0),
                (Small, 2, 0),
                (Small, 2, 1),
                (Medium, 3, 0),
                (Medium, 8, 0),
            ],
        ] {
            let (mut b, ids) = sample(layout.len());
            for (p, &(size, x, y)) in b.first_items_mut().iter_mut().zip(&layout) {
                p.size = size;
                p.anchor = (x, y);
            }
            b.shift_to(ids.last().unwrap(), None, 0, (5, 0), 12)
                .unwrap();
            assert!(b.valid(|_| true));
            for (id, &(_, x, y)) in ids.iter().zip(&layout) {
                assert_eq!(b.layout(id).unwrap().anchor, (x.min(5), y));
            }
            assert_eq!(BoardState::parse(&b.json()), Some(b));
        }
    }
    #[test]
    fn block_wrap_and_sparse_offsets() {
        let (mut b, ids) = sample(9);
        for (i, p) in b.first_items_mut().iter_mut().enumerate() {
            p.size = TileSize::Small;
            p.anchor = [
                (0, 0),
                (1, 0),
                (0, 1),
                (1, 1),
                (2, 0),
                (3, 0),
                (4, 0),
                (5, 0),
                (5, 1),
            ][i];
        }
        let block = Block::from_grid(&b.grid(None, 6), &ids[..4]).unwrap();
        b.shift_block_to(&block, None, 0, (2, 0), 6).unwrap();
        for (id, at) in ids.iter().zip([
            (2, 0),
            (3, 0),
            (2, 1),
            (3, 1),
            (4, 0),
            (5, 0),
            (0, 1),
            (1, 1),
            (5, 1),
        ]) {
            assert_eq!(b.layout(id).unwrap().anchor, at);
        }
        assert!(b.valid(|_| true));
        let target = b.new_block_group(&block, 1, 11, 12).unwrap();
        assert_eq!(b.group_index(&target), Some(1));
        for p in block.at((10, 0)) {
            assert_eq!(b.layout(&p.instance_id).unwrap().anchor, p.anchor);
        }
        assert!(b.valid(|_| true));
        let (mut b, ids) = sample(4);
        for (i, p) in b.first_items_mut().iter_mut().enumerate() {
            p.size = TileSize::Small;
            p.anchor = (0, i as u16);
        }
        let sparse =
            Block::from_grid(&b.grid(None, 12), &[ids[0].clone(), ids[3].clone()]).unwrap();
        b.new_block_group(&sparse, 1, 0, 12).unwrap();
        assert_eq!(b.layout(&ids[3]).unwrap().anchor, (0, 3));
        assert_eq!(b.layout(&ids[1]).unwrap().anchor, (0, 0));
    }
    #[test]
    fn folder_block_keeps_sizes_and_dissolves_only_when_empty() {
        let (mut b, ids) = sample(5);
        let f = b.create(&ids[1], &ids[0]).unwrap();
        b.position(&ids[2], (4, 0), TileSize::Wide).unwrap();
        let incoming = Block::from_grid(&b.grid(None, 12), &ids[2..4]).unwrap();
        b.shift_block_to(&incoming, Some(&f), 0, (1, 0), 12)
            .unwrap();
        for p in incoming.at((1, 0)) {
            assert_eq!(b.layout(&p.instance_id).unwrap().anchor, p.anchor);
        }
        let outgoing = Block::from_grid(&b.grid(Some(&f), 12), &ids[1..4]).unwrap();
        b.shift_block_to(&outgoing, None, 0, (0, 2), 12).unwrap();
        assert_eq!(b.folder(&f).unwrap().children.len(), 1);
        assert_eq!(b.layout(&ids[2]).unwrap().size, TileSize::Wide);
        b.shift_to(&ids[0], None, 0, (5, 0), 12).unwrap();
        assert!(b.folder(&f).is_none() && b.valid(|_| true));
    }
    #[test]
    fn row_union_and_stable_reading_order_preview() {
        let (mut b, ids) = sample(2);
        b.position(&ids[1], (0, 30), TileSize::Medium).unwrap();
        assert_eq!(b.groups[0].items[1].anchor, (0, 2));
        b.position(&ids[0], (0, 0), TileSize::Small).unwrap();
        assert_eq!(b.groups[0].items[1].anchor, (0, 1));
        b.position(&ids[0], (3, 1), TileSize::Small).unwrap();
        assert_eq!(b.groups[0].items[0].anchor.1, 0);
        let mut json = b.json();
        json["groups"][0]["items"][1]["anchor"] = json!([3, 40]);
        assert_eq!(
            BoardState::parse(&json).unwrap().groups[0].items[1]
                .anchor
                .1,
            2
        );
        let (b, ids) = sample(3);
        for src in [0, 2] {
            let mut preview = b.clone();
            preview.shift_to(&ids[src], None, 0, (2, 0), 12).unwrap();
            assert_eq!(preview.app(&ids[1]).unwrap().anchor, (4, 0));
            assert!(preview.valid(|_| true));
            assert_eq!(b.app(&ids[1]).unwrap().anchor, (2, 0));
        }
        let (b, ids) = sample(13);
        for src in [0, 12] {
            let mut preview = b.clone();
            preview.shift_to(&ids[src], None, 0, (0, 2), 12).unwrap();
            assert_eq!(preview.app(&ids[6]).unwrap().anchor, (2, 2));
            assert_eq!(preview.app(&ids[11]).unwrap().anchor, (0, 4));
            for id in &ids[1..6] {
                assert_eq!(
                    preview.layout(id).unwrap().anchor,
                    b.layout(id).unwrap().anchor
                );
            }
            assert!(preview.valid(|_| true));
        }
    }
    #[test]
    fn mixed_grid_reflow_keeps_unaffected_prefix_and_is_reversible() {
        let (mut b, ids) = sample(30);
        for (i, p) in b.first_items_mut().iter_mut().enumerate() {
            if i < 12 {
                p.size = TileSize::Small;
                p.anchor = (i as u16, 0);
            } else {
                p.anchor.1 -= 3;
            }
        }
        let original = b.clone();
        for row in [1, 3, 5] {
            for x in 0..=10 {
                let mut next = original.clone();
                next.shift_to(&ids[12], None, 0, (x, row), 12).unwrap();
                assert!(next.valid(|_| true));
                assert_eq!(next.layout(&ids[12]).unwrap().anchor, (x, row));
                for p in next.roots() {
                    if p.size == TileSize::Small || p.anchor.1 < row && p.instance_id != ids[12] {
                        assert_eq!(p.anchor, original.layout(&p.instance_id).unwrap().anchor);
                    }
                    if p.instance_id != ids[12] {
                        assert!(p.reading().0 >= original.layout(&p.instance_id).unwrap().anchor.1);
                    }
                }
                let mut restored = original.clone();
                restored.shift_to(&ids[12], None, 0, (0, 1), 12).unwrap();
                assert_eq!(restored, original);
            }
        }
    }
    #[test]
    fn narrow_drag_keeps_unaffected_columns() {
        let (mut b, ids) = sample(12);
        b.shift_to(&ids[0], None, 0, (2, 0), 6).unwrap();
        assert_eq!(b.app(&ids[5]).unwrap().anchor, (10, 0));
        assert!(b.valid(|_| true));
        let f = b.create(&ids[1], &ids[2]).unwrap();
        b.add(&ids[3], &f, 2).unwrap();
        let prior = b.clone();
        b.shift_to(&ids[2], Some(&f), 0, (2, 0), 12).unwrap();
        assert_eq!(b.app(&ids[1]).unwrap().anchor, (4, 0));
        assert_eq!(prior.app(&ids[1]).unwrap().anchor, (2, 0));
        assert!(b.valid(|_| true));
    }
    #[test]
    fn snapped_widths_and_reversible_layout() {
        assert_eq!(window_client_width(6, false), 774.);
        assert_eq!(window_client_width(6, true), 1044.);
        for k in 3..=12 {
            let width = span_px(2 * k);
            assert_eq!(columns(width), 2 * k);
            assert_eq!(columns(width - 0.01), 2 * k - 2);
            for phone in [false, true] {
                let w = window_client_width(k, phone);
                assert_eq!(w, width + 84. + if phone { 270. } else { 0. });
                assert_eq!(window_client_width(k + 1, phone) - w, 116.);
                assert_eq!(nearest_medium(w + 57., phone), k);
            }
            let (mut b, ids) = sample(18);
            b.shift_to(&ids[0], None, 0, (2 * k - 2, 0), 2 * k).unwrap();
            assert_eq!(b.layout(&ids[0]).unwrap().anchor, (2 * k - 2, 0));
            let folder = b.create(&ids[1], &ids[2]).unwrap();
            b.shift_to(&ids[1], Some(&folder), 0, (2 * k - 2, 0), 2 * k)
                .unwrap();
            assert!(b.valid(|_| true));
            let saved = b.clone();
            for n in [6, 12, 16, 20, 6, 2 * k] {
                for parent in [None, Some(folder.as_str())] {
                    let cells = b.grid(parent, n);
                    for (i, p) in cells.iter().enumerate() {
                        assert!(p.valid(n) && !cells[..i].iter().any(|a| a.overlaps(p)));
                    }
                }
            }
            assert_eq!(BoardState::parse(&saved.json()), Some(b));
        }
    }
    #[test]
    fn exact_grid() {
        assert_eq!(
            TileSize::ALL.map(TileSize::pixels),
            [(52., 52.), (110., 110.), (226., 110.), (226., 226.)]
        );
        assert_eq!(
            [0., 225., 226., 341., 342., 457., 458., 689., 690., 910.].map(columns),
            [4, 4, 4, 4, 6, 6, 8, 10, 12, 14]
        );
        assert_eq!(inset(710.), 10.);
        assert_eq!(inset(190.), 0.);
        assert_eq!(TileSize::ALL.map(TileSize::capacity), [2, 4, 8, 16])
    }
    #[test]
    fn reserve_displace_and_restore() {
        let (mut b, ids) = sample(14);
        b.position(&ids[2], (8, 9), TileSize::Small).unwrap();
        b.position(&ids[0], (0, 0), TileSize::Wide).unwrap();
        assert_eq!(b.app(&ids[1]).unwrap().anchor, (4, 0));
        assert_eq!(b.app(&ids[2]).unwrap().anchor, (8, 6));
        b.position(&ids[5], (11, 1), TileSize::Large).unwrap();
        assert_eq!(b.app(&ids[5]).unwrap().anchor, (8, 1));
        assert!(b.valid(|_| true));
        let original = b.grid(None, 12);
        for cols in [4, 6, 8] {
            let view = b.grid(None, cols);
            assert_eq!(view.len(), original.len());
            for (i, p) in view.iter().enumerate() {
                assert!(p.anchor.0 + p.size.units().0 <= cols);
                assert!(view[..i].iter().all(|other| !p.overlaps(other)))
            }
        }
        assert_eq!(b.grid(None, 12), original);
        assert_eq!(BoardState::parse(&b.json()), Some(b));
    }
    fn neighbor<'a>(grid: &'a [Placement], from: &str, delta: (i16, i16)) -> Option<&'a str> {
        let rects: Vec<_> = grid
            .iter()
            .map(|p| FocusRect::new(p, f32::from(p.anchor.1) * STEP))
            .collect();
        let start = rects.iter().find(|p| p.id == from)?;
        let (x, y) = start.center();
        let target = start.neighbor(&rects, delta, if delta.0 != 0 { y } else { x })?;
        grid.iter()
            .find(|p| p.instance_id == target.id)
            .map(|p| p.instance_id.as_str())
    }
    #[test]
    fn sticky_horizontal_row_survives_large_tile() {
        let (mut b, ids) = sample(4);
        for (p, (x, y, size)) in b.first_items_mut().iter_mut().zip([
            (0, 0, TileSize::Medium),
            (2, 0, TileSize::Large),
            (6, 2, TileSize::Medium),
            (0, 2, TileSize::Medium),
        ]) {
            p.anchor = (x, y);
            p.size = size;
        }
        let grid: Vec<_> = b
            .roots()
            .map(|p| FocusRect::new(p, 40. + f32::from(p.anchor.1) * STEP))
            .collect();
        let sticky = grid[3].center().1;
        let large = grid[3].neighbor(&grid, (1, 0), sticky).unwrap();
        assert_eq!(large.id, ids[1]);
        assert_eq!(large.neighbor(&grid, (-1, 0), sticky).unwrap().id, ids[3]);
        assert_eq!(large.neighbor(&grid, (1, 0), sticky).unwrap().id, ids[2]);
    }
    #[test]
    fn navigation_prefers_overlapping_edges() {
        let (b, ids) = sample(9);
        let g = b.grid(None, 12);
        assert_eq!(neighbor(&g, &ids[0], (1, 0)), Some(ids[1].as_str()));
        assert_eq!(neighbor(&g, &ids[0], (0, 1)), Some(ids[6].as_str()));
        assert_eq!(neighbor(&g, &ids[6], (0, -1)), Some(ids[0].as_str()));
        assert_eq!(neighbor(&g, &ids[0], (-1, 0)), None);
    }
    #[test]
    fn ownership_and_dissolution() {
        let (mut b, ids) = sample(4);
        b.position(&ids[0], (1, 0), TileSize::Large).unwrap();
        b.surface(&ids[0], TileSurface::Light).unwrap();
        let f = b.create(&ids[0], &ids[1]).unwrap();
        b.rename(&f, "   ").unwrap();
        assert_eq!(b.folder(&f).unwrap().label, "");
        assert!(b.add(&f, &f, 0).is_none());
        assert!(b.add(&ids[1], &f, 0).is_none());
        b.add(&ids[2], &f, 0).unwrap();
        b.reorder(&ids[0], 0).unwrap();
        b.position(&f, (0, 0), TileSize::Small).unwrap();
        assert_eq!(b.folder(&f).unwrap().children[0].size, TileSize::Large);
        let before = b.clone();
        b.unpin(&ids[1]).unwrap();
        b.unpin(&ids[2]).unwrap();
        assert_eq!(b.folder(&f).unwrap().children.len(), 1);
        b.move_out(&ids[0], None).unwrap();
        assert!(b.folder(&f).is_none());
        assert_eq!(b.app(&ids[0]).unwrap().surface, TileSurface::Light);
        assert_eq!(b.app(&ids[0]).unwrap().size, TileSize::Large);
        b = before;
        b.ungroup(&f).unwrap();
        assert_eq!(b.roots().count(), 4);
        assert!(b.valid(|_| true))
    }
    #[test]
    fn reject_invalid_layouts() {
        let (mut b, ids) = sample(4);
        let f = b.create(&ids[0], &ids[1]).unwrap();
        let (_, i) = b.root(&f).unwrap();
        let good = b.json();
        for (field, val) in [
            ("size", json!("Tiny")),
            ("anchor", json!([11, 1])),
            ("anchor", json!([0, 65535])),
            ("last_focused_child", json!("missing")),
            ("instance_id", json!(ids[0])),
            ("order", json!(99)),
        ] {
            let mut v = good.clone();
            v["groups"][0]["items"][i][field] = val;
            assert!(BoardState::parse(&v).is_none())
        }
        for val in [
            good["groups"][0]["items"][i].clone(),
            good["groups"][0]["items"][i]["children"][0].clone(),
        ] {
            let mut v = good.clone();
            v["groups"][0]["items"][i]["children"][1] = val;
            assert!(BoardState::parse(&v).is_none())
        }
        let mut v = good.clone();
        v["groups"][0]["items"][i]["children"][0]["adapter"] =
            json!({"provider":"Mail","binding_id":"a@example.test"});
        assert!(BoardState::parse(&v).is_none());
        assert!(!b.valid(|key| key != b.app(&ids[0]).unwrap().key))
    }
    #[test]
    fn undo_preserves_theme_history_and_gaps() {
        let (mut b, ids) = sample(5);
        let f = b.create(&ids[0], &ids[1]).unwrap();
        b.position(&ids[0], (8, 6), TileSize::Large).unwrap();
        let before = b.clone();
        let mut undo = vec![LayoutSnapshot::from_board(before.clone())];
        b.add(&ids[2], &f, 0).unwrap();
        assert_eq!(b.app(&ids[0]).unwrap().anchor, (8, 2));
        undo.push(LayoutSnapshot::from_board(b.clone()));
        b.ungroup(&f).unwrap();
        b.dark = true;
        b.recent.push(("0123456789abcdef".into(), 123));
        undo.pop().unwrap().restore(&mut b);
        assert_eq!(b.folder(&f).unwrap().children.len(), 3);
        undo.pop().unwrap().restore(&mut b);
        assert_eq!(b.groups, before.groups);
        assert!(b.dark);
        assert_eq!(b.recent.len(), 1)
    }
    #[test]
    fn exact_recovery_including_folder() {
        let (mut b, ids) = sample(3);
        let f = b.create(&ids[0], &ids[1]).unwrap();
        let key = b.app(&ids[1]).unwrap().key.clone();
        b.reconcile(|k| (k != key).then_some(true)).unwrap();
        assert_eq!(b.recovery.len(), 1);
        assert!(b.app(&ids[1]).is_none());
        let mut reloaded = BoardState::parse(&b.json()).unwrap();
        reloaded.reconcile(|_| Some(true)).unwrap();
        assert_eq!(reloaded.folder(&f).unwrap().children.len(), 2);
        reloaded.reconcile(|_| None).unwrap();
        assert!(reloaded.groups.is_empty());
        reloaded.reconcile(|_| Some(true)).unwrap();
        assert!(reloaded.valid(|_| true));
        assert_eq!(reloaded.apps().count(), 3)
    }

    #[test]
    fn legacy_items_and_grouped_v2_round_trip() {
        let (mut b, ids) = sample(40);
        for i in 0..4 {
            b.create(&ids[2 * i], &ids[2 * i + 1]).unwrap();
        }
        b.position(&ids[9], (4, 4), TileSize::Wide).unwrap();
        b.all_apps_mut()
            .find(|a| a.instance_id == ids[9])
            .unwrap()
            .adapter = AdapterBinding::Spotify("test".into());
        b.dark = true;
        b.show_phone = false;
        b.bottom_folders[2] = false;
        b.recent.push((b.app(&ids[9]).unwrap().key.clone(), 53));
        let mut legacy = b.json();
        legacy["items"] = legacy["groups"][0]["items"].take();
        legacy.as_object_mut().unwrap().remove("groups");
        let mut loaded = BoardState::parse(&legacy).unwrap();
        assert_eq!(loaded, b);
        assert_eq!(loaded.groups[0].id, "group-1");
        assert_eq!(loaded.groups[0].label, "");
        assert_eq!(loaded.roots().count(), 36);
        let id = loaded.new_group(&ids[9], 1).unwrap();
        loaded.rename_group(&id, "Media").unwrap();
        let data = loaded.json();
        assert!(data.get("items").is_none());
        assert_eq!(BoardState::parse(&data), Some(loaded));
        let mut ambiguous = data.clone();
        ambiguous["items"] = json!([]);
        assert!(BoardState::parse(&ambiguous).is_none());
        for (field, val) in [
            ("id", json!("group-1")),
            ("id", json!("bad id")),
            ("items", json!([])),
            ("label", json!("a\nb")),
        ] {
            let mut bad = data.clone();
            bad["groups"][1][field] = val;
            assert!(BoardState::parse(&bad).is_none());
        }
        let mut bad = data.clone();
        bad["groups"][1]["items"][0]["instance_id"] =
            data["groups"][0]["items"][0]["instance_id"].clone();
        assert!(BoardState::parse(&bad).is_none());
        let mut bad = data.clone();
        bad["recovery"] = json!([{"parent":null,"item":data["groups"][1]["items"][0]}]);
        assert!(BoardState::parse(&bad).is_none());
    }
    #[test]
    fn group_transfers_navigation_and_merge() {
        let (mut b, ids) = sample(8);
        let g = b.new_group(&ids[6], 1).unwrap();
        b.move_to_group(&ids[7], &g).unwrap();
        b.rename_group(&g, " Games ").unwrap();
        assert_eq!(b.groups[1].label, "Games");
        let cells = b.grid(None, 12);
        assert_eq!(neighbor(&cells, &ids[1], (0, 1)), Some(ids[7].as_str()));
        assert_eq!(neighbor(&cells, &ids[7], (0, -1)), Some(ids[1].as_str()));
        b.shift_to(&ids[0], None, 1, (0, 0), 12).unwrap();
        assert_eq!(b.app(&ids[6]).unwrap().anchor, (2, 0));
        b.position(&ids[0], (0, 0), TileSize::Wide).unwrap();
        let f = b.create(&ids[0], &ids[2]).unwrap();
        b.add(&ids[7], &f, 0).unwrap();
        b.move_to_group(&f, &g).unwrap();
        b.move_out(&ids[0], None).unwrap();
        assert_eq!(b.owner(&ids[0]), Some(1));
        assert_eq!(b.app(&ids[0]).unwrap().size, TileSize::Wide);
        b.ungroup(&f).unwrap();
        assert_eq!(b.owner(&ids[2]), Some(1));
        b.reorder_group(&g, 0).unwrap();
        b.reorder_group(&g, 1).unwrap();
        b.merge_above(&g).unwrap();
        assert_eq!(b.groups.len(), 1);
        assert_eq!(b.apps().count(), 8);
        assert!(b.valid(|_| true));
        let g = b.new_group(&ids[1], 1).unwrap();
        b.unpin(&ids[1]).unwrap();
        assert!(b.group_index(&g).is_none());
    }
}
