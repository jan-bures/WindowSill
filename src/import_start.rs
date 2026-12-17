//! Import only identities in the verified catalog. Never follow a path supplied by JSON.
use crate::{
    App, Prefs, adapters,
    board::{AppTile, BoardItem, BoardState, FolderTile, Placement, TileSize},
    windows,
};
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::Write,
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Command, Stdio},
};

#[derive(Debug, PartialEq)]
pub enum ImportedPin {
    Link(String),
    Package(String),
    Folder(String, Vec<ImportedPin>),
    Unknown,
}
pub type Layout = Result<Vec<ImportedPin>, &'static str>;

pub fn parse_start_layout(json: &str) -> Layout {
    fn parse(item: &Value) -> ImportedPin {
        if let Some(s) = item["desktopAppLink"].as_str() {
            return ImportedPin::Link(s.into());
        }
        if let Some(s) = item["packagedAppId"].as_str() {
            return ImportedPin::Package(s.into());
        }
        let folder = item.get("folder").filter(|f| f.is_object()).unwrap_or(item);
        if let Some(children) = folder["pinnedList"]
            .as_array()
            .or_else(|| item["folder"].as_array())
        {
            let label = folder["name"]
                .as_str()
                .or_else(|| item["folder"].as_str())
                .map(str::trim)
                .filter(|s| {
                    !s.is_empty() && !s.contains(['\\', '/']) && !s.chars().any(char::is_control)
                })
                .unwrap_or("New folder");
            return ImportedPin::Folder(label.into(), children.iter().map(parse).collect());
        }
        ImportedPin::Unknown
    }
    let root: Value = serde_json::from_str(json.trim_start_matches('\u{feff}'))
        .map_err(|_| "Invalid Start export")?;
    let list = root["pinnedList"]
        .as_array()
        .ok_or("Missing Start pin list")?;
    Ok(list.iter().map(parse).collect())
}

pub fn run_export_start_layout() -> Layout {
    const FAILED: &str = "Couldn’t export Windows Start pins";
    let id = adapters::store::new_id().ok_or(FAILED)?;
    let dir = std::env::temp_dir().join(format!("WindowSill-{id}"));
    let file = dir.join("pins.json");
    let shell = PathBuf::from(std::env::var_os("SystemRoot").ok_or(FAILED)?)
        .join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    fs::create_dir(&dir).map_err(|_| FAILED)?;
    // Pass the path as data, never interpolate it into a PowerShell command.
    let result = Command::new(shell)
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "$ErrorActionPreference='Stop'; Export-StartLayout -LiteralPath $env:FM_START_EXPORT",
        ])
        .env("FM_START_EXPORT", &file)
        .creation_flags(0x08000000)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .ok()
        .filter(|s| s.success())
        .and_then(|_| fs::read_to_string(&file).ok());
    let removed = fs::remove_file(&file);
    let cleaned = fs::remove_dir(&dir);
    if removed.is_err() || cleaned.is_err() {
        return Err(FAILED);
    }
    parse_start_layout(&result.ok_or(FAILED)?)
}

fn expand(path: &str) -> Option<String> {
    if path.contains('\0') {
        return None;
    }
    let mut expanded = String::new();
    let mut rest = path;
    while let Some((before, after)) = rest.split_once('%') {
        expanded.push_str(before);
        let Some((var, tail)) = after.split_once('%') else {
            rest = after;
            expanded.push('%');
            break;
        };
        if let Ok(value) = std::env::var(var) {
            expanded.push_str(&value);
        } else {
            expanded.push('%');
            expanded.push_str(var);
            expanded.push('%');
        }
        rest = tail;
    }
    expanded.push_str(rest);
    Some(expanded)
}
// Lexical normalization only. In particular, do not canonicalize a UNC path via the filesystem.
fn canonical(path: &str) -> Option<String> {
    let s = path.replace('/', r"\").to_lowercase();
    let (drive, tail) = s.split_once(r":\")?;
    if drive.len() != 1 || !drive.as_bytes()[0].is_ascii_alphabetic() || tail.contains(':') {
        return None;
    }
    let mut parts = vec![];
    for part in tail.split('\\') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            _ => parts.push(part),
        }
    }
    Some(format!(r"{drive}:\{}", parts.join(r"\")))
}

struct Index<'a> {
    paths: HashMap<String, &'a App>,
    packages: HashMap<String, &'a App>,
}
impl<'a> Index<'a> {
    fn new(apps: &'a [App]) -> Self {
        let mut paths = HashMap::new();
        let mut packages = HashMap::new();
        for app in apps {
            let e = &app.source;
            if e.kind == 2 {
                packages.insert(e.identity.to_lowercase(), app);
            } else if matches!(e.kind, 0 | 1) {
                for path in std::iter::once(&e.path).chain(&e.aliases) {
                    if let Some(key) = canonical(path) {
                        paths.insert(key, app);
                    }
                }
            }
        }
        Self { paths, packages }
    }
    fn lookup(&self, pin: &ImportedPin) -> Option<&'a App> {
        match pin {
            ImportedPin::Package(id) => self.packages.get(&id.to_lowercase()).copied(),
            ImportedPin::Link(path) => self.paths.get(&canonical(&expand(path)?)?).copied(),
            _ => None,
        }
    }
}
#[derive(Default, Debug)]
pub struct ImportSummary {
    pub imported: usize,
    pub preserved_adapters: usize,
    pub skipped_excluded: usize,
    pub skipped_missing: usize,
    pub skipped_duplicates: usize,
    pub valid: bool,
}
fn leaves<'a>(pins: &'a [ImportedPin], out: &mut Vec<&'a ImportedPin>) {
    for pin in pins {
        if let ImportedPin::Folder(_, children) = pin {
            leaves(children, out)
        } else {
            out.push(pin)
        }
    }
}

pub fn apply_import(
    board: &mut BoardState,
    apps: &[App],
    imported: &[ImportedPin],
) -> ImportSummary {
    let index = Index::new(apps);
    let mut summary = ImportSummary::default();
    let mut seen = HashSet::new();
    let mut used = HashSet::new();
    let mut next = board.clone();
    next.groups.clear();
    // Start doesn't describe the previous board's folders. Detached missing children
    // must still be recoverable without pointing at a removed parent.
    for r in &mut next.recovery {
        r.parent = None;
    }
    let mut resolve = |pin: &ImportedPin| -> Option<AppTile> {
        let Some(app) = index.lookup(pin) else {
            summary.skipped_missing += 1;
            return None;
        };
        if app.art_missing {
            summary.skipped_missing += 1;
            return None;
        }
        if !seen.insert(&app.key) {
            summary.skipped_duplicates += 1;
            return None;
        }
        let tile = board
            .pin_for(&app.key)
            .or_else(|| board.apps().find(|a| a.key == app.key))
            .cloned()
            .unwrap_or_else(|| AppTile::plain(app.key.clone(), 0));
        used.insert(tile.instance_id.clone());
        summary.imported += 1;
        Some(tile)
    };
    for (i, pin) in imported.iter().enumerate() {
        if let ImportedPin::Folder(label, pins) = pin {
            // The board supports one level of folders. Preserve deeper source order.
            let mut list = vec![];
            leaves(pins, &mut list);
            let mut group = BoardState::default();
            *group.first_items_mut() = list
                .into_iter()
                .filter_map(&mut resolve)
                .map(BoardItem::App)
                .collect();
            if group.groups[0].items.is_empty() {
                continue;
            }
            if group.pack_in_order().is_none() {
                return summary;
            }
            let children: Vec<AppTile> = group
                .groups
                .remove(0)
                .items
                .into_iter()
                .filter_map(|p| match p {
                    BoardItem::App(a) => Some(a),
                    _ => None,
                })
                .collect();
            // Start supplies no stable folder ID. Match membership independently
            // of order, label and export slot to avoid coloring an unrelated folder.
            let color = board
                .roots()
                .find_map(|item| match item {
                    BoardItem::Folder(f)
                        if f.children.len() == children.len()
                            && children.iter().all(|a| {
                                f.children.iter().any(|b| a.instance_id == b.instance_id)
                            }) =>
                    {
                        Some(f.color)
                    }
                    _ => None,
                })
                .unwrap_or_default();
            next.first_items_mut().push(BoardItem::Folder(FolderTile {
                color,
                layout: Placement {
                    instance_id: format!("start-folder-{i}"),
                    anchor: (0, 0),
                    order: 0,
                    size: TileSize::Medium,
                },
                children,
                label: label.clone(),
                last_focused_child: None,
            }));
        } else if let Some(tile) = resolve(pin) {
            next.first_items_mut().push(BoardItem::App(tile))
        }
    }
    for tile in board.apps().filter(|a| a.adapter.parts().is_some()) {
        summary.preserved_adapters += 1;
        if !used.contains(&tile.instance_id) {
            next.first_items_mut().push(BoardItem::App(tile.clone()));
        }
    }
    crate::adapters::reconcile(&mut next, apps);
    if summary.imported > 0 && next.pack_in_order().is_some() && next.valid(|_| true) {
        summary.valid = true;
        *board = next;
    }
    summary
}

fn import_file(path: PathBuf) -> Result<String, &'static str> {
    let mut prefs = Prefs::load(Some(path));
    if prefs.damaged {
        return Err("invalid_state");
    }
    let pins = run_export_start_layout().map_err(|_| "export_failed")?;
    let (entries, _, status) = windows::catalog();
    if status != 0 {
        return Err("catalog_incomplete");
    }
    let mut apps: Vec<_> = entries.into_iter().map(App::new).collect();
    let index = Index::new(&apps);
    let mut list = vec![];
    leaves(&pins, &mut list);
    let exported = list.len();
    let keys: HashSet<_> = list
        .into_iter()
        .filter_map(|p| index.lookup(p))
        .map(|a| a.key.clone())
        .collect();
    let (mut icons, mut msi, mut urls, mut packages) = (0, 0, 0, 0);
    for a in apps.iter_mut().filter(|a| keys.contains(&a.key)) {
        if let Some(b) = a.source.icon() {
            icons += 1;
            msi += usize::from(b.advertised);
            urls += usize::from(a.source.identity.starts_with("url:"));
            packages += usize::from(a.source.kind == 2);
        } else {
            a.art_missing = true
        }
    }
    if !prefs.prepare_catalog(&apps, false) {
        return Err("invalid_layout");
    }
    let mut next = prefs.board.clone();
    let r = apply_import(&mut next, &apps, &pins);
    if !r.valid {
        return Err("no_valid_layout");
    }
    prefs.save_import(next).ok_or("save_failed")?;
    if !prefs.same_pins_on_disk() {
        return Err("readback_failed");
    }
    Ok(format!(
        "exported={exported} imported={} preserved_adapters={} skipped_excluded={} skipped_missing={} skipped_duplicates={} icons={icons} msi={msi} urls={urls} packages={packages}",
        r.imported,
        r.preserved_adapters,
        r.skipped_excluded,
        r.skipped_missing,
        r.skipped_duplicates
    ))
}
pub fn cli(path: PathBuf) -> i32 {
    let result = windows::in_apartment(|| import_file(path));
    let code = i32::from(result.is_err());
    let _ = writeln!(
        std::io::stdout(),
        "{}",
        result.unwrap_or_else(|e| format!("import_failed={e}"))
    );
    code
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        board::{AdapterBinding, BadgeMode, LayoutSnapshot, TileSurface},
        windows::Entry,
    };
    fn app(i: usize) -> App {
        App::new(Entry {
            aliases: vec![],
            kind: 2,
            name: format!("Sample {i}"),
            path: String::new(),
            identity: format!("Package_{i}!Test"),
        })
    }
    fn pin(app: &App) -> ImportedPin {
        ImportedPin::Package(app.source.identity.to_lowercase())
    }

    #[test]
    fn reimport_matches_color_by_membership() {
        use crate::board::FolderColor;
        let apps = [app(0), app(1), app(2)];
        let folder = |i: usize, j: usize| {
            ImportedPin::Folder("Tools".into(), vec![pin(&apps[i]), pin(&apps[j])])
        };
        let mut board = BoardState::default();
        assert!(apply_import(&mut board, &apps, &[folder(0, 1)]).valid);
        board.folder_mut("start-folder-0").unwrap().color = FolderColor::Blue;
        assert!(apply_import(&mut board, &apps, &[pin(&apps[2]), folder(1, 0)]).valid);
        assert_eq!(
            board.folder("start-folder-1").unwrap().color,
            FolderColor::Blue
        );
        assert!(apply_import(&mut board, &apps, &[pin(&apps[0]), folder(1, 2)]).valid);
        assert_eq!(
            board.folder("start-folder-1").unwrap().color,
            FolderColor::Default
        );
    }
    #[test]
    fn layout_bom_aliases_environment_and_nested_folder() {
        let text = r#"{"pinnedList":[{"desktopAppLink":"%APPDATA%\\One.lnk"},
        {"name":"Group","pinnedList":[{"desktopAppLink":"%ALLUSERSPROFILE%\\Two.url"},
        {"folder":{"name":"Inner","pinnedList":[{"packagedAppId":"PACKAGE_2!TEST"}]}}]}]}"#;
        let pins = parse_start_layout(&format!("\u{feff}{text}")).unwrap();
        let mut apps = [app(0), app(1), app(2)];
        apps[0].source.kind = 0;
        apps[0].source.path = r"C:\Other.lnk".into();
        apps[0]
            .source
            .aliases
            .push(format!(r"{}\.\ONE.LNK", std::env::var("APPDATA").unwrap()));
        apps[1].source.kind = 1;
        apps[1].source.path = format!("{}/two.url", std::env::var("ALLUSERSPROFILE").unwrap());
        let mut board = BoardState::default();
        let r = apply_import(&mut board, &apps, &pins);
        assert!(r.valid && r.imported == 3);
        assert_eq!(board.roots().count(), 2);
        let BoardItem::Folder(f) = &board.groups[0].items[1] else {
            panic!()
        };
        assert_eq!(f.label, "Group");
        assert_eq!(f.children.len(), 2);
        assert!(board.apps().map(|a| &a.key).eq(apps.iter().map(|a| &a.key)));
        assert_eq!(BoardState::parse(&board.json()), Some(board));
        assert!(parse_start_layout("{}").is_err());
        assert!(parse_start_layout(r#"{"pinnedList":null}"#).is_err());
    }
    #[test]
    fn keeps_custom_tiles_multiple_bindings_unlisted_live_and_undo() {
        let mut apps: Vec<_> = (0..5).map(app).collect();
        for (i, key) in [(0, crate::adapters::SPOTIFY), (3, crate::adapters::MAIL)] {
            apps[i].source.path = key.into();
            apps[i].source.identity = key.into();
        }
        let mut board = BoardState {
            dark: true,
            recent: vec![(apps[1].key.clone(), 124)],
            ..Default::default()
        };
        let mut live = AppTile::plain(apps[0].key.clone(), 0);
        live.instance_id = "custom".into();
        live.adapter = AdapterBinding::Spotify("bound".into());
        live.size = TileSize::Wide;
        live.surface = TileSurface::Light;
        live.badge_mode = BadgeMode::Hidden;
        board.first_items_mut().push(BoardItem::App(live.clone()));
        let mut other = live.clone();
        other.instance_id = "second".into();
        other.adapter = AdapterBinding::Spotify("second".into());
        board.first_items_mut().push(BoardItem::App(other));
        let mut absent = AppTile::plain(apps[3].key.clone(), 2);
        absent.adapter = AdapterBinding::Mail("extra".into());
        board.first_items_mut().push(BoardItem::App(absent));
        board.pack_in_order().unwrap();
        let id = board.pin(&apps[2].key).unwrap();
        board.create(&live.instance_id, &id).unwrap();
        let old = board.clone();
        let undo = LayoutSnapshot::from_board(old.clone());
        let result = apply_import(&mut board, &apps, &[pin(&apps[1]), pin(&apps[0])]);
        assert!(result.valid);
        assert_eq!((result.imported, result.preserved_adapters), (2, 3));
        assert_eq!(board.apps().count(), 4);
        // With two live instances, the first in the original board occupies the
        // exported slot and the other survives at the end, even inside a folder.
        let first = old.apps().find(|a| a.key == apps[0].key).unwrap();
        assert_eq!(board.groups[0].items[1].instance_id, first.instance_id);
        assert!(board.app("second").is_some());
        let tile = board.app("custom").unwrap();
        assert_eq!(tile.adapter, live.adapter);
        assert_eq!(tile.size, live.size);
        assert_eq!(tile.surface, live.surface);
        assert_eq!(tile.badge_mode, live.badge_mode);
        assert!(board.dark && board.recent == old.recent);
        assert_eq!(BoardState::parse(&board.json()), Some(board.clone()));
        undo.restore(&mut board);
        assert_eq!(board, old);
    }
    #[test]
    fn teams_plain_duplicate_missing_and_empty_import() {
        let mut apps = [app(0), app(1)];
        apps[1] = App::new(Entry {
            kind: 0,
            name: "Sample".into(),
            path: r"C:\Sample.lnk".into(),
            identity: "C:\\Sample\\Teams.exe\n".into(),
            aliases: vec![],
        });
        let mut board = BoardState::default();
        let r = apply_import(
            &mut board,
            &apps,
            &[
                pin(&apps[0]),
                pin(&apps[0]),
                ImportedPin::Package("MSTeams_x!App".into()),
                ImportedPin::Link(r"c:\sample.lnk".into()),
                pin(&app(3)),
                ImportedPin::Unknown,
            ],
        );
        assert_eq!(
            (
                r.imported,
                r.skipped_excluded,
                r.skipped_missing,
                r.skipped_duplicates
            ),
            (2, 0, 3, 1)
        );
        assert!(
            board
                .pin_for(&apps[1].key)
                .unwrap()
                .adapter
                .parts()
                .is_none()
        );
        let old = board.clone();
        assert!(!apply_import(&mut board, &apps, &[ImportedPin::Unknown]).valid);
        assert_eq!(old, board);
    }
    #[test]
    fn large_grid_mixed_sizes_keeps_exact_order_and_round_trips() {
        let apps: Vec<_> = (0..150).map(app).collect();
        let mut board = BoardState::default();
        for (i, size) in [
            (5, TileSize::Wide),
            (9, TileSize::Small),
            (11, TileSize::Large),
        ] {
            let mut tile = AppTile::plain(apps[i].key.clone(), 0);
            tile.size = size;
            board.first_items_mut().push(BoardItem::App(tile));
        }
        board.pack_in_order().unwrap();
        let pins: Vec<_> = apps.iter().map(pin).collect();
        let r = apply_import(&mut board, &apps, &pins);
        assert!(r.valid && r.imported == 150 && board.valid(|_| true));
        assert!(board.apps().map(|a| &a.key).eq(apps.iter().map(|a| &a.key)));
        assert!(board.roots().map(|p| (p.anchor.1, p.anchor.0)).is_sorted());
        for width in [4, 6, 8, 12] {
            let g = board.grid(None, width);
            for (i, p) in g.iter().enumerate() {
                assert!(
                    p.anchor.0 + p.size.units().0 <= width
                        && g[..i].iter().all(|other| !p.overlaps(other))
                );
            }
        }
        let raw = board.json().to_string();
        assert!(!raw.contains("Package_") && !raw.contains("Sample"));
        assert_eq!(
            BoardState::parse(&serde_json::from_str(&raw).unwrap()),
            Some(board)
        );
    }
    #[test]
    fn backups_are_immutable_and_conflicts_do_not_commit() {
        let dir =
            std::env::temp_dir().join(format!("fm-import-{}", adapters::store::new_id().unwrap()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("state.json");
        let backup = dir.join("state.pre-import.bak.json");
        let first = BoardState::default().json().to_string();
        fs::write(&path, &first).unwrap();
        let mut prefs = Prefs::load(Some(path.clone()));
        let apps = [app(0), app(1)];
        assert!(prefs.prepare_catalog(&apps, false));
        let mut next = prefs.board.clone();
        next.pin(&apps[0].key).unwrap();
        prefs.save_import(next.clone()).unwrap();
        let second = fs::read(&path).unwrap();
        next.pin(&apps[1].key).unwrap();
        prefs.save_import(next.clone()).unwrap();
        assert_eq!(fs::read_to_string(&backup).unwrap(), first);
        assert!(
            fs::read_dir(&dir)
                .unwrap()
                .any(|e| fs::read(e.unwrap().path()).unwrap() == second)
        );
        fs::write(&path, b"conflict").unwrap();
        assert!(prefs.save_import(BoardState::default()).is_none());
        assert_eq!(prefs.board, next);
        assert_eq!(fs::read(&path).unwrap(), b"conflict");
        for entry in fs::read_dir(&dir).unwrap() {
            fs::remove_file(entry.unwrap().path()).unwrap();
        }
        fs::remove_dir(dir).unwrap();
    }
}
