//! Public proof is isolated from the installed catalog, search provider, and production settings.
use super::*;
use rune::{Env, Runtime};
use std::path::Path;
type Harness = Runtime<State>;
fn settle(rt: &mut Harness) {
    for _ in 0..24 {
        rt.frame(1. / 60.);
    }
}
fn key(rt: &mut Harness, key: Key) {
    rt.key(KeyEvent {
        key,
        mods: Default::default(),
    });
    rt.frame(1. / 60.);
}
fn scroll_to(rt: &mut Harness, key: &str) {
    let target = key.to_owned();
    rt.update(move |_, tx| tx.scroll_into_view(target));
    settle(rt);
}
#[track_caller]
fn click(rt: &mut Harness, key: &str) {
    let (x, y) = rt
        .find(key)
        .unwrap_or_else(|| panic!("missing control {key}"));
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(1. / 60.);
}
fn capture(rt: &mut Harness, out: &Path, name: &str) {
    assert!(rt.state.private_test && rt.state.workers.is_none());
    if cfg!(test) {
        settle(rt);
        return;
    }
    settle(rt);
    let im = rt.capture_subtree_pixels("workspace").unwrap();
    let (w, height) = im.size();
    let h = match name {
        "TaskbarNotificationsEmptyCompact" => 236,
        "TaskbarAiRingsLight"
        | "TaskbarCompactLight"
        | "TaskbarCompactDark"
        | "TaskbarNativeFlyoutHighlight"
        | "TaskbarMusicAutoHidden"
        | "TaskbarPromotedTrayLight"
        | "TaskbarPromotedTrayDark"
        | "TaskbarEditMode"
        | "TaskbarCompactClockNoYear"
        | "TaskbarRearrangedLayout" => 120,
        "TaskbarMinimizedPreviewFallback" => 246,
        "TaskbarOverflowDraggable"
        | "TaskbarFlyoutInputWin11"
        | "TaskbarInputCleanRightPill"
        | "TaskbarPreviewMediaActions" => 320,
        "TaskbarNotificationsWin11" | "TaskbarNotificationSwiping" | "TaskbarCalendarWin11" => 534,
        "TaskbarAppJumpListMenu" => 436,
        _ => height,
    };
    image::save_buffer(
        out.join(format!("{name}.png")),
        &im.rgba()[((height - h) * w * 4) as usize..],
        w,
        h,
        image::ColorType::Rgba8,
    )
    .unwrap();
    std::fs::write(
        out.join(format!("{name}.json")),
        rt.accessibility_json().to_string(),
    )
    .unwrap();
}
// Reserved fixture kinds use local bitmap art even in a packaged headless run.
// This also keeps the catalog worker and the repeatability check independent of COM.
pub(super) fn fixture_icon(id: i32) -> windows::Bitmap {
    let image = image::RgbaImage::from_fn(64, 64, |x, y| {
        let (x, y) = (x as i32, y as i32);
        let circle = |a: i32, b: i32, r: i32| (x - a).pow(2) + (y - b).pow(2) <= r * r;
        let rounded = |l: i32, t: i32, r: i32, b: i32, rad: i32| {
            circle(x.clamp(l + rad, r - rad), y.clamp(t + rad, b - rad), rad)
        };
        let white = 0xffffff;
        let mut color = match id {
            201 if circle(22, 34, 13)
                || circle(36, 27, 17)
                || circle(48, 39, 12)
                || rounded(4, 31, 54, 51, 10) =>
            {
                if y > 45 - x / 3 {
                    0x26b5f9
                } else if x < 30 {
                    0x087cdc
                } else {
                    0x184ca9
                }
            }
            201 => 0,
            202 if y > 55 - (x - 32).abs() / 2 || y < 9 || (x - 32).abs() > 20 => 0,
            202 if x >= 32 && x <= 46 && (15..=47 - (x - 32) / 2).contains(&y) => white,
            202 => 0x2464d9,
            3 if rounded(3, 10, 30, 31, 5) => 0xffaa21,
            3 if rounded(3, 16, 60, 54, 5) => 0xf18a20,
            3 => 0,
            71 if !circle(32, 32, 28) => 0,
            71 if circle(22, 42, 6)
                || circle(42, 38, 6)
                || (24..=28).contains(&x) && (20..=42).contains(&y)
                || (44..=48).contains(&x) && (16..=38).contains(&y)
                || (24..=48).contains(&x) && (121..=152).contains(&(y * 5 + x)) =>
            {
                white
            }
            71 => 0xdb2071,
            72 if !rounded(5, 5, 58, 58, 10) => 0,
            72 if circle(43, 19, 6) => 0xffdf77,
            72 if y >= 31 + (x - 43).abs() => 0x1644ae,
            72 if y >= 24 + (x - 22).abs() => 0x197ced,
            72 => 0x67d9ff,
            100 | 101 if circle(32, 34, 10) => 0x2266a8,
            100 | 101 if circle(32, 34, 14) || circle(51, 21, 2) => white,
            100 | 101 if rounded(3, 13, 60, 54, 7) || rounded(20, 7, 44, 21, 4) => 0x243650,
            100 | 101 => 0,
            8 if circle(49, 39, 3) => 0x16bfb5,
            8 if rounded(4, 31, 59, 48, 5) => 0x22334b,
            8 if rounded(4, 16, 59, 43, 6) => 0x70849b,
            8 => 0,
            81 if y > 54 - (x - 32).abs() / 2
                || y < 7 + (x - 32).abs() / 3
                || (x - 32).abs() > 23 =>
            {
                0
            }
            81 if (x < 32) == (y < 29) => 0x1558b5,
            81 => 0x20a2ec,
            96 if circle(32, 23, 9) || rounded(17, 35, 47, 49, 7) => white,
            _ if !rounded(7, 5, 56, 58, 10) => 0,
            96 => 0x8056cb,
            57 if (15..=48).contains(&y)
                && ((17..=22).contains(&x)
                    || (28..=33).contains(&x)
                    || (38..=43).contains(&(x - (y - 24) / 5))) =>
            {
                white
            }
            57 => 0x00a5a1,
            _ if (18..=44).contains(&x) && (17..=46).contains(&y) && y % 11 <= 3 => white,
            _ => [0x1681c9, 0x354da3, 0x8562cc, 0x008773][id.rem_euclid(4) as usize],
        };
        if id == 3 {
            if rounded(8, 21, 55, 48, 3) {
                color = white
            }
            if rounded(3, 25, 60, 54, 5) {
                color = 0xffc42c
            }
        }
        let shade = |v: i32| ((v & 255) * (282 - y) / 255).min(255) as u8;
        image::Rgba([
            shade(color >> 16),
            shade(color >> 8),
            shade(color),
            if color == 0 { 0 } else { 255 },
        ])
    });
    windows::Bitmap {
        w: 64,
        h: 64,
        rgba: image.into_raw(),
        advertised: false,
    }
}
fn sample_icon(app: &mut App, stock: i32) {
    app.set_icon(fixture_icon(stock))
}
fn sample_state(path: PathBuf) -> State {
    let mut s = State::new(Prefs::load(Some(path.clone())), true);
    s.prefs.show_phone = false;
    for (name, stock) in [
        ("Archive", 105),
        ("Camera", 100),
        ("Camera Studio", 101),
        ("Catalog", 55),
        ("Contacts", 96),
        ("Desktop", 94),
        ("Files", 3),
        ("Library", 57),
        ("Music", 71),
        ("Photos", 72),
        ("Print", 16),
        ("Security", 81),
        ("Storage", 8),
        ("Video", 73),
        ("Workspace", 49),
        ("Stationery", 105),
        ("Notebook", 55),
        ("Teams", 94),
    ] {
        let mut a = App::new(Entry {
            aliases: vec![],
            kind: 1000 + stock,
            name: name.into(),
            identity: name.into(),
            path: String::new(),
        });
        sample_icon(&mut a, stock);
        s.apps.push(a);
    }
    // Geometry fixtures exercise the capabilities of unconnected Outlook shortcuts.
    let scene = path
        .file_stem()
        .and_then(|v| v.to_str())
        .unwrap_or_default();
    for (i, app) in s.apps.iter_mut().enumerate() {
        if match scene {
            "geometry" | "matrix" => i < 17,
            "flush" => matches!(i, 4 | 5),
            "hold" => i == 0,
            "editing" => i == 2,
            _ => false,
        } {
            app.source.kind = 0;
            app.source.identity = format!("C:\\Fixture{i}\\outlook.exe\n");
        }
    }
    let first = !s.prefs.initialized;
    s.prefs.initialized = true;
    assert!(s.prefs.prepare(&s.apps));
    if first {
        s.prefs.initialized = true;
        for a in &s.apps[..12] {
            s.prefs.pin(&a.key).unwrap();
        }
        for i in [3, 0, 9, 10, 6, 1] {
            s.prefs.opened(&s.apps[i].key);
        }
        assert!(s.prefs.save());
    }
    s.loading = false;
    s
}
fn synthetic(path: PathBuf, size: (f32, f32), scale: f32) -> Harness {
    let mut rt = spec()
        .with_state(sample_state(path))
        .headless_runtime(size, Env::new(false, scale));
    rt.frame(0.);
    rt
}
fn merge(rt: &mut Harness, rev: u64, result: Result<Vec<FileHit>, i32>) {
    rt.update(move |s, _| {
        s.receive(Event::Files(rev, result));
    });
    rt.frame(1. / 60.);
}
fn focus(rt: &Harness) -> String {
    rt.elements()
        .iter()
        .find(|e| e.focused)
        .and_then(|e| e.key.clone())
        .unwrap_or_default()
}
fn sample_files() -> Vec<FileHit> {
    vec![
        FileHit {
            path: r"C:\Samples\Camera notes.txt".into(),
            folder: false,
        },
        FileHit {
            path: r"c:\samples\camera notes.txt".into(),
            folder: false,
        },
        FileHit {
            path: r"C:\Samples\Camera roll".into(),
            folder: true,
        },
    ]
}
pub fn install_profile(home: &Path) {
    use std::fs;
    let pairing = "0123456789abcdef0123456789abcdef";
    fs::create_dir(home).unwrap();
    let dir = home.join("pairings").join(pairing);
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        home.join("config.json"),
        serde_json::json!({"pairing":pairing}).to_string(),
    )
    .unwrap();
    fs::write(home.join("device-token.bin"), b"synthetic").unwrap();
    fs::write(
        dir.join("cache.sqlite"),
        include_bytes!("fixtures/todo-synthetic.sqlite"),
    )
    .unwrap();
}

pub fn run(out: &Path) {
    v23_scenes(out);
    v19_scenes(out);
    v18_scenes(out);
    v17_scenes(out);
    v16_scenes(out);
    taskbar_scenes(out);
    appearance(out);
    resize_scenes(out);
    metro_tiles(out);
    v11_tiles(out);
    connected_tiles(out);
    live_tiles(out);
    layout_editing(out);
    folder_transfers(out);
    block_transfers(out);
    phone_companion(out);
    windows::verify_icon(out);
    mixed_navigation(out);
    tall_folder(out);
    ux(out);
    all_apps(out);
    compact_groups(out);
    tile_groups(out);
    warm_large(out);
    start_import(out);
    todo_tiles(out, true);
    search_regression(out);
    edits(out);
    geometry(out);
    folders(out);
    write_proof(out)
}
fn pinned_fixture(path: PathBuf, n: usize) -> (State, Vec<String>) {
    let mut s = sample_state(path);
    for i in s.apps.len()..n {
        let mut a = App::new(Entry {
            aliases: vec![],
            kind: 2,
            name: format!("Sample {i}"),
            identity: format!("Sample{i}!App"),
            path: String::new(),
        });
        a.icon = s.apps[i % 12].icon.clone();
        s.apps.push(a);
    }
    for i in [2, 20] {
        if let Some(app) = s.apps.get_mut(i) {
            app.source.kind = 0;
            app.source.identity = format!("C:\\Fixture{i}\\outlook.exe\n");
        }
    }
    assert!(s.prefs.prepare(&s.apps));
    s.prefs.groups.clear();
    let ids = s
        .apps
        .iter()
        .take(n)
        .map(|a| s.prefs.pin(&a.key).unwrap())
        .collect();
    (s, ids)
}
pub(super) fn layout_editing(out: &Path) {
    use Command::*;
    let (mut s, ids) = pinned_fixture(out.join("selection.json"), 12);
    let tile = |i: usize| format!("tile-{}", ids[i]);
    for (i, p) in s.prefs.first_items_mut().iter_mut().enumerate() {
        if i < 4 {
            p.size = TileSize::Small;
            p.anchor = ((i % 2) as u16, (i / 2) as u16);
        } else {
            p.anchor = (((i - 3) % 6 * 2) as u16, ((i - 3) / 6 * 2) as u16);
        }
    }
    assert!(s.prefs.valid(&s.prefs.board));
    let mut rt = spec()
        .with_state(s)
        .headless_runtime((812., 780.), Env::new(false, 1.));
    settle(&mut rt);
    let (x, y) = rt.find(&tile(0)).unwrap();
    rt.pointer_down(x, y);
    rt.pointer_move(x + 95., y);
    rt.frame(0.05);
    assert!(rt.state.editor.moving.is_none() && !rt.state.editor.editing);
    rt.pointer_up(x + 95., y);
    settle(&mut rt);
    rt.pointer_down(x, y);
    rt.frame(0.01);
    rt.frame(0.30);
    assert!(!rt.state.editor.editing);
    rt.frame(0.07);
    rt.frame(0.01);
    assert!(rt.state.editor.editing);
    rt.pointer_up(x, y);
    settle(&mut rt);
    assert_eq!(rt.state.editor.selected_tiles, ids[..1]);
    click(&mut rt, &tile(0));
    assert!(rt.state.editor.selected_tiles.is_empty());
    key(&mut rt, Key::Text(" ".into()));
    assert_eq!(rt.state.editor.selected_tiles, ids[..1]);
    assert!(rt.state.test_actions.is_empty());
    key(&mut rt, Key::Escape);
    assert!(!rt.state.editor.editing);
    click(&mut rt, &tile(1));
    assert_eq!(rt.state.test_actions.len(), 1);
    context(&mut rt, &tile(0));
    choose(&mut rt, EditLayout);
    settle(&mut rt);
    let (x, y) = rt.find(&tile(0)).unwrap();
    assert_eq!(rt.state.editor.selected_tiles, ids[..1]);
    let original = rt.state.prefs.board.clone();
    let (ax, ay) = (x + 87., y + 87.);
    rt.pointer_down(ax, ay);
    rt.pointer_move(x - 20., y - 20.);
    settle(&mut rt);
    assert!(rt.find("marquee").is_some());
    assert_eq!(rt.state.editor.selected_tiles, ids[..4]);
    key(&mut rt, Key::Escape);
    rt.pointer_up(x - 20., y - 20.);
    settle(&mut rt);
    assert!(rt.state.editor.editing && rt.state.editor.marquee.is_none());
    assert_eq!(rt.state.editor.selected_tiles, ids[..1]);
    rt.pointer_down(ax, ay);
    rt.pointer_move(x - 20., y - 20.);
    rt.pointer_up(x - 20., y - 20.);
    settle(&mut rt);
    assert_eq!(rt.state.editor.selected_tiles, ids[..4]);
    assert!(rt.find("edit-done").is_some());
    assert!(
        rt.accessibility_json()
            .to_string()
            .contains("Edit mode · 4 selected")
    );
    capture(&mut rt, out, "EditModeSelect");
    click(&mut rt, "theme");
    capture(&mut rt, out, "EditModeDark");
    click(&mut rt, "theme");
    settle(&mut rt);
    let (gx, gy) = rt.find(&tile(3)).unwrap();
    let dest = (gx + 3. * board::STEP + 16., gy + 17.);
    rt.pointer_down(gx, gy);
    rt.pointer_move(dest.0, dest.1);
    settle(&mut rt);
    assert!(rt.find("outline-3").is_some());
    let m = rt.state.editor.moving.as_ref().unwrap();
    assert_eq!(m.point, (3, 0));
    let preview = m.preview.clone().unwrap();
    assert_eq!(preview.layout(&ids[4]).unwrap().anchor, (5, 0));
    for (i, id) in ids[..4].iter().enumerate() {
        let pos = rt.find(&format!("floating-{id}")).unwrap();
        assert_eq!(
            pos,
            (
                dest.0 - 58. + (i % 2) as f32 * 58.,
                dest.1 - 58. + (i / 2) as f32 * 58.
            )
        );
        assert_eq!(
            preview.layout(id).unwrap().anchor,
            (3 + (i % 2) as u16, (i / 2) as u16)
        );
    }
    capture(&mut rt, out, "MultiDragFloating");
    rt.pointer_move(gx, gy);
    settle(&mut rt);
    assert!(rt.state.editor.moving.as_ref().unwrap().preview.is_none());
    rt.pointer_move(dest.0, dest.1);
    rt.pointer_up(dest.0, dest.1);
    settle(&mut rt);
    assert_eq!(rt.state.prefs.board, preview);
    assert_eq!(rt.state.editor.history.len(), 1);
    rt.key(KeyEvent {
        key: Key::Right,
        mods: rune::Mods {
            shift: true,
            ..Default::default()
        },
    });
    settle(&mut rt);
    for id in &ids[..4] {
        assert_eq!(
            rt.state.prefs.layout(id).unwrap().anchor.0,
            preview.layout(id).unwrap().anchor.0 + 1
        );
    }
    key(&mut rt, Key::Command('z'));
    key(&mut rt, Key::Command('z'));
    assert_eq!(rt.state.prefs.board, original);
    for cmd in [Resize, Groups, GroupSelection, UnpinSelection] {
        settle(&mut rt);
        for i in 0..4 {
            click(&mut rt, &tile(i));
        }
        context(&mut rt, &tile(1));
        if cmd == Resize {
            capture(&mut rt, out, "BulkMenu");
        }
        choose(&mut rt, cmd.clone());
        match cmd {
            Resize => {
                choose(&mut rt, Size(TileSize::Medium));
                assert!(
                    ids[..4]
                        .iter()
                        .all(|id| rt.state.prefs.layout(id).unwrap().size == TileSize::Medium)
                );
            }
            Groups => {
                choose(&mut rt, NewGroup);
                for (i, id) in ids[..4].iter().enumerate() {
                    assert_eq!(rt.state.prefs.owner(id), Some(1));
                    assert_eq!(
                        rt.state.prefs.layout(id).unwrap().anchor,
                        ((i % 2) as u16, (i / 2) as u16)
                    );
                }
            }
            GroupSelection => {
                let f = rt.state.parent(&ids[0]).unwrap();
                assert_eq!(rt.state.prefs.folder(&f).unwrap().children.len(), 4);
            }
            UnpinSelection => assert!(
                ids[..4]
                    .iter()
                    .all(|id| rt.state.prefs.layout(id).is_none())
            ),
            _ => unreachable!(),
        }
        assert_eq!(rt.state.editor.history.len(), 1);
        key(&mut rt, Key::Command('z'));
        assert_eq!(rt.state.prefs.board, original);
    }
    assert_eq!(rt.state.test_actions.len(), 1);
    click(&mut rt, "edit-done");
    assert!(!rt.state.editor.editing);
    let (mut s, ids) = pinned_fixture(out.join("flush.json"), 6);
    for (i, p) in s.prefs.first_items_mut().iter_mut().enumerate() {
        (p.size, p.anchor) = match i {
            4 => (TileSize::Large, (1, 0)),
            5 => (TileSize::Wide, (8, 0)),
            _ => (TileSize::Small, (0, i as u16)),
        };
    }
    let mut rt = spec()
        .with_state(s)
        .headless_runtime((812., 740.), Env::new(false, 1.));
    settle(&mut rt);
    key(&mut rt, Key::Command('e'));
    let (x, y) = rt.find(&format!("tile-{}", ids[5])).unwrap();
    rt.pointer_down(x, y);
    rt.pointer_move(x - 174., y);
    rt.pointer_up(x - 174., y);
    settle(&mut rt);
    assert_eq!(rt.state.prefs.layout(&ids[5]).unwrap().anchor, (5, 0));
    click(&mut rt, "edit-done");
    capture(&mut rt, out, "GaplessFlush");
}

pub(super) fn block_transfers(out: &Path) {
    let (mut s, ids) = pinned_fixture(out.join("block-transfer.json"), 10);
    let tile = |i: usize| format!("tile-{}", ids[i]);
    let folder = s.prefs.create(&ids[5], &ids[4]).unwrap();
    s.prefs.new_group(&ids[9], 1).unwrap();
    for (i, id) in ids[..4].iter().enumerate() {
        s.prefs
            .position(id, ((i % 2) as u16, (i / 2) as u16), TileSize::Small)
            .unwrap();
    }
    let mut rt = spec()
        .with_state(s)
        .headless_runtime((812., 920.), Env::new(false, 1.));
    settle(&mut rt);
    key(&mut rt, Key::Command('e'));
    let original = rt.state.prefs.board.clone();
    for case in 0..4 {
        settle(&mut rt);
        for i in 0..4 {
            click(&mut rt, &tile(i));
        }
        let (x, y) = rt.find(&tile(0)).unwrap();
        let (fx, fy) = rt.find(&format!("tile-{folder}")).unwrap();
        let (gx, gy) = rt.find(&tile(9)).unwrap();
        let (tx, ty) = match case {
            0 => (gx - 29., gy - 29.),
            1 => (
                x + 58.,
                rt.state.editor.root.get()[1]
                    + rt.state.sections(12)[0].bottom
                    + editor::GROUP_GAP / 2.,
            ),
            2 => (fx, fy),
            _ => {
                context(&mut rt, &tile(0));
                choose(&mut rt, Command::Groups);
                choose(&mut rt, Command::ToGroup("group-2".into()));
                (0., 0.)
            }
        };
        if case < 3 {
            rt.pointer_down(x, y);
            rt.pointer_move(tx, ty);
            settle(&mut rt);
            let m = rt.state.editor.moving.as_ref().unwrap();
            if case == 2 {
                assert!(m.preview.is_none() && m.combine.as_ref() == Some(&folder));
                assert_eq!(rt.find(&format!("tile-{folder}")), Some((fx, fy)));
            } else {
                assert!(rt.find("outline-3").is_some());
                if case == 0 {
                    assert_eq!(
                        m.preview.as_ref().unwrap().layout(&ids[9]).unwrap().anchor,
                        (2, 0)
                    );
                }
            }
            rt.pointer_up(tx, ty);
            settle(&mut rt);
        }
        if case == 1 {
            key(&mut rt, Key::Escape);
        }
        for (i, id) in ids[..4].iter().enumerate() {
            assert_eq!(rt.state.prefs.layout(id).unwrap().size, TileSize::Small);
            if case == 2 {
                assert_eq!(rt.state.parent(id).as_ref(), Some(&folder));
            } else {
                assert_eq!(rt.state.prefs.owner(id), Some(1));
                assert_eq!(
                    rt.state.prefs.layout(id).unwrap().anchor,
                    (
                        (i % 2) as u16 + u16::from(case == 1),
                        (i / 2) as u16 + 2 * u16::from(case == 3)
                    )
                );
            }
        }
        assert_eq!(rt.state.editor.history.len(), 1);
        key(&mut rt, Key::Command('z'));
        assert_eq!(rt.state.prefs.board, original);
    }
    assert!(rt.state.test_actions.is_empty());
}

pub(super) fn folder_transfers(out: &Path) {
    let (mut s, ids) = pinned_fixture(out.join("transfer.json"), 8);
    let tile = |i: usize| format!("tile-{}", ids[i]);
    s.prefs.position(&ids[2], (4, 0), TileSize::Wide).unwrap();
    let mut rt = spec()
        .with_state(s)
        .headless_runtime((812., 870.), Env::new(false, 1.));
    settle(&mut rt);
    let (x, y) = rt.find(&tile(0)).unwrap();
    rt.pointer_down(x, y);
    rt.frame(0.01);
    rt.frame(0.37);
    settle(&mut rt);
    let (bx, by) = rt.find(&tile(1)).unwrap();
    rt.pointer_move(bx, by);
    rt.frame(0.01);
    assert!(rt.state.editor.moving.as_ref().unwrap().preview.is_none());
    assert_eq!(rt.find(&tile(1)), Some((bx, by)));
    settle(&mut rt);
    assert!(rt.find("merge-pill").is_some());
    rt.pointer_up(bx, by);
    settle(&mut rt);
    let folder = rt.state.editor.open.clone().unwrap();
    assert_eq!(rt.state.prefs.folder(&folder).unwrap().anchor, (2, 0));
    key(&mut rt, Key::Escape);
    settle(&mut rt);
    let (x, y) = rt.find(&tile(2)).unwrap();
    let [cx, cy, _, _] = rt.state.editor.children.get();
    let (dx, dy) = (cx + 58. + 113., cy + 55.);
    rt.pointer_down(x, y);
    rt.pointer_move(dx, dy);
    settle(&mut rt);
    let m = rt.state.editor.moving.as_ref().unwrap();
    assert_eq!(m.parent.as_ref(), Some(&folder));
    assert_eq!(
        m.preview.as_ref().unwrap().layout(&ids[2]).unwrap().anchor,
        (1, 0)
    );
    assert_eq!(rt.find("outline"), Some((dx, dy)));
    assert_eq!(rt.find(&tile(2)), Some((x, y)));
    capture(&mut rt, out, "FolderDragIn");
    rt.pointer_up(dx, dy);
    settle(&mut rt);
    assert_eq!(rt.state.parent(&ids[2]), Some(folder.clone()));
    assert_eq!(rt.state.prefs.layout(&ids[2]).unwrap().anchor, (1, 0));
    let (x, y) = rt.find(&tile(2)).unwrap();
    let [rx, ry, rw, _] = rt.state.editor.root.get();
    let (dx, dy) = (
        rx + board::inset(rw) + 3. * 58. + 113.,
        ry + rt.state.sections(12)[0].top + 55.,
    );
    rt.pointer_down(x, y);
    for (u, v) in [(dx, dy), (x, y), (dx, dy)] {
        rt.pointer_move(u, v);
        settle(&mut rt);
        assert!(rt.state.editor.moving.is_some() && rt.find(&tile(2)).is_some());
    }
    assert!(!rt.state.dimmed(&ids[3]));
    assert_eq!(rt.find("outline"), Some((dx, dy)));
    let [_, top, _, height] = rt.state.editor.tray.get();
    for id in &ids[3..] {
        let (_, cy) = rt.find(&format!("tile-{id}")).unwrap();
        assert!(
            cy + 55. <= top || cy - 55. >= top + height,
            "root tile overlaps the folder tray"
        );
    }
    capture(&mut rt, out, "FolderDragOut");
    rt.pointer_up(dx, dy);
    settle(&mut rt);
    assert!(rt.state.prefs.root(&ids[2]).is_some());
    assert_eq!(rt.state.prefs.layout(&ids[2]).unwrap().anchor, (3, 0));
    assert_eq!(rt.state.prefs.layout(&ids[2]).unwrap().size, TileSize::Wide);
    assert_eq!(rt.state.editor.history.len(), 3);
    key(&mut rt, Key::Command('z'));
    assert_eq!(rt.state.parent(&ids[2]), Some(folder));
    assert!(rt.state.test_actions.is_empty());
}
pub(super) fn mixed_navigation(out: &Path) {
    let (mut s, ids) = pinned_fixture(out.join("mixed.json"), 30);
    let tile = |i: usize| format!("tile-{}", ids[i]);
    for (i, p) in s.prefs.first_items_mut().iter_mut().enumerate() {
        if i < 12 {
            p.size = TileSize::Small;
            p.anchor = (i as u16, 0);
        } else {
            p.anchor.1 -= 3;
        }
    }
    assert!(s.prefs.save());
    let original = s.prefs.board.clone();
    let mut rt = spec()
        .with_state(s)
        .headless_runtime((812., 872.), Env::new(false, 1.));
    settle(&mut rt);
    assert_eq!(focus(&rt), "search");
    key(&mut rt, Key::Command('e'));
    settle(&mut rt);
    let (x, y) = rt.find(&tile(12)).unwrap();
    // Offset grab rules out a floating tile that merely centers on the pointer.
    let (px, py) = (x - 38., y - 19.);
    rt.pointer_down(px, py);
    let mut bands = vec![];
    for step in 1..=232 {
        rt.pointer_move(px, py + step as f32);
        rt.frame(1. / 120.);
        if step < 5 {
            continue;
        }
        let m = rt.state.editor.moving.as_ref().unwrap();
        assert_eq!(m.grab, [17., 36.]);
        assert_eq!(m.point.0, 0);
        if bands.last() != Some(&m.point.1) {
            bands.push(m.point.1);
        }
        if m.point.1 != 1 {
            let b = m.preview.as_ref().unwrap();
            assert_eq!(b.layout(&ids[12]).unwrap().anchor, m.point);
            assert!(b.valid(|_| true));
        }
        assert_eq!(rt.state.prefs.board, original);
    }
    assert_eq!(bands, [1, 2, 3, 4, 5]);
    for step in 0..50 {
        rt.pointer_move(px, py + if step % 2 == 0 { 199. } else { 207. });
        rt.frame(1. / 120.);
        assert_eq!(rt.state.editor.moving.as_ref().unwrap().point, (0, 5));
    }
    rt.pointer_move(px + 3., py + 222.);
    settle(&mut rt);
    let (fx, fy) = rt.find("drag-floating").unwrap();
    let (ox, oy) = rt.find("outline").unwrap();
    assert_eq!((fx, fy), (x + 3., y + 222.));
    assert_eq!((ox, oy), (x, y + 232.));
    assert_eq!(rt.find(&tile(12)), Some((x, y)));
    capture(&mut rt, out, "DragFloating");
    rt.pointer_move(px, py);
    settle(&mut rt);
    assert!(rt.state.editor.moving.as_ref().unwrap().preview.is_none());
    for delta in [26., 31., 26., 34., 25.] {
        rt.pointer_move(px, py + delta);
        rt.frame(1. / 120.);
        assert!(rt.state.editor.moving.as_ref().unwrap().preview.is_none());
    }
    rt.pointer_up(px, py);
    settle(&mut rt);
    assert_eq!(rt.state.prefs.board, original);
    assert!(rt.state.editor.history.is_empty());
    key(&mut rt, Key::Command('e'));
    let mut b = original;
    b.unpin(&ids[21]).unwrap();
    b.position(&ids[20], (4, 3), TileSize::Wide).unwrap();
    let group = b.new_group(&ids[24], 1).unwrap();
    for id in &ids[25..] {
        b.move_to_group(id, &group).unwrap();
    }
    b.groups[0].label = "Tools".into();
    b.groups[1].label = "Media".into();
    rt.update(move |s, tx| {
        s.prefs.board = b;
        s.save();
        tx.focus("search", true);
        tx.instant();
    });
    settle(&mut rt);
    key(&mut rt, Key::Down);
    assert_eq!(focus(&rt), tile(0));
    key(&mut rt, Key::Up);
    assert_eq!(focus(&rt), "search");
    key(&mut rt, Key::Down);
    for _ in 0..7 {
        key(&mut rt, Key::Right);
    }
    assert_eq!(focus(&rt), tile(7));
    for (k, i) in [
        (Key::Down, 15),
        (Key::Up, 7),
        (Key::Down, 15),
        (Key::Down, 20),
        (Key::Down, 27),
        (Key::Up, 20),
        (Key::Up, 15),
        (Key::Up, 7),
    ] {
        key(&mut rt, k);
        assert_eq!(focus(&rt), tile(i));
    }
    for _ in 0..4 {
        key(&mut rt, Key::Down);
    }
    assert!(focus(&rt).starts_with("recent-"));
    rt.update(|s, tx| {
        s.collapsed = true;
        tx.focus("search", true);
        tx.scroll_to_instant("home", 0., 0.);
    });
    settle(&mut rt);
    for _ in 0..4 {
        key(&mut rt, Key::Down);
    }
    assert!(rt.state.collapsed && focus(&rt).starts_with("recent-"));
    assert!(rt.find(&tile(27)).is_none());
    rt.update(|s, tx| {
        s.prefs.groups.clear();
        s.prefs.recent.clear();
        tx.focus("search", true);
    });
    settle(&mut rt);
    key(&mut rt, Key::Down);
    assert!(focus(&rt).starts_with("app-"));
}
pub(super) fn tall_folder(out: &Path) {
    let path = out.join("tall.json");
    let (mut s, ids) = pinned_fixture(path.clone(), 24);
    let folder = s.prefs.create(&ids[1], &ids[0]).unwrap();
    for (i, id) in ids.iter().enumerate().skip(2) {
        s.prefs.add(id, &folder, i).unwrap();
    }
    assert!(s.prefs.save());
    let saved = std::fs::read(&path).unwrap();
    #[cfg(test)]
    let writes = s.prefs.save_attempts;
    let mut rt = spec()
        .with_state(s)
        .headless_runtime((812., 480.), Env::new(false, 1.));
    settle(&mut rt);
    let chevron = format!("tile-{folder}");
    click(&mut rt, &chevron);
    settle(&mut rt);
    let check = |rt: &Harness, i: usize| {
        let k = format!("tile-{}", ids[i]);
        assert_eq!(focus(rt), k);
        let [_, top, _, h] = rt.state.editor.viewport.get();
        let (_, cy) = rt.find(&k).unwrap();
        assert!(
            cy - 55. >= top + 12. && cy + 55. <= top + h - 12.,
            "row {i}: {cy} in {top} + {h}"
        );
    };
    check(&rt, 0);
    for _ in 0..5 {
        key(&mut rt, Key::Right);
    }
    key(&mut rt, Key::Up);
    assert_eq!(focus(&rt), chevron);
    key(&mut rt, Key::Down);
    assert_eq!(focus(&rt), format!("tile-{}", ids[5]));
    for i in [11, 17, 23] {
        key(&mut rt, Key::Down);
        settle(&mut rt);
        check(&rt, i);
    }
    capture(&mut rt, out, "FolderKeyboard");
    for i in [17, 11, 5] {
        key(&mut rt, Key::Up);
        settle(&mut rt);
        check(&rt, i);
    }
    assert_eq!(std::fs::read(&path).unwrap(), saved);
    #[cfg(test)]
    assert_eq!(rt.state.prefs.save_attempts, writes);
    key(&mut rt, Key::Up);
    assert_eq!(focus(&rt), chevron);
    key(&mut rt, Key::Enter);
    settle(&mut rt);
    assert!(rt.state.editor.open.is_none());
    #[cfg(test)]
    assert_eq!(rt.state.prefs.save_attempts, writes + 1);
    assert_eq!(
        Prefs::load(Some(path))
            .folder(&folder)
            .unwrap()
            .last_focused_child
            .as_ref(),
        Some(&ids[5])
    );
    key(&mut rt, Key::Enter);
    settle(&mut rt);
    check(&rt, 5);
    key(&mut rt, Key::Up);
    key(&mut rt, Key::Text(" ".into()));
    assert!(rt.state.editor.open.is_none());
}

#[test]
fn administrator_shortcuts_on_start_and_search() {
    let mods = rune::Mods {
        ctrl: true,
        cmd: true,
        shift: true,
        ..Default::default()
    };
    for search in [false, true] {
        for keyboard in [false, true] {
            let path = std::env::temp_dir().join(adapters::store::new_id().unwrap());
            let mut rt = synthetic(path, (812., 720.), 1.);
            let (button, hit) = if search {
                key(&mut rt, Key::Text("camera".into()));
                ("app-1".to_owned(), Hit::App(1))
            } else {
                let button = format!("tile-a-{}", rt.state.apps[0].key);
                let focus = button.clone();
                rt.update(move |_, tx| tx.focus(focus, true));
                (button, Hit::App(0))
            };
            settle(&mut rt);
            if keyboard {
                assert_eq!(focus(&rt), if search { "search" } else { &button });
                rt.key(KeyEvent {
                    key: Key::Enter,
                    mods,
                });
                rt.frame(1. / 60.);
            } else {
                rt.physical_input(rune::PhysicalInput::Modifiers(mods));
                click(&mut rt, &button);
            }
            assert_eq!(
                rt.state.test_actions,
                [(hit, false)],
                "{button} keyboard={keyboard}"
            );
            assert_eq!(
                rt.state.last_launch_mode,
                Some(2),
                "{button} keyboard={keyboard}"
            );
        }
    }
}

fn search_regression(out: &Path) {
    let path = out.join("isolated-settings.json");
    let mut rt = synthetic(path.clone(), (812., 720.), 1.);
    capture(&mut rt, out, "Home");
    assert_eq!(focus(&rt), "search");
    let (x, y) = rt
        .find(&format!("tile-a-{}", rt.state.apps[0].key))
        .unwrap();
    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    rt.frame(0.);
    assert!(rt.state.panel.is_some());
    click(&mut rt, "action-0");
    assert!(rt.state.test_actions.last() == Some(&(Hit::App(0), false)));
    key(&mut rt, Key::Escape);
    click(&mut rt, "theme");
    assert!(rt.state.prefs.dark);
    capture(&mut rt, out, "Dark");
    click(&mut rt, "theme");
    key(&mut rt, Key::Command('f'));
    for ch in ["c", "a", "m"] {
        key(&mut rt, Key::Text(ch.into()));
    }
    let old = rt.state.generation;
    key(&mut rt, Key::Text("era".into()));
    assert_eq!(rt.state.matches, [1, 2]);
    key(&mut rt, Key::Down);
    assert!(rt.state.selected == Some(Hit::App(2)));
    let rev = rt.state.generation;
    let before = rt.find("app-2");
    merge(&mut rt, old, Ok(sample_files()));
    assert!(rt.state.files.is_empty());
    merge(&mut rt, rev, Ok(sample_files()));
    assert_eq!(rt.state.files.len(), 2);
    assert!(rt.find("app-2").unwrap().1 < rt.find("file-0").unwrap().1);
    assert_eq!(rt.find("app-2"), before);
    assert_eq!(focus(&rt), "search");
    assert!(rt.state.selected == Some(Hit::App(2)));
    for key in ["pin-2", "location-1"] {
        let control = rt
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))
            .unwrap();
        assert_eq!(control.rect[2..], [34., 34.]);
    }
    capture(&mut rt, out, "Matches");
    key(&mut rt, Key::Command('k'));
    assert!(rt.state.panel.is_some());
    assert_eq!(focus(&rt), "action-0");
    key(&mut rt, Key::Down);
    assert_eq!(focus(&rt), "action-1");
    capture(&mut rt, out, "Actions");
    key(&mut rt, Key::Enter);
    assert!(rt.state.panel.is_none());
    assert!(
        !Prefs::load(Some(path.clone()))
            .keys()
            .contains(&rt.state.apps[2].key)
    );
    key(&mut rt, Key::Enter);
    assert!(rt.state.test_actions.last() == Some(&(Hit::App(2), false)));
    key(&mut rt, Key::Down);
    assert!(rt.state.selected == Some(Hit::File(0)));
    key(&mut rt, Key::Command('k'));
    click(&mut rt, "action-1");
    assert!(rt.state.test_actions.last() == Some(&(Hit::File(0), true)));
    key(&mut rt, Key::Enter);
    assert!(rt.state.test_actions.last() == Some(&(Hit::File(0), false)));
    click(&mut rt, "location-1");
    assert!(rt.state.test_actions.last() == Some(&(Hit::File(1), true)));
    click(&mut rt, "file-1");
    assert!(rt.state.test_actions.last() == Some(&(Hit::File(1), false)));
    key(&mut rt, Key::Escape);
    assert!(rt.state.home());
    merge(&mut rt, rev, Ok(sample_files()));
    assert!(rt.state.files.is_empty());
    key(&mut rt, Key::Text("cmra".into()));
    let rev = rt.state.generation;
    merge(&mut rt, rev, Err(-1));
    assert!(rt.state.status == Status::Unavailable && rt.state.matches[0] == 1);
    capture(&mut rt, out, "IndexOff");
    key(&mut rt, Key::Enter);
    assert!(rt.state.test_actions.last() == Some(&(Hit::App(1), false)));
    click(&mut rt, "clear");
    scroll_to(&mut rt, "view");
    click(&mut rt, "view");
    choose(&mut rt, Command::View(board::AppView::List));
    assert_eq!(rt.state.prefs.app_view, board::AppView::List);
    assert!(rt.find("pin-2").is_none());
    scroll_to(&mut rt, "app-2");
    app_context(&mut rt, "app-2", "Pin to Start", Some("1"));
    assert!(rt.state.prefs.keys().contains(&rt.state.apps[2].key));
    scroll_to(&mut rt, "app-0");
    click(&mut rt, "app-0");
    assert!(rt.state.test_actions.last() == Some(&(Hit::App(0), false)));
    scroll_to(&mut rt, "recent-0");
    click(&mut rt, "recent-0");
    assert!(rt.state.test_actions.last() == Some(&(Hit::App(0), false)));
    let tile = format!("tile-a-{}", rt.state.apps[1].key);
    scroll_to(&mut rt, &tile);
    click(&mut rt, &tile);
    assert!(rt.state.test_actions.last() == Some(&(Hit::App(1), false)));
    key(&mut rt, Key::Down);
    key(&mut rt, Key::Command('k'));
    key(&mut rt, Key::Escape);
    assert!(rt.state.panel.is_none());
    key(&mut rt, Key::Command('p'));
    assert_eq!(rt.state.prefs.keys().len(), 11);
    click(&mut rt, "theme");
    let mut next = synthetic(path, (530., 488.), 1.5);
    assert!(next.state.prefs.dark);
    click(&mut next, "theme");
    assert_eq!(next.state.prefs.keys(), rt.state.prefs.keys());
    assert_eq!(next.state.prefs.recent, rt.state.prefs.recent);
    capture(&mut next, out, "Compact");
    key(&mut next, Key::Text("camera".into()));
    let rev = next.state.generation;
    merge(&mut next, rev, Ok(sample_files()));
    key(&mut next, Key::Up);
    settle(&mut next);
    assert!(next.state.selected == Some(Hit::File(1)));
    assert!(next.find("file-1").unwrap().1 < 412.);
    capture(&mut next, out, "CompactSearch");
    key(&mut next, Key::Command('k'));
    key(&mut next, Key::Escape);
    assert!(next.state.panel.is_none() && next.state.searching());
    key(&mut next, Key::Escape);
    key(&mut next, Key::Text("unmatched".into()));
    let rev = next.state.generation;
    merge(&mut next, rev, Ok(sample_files()));
    assert!(next.state.selected == Some(Hit::File(0)));
    key(&mut next, Key::Enter);
    assert!(next.state.test_actions.last() == Some(&(Hit::File(0), false)));
    key(&mut next, Key::Escape);
    key(&mut next, Key::Text("x".repeat(300)));
    assert!(next.state.status == Status::Long);
    drop(next);
    drop(rt);
}
fn write_proof(out: &Path) {
    std::fs::write(
        out.join("passed.txt"),
        "Passed compact taskbar resizing, both themes, Start and Phone Link clearance, settings and quick toggle. Passed tray promotion, drag in both directions, tray menus, native preference fallbacks and persistence. Passed modular taskbar drag, section and monitor menus, compact clock, persistence, keyboard layouts and edit exit. Passed separate taskbar Calendar and Notifications, DND sync, mute, drag, sound output, language and tray fixtures. Passed Metro light and dark tiles, optimistic heart save and removal, click and drag seeking with unchanged layout and no launch. Passed automatic local integrations, synthetic SQLite My Day and view switching, clean tiles, plain/live size menus, direct sign-in cards without browser dispatch, one-step city selection and opt-out persistence. Passed Edit Mode hold, click, marquee, rigid drag, Shift+Arrow, bulk menus, Undo, flush column 5, frozen merge, open folder entry and exit. Passed synthetic Phone Link light/dark, hover and keyboard previews, compact scrolling, overflow, twelve recorded deep links and lock purge. Passed floating drag, 232 one-DIP steps without oscillation, origin restore, sticky mixed-size and multi-group arrows, search and Recent boundaries, collapsed pins, 24-child folder scrolling and deferred persistence. Passed WIC multi-frame extraction, framed and transparent shell crops, cardless folder geometry, chevron and rename, named tile groups, group menus, cross-group shift, gap insertion, header drag and undo, reversible drag preview, phone handoffs recorded only, warm startup, category cards and dialog, native app menu requests, grouped Grid/List, letter index, keyboard and pointer jumps, focus and scroll restoration, light/dark, phone fixture, anchored flyouts and cascades, nine Start folder toggles, all four power choices recorded only. Passed synthetic Start import, 151 tiles, scrolling, backup and undo. Passed synthetic Rune input, drag, editing, search, persistence, attention, pixels and accessibility trees. 8 DPI/theme cases, 96 folder cases, 6 adapters at 4 sizes (24 distinct combinations), simulated HTTPS, Save, duplicate Inboxes, To Do view selection, title privacy, zero, expiry, missing file, collapsed folder, inline actions, lock purge, revalidation and disconnect.",
    ).unwrap();
}
fn start_import(out: &Path) {
    let path = out.join("import.json");
    let mut s = sample_state(path.clone());
    let tile = s.prefs.groups[0].items[0].instance_id.clone();
    s.prefs.new_group(&tile, 1).unwrap();
    s.prefs.rename_group("group-2", "Keep on undo").unwrap();
    assert!(s.prefs.save());
    let old = s.prefs.board.clone();
    let original = std::fs::read(&path).unwrap();
    for app in &mut s.apps {
        app.source.kind = 2;
    }
    for i in 0..133 {
        let mut a = App::new(Entry {
            aliases: vec![],
            kind: 2,
            name: format!("Sample {i}"),
            identity: format!("Fixture_{i}!App"),
            path: String::new(),
        });
        a.icon = s.apps[i % 12].icon.clone();
        s.apps.push(a);
    }
    assert!(s.prefs.prepare(&s.apps));
    let list: Vec<_> = s
        .apps
        .iter()
        .rev()
        .map(|a| serde_json::json!({"packagedAppId":a.source.identity}))
        .collect();
    s.test_layout = Some(serde_json::json!({"pinnedList":list}).to_string());
    let mut rt = spec()
        .with_state(s)
        .headless_runtime((812., 720.), Env::new(false, 1.));
    rt.frame(0.);
    assert!(
        rt.state.workers.is_none() && !rt.accessibility_json().to_string().contains("Import Start")
    );
    click(&mut rt, "account");
    choose(&mut rt, Command::Import);
    settle(&mut rt);
    assert_eq!(rt.state.prefs.roots().count(), 151);
    assert!(
        rt.state.prefs.same_pins_on_disk()
            && rt.state.notice.as_deref() == Some("Imported 151 pins from Windows Start")
    );
    assert_eq!(
        std::fs::read(path.with_extension("pre-import.bak.json")).unwrap(),
        original
    );
    for width in [812., 430.] {
        rt.set_viewport((width, 620.), 1.);
        settle(&mut rt);
        let [left, top, w, h] = rt.state.editor.viewport.get();
        let bounds = grid_bounds(&rt);
        for (i, &[x, y, tw, th]) in bounds.iter().enumerate() {
            assert!(x >= left - 1. && x + tw <= left + w + 1.);
            assert!(bounds[..i].iter().all(|&[a, b, c, d]| x >= a + c + 6.
                || a >= x + tw + 6.
                || y >= b + d + 6.
                || b >= y + th + 6.));
        }
        let bottom = bounds
            .iter()
            .enumerate()
            .max_by_key(|(_, b)| b[1] as i32)
            .unwrap()
            .0;
        let id = rt.state.prefs.groups[0].items[bottom].instance_id.clone();
        rt.update(move |s, tx| s.focus_tile(&id, tx));
        settle(&mut rt);
        let [_, y, _, th] = grid_bounds(&rt)[bottom];
        assert!(rt.state.editor.scroll.get()[1] > 0. && y >= top - 1. && y + th <= top + h + 1.);
    }
    key(&mut rt, Key::Command('z'));
    settle(&mut rt);
    assert_eq!(rt.state.prefs.board, old);
    assert!(rt.state.prefs.same_pins_on_disk() && rt.state.editor.history.is_empty());
}

// Private integration mode has no renderer export, tree dump or real preference path.
pub(super) fn private_runtime(rt: &mut Harness, log: &mut std::fs::File) -> bool {
    use std::{io::Write, time::Duration};
    assert!(!rt.state.interactive);
    for n in 0..4 {
        rt.state.system(SystemAction::Power(n))
    }
    let dry = rt.state.system_log == (0..4).map(SystemAction::Power).collect::<Vec<_>>();
    let _ = writeln!(log, "power_record_only={dry}");
    if !dry {
        return false;
    }
    let start = Instant::now();
    rt.frame(0.);
    while rt.state.loading && start.elapsed() < Duration::from_secs(60) {
        std::thread::sleep(Duration::from_millis(32));
        rt.frame(0.032);
    }
    let counts = rt.state.sources;
    let _ = writeln!(
        log,
        "source_counts={counts:?} distinct={} catalog_ms={}",
        rt.state.apps.len(),
        start.elapsed().as_millis()
    );
    if rt.state.apps.is_empty() {
        return false;
    }
    let pins: Vec<_> = rt
        .state
        .prefs
        .apps()
        .filter_map(|a| rt.state.app_index(&a.key))
        .collect();
    let _ = writeln!(log, "seed_count={}", pins.len());
    // Simulate overlapping searches through the real debounce channel.
    key(rt, Key::Text("views".into()));
    key(rt, Key::Text(".rs.txt".into()));
    let file = Path::new(r"C:\Samples\views.rs.txt");
    let time = Instant::now();
    while matches!(rt.state.status, Status::Pending | Status::Slow)
        && time.elapsed() < Duration::from_secs(12)
    {
        std::thread::sleep(Duration::from_millis(24));
        rt.frame(0.024);
    }
    let merged =
        rt.state.files.iter().any(|f| Path::new(&f.path) == file) && rt.find("file-0").is_some();
    let _ = writeln!(
        log,
        "synthetic_search_worker_ui={merged} elapsed_ms={}",
        time.elapsed().as_millis()
    );
    key(rt, Key::Escape);
    while !rt.state.cached && start.elapsed() < Duration::from_secs(90) {
        std::thread::sleep(Duration::from_millis(35));
        rt.frame(0.035);
    }
    let mut different = std::collections::HashSet::new();
    let mut stable = [false; 3];
    let mut count = 0;
    for a in &rt.state.apps {
        let Some(icon) = &a.icon else { continue };
        count += 1;
        let k = if a.source.kind >= 1000 {
            0
        } else {
            a.source.kind as usize
        };
        if !stable[k] || different.len() < 10 {
            if let Some(b) = a.source.icon()
                && b.rgba == icon.source.rgba()
            {
                stable[k] = true;
                different.insert(b.rgba);
            }
        }
    }
    let _ = writeln!(
        log,
        "cached={count} complete={} repeatable={stable:?} distinct_icons={} total_ms={}",
        rt.state.cached,
        different.len(),
        start.elapsed().as_millis()
    );
    let id = pins.first().copied().unwrap_or(0);
    let target = rt.state.apps[id].key.clone();
    let pinned = rt.state.prefs.keys().contains(&target);
    rt.update(move |s, tx| s.pin(id, tx));
    rt.frame(0.);
    let persisted = rt.state.prefs.keys().contains(&target) != pinned
        && !rt.state.save_failed
        && rt.state.prefs.same_pins_on_disk();
    let _ = writeln!(log, "pin_write={persisted}");
    merged
        && persisted
        && rt.state.cached
        && different.len() > 1
        && (0..3).all(|i| counts[i] == 0 || stable[i])
}
use attention::{AttentionKey, AttentionRecord, AttentionState};
use board::{AdapterBinding, AppTile, BadgeMode, BoardItem, BoardState, TileSize, TileSurface};
fn tile_id(rt: &Harness, i: usize) -> String {
    format!("a-{}", rt.state.apps[i].key)
}
fn tile_key(rt: &Harness, i: usize) -> String {
    format!("tile-{}", tile_id(rt, i))
}
#[track_caller]
fn context(rt: &mut Harness, k: &str) {
    settle(rt);
    let (x, y) = rt.find(k).unwrap();
    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    rt.frame(0.);
    if rt.state.shell.enabled {
        assert!(rt.state.shell.popup.is_some())
    } else {
        assert!(rt.state.panel.is_some())
    }
}
#[track_caller]
fn choose(rt: &mut Harness, cmd: Command) {
    if let Some(sub) = &rt.state.fly.sub
        && let Some(i) = sub.choices.iter().position(|v| v.1 == cmd)
    {
        click(rt, &format!("sub-{i}"));
        return;
    }
    let i = rt
        .state
        .panel
        .as_ref()
        .unwrap()
        .choices
        .iter()
        .position(|v| v.1 == cmd)
        .unwrap();
    click(rt, &format!("action-{i}"))
}
fn compact_groups(out: &Path) {
    let (mut s, ids) = pinned_fixture(out.join("compact.json"), 10);
    let games = s.prefs.new_group(&ids[6], 1).unwrap();
    s.prefs.rename_group(&games, "Games").unwrap();
    for id in &ids[7..] {
        s.prefs.move_to_group(id, &games).unwrap();
    }
    let mut rt = spec()
        .with_state(s)
        .headless_runtime((812., 820.), Env::new(false, 1.));
    let tile = |i: usize| format!("tile-{}", ids[i]);
    let rect = |rt: &Harness, k: &str| {
        rt.elements()
            .into_iter()
            .find(|e| !e.exiting && e.key.as_deref() == Some(k))
            .unwrap()
            .rect
    };
    for editing in [false, true] {
        if editing {
            key(&mut rt, Key::Command('e'));
        }
        settle(&mut rt);
        let [_, y, _, h] = rect(&rt, "pinned-heading");
        let root = rt.state.editor.root.get()[1];
        assert_eq!(root, y + h + 8.);
        let sections = rt.state.sections(rt.state.cols());
        assert_eq!(sections[0].top, if editing { 30. } else { 0. });
        assert_eq!(rt.find("group-group-1").is_some(), editing);
        assert_eq!(rt.find("grip-group-1").is_some(), editing);
        assert_eq!(
            rt.accessibility_json().to_string().contains("Name group"),
            editing
        );
        let [_, first, _, height] = rect(&rt, &tile(0));
        let [_, heading, _, hh] = rect(&rt, "header-group-2");
        assert_eq!(first, root + sections[0].top);
        assert_eq!(heading, first + height + 12.);
        assert_eq!(hh, 26.);
        assert_eq!(rect(&rt, &tile(6))[1], heading + hh + 4.);
        for r in &sections {
            for p in &r.grid {
                let top = rect(&rt, &format!("tile-{}", p.instance_id))[1];
                assert_eq!(top, root + r.y(p.anchor.1));
                assert_eq!(r.local_y(top - root), f32::from(p.anchor.1) * board::STEP);
            }
        }
        capture(
            &mut rt,
            out,
            if editing {
                "EditModeGroups"
            } else {
                "CompactGroups"
            },
        );
        if !editing {
            context(&mut rt, &tile(0));
            key(&mut rt, Key::Escape);
            settle(&mut rt);
        }
    }
    let (x, y) = rt.find(&tile(0)).unwrap();
    let (gx, gy) = rt.find(&tile(6)).unwrap();
    rt.pointer_down(x, y);
    rt.pointer_move(gx + 8. * board::STEP, gy);
    settle(&mut rt);
    let m = rt.state.editor.moving.as_ref().unwrap();
    assert_eq!((m.group, m.point), (1, (8, 0)));
    assert_eq!(rt.find("outline"), Some((gx + 8. * board::STEP, gy)));
    rt.pointer_up(gx + 8. * board::STEP, gy);
    settle(&mut rt);
    assert_eq!(rt.find(&tile(0)), Some((gx + 8. * board::STEP, gy)));
}

#[test]
fn compact_group_rendering_and_pointer_targets() {
    let dir = std::env::temp_dir().join(adapters::store::new_id().unwrap());
    std::fs::create_dir(&dir).unwrap();
    compact_groups(&dir);
    std::fs::remove_file(dir.join("compact.json")).unwrap();
    std::fs::remove_dir(dir).unwrap();
}

pub(super) fn tile_groups(out: &Path) {
    use Command::*;
    let path = out.join("groups.json");
    let mut rt = synthetic(path.clone(), (812., 872.), 1.);
    let ids: Vec<_> = (0..12).map(|i| tile_id(&rt, i)).collect();
    let tile = |i: usize| format!("tile-{}", ids[i]);
    let first = "group-group-1";
    let second = "group-group-2";
    let original = rt.state.prefs.board.clone();
    assert!(rt.find(first).is_none());
    key(&mut rt, Key::Command('e'));
    settle(&mut rt);
    let (x, y) = rt.find(first).unwrap();
    rt.pointer_move(x, y);
    settle(&mut rt);
    assert_eq!(rt.state.editor.hot_group.as_deref(), Some("group-1"));
    click(&mut rt, first);
    key(&mut rt, Key::Text("Productivity".into()));
    key(&mut rt, Key::Enter);
    key(&mut rt, Key::Command('e'));
    settle(&mut rt);
    assert_eq!(rt.state.prefs.groups[0].label, "Productivity");
    let named = rt.state.prefs.board.clone();
    context(&mut rt, &tile(6));
    choose(&mut rt, Organize);
    settle(&mut rt);
    assert!(
        rt.state
            .fly
            .sub
            .as_ref()
            .unwrap()
            .choices
            .iter()
            .any(|(label, cmd)| matches!(cmd, ToGroup(_)) && label.starts_with('✓'))
    );
    choose(&mut rt, NewGroup);
    settle(&mut rt);
    assert_eq!(focus(&rt), "rename-field");
    assert_eq!(rt.state.prefs.groups.len(), 2);
    key(&mut rt, Key::Text("Media".into()));
    key(&mut rt, Key::Enter);
    settle(&mut rt);
    assert_eq!(rt.state.prefs.groups[1].label, "Media");
    let two = rt.state.prefs.board.clone();
    context(&mut rt, &tile(6));
    choose(&mut rt, Organize);
    settle(&mut rt);
    capture(&mut rt, out, "MoveToGroup");
    choose(&mut rt, ToGroup("group-1".into()));
    settle(&mut rt);
    assert_eq!(rt.state.prefs.groups.len(), 1);
    key(&mut rt, Key::Command('z'));
    assert_eq!(rt.state.prefs.board, two);
    for (header, cmd) in [
        (first, ShiftGroup(1)),
        (second, ShiftGroup(-1)),
        (second, MergeAbove),
    ] {
        context(&mut rt, header);
        if cmd == MergeAbove {
            capture(&mut rt, out, "GroupMenu");
        }
        choose(&mut rt, cmd.clone());
        settle(&mut rt);
        if cmd == MergeAbove {
            assert_eq!(rt.state.prefs.groups.len(), 1);
        } else {
            assert_eq!(rt.state.prefs.groups[0].label, "Media");
        }
        key(&mut rt, Key::Command('z'));
        assert_eq!(rt.state.prefs.board, two);
    }
    settle(&mut rt);
    let (x, y) = rt.find("grip-group-2").unwrap();
    let (dx, dy) = rt.find(first).unwrap();
    rt.pointer_down(x, y);
    rt.pointer_move(dx, dy);
    settle(&mut rt);
    assert!(rt.find("group-insertion").is_some());
    rt.pointer_up(dx, dy);
    settle(&mut rt);
    assert_eq!(rt.state.prefs.groups[0].label, "Media");
    key(&mut rt, Key::Command('z'));
    settle(&mut rt);
    assert_eq!(rt.state.prefs.board, two);
    let (x, y) = rt.find("grip-group-1").unwrap();
    let (dx, dy) = rt.find(second).unwrap();
    rt.pointer_down(x, y);
    rt.pointer_move(dx, dy);
    settle(&mut rt);
    rt.pointer_up(dx, dy);
    settle(&mut rt);
    assert_eq!(rt.state.prefs.groups[0].label, "Media");
    key(&mut rt, Key::Command('z'));
    settle(&mut rt);
    assert_eq!(rt.state.prefs.board, two);
    key(&mut rt, Key::Command('e'));
    for slot in [1, 2] {
        let (x, y) = rt.find(&tile(7)).unwrap();
        let top = rt.state.editor.root.get()[1];
        let dy = top + rt.state.sections(12)[slot - 1].bottom + editor::GROUP_GAP / 2.;
        rt.pointer_down(x, y);
        rt.pointer_move(x, dy);
        settle(&mut rt);
        assert!(rt.find("group-insertion").is_some());
        if slot == 1 {
            capture(&mut rt, out, "GroupInsertion");
        }
        rt.pointer_up(x, dy);
        settle(&mut rt);
        assert_eq!(rt.state.prefs.owner(&ids[7]), Some(slot));
        assert_eq!(focus(&rt), "rename-field");
        key(&mut rt, Key::Escape);
        key(&mut rt, Key::Command('z'));
        settle(&mut rt);
        assert_eq!(rt.state.prefs.board, two);
    }
    key(&mut rt, Key::Command('e'));
    context(&mut rt, first);
    choose(&mut rt, NewBelow);
    choose(&mut rt, SplitWith(ids[0].clone()));
    settle(&mut rt);
    assert_eq!(rt.state.prefs.owner(&ids[0]), Some(1));
    key(&mut rt, Key::Command('z'));
    settle(&mut rt);
    assert_eq!(rt.state.prefs.board, two);
    context(&mut rt, second);
    choose(&mut rt, RenameGroup);
    click(&mut rt, "clear-name");
    key(&mut rt, Key::Enter);
    settle(&mut rt);
    assert!(rt.state.prefs.groups[1].label.is_empty());
    key(&mut rt, Key::Command('z'));
    assert_eq!(rt.state.prefs.board, two);
    key(&mut rt, Key::Command('z'));
    assert!(rt.state.prefs.groups[1].label.is_empty());
    key(&mut rt, Key::Command('z'));
    assert_eq!(rt.state.prefs.board, named);
    key(&mut rt, Key::Command('z'));
    assert_eq!(rt.state.prefs.board, original);

    let mut b = two;
    for id in &ids[7..11] {
        b.move_to_group(id, "group-2").unwrap();
    }
    let folder = b.create(&ids[9], &ids[8]).unwrap();
    b.rename(&folder, "Photos & music").unwrap();
    let folder_key = format!("tile-{folder}");
    rt.update(move |s, tx| {
        s.prefs.board = b;
        s.save();
        tx.instant();
    });
    settle(&mut rt);
    let fixture = rt.state.prefs.board.clone();
    let (x, y) = rt.find(&tile(11)).unwrap();
    let (bx, by) = rt.find(&tile(6)).unwrap();
    key(&mut rt, Key::Command('e'));
    let dx = bx - 49.;
    rt.pointer_down(x, y);
    rt.pointer_move(dx, by);
    settle(&mut rt);
    assert!(rt.find("outline").is_some());
    assert_eq!(rt.state.prefs.board, fixture);
    assert!(rt.find(&tile(6)).unwrap().0 > bx);
    assert_eq!(
        rt.state.sections(12)[0].bottom,
        editor::GROUP_CONTENT + 110.
    );
    assert!(rt.find(&tile(6)).unwrap().1 < by);
    capture(&mut rt, out, "GroupDrag");
    rt.pointer_up(dx, by);
    settle(&mut rt);
    assert_eq!(rt.state.prefs.owner(&ids[11]), Some(1));
    assert_eq!(
        rt.state.sections(12)[0].bottom,
        editor::GROUP_CONTENT + 110.
    );
    assert!(rt.state.prefs.same_pins_on_disk());
    key(&mut rt, Key::Command('z'));
    settle(&mut rt);
    assert_eq!(rt.state.prefs.board, fixture);
    context(&mut rt, &folder_key);
    choose(&mut rt, Organize);
    choose(&mut rt, ToGroup("group-1".into()));
    settle(&mut rt);
    assert_eq!(rt.state.prefs.owner(&ids[8]), Some(0));
    key(&mut rt, Key::Command('z'));
    settle(&mut rt);
    assert_eq!(rt.state.prefs.board, fixture);
    let (x, y) = rt.find(&folder_key).unwrap();
    let (to_x, to_y) = rt.find(&tile(0)).unwrap();
    rt.pointer_down(x, y);
    rt.pointer_move(to_x - 48., to_y);
    settle(&mut rt);
    rt.pointer_up(to_x - 48., to_y);
    settle(&mut rt);
    assert_eq!(rt.state.prefs.owner(&ids[8]), Some(0));
    key(&mut rt, Key::Command('z'));
    settle(&mut rt);
    assert_eq!(rt.state.prefs.board, fixture);
    key(&mut rt, Key::Command('e'));
    let last = ids[11].clone();
    rt.update(move |s, tx| s.run_command(&last, ToGroup("group-2".into()), tx));
    settle(&mut rt);
    let from = ids[0].clone();
    rt.update(move |s, tx| s.focus_tile(&from, tx));
    settle(&mut rt);
    key(&mut rt, Key::Down);
    assert_eq!(focus(&rt), tile(6));
    key(&mut rt, Key::Up);
    assert_eq!(focus(&rt), tile(0));
    click(&mut rt, &folder_key);
    settle(&mut rt);
    for id in [&ids[0], &ids[6], &ids[8], &folder] {
        let k = format!("frame-{id}");
        let opacity = rt
            .elements()
            .iter()
            .find(|e| !e.exiting && e.key.as_ref() == Some(&k))
            .unwrap()
            .opacity;
        assert!(
            (opacity
                - if id == &folder || id == &ids[8] {
                    1.
                } else {
                    0.42
                })
            .abs()
                < 0.01
        );
    }
    key(&mut rt, Key::Command('e'));
    let (x, y) = rt.find(&tile(9)).unwrap();
    let (tx, ty) = rt.find(&tile(8)).unwrap();
    rt.pointer_down(x, y);
    rt.pointer_move(tx - 15., ty);
    settle(&mut rt);
    assert!(rt.find(&tile(8)).unwrap().0 > tx);
    rt.pointer_up(tx - 15., ty);
    settle(&mut rt);
    assert_eq!(rt.state.prefs.app(&ids[9]).unwrap().anchor, (0, 0));
    key(&mut rt, Key::Command('z'));
    settle(&mut rt);
    key(&mut rt, Key::Command('e'));
    capture(&mut rt, out, "TileGroups");
    click(&mut rt, "theme");
    capture(&mut rt, out, "TileGroupsDark");
    click(&mut rt, &tile(0));
    settle(&mut rt);
    assert!(rt.state.editor.open.is_none() && rt.state.test_actions.is_empty());
    assert!(rt.state.prefs.same_pins_on_disk());
}

fn edits(out: &Path) {
    use Command::*;
    let path = out.join("editing.json");
    let mut rt = synthetic(path.clone(), (812., 820.), 1.);
    let (a, b, c) = (tile_id(&rt, 0), tile_id(&rt, 1), tile_id(&rt, 2));
    let (ka, kb, kc) = (tile_key(&rt, 0), tile_key(&rt, 1), tile_key(&rt, 2));
    let original = rt.state.prefs.board.clone();
    context(&mut rt, &ka);
    choose(&mut rt, Organize);
    choose(&mut rt, New);
    choose(&mut rt, Pair(b.clone()));
    assert_eq!(focus(&rt), "rename-field");
    let folder = rt.state.editor.open.clone().unwrap();
    let kf = format!("tile-{folder}");
    key(&mut rt, Key::Command('a'));
    key(&mut rt, Key::Backspace);
    key(&mut rt, Key::Enter);
    assert_eq!(rt.state.prefs.folder(&folder).unwrap().label, "");
    key(&mut rt, Key::Function(2));
    assert_eq!(focus(&rt), "rename-field");
    key(&mut rt, Key::Text("Design".into()));
    key(&mut rt, Key::Enter);
    assert_eq!(rt.state.prefs.folder(&folder).unwrap().label, "Design");
    assert_eq!(focus(&rt), kb);
    key(&mut rt, Key::Right);
    assert_eq!(focus(&rt), ka);
    key(&mut rt, Key::Function(2));
    key(&mut rt, Key::Escape);
    assert_eq!(focus(&rt), ka);
    context(&mut rt, &kf);
    choose(&mut rt, Organize);
    choose(&mut rt, Add);
    choose(&mut rt, Choose(c.clone()));
    choose(&mut rt, Insert(c.clone(), folder.clone(), 2));
    assert_eq!(focus(&rt), kc);
    key(&mut rt, Key::Command('k'));
    choose(&mut rt, Organize);
    choose(&mut rt, Move);
    assert!(rt.state.editor.moving.is_some());
    key(&mut rt, Key::Home);
    assert_eq!(rt.state.editor.moving.as_ref().unwrap().index, Some(0));
    key(&mut rt, Key::Enter);
    assert_eq!(rt.state.prefs.child(&c).unwrap().1, 0);
    key(&mut rt, Key::Command('k'));
    choose(&mut rt, Resize);
    assert!(rt.find("submenu").is_some());
    choose(&mut rt, Size(TileSize::Wide));
    assert_eq!(rt.state.prefs.app(&c).unwrap().size, TileSize::Wide);
    settle(&mut rt);
    context(&mut rt, &kc);
    choose(&mut rt, Styles);
    choose(&mut rt, Paint(TileSurface::Light));
    assert_eq!(rt.state.prefs.app(&c).unwrap().surface, TileSurface::Light);
    let before = rt.state.prefs.board.clone();
    assert!(rt.find(&format!("more-{c}")).is_none());
    key(&mut rt, Key::Command('e'));
    settle(&mut rt);
    let (x, y) = rt.find(&kc).unwrap();
    let [rx, ry, _, _] = rt.state.editor.root.get();
    rt.pointer_down(x, y);
    rt.pointer_move(rx + 35., ry + 35.);
    rt.frame(0.);
    rt.pointer_up(rx + 35., ry + 35.);
    settle(&mut rt);
    assert!(rt.state.prefs.root(&c).is_some());
    assert_eq!(rt.state.prefs.app(&c).unwrap().size, TileSize::Wide);
    let (x, y) = rt.find(&kc).unwrap();
    let [cx, cy, _, _] = rt.state.editor.children.get();
    rt.pointer_down(x, y);
    rt.pointer_move(cx + 13., cy + 32.);
    rt.frame(0.);
    rt.pointer_up(cx + 13., cy + 32.);
    settle(&mut rt);
    assert_eq!(rt.state.prefs.child(&c).unwrap().1, 0);
    key(&mut rt, Key::Command('z'));
    key(&mut rt, Key::Command('z'));
    settle(&mut rt);
    assert_eq!(rt.state.prefs.board, before);
    rt.update(|s, tx| s.restore(tx));
    rt.frame(0.);
    key(&mut rt, Key::Command('e'));
    capture(&mut rt, out, "Edited");
    key(&mut rt, Key::Text("camera".into()));
    assert!(rt.state.searching());
    key(&mut rt, Key::Escape);
    assert_eq!(focus(&rt), kc);
    assert_eq!(rt.state.editor.open.as_deref(), Some(folder.as_str()));
    key(&mut rt, Key::Escape);
    assert_eq!(focus(&rt), kf);
    key(&mut rt, Key::Text("archive".into()));
    key(&mut rt, Key::Command('k'));
    choose(&mut rt, Locate(a.clone()));
    assert_eq!(focus(&rt), ka);
    assert!(rt.state.home());
    context(&mut rt, &kc);
    choose(&mut rt, Organize);
    choose(&mut rt, Out);
    assert!(rt.state.prefs.root(&c).is_some());
    assert_eq!(rt.state.prefs.app(&c).unwrap().size, TileSize::Wide);
    click(&mut rt, "undo");
    assert!(rt.state.prefs.child(&c).is_some());
    context(&mut rt, &kf);
    choose(&mut rt, Ungroup);
    key(&mut rt, Key::Enter);
    assert!(rt.state.prefs.folder(&folder).is_none());
    key(&mut rt, Key::Command('z'));
    assert!(rt.state.prefs.folder(&folder).is_some());
    while !rt.state.editor.history.is_empty() {
        let n = rt.state.editor.history.len();
        key(&mut rt, Key::Command('z'));
        assert!(rt.state.editor.history.len() < n)
    }
    assert_eq!(rt.state.prefs.board, original);
    context(&mut rt, &ka);
    choose(&mut rt, Organize);
    choose(&mut rt, Move);
    key(&mut rt, Key::Right);
    key(&mut rt, Key::Escape);
    assert_eq!(rt.state.prefs.board, original);
    context(&mut rt, &ka);
    choose(&mut rt, Organize);
    choose(&mut rt, Move);
    key(&mut rt, Key::Right);
    key(&mut rt, Key::Enter);
    assert_eq!(rt.state.prefs.app(&a).unwrap().anchor, (1, 0));
    rt.frame(0.04);
    let node = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_ref() == Some(&ka))
        .unwrap();
    assert!(node.opacity > 0.99);
    let at = rt.state.editor.root.get()[0] + board::inset(rt.state.editor.viewport.get()[2]);
    assert!(node.rect[0] > at && node.rect[0] < at + board::STEP);
    settle(&mut rt);
    key(&mut rt, Key::Command('z'));
    context(&mut rt, &ka);
    choose(&mut rt, Organize);
    choose(&mut rt, Move);
    settle(&mut rt);
    let [x, y, _, _] = rt.state.editor.root.get();
    let x = x + board::inset(rt.state.editor.viewport.get()[2]);
    let y = y + rt.state.sections(rt.state.cols())[0].top;
    rt.pointer_down(x + 8., y + 240.);
    rt.pointer_up(x + 8., y + 240.);
    rt.frame(0.);
    assert_eq!(rt.state.prefs.app(&a).unwrap().anchor, (0, 4));
    rt.set_system_reduced_motion(true);
    settle(&mut rt);
    key(&mut rt, Key::Command('z'));
    settle(&mut rt);
    assert!(rt.reduced_motion());
    key(&mut rt, Key::Command('e'));
    let (ax, ay) = rt.find(&ka).unwrap();
    let (bx, by) = rt.find(&kb).unwrap();
    rt.pointer_down(ax, ay);
    rt.pointer_move(bx, by);
    rt.frame(0.);
    assert!(rt.state.editor.moving.is_some());
    key(&mut rt, Key::Escape);
    rt.pointer_up(bx, by);
    rt.frame(0.);
    assert!(rt.state.editor.moving.is_none());
    assert_eq!(rt.state.prefs.board, original);
    rt.pointer_down(ax, ay);
    rt.pointer_move(bx, by - 34.);
    rt.frame(0.);
    assert!(rt.find("outline").is_some());
    assert_eq!(rt.state.prefs.board, original);
    assert!(rt.find(&kb).unwrap().0 > bx);
    rt.pointer_move(ax, ay);
    settle(&mut rt);
    assert_eq!(rt.find(&kb).unwrap().0, bx);
    rt.pointer_move(bx, by - 34.);
    rt.frame(0.);
    rt.pointer_move(2., 2.);
    settle(&mut rt);
    assert_eq!(rt.find(&kb).unwrap().0, bx);
    assert_eq!(rt.state.prefs.board, original);
    rt.pointer_move(bx, by - 34.);
    rt.frame(0.);
    rt.pointer_up(bx, by - 34.);
    rt.frame(0.);
    assert_eq!(rt.state.prefs.app(&a).unwrap().anchor, (2, 0));
    assert_eq!(rt.find(&ka).unwrap().0, bx);
    rt.set_system_reduced_motion(false);
    key(&mut rt, Key::Command('z'));
    settle(&mut rt);
    rt.pointer_down(ax, ay);
    rt.pointer_move(bx, by);
    rt.frame(0.);
    assert!(rt.state.editor.moving.as_ref().unwrap().combine.is_none());
    rt.frame(0.23);
    rt.pointer_move(bx + 1., by);
    rt.frame(0.02);
    assert!(rt.state.editor.moving.as_ref().unwrap().combine.is_some());
    capture(&mut rt, out, "Drop");
    capture(&mut rt, out, "FolderMergePreview");
    assert_eq!(rt.find("merge-grip"), Some((bx + 1., by)));
    assert_eq!(rt.find("outline"), Some((bx, by)));
    rt.pointer_up(bx + 1., by);
    rt.frame(0.);
    assert!(rt.state.editor.renaming);
    key(&mut rt, Key::Escape);
    key(&mut rt, Key::Command('e'));
    key(&mut rt, Key::Escape);
    assert_eq!(focus(&rt), kf);
    key(&mut rt, Key::Text(" ".into()));
    assert_eq!(rt.state.editor.open.as_deref(), Some(folder.as_str()));
    key(&mut rt, Key::Escape);
    rt.key(KeyEvent {
        key: Key::Function(10),
        mods: rune::Mods {
            shift: true,
            ..Default::default()
        },
    });
    rt.frame(0.);
    choose(&mut rt, Resize);
    key(&mut rt, Key::End);
    capture(&mut rt, out, "Resize");
    key(&mut rt, Key::Enter);
    assert_eq!(
        rt.state.prefs.folder(&folder).unwrap().size,
        TileSize::Large
    );
    key(&mut rt, Key::Command('z'));
    key(&mut rt, Key::Command('z'));
    assert_eq!(rt.state.prefs.board, original);
    key(&mut rt, Key::Text("teams".into()));
    assert_eq!(rt.state.matches.first(), Some(&17));
    assert!(rt.find("pin-17").is_some());
    key(&mut rt, Key::Command('p'));
    key(&mut rt, Key::Command('k'));
    assert_eq!(rt.state.panel.as_ref().unwrap().choices.len(), 3);
    key(&mut rt, Key::Enter);
    assert_eq!(rt.state.test_actions.last(), Some(&(Hit::App(17), false)));
    assert!(
        rt.state
            .prefs
            .pin_for(&rt.state.apps[17].key)
            .unwrap()
            .adapter
            .parts()
            .is_none()
    );
    key(&mut rt, Key::Escape);
    key(&mut rt, Key::Text("workspace".into()));
    key(&mut rt, Key::Command('p'));
    assert_eq!(rt.state.query(), "workspace");
    assert!(rt.state.prefs.pin_for(&rt.state.apps[14].key).is_some());
    assert!(rt.state.prefs.same_pins_on_disk());
    key(&mut rt, Key::Escape);
    rt.set_viewport((430., 680.), 1.);
    settle(&mut rt);
    context(&mut rt, &ka);
    choose(&mut rt, Organize);
    choose(&mut rt, Move);
    key(&mut rt, Key::Down);
    key(&mut rt, Key::Enter);
    settle(&mut rt);
    assert_eq!(
        rt.state
            .prefs
            .grid(None, 6)
            .iter()
            .find(|p| p.instance_id == a)
            .unwrap()
            .anchor,
        (0, 1)
    );
    key(&mut rt, Key::Command('z'));
    assert_eq!(rt.state.prefs.app(&a).unwrap().anchor, (0, 0));
    // Keep an unsaved mutation in memory across a sharing violation.
    use std::os::windows::fs::OpenOptionsExt;
    let locked = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&path)
        .unwrap();
    click(&mut rt, "theme");
    assert!(rt.state.save_failed);
    assert!(rt.find("retry").is_some());
    drop(locked);
    click(&mut rt, "retry");
    assert!(!rt.state.save_failed);
    assert!(rt.state.prefs.same_pins_on_disk());
}

fn attention_record(feed: &mut attention::Attention, id: &str, state: AttentionState) {
    let now = Instant::now();
    feed.publish(
        AttentionKey {
            provider: "Mail".into(),
            binding_id: id.into(),
            subject_id: "inbox".into(),
        },
        AttentionRecord {
            checked_at: now,
            expires_at: now + std::time::Duration::from_secs(300),
            state,
            disclosure_allowed: true,
        },
    )
}
fn grid_bounds(rt: &Harness) -> Vec<[f32; 4]> {
    let nodes = rt.elements();
    rt.state
        .prefs
        .roots()
        .map(|p| {
            let key = format!("tile-{}", p.instance_id);
            let b = nodes
                .iter()
                .find(|e| e.key.as_ref() == Some(&key))
                .unwrap()
                .rect;
            assert_eq!((b[2], b[3]), p.size.pixels());
            b
        })
        .collect()
}
#[test]
fn metro_badge_placement_at_each_scale() {
    let dir = std::env::temp_dir().join(adapters::store::new_id().unwrap());
    std::fs::create_dir(&dir).unwrap();
    geometry(&dir);
    std::fs::remove_dir_all(dir).unwrap()
}
fn geometry(out: &Path) {
    let path = out.join("geometry.json");
    for dpi in [100, 125, 150, 200] {
        let scale = dpi as f32 / 100.;
        for dark in [false, true] {
            let mut rt = synthetic(path.clone(), (812., 720.), scale);
            rt.update(move |s, tx| {
                let mut board = BoardState {
                    dark,
                    show_phone: false,
                    ..BoardState::default()
                };
                for (i, (size, at)) in [
                    (TileSize::Small, (0, 0)),
                    (TileSize::Medium, (1, 0)),
                    (TileSize::Wide, (3, 0)),
                    (TileSize::Large, (7, 0)),
                    (TileSize::Small, (0, 1)),
                    (TileSize::Wide, (3, 2)),
                ]
                .into_iter()
                .enumerate()
                {
                    let mut a = AppTile::plain(s.apps[i].key.clone(), i);
                    a.anchor = at;
                    a.size = size;
                    if i == 3 {
                        a.surface = TileSurface::Light
                    }
                    if i == 1 || i == 2 {
                        a.adapter = AdapterBinding::Mail("synthetic".into());
                    }
                    if i == 2 {
                        a.badge_mode = BadgeMode::Count
                    }
                    board.first_items_mut().push(BoardItem::App(a))
                }
                s.prefs.board = board;
                s.save();
                assert!(!s.save_failed);
                attention_record(&mut s.attention, "synthetic", AttentionState::Count(132));
                tx.instant()
            });
            let name = format!("Grid-{dpi}-{}", if dark { "dark" } else { "light" });
            capture(&mut rt, out, &name);
            let original = rt.state.prefs.board.clone();
            let b = grid_bounds(&rt);
            for i in 1..4 {
                assert_eq!(b[i][0] - b[i - 1][0] - b[i - 1][2], 6.)
            }
            assert_eq!(b[4][1] - b[0][1] - b[0][3], 6.);
            assert_eq!(b[5][1] - b[2][1] - b[2][3], 6.);
            let tree = rt.accessibility_json().to_string();
            assert!(
                tree.contains("Camera Studio, 132 unread items")
                    && tree.contains("Camera, unread items")
            );
            for i in 0..4 {
                let id = tile_id(&rt, i);
                let node = rt
                    .elements()
                    .into_iter()
                    .find(|e| e.key == Some(format!("tile-{id}")))
                    .unwrap();
                assert!(
                    node.accessible_name
                        .as_deref()
                        .unwrap()
                        .starts_with(&rt.state.apps[i].source.name)
                );
                assert!(rt.find(&format!("more-{id}")).is_none());
                let im = rt.capture_subtree_pixels(&format!("frame-{id}")).unwrap();
                let (w, h) = im.size();
                assert!(
                    (w as f32 - b[i][2] * scale).abs() <= 1.
                        && (h as f32 - b[i][3] * scale).abs() <= 1.
                );
                let rgba = im.rgba();
                let colors: std::collections::HashSet<_> =
                    rgba.chunks_exact(4).filter(|p| p[3] == 255).collect();
                assert!(colors.len() > 10);
                if i == 0 {
                    assert!(
                        !rt.elements()
                            .iter()
                            .any(|e| e.path.starts_with(&node.path) && e.text.is_some())
                    );
                    let sample = |x: usize, y: usize| &rgba[(y * w as usize + x) * 4..][..4];
                    let flat = sample(w as usize / 2, (6. * scale) as usize);
                    for row in [7., 45.] {
                        for col in 8..44 {
                            assert_eq!(
                                sample((col as f32 * scale) as usize, (row * scale) as usize),
                                flat
                            )
                        }
                    }
                }
                if i == 1 || i == 2 {
                    // Check the foreground in the reserved lower-right region.
                    // A plain dot is smaller than the three-character count.
                    let white = rgba
                        .chunks_exact(4)
                        .enumerate()
                        .filter(|(index, p)| {
                            let x = (*index % w as usize) as f32 / scale;
                            let y = (*index / w as usize) as f32 / scale;
                            x >= b[i][2] - 40. && y >= b[i][3] - 27. && p.iter().all(|v| *v > 220)
                        })
                        .count();
                    assert!(white > if i == 1 { 10 } else { 28 });
                    assert!(!rgba.chunks_exact(4).any(|p| p == [196, 19, 37, 255]));
                }
            }
            for width in [540., 430., 316., 290., 812.] {
                rt.set_viewport((width, 720.), scale);
                settle(&mut rt);
                let bounds = grid_bounds(&rt);
                for (i, &[x, y, w, h]) in bounds.iter().enumerate() {
                    assert!(bounds[..i].iter().all(|&[a, b, c, d]| x >= a + c + 6.
                        || a >= x + w + 6.
                        || y >= b + d + 6.
                        || b >= y + h + 6.))
                }
                assert_eq!(rt.state.prefs.board, original)
            }
            assert_eq!(grid_bounds(&rt), b);
            drop(rt);
            let restarted = synthetic(path.clone(), (812., 720.), scale);
            assert_eq!(restarted.state.prefs.board, original);
            assert_eq!(grid_bounds(&restarted), b);
        }
    }
}
#[test]
fn collapsed_badge_and_folder_matrix() {
    let dir = std::env::temp_dir().join(adapters::store::new_id().unwrap());
    std::fs::create_dir(&dir).unwrap();
    folders(&dir);
    std::fs::remove_dir_all(dir).unwrap()
}
fn folders(out: &Path) {
    let path = out.join("matrix.json");
    let mut rt = synthetic(path.clone(), (812., 820.), 1.);
    let proofs = out.join("matrix");
    std::fs::create_dir(&proofs).unwrap();
    let mut cases = Vec::new();
    for parent in TileSize::ALL {
        for size in TileSize::ALL {
            for n in [1usize, 2, 4, 8, 16, 17] {
                let last = tile_id(&rt, n - 1);
                let first = tile_id(&rt, 0);
                let second = tile_id(&rt, 1);
                let mut b = BoardState {
                    show_phone: false,
                    ..Default::default()
                };
                for i in 0..n.max(2) {
                    b.pin(&rt.state.apps[i].key).unwrap();
                }
                let id = b.create(&second, &first).unwrap();
                if n == 1 {
                    b.unpin(&second).unwrap()
                }
                for i in 2..n {
                    b.add(&tile_id(&rt, i), &id, i).unwrap()
                }
                b.position(&id, (0, 0), parent).unwrap();
                let f = b.folder_mut(&id).unwrap();
                f.label = "Design".into();
                f.last_focused_child = Some(last.clone());
                let (w, h) = size.units();
                for (j, a) in f.children.iter_mut().enumerate() {
                    a.size = size;
                    a.anchor = ((j as u16 * w) % 12, (j as u16 * w / 12) * h);
                    a.adapter = AdapterBinding::Mail(if j < 2 {
                        "shared".into()
                    } else {
                        "second".into()
                    });
                }
                let candidate = b.clone();
                rt.update(move |s, tx| {
                    s.editor.active = None;
                    s.prefs.board = candidate;
                    s.save();
                    assert!(!s.save_failed);
                    attention_record(&mut s.attention, "shared", AttentionState::Count(5));
                    attention_record(&mut s.attention, "second", AttentionState::Attention);
                    tx.scroll_to_instant("home", 0., 0.);
                    tx.focus("search", false);
                    tx.instant()
                });
                settle(&mut rt);
                let f = rt.state.prefs.folder(&id).unwrap();
                assert_eq!(
                    rt.state.attention.distinct(f, Instant::now()),
                    if n <= 2 { 1 } else { 2 }
                );
                let tree = rt.accessibility_json().to_string();

                assert!(
                    tree.contains("Design, folder,")
                        && tree.matches("needs attention").count() == 1
                );
                assert!(!tree.contains("unread") && !tree.contains("shared"));
                for a in &rt.state.apps[..n] {
                    // The alphabetical All section names each app independently.
                    assert!(rt.find(&format!("tile-a-{}", a.key)).is_none())
                }
                let previews = rt
                    .elements()
                    .iter()
                    .filter(|e| {
                        !e.exiting && e.key.as_deref().is_some_and(|k| k.starts_with("preview-"))
                    })
                    .count();
                assert_eq!(previews, parent.capacity().min(n));
                let kf = format!("tile-{id}");
                let im = rt.capture_subtree_pixels(&kf).unwrap();
                let (pw, ph) = im.size();
                assert_eq!((pw as f32, ph as f32), parent.pixels());
                // Hover brightness may change the rendered channels. Check the
                // actual 14px corner badge for both its slate core and light ring.
                let pixels = im.rgba();
                let mut core = 0;
                let mut ring = 0;
                for y in 4..18 {
                    for x in pw - 18..pw - 4 {
                        let offset = ((y * pw + x) * 4) as usize;
                        let p = &pixels[offset..offset + 4];
                        if p[3] > 230
                            && p[0].abs_diff(38) < 18
                            && p[1].abs_diff(62) < 18
                            && p[2].abs_diff(96) < 20
                        {
                            core += 1
                        }
                        if p.iter().all(|c| *c > 210) {
                            ring += 1
                        }
                    }
                }
                assert!(
                    core > 35 && ring > 25,
                    "folder badge {parent:?} {size:?} {n}: {core} {ring}"
                );
                if size == TileSize::Medium && n == 17 {
                    capture(&mut rt, out, &format!("Folder-{parent:?}"))
                }
                let case = format!("{parent:?}-{size:?}-{n}");
                image::save_buffer(
                    proofs.join(format!("{case}.png")),
                    &im.rgba(),
                    pw,
                    ph,
                    image::ColorType::Rgba8,
                )
                .unwrap();
                std::fs::write(proofs.join(format!("{case}-closed.json")), tree).unwrap();
                drop(rt);
                rt = synthetic(path.clone(), (812., 820.), 1.);
                assert_eq!(rt.state.prefs.board, b);
                assert!(
                    !rt.accessibility_json()
                        .to_string()
                        .contains("needs attention")
                );
                rt.update(|s, _| {
                    attention_record(&mut s.attention, "shared", AttentionState::Count(5));
                    attention_record(&mut s.attention, "second", AttentionState::Attention);
                });
                rt.frame(0.);
                click(&mut rt, &kf);
                settle(&mut rt);
                assert_eq!(focus(&rt), format!("tile-{last}"));
                let nodes = rt.elements();
                for j in 0..n {
                    let k = tile_key(&rt, j);
                    let node = nodes.iter().find(|e| e.key.as_ref() == Some(&k)).unwrap();
                    assert_eq!((node.rect[2], node.rect[3]), size.pixels())
                }
                std::fs::write(
                    proofs.join(format!("{case}-open.json")),
                    rt.accessibility_json().to_string(),
                )
                .unwrap();
                if parent == TileSize::Medium && n == 17 {
                    capture(&mut rt, out, &format!("Open-{size:?}"))
                }
                if size == TileSize::Large && n == 17 {
                    let before = rt.state.editor.scroll.get();
                    assert!(before[1] > 0.);
                    key(&mut rt, Key::Text("sample".into()));
                    settle(&mut rt);
                    key(&mut rt, Key::Escape);
                    settle(&mut rt);
                    assert_eq!(focus(&rt), format!("tile-{last}"));
                    assert!((rt.state.editor.scroll.get()[1] - before[1]).abs() < 1.);
                }
                key(&mut rt, Key::Escape);
                settle(&mut rt);
                assert_eq!(focus(&rt), kf);
                assert_eq!(rt.state.prefs.board, b);
                rt.update(|s, _| {
                    attention_record(&mut s.attention, "shared", AttentionState::Clear)
                });
                rt.frame(0.);
                assert_eq!(
                    rt.accessibility_json()
                        .to_string()
                        .contains("needs attention"),
                    n > 2
                );
                rt.update(|s, _| {
                    attention_record(&mut s.attention, "second", AttentionState::Clear)
                });
                rt.frame(0.);
                assert!(
                    !rt.accessibility_json()
                        .to_string()
                        .contains("needs attention")
                );
                cases.push(serde_json::json!({"parent":format!("{parent:?}"),"child":format!("{size:?}"),"count":n,"preview":previews}))
            }
        }
    }
    assert_eq!(cases.len(), 96);
    std::fs::write(
        out.join("folder-matrix.json"),
        serde_json::to_string_pretty(&cases).unwrap(),
    )
    .unwrap();
}

#[track_caller]
fn wait_live(rt: &mut Harness, condition: impl Fn(&State) -> bool) {
    let start = Instant::now();
    loop {
        rt.frame(0.016);
        if condition(&rt.state) {
            break;
        }
        assert!(
            start.elapsed() < std::time::Duration::from_secs(5),
            "Live worker timeout"
        );
        std::thread::sleep(std::time::Duration::from_millis(12));
    }
    settle(rt)
}
#[test]
fn todo_offscreen_privacy_and_revocation() {
    let dir = std::env::temp_dir().join(adapters::store::new_id().unwrap());
    std::fs::create_dir(&dir).unwrap();
    todo_tiles(&dir, false);
    let fixture = dir.join("todo");
    for name in ["state.json", "grants.bin", "grants.lock"] {
        std::fs::remove_file(fixture.join(name)).unwrap();
    }
    std::fs::remove_dir(fixture).unwrap();
    std::fs::remove_dir(dir).unwrap();
}

fn todo_tiles(out: &Path, proof: bool) {
    use adapters::{Status as LiveStatus, todo};
    use attention::Mark;
    use editor::Step::*;
    use serde_json::json;
    use std::fs;
    let dir = out.join("todo");
    fs::create_dir(&dir).unwrap();
    let path = dir.join("state.json");
    let file = dir.join("sample-export.json");
    let write = |count: u32, age| {
        let tasks: Vec<_> = ["Sketch layout","Check spacing","Choose colors","Test motion","Review labels","Extra item"]
            .into_iter().enumerate().take(count as usize).map(|(i,title)| {
                json!({"title":title,"due_label":format!("Today {}:00",12+i),"overdue":i==0})
            }).collect();
        let data = json!({"schema":"windowsill.todo-summary.v1","generated_at":catalog::now()-age,
            "views":[{"id":"empty","label":"Later","open_count":0,"overdue_count":0,"upcoming":[]},
                {"id":"selected","label":"Today","open_count":count,"overdue_count":count.min(1),"upcoming":tasks}]});
        fs::write(&file, data.to_string()).unwrap();
    };
    write(17, 120u64);
    let mut s = State::new(Prefs::load(Some(path.clone())), true);
    s.prefs.show_phone = false;
    s.prefs.initialized = true;
    s.live.wake = Some(std::sync::Arc::new(|| {}));
    let mut app = App::new(Entry {
        aliases: vec![],
        kind: 0,
        name: "To-do or not to do".into(),
        path: "Sample.lnk".into(),
        identity: "C:\\Sample\\todo-desktop.exe\n".into(),
    });
    sample_icon(&mut app, 55);
    let id = s.prefs.pin(&app.key).unwrap();
    s.apps.push(app);
    assert!(s.prefs.prepare(&s.apps));
    s.loading = false;
    let mut rt = spec()
        .with_state(s)
        .headless_runtime((812., 650.), Env::new(false, 1.));
    settle(&mut rt);
    let menu = |rt: &mut Harness| {
        context(rt, &format!("tile-{id}"));
        choose(rt, Command::Live);
    };
    let shot = |rt: &mut Harness, name: &str| {
        if proof {
            capture(rt, &dir, name);
        }
    };
    let select = |rt: &mut Harness, more| {
        menu(rt);
        choose(rt, Command::Setup(Begin("ToDo", more)));
        assert!(
            rt.state
                .panel
                .as_ref()
                .unwrap()
                .choices
                .iter()
                .any(|c| c.1 == Command::Setup(PickSummary))
        );
        let selection = todo::choices(file.to_str().unwrap()).unwrap();
        rt.update(|s, tx| s.show_summary_choices(selection, tx));
        settle(rt);
        let tree = rt.accessibility_json().to_string();
        assert!(
            tree.contains("Today")
                && tree.contains("Later")
                && !tree.contains("Sketch layout")
                && !tree.contains("sample-export")
        );
        choose(rt, Command::Setup(SelectView(1)));
    };
    let mark = |s: &State| s.attention.mark(s.prefs.app(&id).unwrap(), Instant::now());
    let active = |s: &State| {
        s.live
            .view(s.prefs.app(&id).unwrap())
            .is_some_and(|v| v.status == LiveStatus::Active)
    };
    let resize = |rt: &mut Harness, size| {
        rt.update(|s, tx| {
            s.prefs.position(&id, (0, 0), size).unwrap();
            s.save();
            tx.instant()
        });
        settle(rt);
    };
    select(&mut rt, false);
    resize(&mut rt, TileSize::Large);
    wait_live(&mut rt, |s| active(s) && mark(s) == Some(Mark::Dot));
    let hidden = rt.accessibility_json().to_string();
    assert!(
        hidden.contains("17 open")
            && !hidden.contains("Sketch layout")
            && !hidden.contains("12:00")
    );
    shot(&mut rt, "TitlesHidden");
    menu(&mut rt);
    choose(&mut rt, Command::Setup(Badge(BadgeMode::Hidden)));
    assert!(mark(&rt.state).is_none());
    choose(&mut rt, Command::Setup(Badge(BadgeMode::Count)));
    choose(&mut rt, Command::Setup(Toggle("show_titles")));
    let refresh = format!("inline-refresh-{id}");
    for size in TileSize::ALL {
        resize(&mut rt, size);
        wait_live(&mut rt, |s| {
            mark(s) == Some(Mark::Count(17)) && (size == TileSize::Small || active(s))
        });
        let tree = rt.accessibility_json().to_string();
        let rich = matches!(size, TileSize::Wide | TileSize::Large);
        assert!(
            tree.contains("17 open") && !tree.contains("unread") && !tree.contains("Extra item")
        );
        assert_eq!(tree.contains("Today"), size != TileSize::Small);
        assert_eq!(
            tree.contains("Sketch layout") && tree.contains("Check spacing"),
            rich
        );
        assert_eq!(tree.contains("Choose colors"), size == TileSize::Large);
        assert_eq!(tree.contains("Review labels"), size == TileSize::Large);
        assert!(!tree.contains("Updated "));
        assert_eq!(rt.find(&refresh).is_some(), rich);
        assert!(rt.find(&format!("inline-open-{id}")).is_none());
        let frame = rt.capture_subtree_pixels(&format!("frame-{id}")).unwrap();
        let (w, h) = frame.size();
        assert_eq!((w as f32, h as f32), size.pixels());
        shot(&mut rt, &format!("ToDo-{size:?}"));
        if rich {
            let at = rt
                .state
                .live
                .view(rt.state.prefs.app(&id).unwrap())
                .unwrap()
                .checked_at;
            click(&mut rt, &refresh);
            wait_live(&mut rt, |s| {
                s.live
                    .view(s.prefs.app(&id).unwrap())
                    .is_some_and(|v| v.checked_at > at)
            });
            click(&mut rt, &format!("tile-{id}"));
            assert_eq!(rt.state.test_actions.last(), Some(&(Hit::App(0), false)));
        }
    }
    menu(&mut rt);
    choose(&mut rt, Command::Setup(Toggle("show_titles")));
    assert!(
        !rt.accessibility_json()
            .to_string()
            .contains("Sketch layout")
    );
    wait_live(&mut rt, active);
    assert!(
        !rt.accessibility_json()
            .to_string()
            .contains("Sketch layout")
    );
    menu(&mut rt);
    choose(&mut rt, Command::Setup(Toggle("show_titles")));
    wait_live(&mut rt, active);
    assert!(
        rt.accessibility_json()
            .to_string()
            .contains("Sketch layout")
    );
    rt.update(|s, tx| {
        s.on_session_lock();
        tx.instant()
    });
    rt.frame(0.);
    let private = |rt: &Harness| {
        let tree = rt.accessibility_json().to_string();
        for token in [
            "Sketch layout",
            "Review labels",
            "17 open",
            "1 overdue",
            "Today",
            "Refresh",
        ] {
            assert!(!tree.contains(token));
        }
    };
    private(&rt);
    assert!(!active(&rt.state) && rt.state.attention.deadline().is_none());
    rt.update(|s, _| s.on_session_unlock());
    wait_live(&mut rt, active);
    select(&mut rt, true);
    let other = rt
        .state
        .prefs
        .apps()
        .find(|a| a.instance_id != id)
        .unwrap()
        .instance_id
        .clone();
    let mut folder = String::new();
    rt.update(|s, tx| {
        s.editor.active = None;
        folder = s.prefs.create(&other, &id).unwrap();
        s.prefs.position(&folder, (0, 0), TileSize::Medium).unwrap();
        tx.instant()
    });
    wait_live(&mut rt, |s| {
        s.prefs
            .apps()
            .all(|a| s.attention.mark(a, Instant::now()).is_some())
    });
    assert_eq!(
        rt.state
            .attention
            .distinct(rt.state.prefs.folder(&folder).unwrap(), Instant::now()),
        1
    );
    private(&rt);
    assert_eq!(
        rt.accessibility_json()
            .to_string()
            .matches("needs attention")
            .count(),
        1
    );
    shot(&mut rt, "Folder");
    rt.update(|s, tx| {
        s.prefs.ungroup(&folder).unwrap();
        s.prefs.position(&id, (0, 0), TileSize::Large).unwrap();
        s.run_command(&other, Command::Disconnect, tx);
        s.run_command(&other, Command::Unpin, tx);
        tx.instant()
    });
    wait_live(&mut rt, active);
    for (name, message) in [
        ("Zero", "No open tasks"),
        ("Expired", "Update expired"),
        ("Missing", "Summary unavailable"),
    ] {
        match name {
            "Zero" => write(0, 0),
            "Expired" => write(17, 901),
            _ => fs::remove_file(&file).unwrap(),
        }
        click(&mut rt, &refresh);
        wait_live(&mut rt, |s| {
            let v = s.live.view(s.prefs.app(&id).unwrap()).unwrap();
            match &v.payload {
                adapters::LivePayload::ToDo(summary) => summary.open_count == 0 && name == "Zero",
                _ => v.warning().as_deref() == Some(message),
            }
        });
        let tree = rt.accessibility_json().to_string();
        assert!(
            tree.contains(message) && !tree.contains("Sketch layout") && mark(&rt.state).is_none()
        );
        assert_eq!(tree.contains("No open tasks"), name == "Zero");
        shot(&mut rt, name);
        if name == "Zero" {
            resize(&mut rt, TileSize::Medium);
            wait_live(&mut rt, active);
            assert!(rt.accessibility_json().to_string().contains("All clear"));
            resize(&mut rt, TileSize::Large);
            wait_live(&mut rt, active);
        }
    }
    resize(&mut rt, TileSize::Small);
    settle(&mut rt);
    private(&rt);
    assert!(!rt.accessibility_json().to_string().contains("unavailable"));
    resize(&mut rt, TileSize::Large);
    wait_live(&mut rt, |s| {
        s.live
            .view(s.prefs.app(&id).unwrap())
            .is_some_and(|v| v.warning().is_some())
    });
    write(17, 0);
    click(&mut rt, &refresh);
    wait_live(&mut rt, active);
    assert!(
        rt.accessibility_json()
            .to_string()
            .contains("Sketch layout")
    );
    let binding = rt
        .state
        .prefs
        .app(&id)
        .unwrap()
        .adapter
        .parts()
        .unwrap()
        .1
        .to_owned();
    let raw = fs::read_to_string(&path).unwrap();
    assert!(raw.contains(&binding) && !rt.state.save_failed);
    for token in [
        "sample-export",
        "selected",
        "Sketch layout",
        "Today",
        "show_titles",
        "open_count",
        "\\",
    ] {
        assert!(!raw.contains(token));
    }
    menu(&mut rt);
    choose(&mut rt, Command::Disconnect);
    private(&rt);
    assert_eq!(
        rt.state.prefs.app(&id).unwrap().adapter,
        AdapterBinding::None
    );
    assert!(rt.state.live.store.get(&binding).is_none() && rt.state.attention.deadline().is_none());
    drop(rt);
    fs::remove_file(file).unwrap();
}

fn live_tiles(out: &Path) {
    use adapters::{LivePayload, Status as LiveStatus, TileAction};
    let dir = out.join("live");
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("state.json");
    let root = dir.join("fixture");
    std::fs::create_dir(&root).unwrap();
    for (n, c) in [
        ("a.png", [19, 174, 208, 255]),
        ("b.png", [233, 88, 45, 255]),
    ] {
        let im = image::RgbaImage::from_fn(320, 180, |x, y| {
            image::Rgba(if (x + 2 * y) % 160 < 40 {
                [245, 196, 86, 255]
            } else {
                c
            })
        });
        im.save(root.join(n)).unwrap();
    }
    let grant = adapters::photos::fixture(&root);
    let mut s = State::new(Prefs::load(Some(path.clone())), true);
    s.prefs.show_phone = false;
    s.prefs.initialized = true;
    for (name, identity, stock) in [
        ("Spotify", adapters::SPOTIFY, 71),
        ("Photos", adapters::PHOTOS, 72),
    ] {
        let mut a = App::new(Entry {
            aliases: vec![],
            kind: 2,
            name: name.into(),
            identity: identity.into(),
            path: identity.into(),
        });
        sample_icon(&mut a, stock);
        s.prefs.pin(&a.key).unwrap();
        s.apps.push(a);
    }
    assert!(s.prefs.prepare(&s.apps));
    s.loading = false;
    s.live.wake = Some(std::sync::Arc::new(|| {}));
    let cover = image::RgbaImage::from_fn(144, 144, |x, y| {
        let r = (x as i32 - 72).pow(2) + (y as i32 - 72).pow(2);
        image::Rgba(if r < 400 {
            [250, 192, 60, 255]
        } else if r < 3600 {
            [177, 44, 124, 255]
        } else {
            [24, 24, 57, 255]
        })
    });
    s.live.fake = Some(adapters::spotify::Fake::playing(Pixels::from_rgba(
        144,
        144,
        cover.into_raw(),
    )));
    let mut rt = spec()
        .with_state(s)
        .headless_runtime((812., 580.), Env::new(false, 1.));
    settle(&mut rt);
    let ids = [tile_id(&rt, 0), tile_id(&rt, 1)];
    let [music, photos] = &ids;
    wait_live(&mut rt, |s| {
        s.live
            .view(s.prefs.app(music).unwrap())
            .is_some_and(|v| v.status == LiveStatus::Active)
    });
    context(&mut rt, &format!("tile-{music}"));
    choose(&mut rt, Command::Live);
    choose(
        &mut rt,
        Command::Setup(editor::Step::SignIn("Spotify", "Personal")),
    );
    assert!(rt.find("setup-input").is_none());
    capture(&mut rt, &dir, "SpotifySignIn");
    choose(&mut rt, Command::Setup(editor::Step::Cancel));
    context(&mut rt, &format!("tile-{photos}"));
    choose(&mut rt, Command::Live);
    assert!(
        rt.state
            .fly
            .sub
            .as_ref()
            .unwrap()
            .choices
            .iter()
            .any(|c| c.1 == Command::PickPhotos)
    );
    key(&mut rt, Key::Escape);
    key(&mut rt, Key::Escape);
    rt.update(|s, tx| s.bind_live(photos, grant, tx));
    let current = |s: &State, i: usize| {
        s.live
            .view(s.prefs.app(&ids[i]).unwrap())
            .is_some_and(|v| v.status == LiveStatus::Active)
    };
    for size in TileSize::ALL {
        rt.update(|s, tx| {
            s.prefs.position(photos, (4, 0), size).unwrap();
            s.prefs.position(music, (0, 0), size).unwrap();
            s.save();
            tx.instant()
        });
        settle(&mut rt);
        wait_live(&mut rt, |s| {
            current(s, 0) && (size == TileSize::Small || current(s, 1))
        });
        let rich = matches!(size, TileSize::Wide | TileSize::Large);
        let tree = rt.accessibility_json().to_string();
        assert_eq!(tree.contains("Playing"), size != TileSize::Small);
        assert_eq!(tree.contains("Paper Planets"), size != TileSize::Small);
        assert!(!tree.contains("Open photo"));
        assert!(!tree.contains("Open folder"));
        assert_eq!(tree.contains("Pause"), size != TileSize::Small);
        assert!(!tree.contains("fixture") && !tree.contains(".png"));
        for (i, id) in ids.iter().enumerate() {
            let nodes = rt.elements();
            let frame = nodes
                .iter()
                .find(|e| e.key == Some(format!("frame-{id}")))
                .unwrap();
            let inline: Vec<_> = nodes
                .iter()
                .filter(|e| {
                    e.key
                        .as_ref()
                        .is_some_and(|k| k.starts_with("inline-") && k.ends_with(id))
                })
                .collect();
            assert_eq!(
                inline.len(),
                if i == 0 && size != TileSize::Small {
                    3
                } else if i == 1 && rich {
                    1
                } else {
                    0
                }
            );
            assert!(inline.iter().all(|e| e.rect[2] >= 32. && e.rect[3] >= 32.));
            if size == TileSize::Small {
                assert!(
                    !nodes
                        .iter()
                        .any(|e| e.path.starts_with(&frame.path) && e.text.is_some())
                );
                assert_eq!(current(&rt.state, i), i == 0);
            }
            let im = rt.capture_subtree_pixels(&format!("frame-{id}")).unwrap();
            let (w, h) = im.size();
            assert_eq!((w as f32, h as f32), size.pixels());
            let pixels = im.rgba();
            let color = if i == 0 {
                [177, 44, 124]
            } else {
                [19, 174, 208]
            };
            assert_eq!(
                pixels
                    .chunks_exact(4)
                    .filter(|p| p[..3]
                        .iter()
                        .zip(color)
                        .all(|(&v, c)| v as i32 <= c && v as i32 >= c / 4)
                        && (p[0] as i32 * color[2] - p[2] as i32 * color[0]).abs() < 400
                        && (p[1] as i32 * color[2] - p[2] as i32 * color[1]).abs() < 400)
                    .count()
                    > 60,
                size != TileSize::Small
            );
        }
        capture(&mut rt, &dir, &format!("Live-{size:?}"));
        if size == TileSize::Small {
            context(&mut rt, &format!("tile-{photos}"));
            choose(&mut rt, Command::Live);
            choose(&mut rt, Command::Still);
            key(&mut rt, Key::Escape);
            wait_live(&mut rt, |s| current(s, 1));
            capture(&mut rt, &dir, "Still");
            assert!(!rt.accessibility_json().to_string().contains("Open photo"));
        }
        if rich {
            for id in &ids {
                let before = rt.state.prefs.board.clone();
                let (x, y) = rt.find(&format!("inline-next-{id}")).unwrap();
                rt.pointer_down(x, y);
                rt.pointer_move(x + 126., y + 40.);
                rt.frame(0.);
                assert!(rt.state.editor.moving.is_none());
                rt.pointer_up(x + 126., y + 40.);
                settle(&mut rt);
                assert_eq!(rt.state.prefs.board, before);
            }
            rt.update(|s, tx| s.focus_tile(music, tx));
            settle(&mut rt);
            key(&mut rt, Key::Tab);
            assert_eq!(focus(&rt), format!("inline-prev-{music}"));
            click(&mut rt, &format!("inline-toggle-{music}"));
            wait_live(&mut rt, |s| {
                s.live.view(s.prefs.app(music).unwrap()).is_some_and(|v| {
                    matches!(v.payload, LivePayload::Spotify { playing: false, .. })
                        && v.actions.contains(&TileAction::SpotifyPlay)
                })
            });
            if size == TileSize::Large {
                context(&mut rt, &format!("tile-{photos}"));
                choose(&mut rt, Command::Live);
                choose(&mut rt, Command::Rotate);
                assert!(
                    rt.state
                        .panel
                        .as_ref()
                        .unwrap()
                        .choices
                        .iter()
                        .any(|(name, cmd)| *cmd == Command::Rotate && name.starts_with('✓'))
                );
                key(&mut rt, Key::Escape);
                wait_live(&mut rt, |s| current(s, 1));
                rt.set_system_reduced_motion(true);
                settle(&mut rt);
                wait_live(&mut rt, |s| current(s, 1));
                context(&mut rt, &format!("tile-{photos}"));
                choose(&mut rt, Command::Live);
                assert!(
                    !rt.state
                        .fly
                        .sub
                        .as_ref()
                        .unwrap()
                        .choices
                        .iter()
                        .any(|(_, cmd)| *cmd == Command::Rotate)
                );
                key(&mut rt, Key::Escape);
                key(&mut rt, Key::Escape);
                wait_live(&mut rt, |s| current(s, 1));
            }
            click(&mut rt, &format!("inline-next-{photos}"));
            wait_live(&mut rt, |s| {
                s.live
                    .view(s.prefs.app(photos).unwrap())
                    .and_then(|v| v.artwork.as_ref())
                    .is_some_and(|p| p.rgba().chunks_exact(4).any(|p| p[0] == 233))
            });
        }
    }
    rt.update(|s, tx| {
        attention_record(&mut s.attention, "lock", AttentionState::Attention);
        s.on_session_lock();
        tx.instant()
    });
    rt.frame(0.);
    assert!(rt.state.attention.deadline().is_none());
    assert!(ids.iter().all(|id| {
        rt.state
            .live
            .view(rt.state.prefs.app(id).unwrap())
            .is_none()
    }));
    let locked = rt.accessibility_json().to_string();
    assert!(
        !locked.contains("Paper Planets")
            && !locked.contains("Open photo")
            && !locked.contains("Next track")
    );
    capture(&mut rt, &dir, "Locked");
    rt.update(|s, _| s.on_session_unlock());
    wait_live(&mut rt, |s| current(s, 0) && current(s, 1));
    rt.update(|s, tx| {
        s.editor.active = None;
        s.prefs.create(photos, music).unwrap();
        tx.instant()
    });
    settle(&mut rt);
    assert!(!current(&rt.state, 0) && !current(&rt.state, 1));
    let closed = rt.accessibility_json().to_string();
    assert!(!closed.contains("Paper Planets") && !closed.contains("Open photo"));
    let folder = rt.state.prefs.groups[0].items[0].instance_id.clone();
    click(&mut rt, &format!("tile-{folder}"));
    wait_live(&mut rt, |s| current(s, 0) && current(s, 1));
    key(&mut rt, Key::Escape);
    settle(&mut rt);
    assert!(!current(&rt.state, 0) && !current(&rt.state, 1));
    rt.update(|s, tx| {
        s.prefs.ungroup(&folder).unwrap();
        s.editor.active = None;
        s.save();
        tx.instant()
    });
    wait_live(&mut rt, |s| current(s, 0) && current(s, 1));
    for name in ["a.png", "b.png"] {
        std::fs::remove_file(root.join(name)).unwrap()
    }
    wait_live(&mut rt, |s| {
        s.live.view(s.prefs.app(photos).unwrap()).is_some_and(|v| {
            v.artwork.is_none() && v.actions.is_empty() && matches!(v.payload, LivePayload::Empty)
        })
    });
    assert!(!rt.accessibility_json().to_string().contains("Open photo"));
    let raw = std::fs::read_to_string(path).unwrap();
    assert!(
        !raw.contains("fixture")
            && !raw.contains(".png")
            && !raw.contains("Planets")
            && !raw.contains("Ensemble")
    );
    for id in &ids {
        context(&mut rt, &format!("tile-{id}"));
        choose(&mut rt, Command::Live);
        choose(&mut rt, Command::ToggleLive);
        assert!(rt.state.prefs.app(id).unwrap().live_disabled);
        assert!(!current(&rt.state, usize::from(id == photos)));
    }
    drop(rt);
    std::fs::remove_dir(root).unwrap();
}

#[derive(Default)]
struct FixtureHttp {
    showcase: bool,
    taskbar: bool,
    forecasts: std::sync::atomic::AtomicU32,
    writes: std::sync::atomic::AtomicU32,
    mail_status: std::sync::atomic::AtomicU32,
}
impl adapters::http::HttpClient for FixtureHttp {
    fn send(
        &self,
        r: adapters::http::Request<'_>,
    ) -> adapters::http::Result<adapters::http::Response> {
        use adapters::http::*;
        use serde_json::json;
        use std::sync::atomic::Ordering::SeqCst;
        let now = catalog::now();
        let mut status = 200;
        let v = if r.url.starts_with("https://geocoding-api.open-meteo.com/") {
            assert_eq!(
                r.url,
                "https://geocoding-api.open-meteo.com/v1/search?name=Demo&count=6&language=en&format=json"
            );
            json!({"results":[{"name":"Sample Bay","admin1":"West","country":"Example","timezone":"UTC","latitude":12.3456,"longitude":23.4567},{"name":"Sample Bay","admin1":"East","country":"Example","timezone":"UTC","latitude":32.3456,"longitude":43.4567}]})
        } else if r.url.starts_with("https://api.open-meteo.com/v1/forecast?") {
            self.forecasts.fetch_add(1, SeqCst);
            assert!(r.url.contains("latitude=") && r.token.is_none());
            let h = now / 3600 * 3600;
            let offset = if self.taskbar {
                14 - (h / 3600 % 24) as i64
            } else {
                0
            };
            let local = h.checked_add_signed(offset * 3600).unwrap();
            json!({"utc_offset_seconds":offset*3600,"current":{"time":utc((now-600).checked_add_signed(offset*3600).unwrap()),"temperature_2m":18,"weather_code":2},"daily":{"temperature_2m_max":[21],"temperature_2m_min":[11]},"hourly":{"time":(0..8).map(|i|utc(local+i*3600)).collect::<Vec<_>>(),"temperature_2m":[18,19,20,20,19,18,17,16]}})
        } else if r
            .url
            .starts_with("https://graph.microsoft.com/v1.0/me/mailFolders/inbox/messages?")
        {
            assert_eq!(r.token, Some("demo-personal"));
            json!({"value":[{"subject":if self.showcase{"Studio visit on Friday"}else{"Sample subject"},"from":{"emailAddress":{"name":"Maya Lin"}},"receivedDateTime":utc(now-120)},{"subject":"The winter timetable is here","from":{"emailAddress":{"name":"Northline"}},"receivedDateTime":utc(now-1500)},{"subject":"New proofs for the print edition","from":{"emailAddress":{"name":"Alex Morgan"}},"receivedDateTime":utc(now-4200)}]})
        } else if r.url == adapters::graph::MAIL {
            assert!(matches!(r.token, Some("demo-personal" | "demo-work")));
            status = self.mail_status.load(SeqCst).max(200);
            json!({"unreadItemCount":if self.showcase{3}else if r.token==Some("demo-personal"){137}else{8},"subject":"FORBIDDEN"})
        } else if r
            .url
            .starts_with("https://graph.microsoft.com/v1.0/me/calendarView?")
        {
            assert_eq!(r.token, Some("demo-calendar"));
            let row = |a, b, sensitivity: &str, title: &str| json!({"subject":title,"sensitivity":sensitivity,"start":{"dateTime":utc(now-600+a),"timeZone":"UTC"},"end":{"dateTime":utc(now+b),"timeZone":"UTC"},"isCancelled":false,"isAllDay":false,"responseStatus":{"response":"accepted"}});
            json!({"value":[row(6000u64,7200u64,"private","FORBIDDEN"),row(0,1200,"normal","Demo review"),row(2400,3300,"normal","Demo planning")]})
        } else if r.url == "https://api.spotify.com/v1/me/player/currently-playing" {
            assert_eq!(r.token, Some("demo-music"));
            json!({"is_playing":true,"currently_playing_type":"track","item":{"uri":"spotify:track:abc123","is_local":false,"name":"Paper Planets","artists":[{"name":"Test Ensemble"}]}})
        } else if r.url
            == "https://api.spotify.com/v1/me/library/contains?uris=spotify%3Atrack%3Aabc123"
        {
            assert_eq!(r.method, "GET");
            json!([self.writes.load(SeqCst) % 2 == 1])
        } else {
            assert!(matches!(r.method, "PUT" | "DELETE"));
            assert_eq!(
                r.method,
                if self.writes.load(SeqCst) % 2 == 0 {
                    "PUT"
                } else {
                    "DELETE"
                }
            );
            assert_eq!(
                r.url,
                "https://api.spotify.com/v1/me/library?uris=spotify%3Atrack%3Aabc123"
            );
            self.writes.fetch_add(1, SeqCst);
            status = 204;
            json!(null)
        };
        Ok(Response {
            status,
            retry: "90".into(),
            body: v.to_string(),
        })
    }
}
fn connected_tiles(out: &Path) {
    use Command::Setup;
    use adapters::{Status as LiveStatus, TileAction};
    use editor::Step::*;
    use serde_json::json;
    use std::sync::{Arc, atomic::Ordering::SeqCst};
    let dir = out.join("connected");
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("state.json");
    let mut s = State::new(Prefs::load(Some(path.clone())), true);
    s.prefs.show_phone = false;
    let api = Arc::new(FixtureHttp::default());
    s.live.http = api.clone();
    s.live.wake = Some(Arc::new(|| {}));
    s.prefs.initialized = true;
    for (name, identity, stock) in [
        ("Počasí", adapters::WEATHER, 104),
        ("Outlook", adapters::OUTLOOK, 96),
        ("Calendar", adapters::CALENDAR, 55),
        ("Spotify", adapters::SPOTIFY, 71),
        ("Photos", adapters::PHOTOS, 72),
    ] {
        let mut a = App::new(Entry {
            aliases: vec![],
            kind: 2,
            name: name.into(),
            identity: identity.into(),
            path: identity.into(),
        });
        sample_icon(&mut a, stock);
        s.prefs.pin(&a.key).unwrap();
        s.apps.push(a);
    }
    assert!(s.prefs.prepare(&s.apps));
    s.loading = false;
    let root = dir.join("private-fixture");
    std::fs::create_dir(&root).unwrap();
    let art = image::RgbaImage::from_fn(120, 120, |x, y| {
        let r = (x as i32 - 60).pow(2) + (y as i32 - 60).pow(2);
        image::Rgba(if r < 400 {
            [251u8, 209, 94, 255]
        } else if r < 2100 {
            [42, 41, 108, 255]
        } else {
            [121, 101, 220, 255]
        })
    });
    art.save(root.join("private-photo.png")).unwrap();
    let photos = adapters::photos::fixture(&root);
    s.live.fake = Some(adapters::spotify::Fake::playing(Pixels::from_rgba(
        120,
        120,
        art.into_raw(),
    )));
    let mut rt = spec()
        .with_state(s)
        .headless_runtime((812., 810.), Env::new(false, 1.));
    settle(&mut rt);
    let ids: [String; 5] = std::array::from_fn(|i| tile_id(&rt, i));
    let [weather, mail, calendar, music, photo] = &ids;
    let menu = |rt: &mut Harness, id: &str| {
        context(rt, &format!("tile-{id}"));
        choose(rt, Command::Live)
    };
    wait_live(&mut rt, |s| {
        s.live
            .view(s.prefs.app(weather).unwrap())
            .is_some_and(|v| v.status == LiveStatus::Active)
    });
    capture(&mut rt, &dir, "AutomaticWeather");
    menu(&mut rt, weather);
    capture(&mut rt, &dir, "WeatherMenu");
    choose(&mut rt, Setup(Begin("Weather", false)));
    key(&mut rt, Key::Text("Demo".into()));
    choose(&mut rt, Setup(Submit));
    wait_live(&mut rt, |s| {
        s.panel
            .as_ref()
            .is_some_and(|p| p.choices.iter().any(|c| c.1 == Setup(Pick(1))))
    });
    capture(&mut rt, &dir, "ChangeCity");
    choose(&mut rt, Setup(Pick(0)));
    assert!(rt.state.editor.setup.is_none());
    wait_live(&mut rt, |s| {
        s.live
            .view(s.prefs.app(weather).unwrap())
            .is_some_and(|v| v.status == LiveStatus::Active)
    });
    menu(&mut rt, weather);
    choose(&mut rt, Setup(Toggle("fahrenheit")));
    wait_live(&mut rt, |s| {
        s.live.view(s.prefs.app(weather).unwrap()).is_some_and(
            |v| matches!(&v.payload,adapters::LivePayload::Weather(f) if f.city=="Sample Bay"),
        )
    });
    menu(&mut rt, mail);
    let menu_text = rt
        .state
        .fly
        .sub
        .as_ref()
        .unwrap()
        .choices
        .iter()
        .map(|(s, _)| s.clone())
        .collect::<Vec<_>>();
    assert_eq!(menu_text.len(), 4);
    assert!(
        menu_text
            .iter()
            .all(|s| s.contains("Sign in") && !s.contains("Weather"))
    );
    capture(&mut rt, &dir, "OutlookSignIn");
    choose(&mut rt, Setup(SignIn("Mail", "Personal")));
    assert!(rt.find("setup-input").is_none());
    capture(&mut rt, &dir, "MicrosoftWaiting");
    choose(&mut rt, Setup(Cancel));
    let grant = |p: &str, t: &str, account: &str| json!({"provider":p,"category":if account=="fixture-work"{"Work"}else{"Personal"},"account":account,"access":t,"expires":catalog::now()+3600,"titles":p=="Calendar","web":p=="Calendar","client":"demo@example.test"});
    let personal = grant("Mail", "demo-personal", "fixture-personal");
    rt.update(|s, tx| {
        s.bind_live(mail, personal.clone(), tx);
        s.bind_live(
            calendar,
            grant("Calendar", "demo-calendar", "fixture-calendar"),
            tx,
        );
        s.bind_live(music, grant("Spotify", "demo-music", "fixture-music"), tx);
        s.bind_live(photo, photos, tx);
    });
    let active = |s: &State, id: &str| {
        s.live
            .view(s.prefs.app(id).unwrap())
            .is_some_and(|v| v.status == LiveStatus::Active)
    };
    for size in TileSize::ALL {
        rt.update(|s, tx| {
            for (i, id) in ids.iter().enumerate() {
                s.prefs
                    .position(id, ((i % 3 * 4) as u16, (i / 3 * 4) as u16), size)
                    .unwrap();
            }
            s.save();
            tx.instant()
        });
        settle(&mut rt);
        wait_live(&mut rt, |s| {
            s.attention
                .mark(s.prefs.app(mail).unwrap(), Instant::now())
                .is_some()
                && (size == TileSize::Small || ids.iter().all(|id| active(s, id)))
                && (size == TileSize::Small
                    || s.live
                        .view(s.prefs.app(music).unwrap())
                        .unwrap()
                        .actions
                        .contains(&TileAction::SpotifySave))
        });
        let tree = rt.accessibility_json().to_string();
        assert!(!tree.contains("FORBIDDEN") && !tree.contains("137 unread"));
        assert!(
            !tree.contains("Open forecast")
                && !tree.contains("Open Outlook")
                && !tree.contains("Open Calendar")
        );
        for name in ["Save to Library", "Demo review"] {
            assert_eq!(tree.contains(name), size != TileSize::Small)
        }
        assert_eq!(tree.contains("Sample Bay"), size != TileSize::Small);
        assert!(!tree.contains("Refresh now"));
        for id in &ids {
            let image = rt.capture_subtree_pixels(&format!("frame-{id}")).unwrap();
            let (w, h) = image.size();
            assert_eq!((w as f32, h as f32), size.pixels());
        }
        capture(&mut rt, &dir, &format!("Connected-{size:?}"));
        if size == TileSize::Large {
            click(&mut rt, &format!("inline-save-{music}"));
            wait_live(&mut rt, |s| {
                api.writes.load(SeqCst) == 1
                    && s.live
                        .view(s.prefs.app(music).unwrap())
                        .is_some_and(|v| v.actions.contains(&TileAction::SpotifyUnsave))
            });
            click(&mut rt, &format!("inline-save-{music}"));
            wait_live(&mut rt, |s| {
                api.writes.load(SeqCst) == 2
                    && s.live
                        .view(s.prefs.app(music).unwrap())
                        .is_some_and(|v| v.actions.contains(&TileAction::SpotifySave))
            });
            for id in [weather, calendar, mail] {
                let stamp = rt
                    .state
                    .live
                    .view(rt.state.prefs.app(id).unwrap())
                    .unwrap()
                    .checked_at;
                menu(&mut rt, id);
                choose(&mut rt, Command::RetryLive);
                wait_live(&mut rt, |s| {
                    s.live
                        .view(s.prefs.app(id).unwrap())
                        .is_some_and(|v| v.checked_at > stamp)
                });
            }
            click(&mut rt, &format!("tile-{mail}"));
            assert_eq!(rt.state.test_actions.last(), Some(&(Hit::App(1), false)));
            menu(&mut rt, mail);
            choose(&mut rt, Setup(Toggle("titles")));
            wait_live(&mut rt, |s| active(s, mail));
            assert!(
                rt.accessibility_json()
                    .to_string()
                    .contains("Sample subject")
            );
            menu(&mut rt, mail);
            choose(&mut rt, Setup(Toggle("titles")));
            wait_live(&mut rt, |s| active(s, mail));
            assert!(
                !rt.accessibility_json()
                    .to_string()
                    .contains("Sample subject")
                    && !rt.accessibility_json().to_string().contains("Maya Lin")
            );
            menu(&mut rt, mail);
            choose(&mut rt, Setup(Web));
            choose(&mut rt, Setup(CheckWeb));
            choose(&mut rt, Setup(Toggle("web")));
            wait_live(&mut rt, |s| active(s, mail));
            assert!(
                rt.state
                    .live
                    .view(rt.state.prefs.app(mail).unwrap())
                    .unwrap()
                    .actions
                    .contains(&TileAction::OpenWeb)
            );
            menu(&mut rt, mail);
            choose(&mut rt, Setup(Badge(BadgeMode::Count)));
            key(&mut rt, Key::Escape);
            assert!(rt.accessibility_json().to_string().contains("137 unread"));
            menu(&mut rt, mail);
            choose(&mut rt, Setup(Badge(BadgeMode::Hidden)));
            key(&mut rt, Key::Escape);
            assert!(!rt.accessibility_json().to_string().contains("137 unread"));
            menu(&mut rt, calendar);
            choose(&mut rt, Setup(Toggle("titles")));
            assert!(!rt.accessibility_json().to_string().contains("Demo review"));
            wait_live(&mut rt, |s| active(s, calendar));
            assert!(!rt.accessibility_json().to_string().contains("Demo review"));
            capture(&mut rt, &dir, "Private");
        }
    }
    rt.update(|s, tx| {
        s.on_session_lock();
        tx.instant()
    });
    rt.frame(0.);
    assert!(ids.iter().all(|id| !active(&rt.state, id)) && rt.state.attention.deadline().is_none());
    for text in [
        "Sample Bay",
        "Ends in",
        "unread items",
        "Save to Library",
        "Paper Planets",
        "Open photo",
    ] {
        assert!(!rt.accessibility_json().to_string().contains(text))
    }
    capture(&mut rt, &dir, "AllLocked");
    rt.update(|s, _| s.on_session_unlock());
    wait_live(&mut rt, |s| {
        ids.iter().all(|id| active(s, id))
            && s.live
                .view(s.prefs.app(music).unwrap())
                .is_some_and(|v| v.actions.contains(&TileAction::SpotifySave))
    });
    menu(&mut rt, mail);
    choose(&mut rt, Setup(Badge(BadgeMode::Dot)));
    key(&mut rt, Key::Escape);
    let mut extra = vec![];
    let mut folder = String::new();
    rt.update(|s, tx| {
        let key = s.apps[1].key.clone();
        for grant in [personal, grant("Mail", "demo-work", "fixture-work")] {
            let id = s.prefs.board.additional_pin(&key).unwrap();
            s.bind_live(&id, grant, tx);
            extra.push(id);
        }
        folder = s.prefs.create(mail, &extra[0]).unwrap();
        s.prefs.add(&extra[1], &folder, 2).unwrap();
        s.prefs.position(&folder, (0, 0), TileSize::Medium).unwrap();
        s.save();
        tx.instant()
    });
    wait_live(&mut rt, |s| {
        s.attention
            .distinct(s.prefs.folder(&folder).unwrap(), Instant::now())
            == 2
    });
    let tree = rt.accessibility_json().to_string();
    assert_eq!(tree.matches("needs attention").count(), 1);
    assert!(!tree.contains("unread items"));
    capture(&mut rt, &dir, "DuplicateInbox");
    rt.update(|s, tx| {
        s.prefs.ungroup(&folder).unwrap();
        s.prefs.position(mail, (0, 0), TileSize::Large).unwrap();
        s.save();
        tx.instant()
    });
    wait_live(&mut rt, |s| active(s, mail));
    let binding = rt
        .state
        .prefs
        .app(mail)
        .unwrap()
        .adapter
        .parts()
        .unwrap()
        .1
        .to_string();
    api.mail_status.store(403, SeqCst);
    menu(&mut rt, mail);
    choose(&mut rt, Command::RetryLive);
    wait_live(&mut rt, |s| {
        s.live.store.get(&binding).unwrap()["access"].is_null()
    });
    assert!(
        rt.state
            .attention
            .mark(rt.state.prefs.app(mail).unwrap(), Instant::now())
            .is_none()
    );
    menu(&mut rt, mail);
    choose(&mut rt, Command::Disconnect);
    assert!(rt.state.live.store.get(&binding).is_none());
    let raw = std::fs::read_to_string(path).unwrap();
    for bad in [
        "12.3456",
        "23.4567",
        "Sample Bay",
        "demo-",
        "@",
        "private-photo",
        "private-fixture",
        "Demo review",
        "fixture-work",
        "FORBIDDEN",
    ] {
        assert!(!raw.contains(bad))
    }
    assert!(!rt.state.save_failed);
    drop(rt);
    std::fs::remove_file(root.join("private-photo.png")).unwrap();
    std::fs::remove_dir(root).unwrap()
}

fn app_context(rt: &mut Harness, key: &str, verb: &str, pick: Option<&str>) {
    settle(rt);
    let (x, y) = rt.find(key).unwrap();
    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    rt.frame(0.);
    settle(rt);
    let panel = rt.state.panel.as_ref().expect("Fluent app actions");
    assert_eq!(panel.choices[0].0, "Open");
    assert_eq!(panel.choices[1].0, verb);
    assert!(rt.popup_menu().is_none() && rt.find("action-0").is_some());
    if let Some(n) = pick {
        click(rt, &format!("action-{n}"))
    } else {
        self::key(rt, Key::Escape)
    }
    settle(rt);
}

fn all_apps(out: &Path) {
    use board::AppView::*;
    let mut sample = sample_state(out.join("all-apps.json"));
    sample.prefs.show_phone = true;
    // Exercise sparse letters, all seven cards and wrapped labels with fixture art.
    for (name, art) in [
        ("7-Zip", 0),
        ("3D Paint", 9),
        ("Audio Player", 8),
        ("Android Studio", 3),
        ("Adobe Acrobat", 16),
        ("Affinity Designer", 2),
        ("Blender", 1),
        ("Calendar", 16),
        ("Calculator", 3),
        ("Clock", 10),
        ("Code.exe", 6),
        ("Čas", 12),
        ("GitHub Desktop", 5),
        ("Paint", 9),
        ("Solitaire", 15),
        ("Chess", 3),
        ("Xbox", 8),
        ("Steam", 12),
        ("Word", 6),
        ("OneNote", 16),
        ("Mail", 4),
        ("Microsoft Visual Studio Code", 5),
        ("Office", 0),
        ("Settings", 11),
        ("Windows Tools", 5),
        ("Backup", 12),
        ("Archive Manager", 6),
        ("Access Office", 16),
        ("Notepad", 15),
        ("System Information", 11),
        ("Terminal", 5),
        ("PowerShell", 6),
        ("Spotify", 8),
        ("Slack", 17),
        ("Zoom", 1),
        ("Блокнот", 3),
        ("Snipping Tool", 1),
        ("Remote Desktop", 5),
        ("File Explorer", 6),
        ("Windows PowerToys", 2),
        ("Disk Cleanup", 0),
    ] {
        let mut a = App::new(Entry {
            aliases: vec![],
            kind: 2,
            name: name.into(),
            identity: name.into(),
            path: String::new(),
        });
        a.icon = sample.apps[art].icon.clone();
        sample.apps.push(a);
    }
    let mut rt = spec()
        .with_state(sample)
        .headless_runtime((1044., 760.), Env::new(false, 1.));
    rt.set_font_smoothing(rune::FontSmoothing::ClearType);
    rt.frame(0.);
    let switch = |rt: &mut Harness, view| {
        scroll_to(rt, "view");
        click(rt, "view");
        choose(rt, Command::View(view));
        settle(rt);
    };
    let top = |rt: &mut Harness| {
        rt.update(|_, tx| tx.scroll_key_to("view", 2.));
        rt.pointer_move(4., 4.);
        settle(rt);
    };
    let landed = |rt: &Harness, c: char| {
        let key = format!("all-section-{c}");
        assert!(rt.state.editor.jump.is_none());
        assert_eq!(focus(rt), key);
        let y = rt.find(&key).unwrap().1 - 16.;
        assert!(
            (y - rt.state.editor.viewport.get()[1]).abs() <= 1.,
            "{key} top {y}, viewport {:?}",
            rt.state.editor.viewport.get()
        );
    };
    for (mode, name) in [(Grid, "Windows11Grid"), (List, "Windows11List")] {
        switch(&mut rt, mode);
        top(&mut rt);
        assert!(rt.find("pin-0").is_none());
        capture(&mut rt, out, name);
        let pos = rt.state.editor.scroll.get();
        click(&mut rt, "all-section-#");
        settle(&mut rt);
        assert_eq!(focus(&rt), "jump-#");
        key(&mut rt, Key::Text("q".into()));
        assert!(rt.state.editor.jump.is_some() && rt.state.query().is_empty());
        key(&mut rt, Key::Escape);
        settle(&mut rt);
        assert_eq!(focus(&rt), "all-section-#");
        assert_eq!(rt.state.editor.scroll.get(), pos);
        click(&mut rt, "all-section-A");
        settle(&mut rt);
        click(&mut rt, "index-back");
        settle(&mut rt);
        assert_eq!(focus(&rt), "all-section-A");
        assert_eq!(rt.state.editor.scroll.get(), pos);
        click(&mut rt, "all-section-A");
        if mode == Grid {
            capture(&mut rt, out, "LetterJump");
        }
        click(&mut rt, "jump-M");
        settle(&mut rt);
        landed(&rt, 'M');
        click(&mut rt, "all-section-M");
        key(&mut rt, Key::Text("z".into()));
        settle(&mut rt);
        landed(&rt, 'Z');
        click(&mut rt, "all-section-Z");
        key(&mut rt, Key::Right);
        assert_eq!(focus(&rt), "jump-…");
        key(&mut rt, Key::Enter);
        settle(&mut rt);
        landed(&rt, '…');
        click(&mut rt, "all-section-…");
        key(&mut rt, Key::Text("#".into()));
        settle(&mut rt);
        landed(&rt, '#');
        context(&mut rt, "app-0");
        capture(&mut rt, out, &format!("AllAppsActions{name}V25"));
        key(&mut rt, Key::Escape);
        settle(&mut rt);
        app_context(&mut rt, "app-0", "Unpin from Start", None);
        top(&mut rt);
        click(&mut rt, "theme");
        capture(&mut rt, out, &format!("{name}Dark"));
        click(&mut rt, "all-section-#");
        if mode == List {
            capture(&mut rt, out, "LetterJumpDark");
        }
        click(&mut rt, "jump-A");
        settle(&mut rt);
        landed(&rt, 'A');
        key(&mut rt, Key::Down);
        assert!(focus(&rt).starts_with("app-"));
        click(&mut rt, "theme");
    }
    rt.update(|_, tx| tx.focus("app-0", true));
    settle(&mut rt);
    key(&mut rt, Key::Command('p'));
    assert!(rt.state.prefs.pin_for(&rt.state.apps[0].key).is_none());
    switch(&mut rt, Category);
    rt.update(|_, tx| tx.scroll_to_instant("home", 0., 10000.));
    settle(&mut rt);
    rt.pointer_move(4., 4.);
    capture(&mut rt, out, "Categories");
    click(&mut rt, "theme");
    capture(&mut rt, out, "CategoriesDark");
    click(&mut rt, "theme");
    let cluster = "category-Utilities";
    click(&mut rt, cluster);
    settle(&mut rt);
    let ids = catalog::category_groups(&rt.state.apps)
        .into_iter()
        .find(|(n, _)| *n == "Utilities")
        .unwrap()
        .1;
    for i in &ids {
        assert!(rt.find(&format!("detail-{i}")).is_some());
    }
    capture(&mut rt, out, "CategoryOpen");
    app_context(&mut rt, "detail-0", "Pin to Start", None);
    key(&mut rt, Key::Escape);
    settle(&mut rt);
    assert!(rt.state.editor.category.is_none());
    assert_eq!(focus(&rt), cluster);
    let title = "category-title-Productivity";
    click(&mut rt, title);
    settle(&mut rt);
    assert_eq!(
        rt.state.editor.category.as_ref().unwrap().name,
        "Productivity"
    );
    rt.pointer_down(15., 15.);
    rt.pointer_up(15., 15.);
    settle(&mut rt);
    assert!(rt.state.editor.category.is_none());
    assert_eq!(focus(&rt), title);
    app_context(&mut rt, "app-0", "Pin to Start", None);
    click(&mut rt, cluster);
    settle(&mut rt);
    click(&mut rt, "detail-0");
    assert_eq!(rt.state.test_actions, [(Hit::App(0), false)]);
    for (width, columns) in [(1044., 4), (658., 3), (540., 2)] {
        rt.set_viewport((width, 480.), 1.);
        settle(&mut rt);
        let y = rt.find("card-Productivity").unwrap().1;
        assert_eq!(
            catalog::CATEGORIES
                .iter()
                .filter(|name| rt.find(&format!("card-{name}")).unwrap().1 == y)
                .count(),
            columns
        );
    }
    scroll_to(&mut rt, cluster);
    click(&mut rt, cluster);
    settle(&mut rt);
    let last = format!("detail-{}", ids.last().unwrap());
    scroll_to(&mut rt, &last);
    let y = rt.find(&last).unwrap().1;
    assert!((140. ..400.).contains(&y));
    click(&mut rt, "category-back");
    settle(&mut rt);
    assert_eq!(focus(&rt), cluster);
}

#[test]
fn all_apps_sections_jumps_and_categories() {
    let dir = std::env::temp_dir().join(adapters::store::new_id().unwrap());
    std::fs::create_dir(&dir).unwrap();
    all_apps(&dir);
    std::fs::remove_file(dir.join("all-apps.json")).unwrap();
    std::fs::remove_dir(dir).unwrap();
}

#[test]
fn desktop_controls() {
    let dir = std::env::temp_dir().join(adapters::store::new_id().unwrap());
    std::fs::create_dir(&dir).unwrap();
    ux(&dir);
    for file in [
        "cache/catalog-v2.bin",
        "cache/icons-v2.bin",
        "state.json",
        "startup.txt",
    ] {
        std::fs::remove_file(dir.join("ux").join(file)).unwrap();
    }
    for path in ["ux/cache", "ux", ""] {
        std::fs::remove_dir(dir.join(path)).unwrap()
    }
}
fn phone_companion(out: &Path) {
    let path = out.join("phone-state.json");
    let mut rt = synthetic(path.clone(), (1044., 760.), 1.);
    rt.update(|s, _| {
        s.prefs.show_phone = true;
        s.phone.card = Some(phone_card::synthetic().into())
    });
    capture(&mut rt, out, "PhoneCompanionFull");
    let center = rt.find("fold-card").unwrap().0;
    for k in ["phone-preview", "phone-name", "phone-status"] {
        assert!((rt.find(k).unwrap().0 - center).abs() < 1.);
    }
    click(&mut rt, "theme");
    capture(&mut rt, out, "PhoneCompanionDark");
    click(&mut rt, "theme");
    let persisted = std::fs::read_to_string(path).unwrap();
    assert!(
        ![
            "Studio Fold",
            "Studio chat",
            "Design review",
            "mediaid",
            "ms-phone:"
        ]
        .iter()
        .any(|t| persisted.contains(t))
    );
    let (x, y) = rt.find("phone-recent-0").unwrap();
    rt.pointer_move(x, y);
    capture(&mut rt, out, "PhoneNotificationPreview");
    let rect = |rt: &Harness, k: &str| {
        rt.elements()
            .into_iter()
            .find(|e| !e.exiting && e.key.as_deref() == Some(k))
            .unwrap()
            .rect
    };
    let [px, py, pw, ph] = rect(&rt, "phone-notification");
    assert!(px >= 7. && px + pw <= rect(&rt, "fold-card")[0] && py >= 7. && py + ph <= 753.);
    let tree = rt.accessibility_json().to_string();
    for t in [
        "Studio Fold",
        "Studio chat",
        "Design review",
        "layouts",
        "1 of 2",
    ] {
        assert!(tree.contains(t), "{t}");
    }
    rt.pointer_move(1., 1.);
    settle(&mut rt);
    assert!(rt.find("phone-notification").is_none());
    for (key, url) in [
        ("phone-preview", "ms-phone:remoting?ref=StartMenu"),
        ("phone-action-0", "ms-phone:messages?ref=StartMenu"),
        ("phone-action-1", "ms-phone:calling?ref=StartMenu"),
        ("phone-action-2", "ms-phone:photos?ref=StartMenu"),
        ("phone-action-3", "ms-phone:filetransfer?ref=StartMenu"),
        ("phone-recent-0", "ms-phone:remoting?app=chat"),
        ("phone-recent-1", "ms-phone:remoting?app=calendar"),
        ("phone-recent-2", "ms-phone:photos?mediaid=42"),
    ] {
        click(&mut rt, key);
        assert_eq!(rt.state.phone.recorded.pop().as_deref(), Some(url));
    }
    for (i, url) in [
        "ms-phone:startup?ref=StartMenu",
        "ms-phone:filetransfer?ref=More",
        "ms-phone:settings?target=StartMenu",
        "ms-settings:personalization-start",
    ]
    .into_iter()
    .enumerate()
    {
        click(&mut rt, "phone-more");
        settle(&mut rt);
        assert_eq!(rt.state.panel.as_ref().unwrap().choices.len(), 5);
        if i == 0 {
            capture(&mut rt, out, "PhoneCompanionMenu");
        }
        click(&mut rt, &format!("action-{i}"));
        assert_eq!(rt.state.phone.recorded.pop().as_deref(), Some(url));
    }
    click(&mut rt, "phone-more");
    choose(&mut rt, Command::RefreshPhone);
    assert!(rt.state.phone.recorded.is_empty() && rt.state.system_log.is_empty());
    rt.pointer_move(1., 1.);
    rt.set_viewport((860., 480.), 1.25);
    rt.update(|_, tx| tx.focus("phone-action-3", true));
    settle(&mut rt);
    key(&mut rt, Key::Down);
    settle(&mut rt);
    assert_eq!(focus(&rt), "phone-recent-0");
    let [x, y, w, h] = rect(&rt, "phone-notification");
    assert!(x >= 7. && x + w <= rect(&rt, "fold-card")[0] && y >= 7. && y + h <= 473.);
    key(&mut rt, Key::Down);
    key(&mut rt, Key::Down);
    settle(&mut rt);
    assert_eq!(focus(&rt), "phone-recent-2");
    assert!(rt.find("phone-notification").is_none());
    let [_, top, _, height] = rect(&rt, "phone-scroll");
    let [_, y, _, h] = rect(&rt, "phone-recent-2");
    assert!(y >= top - 1. && y + h <= top + height + 1.);
    key(&mut rt, Key::Up);
    key(&mut rt, Key::Up);
    settle(&mut rt);
    assert!(rt.find("phone-notification").is_some());
    rt.update(|s, tx| {
        s.on_session_lock();
        tx.instant();
    });
    rt.frame(0.);
    assert!(
        rt.state.phone.card.is_none()
            && rt.state.phone.focus.is_none()
            && rt.state.phone.hover.is_none()
    );
    let tree = rt.accessibility_json().to_string();
    for text in [
        "Studio Fold",
        "Studio chat",
        "Design review",
        "layouts",
        "1 of 2",
        "phone-notification",
        "fold-card",
        "Lake at sunset",
    ] {
        assert!(!tree.contains(text));
    }
    rt.update(|s, _| s.on_session_unlock());
    settle(&mut rt);
    assert!(rt.find("phone-messages").is_some());
    assert!(rt.find("phone-recent-0").is_none());
}

#[test]
fn phone_card_controls() {
    let dir = std::env::temp_dir().join(adapters::store::new_id().unwrap());
    std::fs::create_dir(&dir).unwrap();
    phone_companion(&dir);
    std::fs::remove_file(dir.join("phone-state.json")).unwrap();
    std::fs::remove_dir(dir).unwrap();
}
fn ux(out: &Path) {
    let dir = out.join("ux");
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("state.json");
    let mut sample = sample_state(path.clone());
    sample.prefs.show_phone = true;
    let folder = sample
        .prefs
        .create(
            &format!("a-{}", sample.apps[9].key),
            &format!("a-{}", sample.apps[8].key),
        )
        .unwrap();
    sample.prefs.rename(&folder, "Media").unwrap();
    assert!(sample.prefs.save());
    let cache_dir = cache::dir(&sample.prefs).unwrap();
    cache::save(&cache_dir, &sample.apps).unwrap();
    let expected = sample.prefs.keys();
    let start = Instant::now();
    let mut warm = State::new(Prefs::load(Some(path.clone())), true);
    let load = Instant::now();
    warm.load_cache();
    let elapsed = load.elapsed().as_micros();
    assert!(
        !warm.loading
            && warm.prefs.keys() == expected
            && warm.apps.iter().all(|a| a.icon.is_some())
    );
    std::fs::write(
        dir.join("startup.txt"),
        format!(
            "cache_us={elapsed} state_with_cache_us={} pins={} loading=false",
            start.elapsed().as_micros(),
            expected.len()
        ),
    )
    .unwrap();
    let mut rt = spec()
        .with_state(warm)
        .headless_runtime((1044., 760.), Env::new(false, 1.));
    rt.set_font_smoothing(rune::FontSmoothing::ClearType);
    rt.frame(0.);
    for k in [
        "fold-card",
        "account",
        "power",
        "view",
        "recent-toggle",
        "root-grid",
    ] {
        assert!(rt.find(k).is_some())
    }
    assert!(
        !rt.accessibility_json()
            .to_string()
            .contains("Loading your apps")
    );
    assert!(rt.find("import-start").is_none());
    let rect = |rt: &Harness, k: &str| {
        rt.elements()
            .into_iter()
            .find(|e| !e.exiting && e.key.as_deref() == Some(k))
            .unwrap()
            .rect
    };
    let pos = |rt: &Harness, k: &str| rt.find(k).unwrap();
    assert!(
        pos(&rt, "bottom-8").0 < pos(&rt, "bottom-0").0
            && pos(&rt, "bottom-0").0 < pos(&rt, "power").0
    );
    assert_eq!(rect(&rt, "power")[2..], [32., 32.]);
    let (x, y) = pos(&rt, "bottom-0");
    rt.pointer_move(x, y);
    for _ in 0..75 {
        rt.frame(1. / 60.);
    }
    let (name, [_, top, _, height]) = rt.help_tooltip().unwrap();
    assert_eq!(name, "Settings");
    assert!((rect(&rt, "bottom-0")[1] - top - height - 9.).abs() <= 1.);
    capture(&mut rt, out, "SettingsHover");
    let center = pos(&rt, "fold-card").0;
    for k in ["phone-preview", "phone-name", "phone-status"] {
        assert!((pos(&rt, k).0 - center).abs() < 1.)
    }
    assert!(rt.find("phone-charging").is_some());
    for (k, a) in [
        ("phone-messages", 0),
        ("phone-calls", 0),
        ("phone-photos", 1),
        ("phone-share", 2),
    ] {
        click(&mut rt, k);
        assert_eq!(rt.state.system_log.last(), Some(&SystemAction::Phone(a)));
    }
    click(&mut rt, "phone-more");
    assert_eq!(rt.state.panel.as_ref().unwrap().choices.len(), 3);
    capture(&mut rt, out, "PhoneMenu");
    key(&mut rt, Key::Escape);
    let tile = format!("tile-{folder}");
    let closed = rect(&rt, &tile);
    click(&mut rt, &tile);
    settle(&mut rt);
    assert_eq!(closed, rect(&rt, &tile));
    let [_, fy, _, fh] = rect(&rt, &tile);
    let [x, y, w, _] = rect(&rt, "folder-tray");
    assert!(fy > rect(&rt, "root-grid")[1] && (y - fy - fh - board::GAP).abs() < 1.);
    for k in ["add", "ungroup", "close-folder"] {
        assert!(rt.find(k).is_none())
    }
    let [cx, cy, cw, ch] = rect(&rt, "collapse-chevron");
    assert!(
        (cx + cw / 2. - closed[0] - closed[2] / 2.).abs() < 1.
            && (cy + ch / 2. - fy - fh / 2.).abs() < 1.
    );
    assert!(rt.find(&format!("preview-{folder}-0")).is_none());
    assert_eq!(rect(&rt, "folder-name")[0], x);
    assert_eq!(
        rect(&rt, &tile_key(&rt, 8))[0],
        rect(&rt, &tile_key(&rt, 0))[0]
    );
    assert_eq!(rect(&rt, &tile_key(&rt, 8))[1], y + editor::CONTENT);
    let tray = rt.capture_subtree_pixels("folder-tray").unwrap();
    let (tw, th) = tray.size();
    assert_eq!(
        tray.rgba()[((tw * (th - 20) + tw - 20) * 4 + 3) as usize],
        0
    );
    capture(&mut rt, out, "InlineFolder");
    click(&mut rt, "rename");
    settle(&mut rt);
    let [lx, _, lw, lh] = rect(&rt, "name-input");
    assert!(lx == x && lw == w && lh == 34.);
    assert_eq!(rect(&rt, "clear-name")[0], x + w - 32.);
    click(&mut rt, "clear-name");
    assert!(rt.state.editor.name_edit.text.is_empty() && focus(&rt) == "rename-field");
    key(&mut rt, Key::Text("Collection".into()));
    capture(&mut rt, out, "InlineRename");
    rt.pointer_down(6., 6.);
    rt.pointer_up(6., 6.);
    settle(&mut rt);
    assert!(rt.state.editor.open.is_none());
    assert_eq!(rt.state.prefs.folder(&folder).unwrap().label, "Collection");
    click(&mut rt, &tile);
    settle(&mut rt);
    click(&mut rt, &tile);
    settle(&mut rt);
    assert!(rt.state.editor.open.is_none());
    click(&mut rt, &tile);
    settle(&mut rt);
    let [x, y, _, _] = rect(&rt, "root-grid");
    rt.pointer_down(x + 2., y - 20.);
    rt.pointer_up(x + 2., y - 20.);
    settle(&mut rt);
    assert!(rt.state.editor.open.is_none());
    click(&mut rt, "view");
    settle(&mut rt);
    let [_, button_y, _, button_h] = rect(&rt, "view");
    assert!((rect(&rt, "actions-panel")[1] - button_y - button_h - 4.).abs() <= 1.);
    assert_eq!(rt.state.panel.as_ref().unwrap().choices.len(), 3);
    capture(&mut rt, out, "ViewMenu");
    key(&mut rt, Key::Escape);
    assert!(rt.state.panel.is_none());
    click(&mut rt, "view");
    choose(&mut rt, Command::View(board::AppView::Category));
    settle(&mut rt);
    assert_eq!(
        Prefs::load(Some(path.clone())).app_view,
        board::AppView::Category
    );
    assert!(rt.find("category-Utilities").is_some());
    scroll_to(&mut rt, "view");
    click(&mut rt, "view");
    choose(&mut rt, Command::View(board::AppView::Grid));
    rt.update(|_, tx| tx.scroll_to_instant("home", 0., 0.));
    settle(&mut rt);
    click(&mut rt, "phone-toggle");
    assert!(rt.find("fold-card").is_none());
    assert!(!Prefs::load(Some(path.clone())).show_phone);
    click(&mut rt, "phone-toggle");
    click(&mut rt, "phone-more");
    choose(&mut rt, Command::RefreshPhone);
    let first = tile_key(&rt, 0);
    let second = tile_key(&rt, 4);
    context(&mut rt, &first);
    capture(&mut rt, out, "ContextMenu");
    context(&mut rt, &second);
    assert_eq!(
        rt.state.panel.as_ref().unwrap().id.as_deref(),
        Some(tile_id(&rt, 4).as_str())
    );
    let (x, y) = rt.find(&second).unwrap();
    assert_eq!(rt.state.fly.anchor, [x, y]);
    let resize_idx = rt
        .state
        .panel
        .as_ref()
        .unwrap()
        .choices
        .iter()
        .position(|v| v.1 == Command::Resize)
        .unwrap();
    for _ in 0..resize_idx {
        key(&mut rt, Key::Down);
    }
    key(&mut rt, Key::Right);
    assert!(rt.find("sub-0").is_some());
    capture(&mut rt, out, "ContextSubmenu");
    key(&mut rt, Key::Left);
    assert!(rt.state.fly.sub.is_none() && rt.state.panel.is_some());
    choose(&mut rt, Command::Organize);
    choose(&mut rt, Command::Front);
    assert_eq!(rt.state.prefs.app(&tile_id(&rt, 4)).unwrap().anchor, (0, 0));
    key(&mut rt, Key::Command('z'));
    assert_eq!(rt.state.prefs.keys(), expected);
    context(&mut rt, &first);
    let i = rt
        .state
        .panel
        .as_ref()
        .unwrap()
        .choices
        .iter()
        .position(|v| v.1 == Command::Organize)
        .unwrap();
    let (x, y) = rt.find(&format!("action-{i}")).unwrap();
    rt.pointer_move(x, y);
    settle(&mut rt);
    assert!(rt.find("sub-0").is_some());
    capture(&mut rt, out, "MoveToFolder");
    choose(&mut rt, Command::Into(folder.clone()));
    assert_eq!(rt.state.parent(&tile_id(&rt, 0)), Some(folder));
    key(&mut rt, Key::Command('z'));
    settle(&mut rt);
    click(&mut rt, "power");
    capture(&mut rt, out, "PowerMenu");
    for i in 0..4 {
        if i > 0 {
            click(&mut rt, "power")
        }
        click(&mut rt, &format!("action-{i}"));
        assert_eq!(rt.state.system_log.last(), Some(&SystemAction::Power(i)));
    }
    context(&mut rt, "power");
    capture(&mut rt, out, "BottomBarSettings");
    for i in 0..9 {
        click(&mut rt, &format!("action-{i}"));
        assert_ne!(
            Prefs::load(Some(path.clone())).bottom_folders[i],
            board::DEFAULT_FOLDERS[i]
        );
    }
    key(&mut rt, Key::Escape);
    click(&mut rt, "account");
    capture(&mut rt, out, "AccountMenu");
    choose(&mut rt, Command::Customize);
    assert_eq!(rt.state.panel.as_ref().unwrap().choices.len(), 9);
    rt.pointer_down(5., 5.);
    rt.pointer_up(5., 5.);
    rt.frame(0.);
    assert!(rt.state.panel.is_none());
    rt.set_viewport(
        (
            board::window_client_width(board::MIN_MEDIUM, true) - 1.,
            700.,
        ),
        1.,
    );
    settle(&mut rt);
    assert!(rt.find("fold-card").is_none());
}
#[test]
fn headless_commands_and_power_are_isolated() {
    let dir = std::env::temp_dir().join(adapters::store::new_id().unwrap());
    std::fs::create_dir(&dir).unwrap();
    let mut rt = synthetic(dir.join("state.json"), (812., 720.), 1.);
    let teams = rt.state.apps[17].key.clone();
    let tid = rt.state.prefs.pin(&teams).unwrap();
    rt.update(|s, tx| s.tile_menu(&tid, tx));
    rt.frame(0.);
    assert!(
        rt.state
            .panel
            .as_ref()
            .unwrap()
            .choices
            .iter()
            .all(|(_, c)| !matches!(c, Command::Live | Command::Disconnect))
    );
    key(&mut rt, Key::Escape);
    rt.update(|s, tx| {
        s.prefs.unpin(&tid).unwrap();
        s.editor.active = None;
        tx.scroll_to_instant("home", 0., 0.);
        tx.instant()
    });
    settle(&mut rt);
    let first = tile_key(&rt, 0);
    let second = tile_key(&rt, 1);
    let third = tile_key(&rt, 2);
    // Verify desktop shortcuts expose "Open file location" right under "Open",
    // while packaged apps omit it (matching native Windows Start).
    rt.update(|s, _| {
        let desktop = s.prefs.groups[0].items[1].apps()[0].key.clone();
        if let Some(i) = s.app_index(&desktop) {
            s.apps[i].source.kind = 0;
        }
        let packaged = s.prefs.groups[0].items[0].apps()[0].key.clone();
        if let Some(i) = s.app_index(&packaged) {
            s.apps[i].source.kind = 2;
        }
    });
    context(&mut rt, &first);
    assert!(
        rt.state
            .panel
            .as_ref()
            .unwrap()
            .choices
            .iter()
            .all(|(label, _)| label != "Open file location")
    );
    key(&mut rt, Key::Escape);
    context(&mut rt, &second);
    let choices = &rt.state.panel.as_ref().unwrap().choices;
    assert!(choices.len() <= 8);
    assert_eq!(choices[0].0, "Open");
    assert_eq!(choices[1].0, "Open file location");
    assert!(matches!(choices[1].1, Command::Launch(_, true)));
    choose(&mut rt, Command::Organize);
    choose(&mut rt, Command::Front);
    assert_eq!(
        rt.state.prefs.groups[0].items[0].instance_id,
        tile_id(&rt, 1)
    );
    key(&mut rt, Key::Command('z'));
    let (a, b) = (tile_id(&rt, 0), tile_id(&rt, 1));
    let f = rt.state.prefs.create(&a, &b).unwrap();
    rt.update(|_, tx| tx.instant());
    settle(&mut rt);
    assert!(rt.find(&first).is_none());
    context(&mut rt, &third);
    choose(&mut rt, Command::Organize);
    choose(&mut rt, Command::Into(f.clone()));
    assert_eq!(rt.state.parent(&tile_id(&rt, 2)), Some(f));
    for n in 0..4 {
        click(&mut rt, "power");
        click(&mut rt, &format!("action-{n}"))
    }
    assert_eq!(
        rt.state.system_log,
        (0..4).map(SystemAction::Power).collect::<Vec<_>>()
    );
    drop(rt);
    std::fs::remove_file(dir.join("state.json")).unwrap();
    std::fs::remove_dir(dir).unwrap();
}

fn warm_large(out: &Path) {
    // Exercise realistic icon dimensions, including pins outside the first
    // 48 All entries, without copying local inventory.
    let dir = out.join("large");
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("state.json");
    let mut p = Prefs::load(Some(path.clone()));
    p.initialized = true;
    let art = Pixels::from_rgba(192, 192, vec![170; 192 * 192 * 4]);
    let apps: Vec<_> = (0..460)
        .map(|i| {
            let mut a = App::new(Entry {
                aliases: vec![],
                kind: 2,
                name: format!("Sample {i:03}"),
                identity: format!("Fixture_{i}!App"),
                path: format!("Fixture_{i}!App"),
            });
            a.icon = Some(art.clone().into());
            if i % 3 == 0 && i < 435 {
                p.pin(&a.key).unwrap();
            }
            if i >= 454 {
                p.opened(&a.key)
            }
            a
        })
        .collect();
    assert!(p.prepare(&apps) && p.save());
    let cache_dir = cache::dir(&p).unwrap();
    cache::save(&cache_dir, &apps).unwrap();
    let start = Instant::now();
    let mut state = State::new(Prefs::load(Some(path)), true);
    let load = Instant::now();
    state.load_cache();
    let elapsed = load.elapsed().as_micros();
    let total = start.elapsed().as_micros();
    assert!(!state.loading && state.prefs.keys().len() == 145);
    assert!(
        state
            .prefs
            .keys()
            .iter()
            .chain(state.prefs.recent.iter().map(|r| &r.0))
            .all(|k| state.apps[state.app_index(k).unwrap()].icon.is_some())
    );
    let mut rt = spec()
        .with_state(state)
        .headless_runtime((1044., 760.), Env::new(false, 1.));
    rt.frame(0.);
    assert!(rt.find("expand").is_some() && rt.find(&tile_key(&rt, 432)).is_some());
    click(&mut rt, "expand");
    settle(&mut rt);
    assert!(rt.state.collapsed && rt.find(&tile_key(&rt, 432)).is_none());
    click(&mut rt, "expand");
    settle(&mut rt);
    assert!(rt.find(&tile_key(&rt, 432)).is_some());
    std::fs::write(dir.join("startup.txt"),format!("apps=460 pins=145 recent=6 cache_us={elapsed} state_with_cache_us={total} loading=false")).unwrap();
    for file in ["catalog-v2.bin", "icons-v2.bin"] {
        std::fs::remove_file(cache_dir.join(file)).unwrap()
    }
    std::fs::remove_dir(cache_dir).unwrap();
}

#[test]
fn continuous_navigation_and_editor() {
    let dir = std::env::temp_dir().join(adapters::store::new_id().unwrap());
    std::fs::create_dir(&dir).unwrap();
    search_regression(&dir);
    edits(&dir);
    for f in ["isolated-settings.json", "editing.json"] {
        std::fs::remove_file(dir.join(f)).unwrap()
    }
    std::fs::remove_dir(dir).unwrap()
}

#[test]
fn held_wide_continues_to_drag_after_controls_change() {
    let dir = std::env::temp_dir().join(adapters::store::new_id().unwrap());
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("hold.json");
    let (mut s, ids) = pinned_fixture(path.clone(), 3);
    s.prefs.position(&ids[0], (0, 0), TileSize::Wide).unwrap();
    let mut rt = spec()
        .with_state(s)
        .headless_runtime((812., 780.), Env::new(false, 1.));
    settle(&mut rt);
    let (x, y) = rt.find(&format!("tile-{}", ids[0])).unwrap();
    rt.pointer_down(x, y);
    rt.frame(0.01);
    settle(&mut rt);
    assert!(rt.state.editor.editing);
    rt.pointer_move(x + 5. * board::STEP, y - 34.);
    settle(&mut rt);
    let m = rt.state.editor.moving.as_ref().unwrap();
    assert_eq!(m.grab, [113., 55.]);
    assert_eq!(m.point, (5, 0));
    assert!(m.preview.is_some());
    rt.pointer_up(x + 5. * board::STEP, y - 34.);
    settle(&mut rt);
    assert_eq!(rt.state.prefs.layout(&ids[0]).unwrap().anchor, (5, 0));
    assert!(rt.state.test_actions.is_empty());
    drop(rt);
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(dir).unwrap();
}

fn v11_tiles(out: &Path) {
    use adapters::{LivePayload, Status as LiveStatus};
    let path = out.join("v11.json");
    let mut s = State::new(Prefs::load(Some(path.clone())), true);
    s.prefs.show_phone = false;
    s.prefs.initialized = true;
    s.live.http = std::sync::Arc::new(FixtureHttp::default());
    s.live.wake = Some(std::sync::Arc::new(|| {}));
    let mut ids = vec![];
    for (name, identity, stock, size, at) in [
        ("Počasí", adapters::WEATHER, 104, TileSize::Large, (0, 0)),
        (
            "To-do or not to do",
            "C:\\Fixture\\todo-desktop.exe\n",
            55,
            TileSize::Large,
            (4, 0),
        ),
        ("Spotify", adapters::SPOTIFY, 71, TileSize::Wide, (8, 0)),
        ("Files", "Example.Files!App", 3, TileSize::Medium, (8, 2)),
        ("Outlook", adapters::OUTLOOK, 96, TileSize::Medium, (10, 2)),
        ("Photos", adapters::PHOTOS, 72, TileSize::Medium, (0, 4)),
        (
            "Camera",
            "Example.Camera!App",
            100,
            TileSize::Medium,
            (2, 4),
        ),
        (
            "Library",
            "Example.Library!App",
            57,
            TileSize::Small,
            (4, 4),
        ),
    ] {
        let mut a = App::new(Entry {
            aliases: vec![],
            kind: if identity.contains('\n') { 0 } else { 2 },
            name: name.into(),
            identity: identity.into(),
            path: identity.into(),
        });
        sample_icon(&mut a, stock);
        let mut tile = AppTile::plain(a.key.clone(), ids.len());
        tile.size = size;
        tile.anchor = at;
        ids.push(tile.instance_id.clone());
        s.prefs.first_items_mut().push(BoardItem::App(tile));
        s.apps.push(a);
    }
    assert!(s.prefs.prepare(&s.apps));
    s.loading = false;
    let art = image::RgbaImage::from_fn(160, 160, |x, y| {
        let r = (x as i32 - 80).pow(2) + (y as i32 - 80).pow(2);
        image::Rgba(if r < 400 {
            [251, 209, 94, 255]
        } else if r < 4400 {
            [42, 41, 108, 255]
        } else {
            [121, 101, 220, 255]
        })
    });
    s.live.fake = Some(adapters::spotify::Fake::playing(Pixels::from_rgba(
        160,
        160,
        art.into_raw(),
    )));
    let mut rt = spec()
        .with_state(s)
        .headless_runtime((812., 780.), Env::new(false, 1.));
    let tile = |i: usize| format!("tile-{}", ids[i]);
    let current = |s: &State, i: usize| {
        s.live
            .view(s.prefs.app(&ids[i]).unwrap())
            .is_some_and(|v| v.status == LiveStatus::Active)
    };
    wait_live(&mut rt, |s| (0..3).all(|i| current(s, i)));
    let todo = |s: &State, expected: u32| {
        let v = s.live.view(s.prefs.app(&ids[1]).unwrap());
        v.is_some_and(|v| matches!(&v.payload, LivePayload::ToDo(a) if a.open_count==expected && a.overdue_count==3))
    };
    assert!(todo(&rt.state, 3));
    assert!(rt.state.editor.setup.is_none() && rt.state.panel.is_none());
    assert!(rt.accessibility_json().to_string().contains("My Day"));
    for id in &ids {
        assert!(
            rt.find(&format!("more-{id}")).is_none()
                && rt.find(&format!("inline-open-{id}")).is_none()
        );
    }
    capture(&mut rt, out, "AutoLiveLight");
    click(&mut rt, "theme");
    capture(&mut rt, out, "AutoLiveDark");
    click(&mut rt, "theme");
    for (i, n, name) in [(3, 2, "PlainResize"), (4, 4, "LiveResize")] {
        context(&mut rt, &tile(i));
        choose(&mut rt, Command::Resize);
        assert_eq!(rt.state.fly.sub.as_ref().unwrap().choices.len(), n);
        capture(&mut rt, out, name);
        key(&mut rt, Key::Escape);
        key(&mut rt, Key::Escape);
    }
    context(&mut rt, &tile(1));
    choose(&mut rt, Command::Live);
    choose(&mut rt, Command::Setup(editor::Step::Views));
    capture(&mut rt, out, "TaskViews");
    choose(&mut rt, Command::Setup(editor::Step::View("all".into())));
    wait_live(&mut rt, |s| todo(s, 5));
    context(&mut rt, &tile(1));
    choose(&mut rt, Command::Live);
    choose(&mut rt, Command::Setup(editor::Step::Toggle("show_titles")));
    wait_live(&mut rt, |s| todo(s, 5));
    assert!(
        !rt.accessibility_json()
            .to_string()
            .contains("Check spacing")
    );
    for i in [0, 1, 2, 5] {
        context(&mut rt, &tile(i));
        choose(&mut rt, Command::Live);
        choose(&mut rt, Command::ToggleLive);
        assert!(
            Prefs::load(Some(path.clone()))
                .app(&ids[i])
                .unwrap()
                .live_disabled
                && !current(&rt.state, i)
        );
    }
    capture(&mut rt, out, "CleanInactive");
    for i in [0, 1, 2, 5] {
        context(&mut rt, &tile(i));
        choose(&mut rt, Command::Live);
        choose(&mut rt, Command::ToggleLive);
    }
    wait_live(&mut rt, |s| (0..3).all(|i| current(s, i)));
    click(&mut rt, &tile(0));
    assert_eq!(rt.state.test_actions.last(), Some(&(Hit::App(0), false)));
    assert!(
        !std::fs::read_to_string(path)
            .unwrap()
            .contains("Check spacing")
    );
}
#[test]
fn bulk_sizes_follow_capabilities() {
    let dir = std::env::temp_dir().join(adapters::store::new_id().unwrap());
    std::fs::create_dir(&dir).unwrap();
    let (state, ids) = pinned_fixture(dir.join("bulk.json"), 4);
    let mut rt = spec()
        .with_state(state)
        .headless_runtime((812., 720.), Env::new(false, 1.));
    settle(&mut rt);
    key(&mut rt, Key::Command('e'));
    for (i, n) in [(1, 2), (2, 4)] {
        rt.update(|s, tx| {
            s.editor.selected_tiles = ids[..=i].to_vec();
            tx.instant()
        });
        context(&mut rt, &format!("tile-{}", ids[0]));
        choose(&mut rt, Command::Resize);
        assert_eq!(rt.state.fly.sub.as_ref().unwrap().choices.len(), n);
        if i == 1 {
            rt.update(|s, tx| s.dismiss(tx));
            settle(&mut rt);
        } else {
            choose(&mut rt, Command::Size(TileSize::Large));
        }
    }
    assert_eq!(rt.state.prefs.app(&ids[2]).unwrap().size, TileSize::Large);
    assert!(
        ids[..2]
            .iter()
            .all(|id| rt.state.prefs.app(id).unwrap().size == TileSize::Medium)
    );
    drop(rt);
    std::fs::remove_file(dir.join("bulk.json")).unwrap();
    std::fs::remove_dir(dir).unwrap();
}

#[test]
fn connected_controls_and_signin_are_isolated() {
    let dir = std::env::temp_dir().join(adapters::store::new_id().unwrap());
    std::fs::create_dir(&dir).unwrap();
    connected_tiles(&dir);
    live_tiles(&dir);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn metro_scrub_and_heart() {
    let dir = std::env::temp_dir().join(adapters::store::new_id().unwrap());
    std::fs::create_dir(&dir).unwrap();
    metro_tiles(&dir);
    std::fs::remove_dir_all(dir).unwrap()
}
fn metro_tiles(out: &Path) {
    use TileSize::*;
    use adapters::{LivePayload, TileAction::*};
    use serde_json::json;
    use std::sync::Arc;
    let dir = out.join("metro");
    std::fs::create_dir(&dir).unwrap();
    let mut s = State::new(Prefs::load(Some(dir.join("state.json"))), true);
    s.prefs.initialized = true;
    s.collapsed = false;
    s.prefs.show_phone = false;
    s.live.http = Arc::new(FixtureHttp {
        showcase: true,
        ..Default::default()
    });
    s.live.wake = Some(Arc::new(|| {}));
    for (name, identity, stock, color) in [
        ("Počasí", adapters::WEATHER, 104, 0x1069b2),
        ("Spotify", adapters::SPOTIFY, 71, 0x00614c),
        ("Outlook", adapters::OUTLOOK, 96, 0x0067b9),
        ("Calendar", adapters::CALENDAR, 55, 0x404c97),
        (
            "To-do or not to do",
            "C:\\Fixture\\todo-desktop.exe\n",
            55,
            0x00675b,
        ),
        ("Photos", adapters::PHOTOS, 72, 0x16659e),
    ] {
        let mut a = App::new(Entry {
            aliases: vec![],
            kind: if identity.contains('\n') { 0 } else { 2 },
            name: name.into(),
            identity: identity.into(),
            path: identity.into(),
        });
        sample_icon(&mut a, stock);
        a.color = color;
        if identity == adapters::SPOTIFY {
            a.icon = None
        }
        s.apps.push(a);
    }
    let mut ids = vec![];
    let mut bindings = vec![];
    for (provider, app) in ["Weather", "Spotify", "Mail", "Calendar", "ToDo", "Photos"]
        .into_iter()
        .zip(&s.apps)
    {
        let key = adapters::store::new_id().unwrap();
        let grant = match provider {
            "Weather" => {
                json!({"provider":provider,"city":{"name":"Prague","latitude":50.08,"longitude":14.42}})
            }
            "Photos" => {
                let photos = dir.join("landscapes");
                std::fs::create_dir(&photos).unwrap();
                for i in [0, 1] {
                    let landscape = image::RgbaImage::from_fn(480, 240, |x, y| {
                        let (u, v) = (x as f32 / 480., y as f32 / 240.);
                        image::Rgba(if v > 0.82 + 0.07 * (u * 11.).sin() - u * 0.1 {
                            [16, 41, 70, 255]
                        } else if v > 0.69 + 0.07 * (u * 16.).cos() {
                            [39, 90, 120, 255]
                        } else if v > 0.53 + 0.11 * (u * 13.).sin() + 0.02 * (u * 90.).sin() {
                            [90, 128, 154, 255]
                        } else if (u - 0.66).powi(2) * 4. + (v - 0.32).powi(2) < 0.013 {
                            [255, 245, 206, 255]
                        } else {
                            [
                                (113. + v * 240.) as u8,
                                (175. + v * 45.) as u8,
                                (226. - v * 106.) as u8,
                                255,
                            ]
                        })
                    });
                    landscape
                        .save(photos.join(format!("hills-{i}.png")))
                        .unwrap();
                }
                adapters::photos::fixture(&photos)
            }
            "ToDo" => {
                let file = dir.join("tasks.json");
                let now = catalog::now();
                let tasks:Vec<_>=["Order art paper","Return library books","Book train tickets","Water the plants","Pick up prints"].into_iter().zip([-9,-1,0,1,6]).map(|(title,delta)|{
 let [y,m,_,d,..]=adapters::http::time(now.checked_add_signed(delta*86400).unwrap(),true);
 json!({"title":title,"due_label":format!("{y:04}-{m:02}-{d:02}"),"overdue":delta<0})
 }).collect();
                std::fs::write(&file,json!({"schema":"windowsill.todo-summary.v1","generated_at":now,"views":[{"id":"my_day","label":"My Day","open_count":5,"overdue_count":2,"upcoming":tasks}]}).to_string()).unwrap();
                json!({"provider":provider,"path":file,"view_id":"my_day","show_titles":true})
            }
            _ => {
                json!({"provider":provider,"category":"Personal","account":app.key,"access":match provider{"Spotify"=>"demo-music","Mail"=>"demo-personal",_=>"demo-calendar"},"expires":catalog::now()+3600,"titles":true})
            }
        };
        s.live.store.put(&key, grant).unwrap();
        bindings.push(match provider {
            "Weather" => board::AdapterBinding::Weather(key),
            "Spotify" => board::AdapterBinding::Spotify(key),
            "Mail" => board::AdapterBinding::Mail(key),
            "Calendar" => board::AdapterBinding::Calendar(key),
            "ToDo" => board::AdapterBinding::ToDo(key),
            _ => board::AdapterBinding::Photos(key),
        })
    }
    for (i, size, x, y) in [
        (0, Large, 0, 0),
        (1, Large, 4, 0),
        (1, Wide, 8, 0),
        (1, Medium, 8, 2),
        (0, Medium, 10, 2),
        (2, Wide, 0, 4),
        (3, Wide, 4, 4),
        (4, Wide, 8, 4),
        (2, Large, 0, 6),
        (3, Large, 4, 6),
        (4, Large, 8, 6),
        (5, Wide, 0, 10),
        (0, Wide, 4, 10),
        (4, Medium, 8, 10),
        (2, Medium, 10, 10),
    ] {
        // Distinct fixture catalog entries share one source across sizes.
        let key = if s.prefs.apps().any(|a| a.key == s.apps[i].key) {
            let mut alias = App::new(s.apps[i].source.clone());
            alias.key = format!("{:016x}", ids.len() + 1);
            sample_icon(&mut alias, [104, 71, 96, 55, 55, 72][i]);
            alias.color = s.apps[i].color;
            if i == 1 {
                alias.icon = None
            }
            let key = alias.key.clone();
            s.apps.push(alias);
            key
        } else {
            s.apps[i].key.clone()
        };
        let mut tile = AppTile::plain(key, ids.len());
        tile.instance_id = format!("{}-{}", tile.instance_id, ids.len());
        tile.size = size;
        tile.anchor = (x, y);
        tile.adapter = bindings[i].clone();
        tile.badge_mode = BadgeMode::Count;
        ids.push(tile.instance_id.clone());
        s.prefs.first_items_mut().push(BoardItem::App(tile));
    }
    assert!(s.prefs.prepare(&s.apps));
    s.loading = false;
    s.live.fake = Some(adapters::spotify::Fake::playing(record_sleeve()));
    let mut rt = spec()
        .with_state(s)
        .headless_runtime((812., 1020.), Env::new(false, 1.));
    let music = &ids[1];
    let view = |s: &State| s.live.view(s.prefs.app(music).unwrap()).cloned();
    wait_live(&mut rt, |s| {
        ids.iter().all(|id| {
            s.live
                .view(s.prefs.app(id).unwrap())
                .is_some_and(|v| v.status == adapters::Status::Active)
        }) && view(s).unwrap().actions.contains(&SpotifySave)
    });
    capture(&mut rt, out, "SpotifyNotSaved");
    let board = rt.state.prefs.board.clone();
    let launched = rt.state.test_actions.len();
    let heart = format!("inline-save-{music}");
    let (hx, hy) = rt.find(&heart).unwrap();
    rt.pointer_down(hx, hy);
    rt.pointer_up(hx, hy);
    rt.frame(0.);
    assert!(matches!(
        view(&rt.state).unwrap().payload,
        LivePayload::Spotify {
            saved: Some(true),
            ..
        }
    ));
    wait_live(&mut rt, |s| {
        view(s).unwrap().actions.contains(&SpotifyUnsave)
    });
    rt.pointer_move(1., 1.);
    capture(&mut rt, out, "SpotifySaved");
    let seek = format!("seek-{music}");
    let (x, y) = rt.find(&seek).unwrap();
    let position = |s: &State| match view(s).unwrap().payload {
        LivePayload::Spotify { position_ms, .. } => position_ms,
        _ => 0,
    };
    let before = view(&rt.state).unwrap().checked_at;
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.);
    wait_live(&mut rt, |s| {
        position(s).abs_diff(100000) < 2000 && view(s).unwrap().checked_at > before
    });
    rt.pointer_down(x - 65., y);
    rt.pointer_move(x + 50., y);
    rt.frame(0.);
    assert!(
        rt.state.editor.moving.is_none()
            && rt
                .state
                .live
                .scrub
                .as_ref()
                .is_some_and(|p| (0.73..0.77).contains(&p.2))
    );
    capture(&mut rt, out, "SpotifyScrub");
    rt.pointer_up(x + 50., y);
    rt.frame(0.);
    wait_live(&mut rt, |s| position(s).abs_diff(150500) < 2000);
    assert_eq!(board, rt.state.prefs.board);
    assert_eq!(launched, rt.state.test_actions.len());
    assert!(rt.state.live.scrub.is_none());
    capture(&mut rt, out, "MetroLiveLight");
    click(&mut rt, "theme");
    rt.pointer_move(x + 50., y);
    capture(&mut rt, out, "MetroLiveDark");
    let (hx, hy) = rt.find(&heart).unwrap();
    rt.pointer_down(hx, hy);
    rt.pointer_up(hx, hy);
    rt.frame(0.);
    assert!(matches!(
        view(&rt.state).unwrap().payload,
        LivePayload::Spotify {
            saved: Some(false),
            ..
        }
    ));
    wait_live(&mut rt, |s| view(s).unwrap().actions.contains(&SpotifySave));
}

fn resize_scenes(out: &Path) {
    for (name, k, height, phone, dark, count) in [
        ("BorderlessButtonsLight", 4, 976., true, false, 16),
        ("BorderlessButtonsDark", 4, 976., true, true, 16),
        ("ResizeNarrow4Cols", 4, 859., false, false, 16),
        ("ResizeWide8Cols", 8, 747., false, false, 16),
        ("ResizeTall", 6, 1237., false, false, 18),
    ] {
        let (mut s, _) = pinned_fixture(out.join(format!("{name}-prefs.json")), count);
        s.prefs.dark = dark;
        s.prefs.show_phone = phone;
        s.collapsed = false;
        if name == "ResizeWide8Cols" {
            for i in 0..5 {
                if let Some(app) = s.apps.get(i) {
                    s.prefs.opened(&app.key);
                }
            }
        }
        if phone {
            s.phone.card = Some(phone_card::synthetic().into());
        }
        // The narrow and wide shots project the very same eight-column layout.
        s.prefs.columns = if !phone && count == 16 { 16 } else { 2 * k };
        s.prefs.pack_in_order().unwrap();
        let size = (board::window_client_width(k, phone), height);
        let mut rt = spec()
            .with_state(s)
            .headless_runtime(size, Env::new(false, 1.));
        rt.set_font_smoothing(rune::FontSmoothing::ClearType);
        rt.frame(0.);
        settle(&mut rt);
        assert_eq!(rt.state.cols(), k * 2);
        let bounds = grid_bounds(&rt);
        let mut positions: Vec<_> = bounds.iter().map(|b| (b[1] as i32, b[0] as i32)).collect();
        positions.sort_unstable();
        for row in positions.chunks(k as usize) {
            assert_eq!(row.len(), k as usize);
            for (i, &(top, left)) in row.iter().enumerate() {
                assert_eq!((top, left), (row[0].0, 42 + i as i32 * 116));
            }
            assert_eq!(
                row.last().unwrap().1 as f32 + 110.,
                board::launcher_client_width(k) - 42.
            );
        }
        if phone {
            for key in [
                "expand",
                "recent-toggle",
                "view",
                "phone-toggle",
                "theme",
                "fold-card",
            ] {
                assert!(
                    rt.find(key)
                        .is_some_and(|(_, y)| y > 0. && y < height - 78.),
                    "{key}"
                );
            }
        }
        capture(&mut rt, out, name);
    }
}
#[test]
fn resize_preserves_layout_and_supports_drag_at_each_width() {
    let dir = std::env::temp_dir().join(adapters::store::new_id().unwrap());
    std::fs::create_dir(&dir).unwrap();
    let (mut s, ids) = pinned_fixture(dir.join("resize.json"), 12);
    s.collapsed = false;
    let mut rt = spec()
        .with_state(s)
        .headless_runtime((774., 900.), Env::new(false, 1.));
    rt.frame(0.);
    let original = rt.state.prefs.board.clone();
    for k in [3, 6, 8, 9] {
        let width = board::window_client_width(k, false);
        rt.set_viewport((width, 900.), 1.);
        settle(&mut rt);
        assert_eq!(rt.state.cols(), 2 * k);
        assert_eq!(original, rt.state.prefs.board);
        assert!(
            grid_bounds(&rt)
                .iter()
                .all(|[x, _, w, _]| *x >= 42. && x + w <= width - 42.)
        );
        key(&mut rt, Key::Command('e'));
        settle(&mut rt);
        let (x, y) = rt.find(&format!("tile-{}", ids[0])).unwrap();
        // Grab above the center so the destination is a move, not a folder merge.
        let y = y - 37.;
        rt.pointer_down(x, y);
        let end = x + (k - 1) as f32 * 116.;
        rt.pointer_move(end, y);
        rt.frame(0.01);
        rt.pointer_up(end, y);
        settle(&mut rt);
        assert_eq!(
            rt.state.prefs.layout(&ids[0]).unwrap().anchor,
            (2 * k - 2, 0)
        );
        key(&mut rt, Key::Command('z'));
        key(&mut rt, Key::Command('e'));
        settle(&mut rt);
    }
    drop(rt);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn responsive_sections_scale_with_window_width() {
    let narrow = board::span_px(6); // 3 medium cols = 342 DIP
    let mid = board::span_px(12); // 6 medium cols = 690 DIP
    let wide = board::span_px(16); // 8 medium cols = 922 DIP
    let ultrawide = board::span_px(20); // 10 medium cols = 1154 DIP

    assert_eq!(State::recent_columns(narrow), 1);
    assert_eq!(State::recent_columns(mid), 3);
    assert_eq!(State::recent_columns(wide), 4);
    assert_eq!(State::recent_columns(ultrawide), 5);

    assert_eq!(ui::apps::grid_columns(narrow), 3);
    assert_eq!(ui::apps::grid_columns(mid), 7);
    assert_eq!(ui::apps::grid_columns(wide), 9);
    assert_eq!(ui::apps::grid_columns(ultrawide), 12);

    assert_eq!(ui::apps::category_columns(narrow), 2);
    assert_eq!(ui::apps::category_columns(mid), 4);
    assert_eq!(ui::apps::category_columns(wide), 5);
    assert_eq!(ui::apps::category_columns(ultrawide), 6);
}

fn appearance(out: &Path) {
    use Command::*;
    use board::{FolderColor as F, TileStyle as T};
    let path = out.join("appearance.json");
    let (mut s, ids) = pinned_fixture(path.clone(), 22);
    for (app, name) in s.apps[18..22]
        .iter_mut()
        .zip(["Backup", "Capture", "Studio", "Notes"])
    {
        app.source.name = name.into();
    }
    assert_eq!(s.prefs.tile_style, T::IconColor);
    assert!(s.prefs.tile_accent.is_none() && s.prefs.tile_image.is_none());
    s.prefs.show_phone = true;
    s.phone.card = Some(phone_card::synthetic().into());
    let mut folders = vec![];
    for (n, (name, color)) in [
        ("Work", F::Default),
        ("Creative", F::Purple),
        ("Travel", F::Teal),
        ("Utilities", F::Amber),
    ]
    .into_iter()
    .enumerate()
    {
        let id = s.prefs.create(&ids[2 * n], &ids[2 * n + 1]).unwrap();
        s.prefs.rename(&id, name).unwrap();
        s.prefs.folder_mut(&id).unwrap().color = color;
        folders.push(id);
    }
    let group = s.prefs.new_group(&ids[16], 1).unwrap();
    s.prefs.rename_group(&group, "Essentials").unwrap();
    for id in &ids[17..] {
        s.prefs.move_to_group(id, &group).unwrap();
    }
    s.prefs.columns = 12;
    s.prefs.pack_in_order().unwrap();
    assert!(s.prefs.save());
    let mut rt = spec()
        .with_state(s)
        .headless_runtime((1044., 812.), Env::new(false, 1.));
    rt.set_font_smoothing(rune::FontSmoothing::ClearType);
    settle(&mut rt);
    let rect = |rt: &Harness, k: &str| {
        rt.elements()
            .into_iter()
            .find(|e| !e.exiting && e.key.as_deref() == Some(k))
            .unwrap_or_else(|| panic!("missing {k}"))
            .rect
    };
    for (k, h) in [
        ("search-bar", 34.),
        ("theme", 32.),
        ("pinned-heading", 28.),
        ("phone-action-0", 36.),
        ("phone-recent-0", 48.),
        ("bottom", 52.),
        ("phone-more", 32.),
    ] {
        assert_eq!(rect(&rt, k)[3], h, "{k}");
    }
    assert_eq!(rect(&rt, "fold-card")[2], 258.);
    let no_ring = |rt: &Harness| {
        assert!(!rt.state.editor.keyboard_focus);
        assert!(
            rt.elements().iter().all(|e| !e.focus_visible || !e.focused),
            "visible focus on {}",
            focus(rt)
        );
        assert!(rt.find("tile-keyboard-ring").is_none());
    };
    let tile = format!("tile-{}", ids[8]);
    let folder = format!("tile-{}", folders[0]);
    for name in [
        "TileStyleIconColor",
        "CompactWin11Light",
        "FolderColorsLight",
    ] {
        capture(&mut rt, out, name);
    }
    click(&mut rt, "theme");
    for name in ["CompactWin11Dark", "FolderColorsDark"] {
        capture(&mut rt, out, name);
    }
    click(&mut rt, "theme");
    click(&mut rt, "phone-more");
    settle(&mut rt);
    no_ring(&rt);
    assert_eq!(rect(&rt, "action-0")[3], 32.);
    capture(&mut rt, out, "MouseMenuNoFocus");
    key(&mut rt, Key::Down);
    assert!(rt.elements().iter().any(|e| e.focused && e.focus_visible));
    key(&mut rt, Key::Escape);
    click(&mut rt, "search");
    key(&mut rt, Key::Down);
    settle(&mut rt);
    assert!(rt.state.editor.keyboard_focus && rt.state.editor.active.is_some());
    assert!(rt.find("tile-keyboard-ring").is_some());
    capture(&mut rt, out, "KeyboardFocusRing");
    click(&mut rt, "pinned-heading");
    settle(&mut rt);
    no_ring(&rt);
    assert!(rt.state.editor.active.is_none());
    capture(&mut rt, out, "ClickOutsideNoFocus");
    for control in ["search", "phone-name", "bottom", "theme"] {
        click(&mut rt, "search");
        key(&mut rt, Key::Down);
        settle(&mut rt);
        assert!(rt.state.editor.keyboard_focus);
        click(&mut rt, control);
        settle(&mut rt);
        no_ring(&rt);
        assert!(rt.state.editor.active.is_none());
    }
    click(&mut rt, "theme");
    let [x, y, _, _] = rect(&rt, "root-grid");
    rt.secondary_down(x + 113., y + 40.);
    rt.secondary_up(x + 113., y + 40.);
    settle(&mut rt);
    assert_eq!(
        rt.state.panel.as_ref().unwrap().title,
        "Start personalization"
    );
    no_ring(&rt);
    rt.pointer_down(5., 5.);
    rt.pointer_up(5., 5.);
    settle(&mut rt);
    assert!(rt.state.panel.is_none() && rt.state.editor.active.is_none());
    click(&mut rt, &tile);
    settle(&mut rt);
    no_ring(&rt);
    click(&mut rt, "search");
    assert!(rt.state.editor.active.is_none());
    context(&mut rt, &folder);
    no_ring(&rt);
    choose(&mut rt, FolderColors);
    settle(&mut rt);
    no_ring(&rt);
    capture(&mut rt, out, "FolderColorMenu");
    choose(&mut rt, ColorFolder(F::Blue));
    let saved = || Prefs::load(Some(path.clone()));
    assert_eq!(saved().folder(&folders[0]).unwrap().color, F::Blue);
    key(&mut rt, Key::Command('z'));
    assert_eq!(saved().folder(&folders[0]).unwrap().color, F::Default);
    for (cmd, name) in [
        (T::Accent, "TileStyleAccent"),
        (T::Transparent, "TileStyleTransparent"),
        (T::BackgroundImage, "TileStyleBackgroundImage"),
    ] {
        context(&mut rt, &tile);
        no_ring(&rt);
        choose(&mut rt, Styles);
        if cmd == T::Accent {
            choose(&mut rt, Accents);
            settle(&mut rt);
            let (x, y) = rt.find("swatch-1").unwrap();
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            settle(&mut rt);
            assert_eq!(saved().tile_accent, F::Blue.rgb());
        } else {
            choose(&mut rt, Style(cmd));
        }
        assert_eq!(saved().tile_style, cmd);
        rt.pointer_move(1., 1.);
        capture(&mut rt, out, name);
    }
    let root = rect(&rt, "root-grid");
    for id in ids[8..].iter().chain(&folders[..1]) {
        assert_eq!(
            rect(&rt, &format!("wallpaper-{id}")),
            root,
            "every cutout uses the same board bounds"
        );
    }
    assert!(rt.find(&format!("wallpaper-{}", folders[1])).is_none());
    click(&mut rt, "theme");
    capture(&mut rt, out, "TileStyleBackgroundImageDark");
    click(&mut rt, "account");
    choose(&mut rt, Styles);
    choose(&mut rt, PickBackground);
    assert!(rt.state.prefs.tile_image.is_none());
    rt.state.prefs.tile_image = Some(r"C:\Fixture\missing.png".into());
    assert!(rt.state.prefs.save());
    assert_eq!(saved().tile_image, rt.state.prefs.tile_image);
    context(&mut rt, "pinned-heading");
    choose(&mut rt, Styles);
    choose(&mut rt, ResetBackground);
    assert!(saved().tile_image.is_none());
    rt.update(|s, _| s.set_editing(true));
    settle(&mut rt);
    click(&mut rt, &folder);
    click(&mut rt, &format!("tile-{}", folders[1]));
    context(&mut rt, &folder);
    choose(&mut rt, FolderColors);
    choose(&mut rt, ColorFolder(F::Green));
    for id in &folders[..2] {
        assert_eq!(saved().folder(id).unwrap().color, F::Green);
    }
    key(&mut rt, Key::Command('z'));
    assert_eq!(saved().folder(&folders[0]).unwrap().color, F::Default);
    assert_eq!(saved().folder(&folders[1]).unwrap().color, F::Purple);
}
#[test]
fn appearance_input_persistence_and_shared_image_bounds() {
    let dir = std::env::temp_dir().join(adapters::store::new_id().unwrap());
    std::fs::create_dir(&dir).unwrap();
    appearance(&dir);
    std::fs::remove_file(dir.join("appearance.json")).unwrap();
    std::fs::remove_dir(dir).unwrap();
}

fn shell_scene(s: &State, cx: &mut rune::Cx<State>) -> rune::El {
    use rune::{Color, SurfaceFit, el};
    let (w, h) = cx.window_size();
    let mut scene = el()
        .key("workspace")
        .size(w, h)
        .child(
            el().absolute(0., 0.)
                .size(w, h)
                .pixels_fit(&s.silk, SurfaceFit::Fill),
        )
        .child(el().absolute(0., 0.).size(w, h).fill(if s.prefs.dark {
            Color::BLACK.alpha(0.52)
        } else {
            Color::WHITE.alpha(0.24)
        }));
    let strip_h = s.prefs.taskbar.size.metrics().strip_h;
    if s.shell.open.is_some() {
        scene = scene.child({
            let bounds = taskbar::Rect {
                right: w as i32,
                bottom: h as i32,
                ..Default::default()
            };
            let monitor = taskbar::Monitor {
                bounds,
                work: bounds,
                dpi: 96,
                ..Default::default()
            };
            let r = monitor.start_bounds(monitor.strip(strip_h), s.prefs.window_size());
            ui::workspace(s, cx, (r.width() as f32, r.height() as f32))
                .key("start-panel")
                .absolute(r.x as f32, r.y as f32)
        });
    }
    scene = scene.child(ui::taskbar::strip(s, 1, w, 1.).absolute(0., h - strip_h));
    if let Some(p) = &s.shell.popup {
        let slots = s.groups(1);
        let group = slots.iter().find(|g| g.key == p.key);
        let (sw, sh) = ui::taskbar::popup_size(s, p, group, h - strip_h);
        let sw = sw.min(w - 24.);
        let x = (p.center - sw / 2.).clamp(12., (w - 12. - sw).max(12.));
        scene = scene.child(ui::taskbar::popup(s, (sw, sh), 1.).absolute(x, h - strip_h - 4. - sh));
    }
    scene
}
fn taskbar_fixture(path: PathBuf, height: f32) -> Harness {
    let mut s = sample_state(path);
    s.shell.enabled = true;
    s.system_accent = 0x0078d4;
    s.phone.card = Some(phone_card::synthetic().into());
    s.shell.clock = [14, 38, 16, 12, 2026];
    s.shell.right = taskbar::right::Right::fixture();
    s.prefs.taskbar.taskbar_pins = [6, 3, 9, 8, 11, 1].map(|i| s.apps[i].key.clone()).to_vec();
    for (hwnd, app, title) in [
        (1, 6, "Files"),
        (2, 9, "Alpine morning"),
        (3, 9, "Evening coast"),
        (4, 8, "Music"),
        (5, 12, "Storage"),
    ] {
        s.shell.windows.push(taskbar::Window {
            hwnd,
            pid: hwnd as u32,
            title: title.into(),
            aumid: Some(s.apps[app].source.identity.clone()),
            monitor_id: 1,
            is_foreground: hwnd == 1,
            ..Default::default()
        });
    }
    let mut spec = spec();
    spec.view = shell_scene;
    spec.min_size = None;
    let mut rt = spec
        .with_state(s)
        .headless_runtime((1360., height), Env::new(false, 1.));
    settle(&mut rt);
    rt
}
fn usage_view(rt: &mut Harness, key: &str) {
    click(rt, "usage-view");
    click(rt, key);
}
fn v23_scenes(out: &Path) {
    let path = out.join("v23-taskbar.json");
    let mut rt = taskbar_fixture(path.clone(), 720.);
    assert!(!rt.state.interactive && rt.state.workers.is_none());
    capture(&mut rt, out, "TaskbarAiRingsLight");
    click(&mut rt, "widget-AiUsage");
    rt.pointer_move(800., 20.);
    capture(&mut rt, out, "TaskbarAiFlyoutRedesignLight");
    assert_eq!(&shell_rect(&rt, "task-flyout")[2..], &[396., 570.]);
    let [_, list_y, _, list_h] = shell_rect(&rt, "usage-list");
    let [_, card_y, _, card_h] = shell_rect(&rt, "usage-card-Antigravity");
    assert!(card_y + card_h <= list_y + list_h);
    click(&mut rt, "usage-view");
    capture(&mut rt, out, "TaskbarAiViewMenu");
    click(&mut rt, "usage-Left");
    usage_view(&mut rt, "usage-%");
    rt.update(|s, _| s.prefs.dark = true);
    rt.pointer_move(800., 20.);
    capture(&mut rt, out, "TaskbarAiFlyoutRedesignDark");
    let saved = Prefs::load(Some(path)).taskbar;
    assert!(saved.ai_usage_show_left);
    assert_eq!(saved.ai_pill_style, taskbar::AiPillStyle::CompactText);
    let [x, y, _, h] = shell_rect(&rt, "usage-list-scrollbar");
    rt.pointer_move(x + 7., y + 40.);
    settle(&mut rt);
    assert_eq!(shell_rect(&rt, "scroll-thumb")[2], 6.);
    rt.pointer_down(x + 7., y + 40.);
    rt.pointer_move(x + 7., y + h);
    rt.frame(0.);
    rt.pointer_up(x + 7., y + h);
    settle(&mut rt);
    assert!(rt.state.shell.right.scrollbar.offset_y() > 0.);
    let [_, top, _, height] = shell_rect(&rt, "usage-card-Claude");
    assert!(
        (y + h - top - height - 12.).abs() < 1.,
        "last card must be fully reachable"
    );
    usage_view(&mut rt, "usage-Used");
    usage_view(&mut rt, "usage-Rings");
    rt.update(|s, tx| {
        s.prefs.dark = false;
        s.shell.dismiss();
        s.shell.windows[0].is_minimized = true;
        s.shell.windows[0].is_foreground = false;
        s.show_surface(
            1,
            s.apps[6].key.clone(),
            610.,
            taskbar::Surface::Preview,
            tx,
        );
    });
    rt.pointer_move(800., 20.);
    capture(&mut rt, out, "TaskbarMinimizedPreviewFallback");
    assert!(rt.find("preview-1").is_some());
    let [x, y, _, _] = shell_rect(&rt, "task-flyout");
    assert_eq!(shell_rect(&rt, "thumb-1"), [x + 16., y + 36., 200., 120.]);
    click(&mut rt, "preview-1");
    assert!(rt.state.shell.popup.is_none());
    rt.update(|s, tx| {
        for id in 10..17 {
            let mut w = s.shell.windows[0].clone();
            w.hwnd = id;
            w.pid = id as u32;
            w.title = format!("Folder {}", id - 8);
            w.is_minimized = false;
            s.shell.windows.push(w);
        }
        s.show_surface(
            1,
            s.apps[6].key.clone(),
            610.,
            taskbar::Surface::Preview,
            tx,
        );
    });
    settle(&mut rt);
    assert!(rt.find("preview-16").is_none());
    let (x, y) = rt.find("preview-10").unwrap();
    rt.wheel_event(rune::WheelEvent::new(0., -80.).at(x, y));
    settle(&mut rt);
    assert!(rt.state.shell.popup.as_ref().unwrap().scroll_x > 0.);
    click(&mut rt, "preview-right");
    settle(&mut rt);
    click(&mut rt, "preview-right");
    capture(&mut rt, out, "TaskbarPreviewOverflow");
    assert!(rt.find("preview-right").is_none());
    assert!(rt.find("preview-left").is_some());
    assert!(rt.find("preview-1").is_none());
    click(&mut rt, "close-16");
    assert!(rt.state.shell.popup.is_none());
}
#[test]
fn v23_usage_controls_scroll_and_minimized_fallback() {
    let dir = std::env::temp_dir().join(adapters::store::new_id().unwrap());
    std::fs::create_dir(&dir).unwrap();
    v23_scenes(&dir);
    std::fs::remove_dir_all(dir).unwrap();
}
fn taskbar_scenes(out: &Path) {
    let mut rt = taskbar_fixture(out.join("bar-settings.json"), 400.);
    capture(&mut rt, out, "TaskbarLight");
    assert!(rt.find("widget-NowPlaying").is_none());
    capture(&mut rt, out, "TaskbarMusicAutoHidden");
    rt.update(|s, _| {
        s.shell.right.native_quick_open = true;
        s.shell.right.native_overflow_open = true;
    });
    capture(&mut rt, out, "TaskbarNativeFlyoutHighlight");
    rt.update(|s, _| {
        s.shell.right.native_quick_open = false;
        s.shell.right.native_overflow_open = false;
    });
    rt.update(|s, _| s.prefs.dark = true);
    capture(&mut rt, out, "TaskbarDark");
    rt.update(|s, _| s.prefs.dark = false);
    let key = format!("task-{}", rt.state.apps[9].key);
    let (x, y) = rt.find(&key).unwrap();
    rt.pointer_move(x, y);
    settle(&mut rt);
    if rt.state.shell.popup.is_none() {
        click(&mut rt, &key);
    }
    assert!(matches!(
        rt.state.shell.popup.as_ref().map(|p| p.kind),
        Some(taskbar::Surface::Preview)
    ));
    rt.update(|s, _| {
        for id in [2, 3] {
            let im = image::RgbaImage::from_fn(200, 120, |x, y| {
                let (x, y) = (x as f32, y as f32);
                let sunset = id == 3;
                let top = if sunset {
                    [103., 73., 163.]
                } else {
                    [72., 153., 216.]
                };
                let base = if sunset {
                    [255., 168., 106.]
                } else {
                    [248., 236., 193.]
                };
                let a = (y / 85.).min(1.);
                let mut c =
                    std::array::from_fn::<_, 3, _>(|i| (top[i] * (1. - a) + base[i] * a) as u8);
                if (x - if sunset { 139. } else { 57. }).powi(2) + (y - 43.).powi(2) < 143. {
                    c = [255, 241, 183]
                }
                let ridge = if sunset {
                    86. - (x * 0.04).sin() * 10.
                } else {
                    38. + (x - 116.).abs() * 0.76
                };
                if y > ridge {
                    c = if sunset {
                        [83, 69, 126]
                    } else if y < 54. + (x * 0.4).sin() * 3. {
                        [252, 244, 238]
                    } else {
                        [76, 105, 144]
                    }
                }
                if y > 86. - (x * 0.042).cos() * 16. {
                    c = if sunset { [67, 49, 102] } else { [36, 87, 100] }
                }
                if y > 96. {
                    c = if sunset {
                        [174, 98, 136]
                    } else {
                        [52, 148, 174]
                    };
                    if (x - 140.).abs() < 19. && y as i32 % 4 == 0 {
                        c = [251, 189, 136]
                    }
                }
                image::Rgba([c[0], c[1], c[2], 255])
            });
            s.shell
                .popup
                .as_mut()
                .unwrap()
                .synthetic
                .insert((id, id as u32), Pixels::from_rgba(200, 120, im.into_raw()));
        }
    });
    capture(&mut rt, out, "TaskbarHoverPreview");
    rt.update(|s, _| {
        for window in &mut s.shell.windows {
            window.is_foreground = window.hwnd == 2;
        }
    });
    rt.pointer_move(x, y);
    capture(&mut rt, out, "TaskbarMultiWindowHover");
    assert!(
        rt.elements()
            .iter()
            .any(|e| e.key.as_ref() == Some(&key) && e.hover > 0.99)
    );
    context(&mut rt, &key);
    for key in [
        "menu-Exit WindowSill",
        "menu-Edit taskbar",
        "menu-Taskbar settings",
        "menu-Active monitor",
        "menu-All monitors",
    ] {
        assert!(rt.find(key).is_none());
    }
    assert!(rt.find("menu-End task").is_some() && rt.find("menu-Close all windows").is_some());
    capture(&mut rt, out, "TaskbarContextMenu");
    let mut rt = taskbar_fixture(out.join("jump-fixture.json"), 480.);
    let teams = rt.state.apps[17].key.clone();
    rt.update(move |s, _| {
        s.prefs.taskbar.taskbar_pins[1] = teams;
        s.shell.windows.push(taskbar::Window {
            hwnd: 7,
            pid: 7,
            title: "Team chat".into(),
            aumid: Some("Teams".into()),
            monitor_id: 1,
            ..Default::default()
        });
    });
    let teams = format!("task-{}", rt.state.apps[17].key);
    context(&mut rt, &teams);
    rt.update(|s, _| {
        let popup = s.shell.popup.as_mut().unwrap();
        popup.jumps = [
            ("Recent chats", "Design studio"),
            ("Recent chats", "Weekly planning"),
            ("Tasks", "New chat"),
            ("Tasks", "Join a meeting"),
        ]
        .into_iter()
        .map(|(category, title)| taskbar::Jump {
            category: category.into(),
            title: title.into(),
            ..Default::default()
        })
        .collect();
    });
    capture(&mut rt, out, "TaskbarAppJumpListMenu");
    for key in [
        "jump-0",
        "jump-3",
        "menu-launch",
        "menu-Unpin from taskbar",
        "menu-End task",
        "menu-Close window",
    ] {
        assert!(rt.find(key).is_some(), "{key}");
    }
    assert!(rt.find("menu-Exit WindowSill").is_none());
    click(&mut rt, "jump-0");
    assert!(rt.state.shell.popup.is_none());
    context(&mut rt, &teams);
    click(&mut rt, "menu-End task");
    assert!(rt.state.shell.popup.is_none() && !rt.state.interactive);
    let idle = format!("task-{}", rt.state.apps[11].key);
    context(&mut rt, &idle);
    assert!(
        rt.find("menu-launch").is_some()
            && rt.find("menu-End task").is_none()
            && rt.find("menu-Close window").is_none()
    );
    let mut rt = taskbar_fixture(out.join("bar-start.json"), 864.);
    rt.update(|s, _| s.prefs.show_phone = true);
    click(&mut rt, "task-start");
    assert_eq!(rt.state.shell.open, Some(1));
    capture(&mut rt, out, "TaskbarWithStartOpen");
    let start = shell_rect(&rt, "start");
    let phone = shell_rect(&rt, "fold-card");
    assert_eq!(phone[0] - (start[0] + start[2]), board::PHONE_GAP);
    assert_eq!((phone[1], phone[3]), (start[1], start[3]));
    let panel = shell_rect(&rt, "start-panel");
    assert_eq!(panel[1] + panel[3], shell_rect(&rt, "taskbar")[1] - 8.);
    assert_eq!(rt.state.shell.slide_y, 0.);
    assert!(start[1] + start[3] < shell_rect(&rt, "taskbar")[1]);
    click(&mut rt, "task-start");
    assert_eq!(rt.state.shell.open, None);
    context(&mut rt, "task-start");
    click(&mut rt, "menu-Compact taskbar");
    settle(&mut rt);
    click(&mut rt, "task-start");
    capture(&mut rt, out, "TaskbarCompactWithStartOpen");
    let panel = shell_rect(&rt, "start-panel");
    assert_eq!(panel[1] + panel[3], 864. - 44. - 8.);
    let phone = shell_rect(&rt, "fold-card");
    let start = shell_rect(&rt, "start");
    assert_eq!((phone[1], phone[3]), (start[1], start[3]));
    assert_eq!(phone[0] - start[0] - start[2], board::PHONE_GAP);
}
fn shell_rect(rt: &Harness, key: &str) -> [f32; 4] {
    rt.elements()
        .iter()
        .find(|e| e.key.as_deref() == Some(key))
        .unwrap_or_else(|| panic!("missing {key}"))
        .rect
}
#[test]
fn stack_clip_starts_outside_hovered_face() {
    check_stack_pixels(taskbar::TaskbarSize::Normal);
}
#[test]
fn compact_stack_has_no_shine_through() {
    check_stack_pixels(taskbar::TaskbarSize::Compact);
}
#[cfg(test)]
fn check_stack_pixels(size: taskbar::TaskbarSize) {
    let dir = std::env::temp_dir().join(adapters::store::new_id().unwrap());
    std::fs::create_dir(&dir).unwrap();
    let mut rt = taskbar_fixture(dir.join("stack.json"), 400.);
    rt.update(move |s, _| s.prefs.taskbar.size = size);
    settle(&mut rt);
    let key = format!("task-{}", rt.state.apps[9].key);
    let edge = format!("stack-edge-{}", rt.state.apps[9].key);
    let next = format!("task-{}", rt.state.apps[8].key);
    let (x, y) = rt.find(&key).unwrap();
    rt.update(|s, _| {
        for window in &mut s.shell.windows {
            window.is_foreground = window.hwnd == 2;
        }
    });
    rt.pointer_move(x, y);
    settle(&mut rt);
    let [left, top, w, h] = shell_rect(&rt, &key);
    assert_eq!(shell_rect(&rt, &edge), [left + w, top, 2.5, h]);
    assert!(
        rt.elements()
            .iter()
            .any(|e| e.key.as_ref() == Some(&edge) && e.clips && e.visible == e.rect)
    );
    assert_eq!(shell_rect(&rt, &next)[0], left + size.metrics().pitch);
    let stacked = rt.capture_subtree_pixels("workspace").unwrap();
    rt.update(|s, _| s.shell.windows.retain(|win| win.hwnd != 3));
    settle(&mut rt);
    let single = rt.capture_subtree_pixels("workspace").unwrap();
    let mut edge_changed = false;
    for row in top as usize..(top + h) as usize {
        let start = (row * stacked.size().0 as usize + left as usize) * 4;
        let end = start + w as usize * 4;
        assert_eq!(
            &stacked.rgba()[start..end],
            &single.rgba()[start..end],
            "face row {row}"
        );
        edge_changed |= stacked.rgba()[end..end + 8] != single.rgba()[end..end + 8];
    }
    assert!(edge_changed);
    std::fs::remove_dir_all(dir).unwrap();
}
#[test]
fn unified_launch_closes_start() {
    let dir = std::env::temp_dir().join(adapters::store::new_id().unwrap());
    std::fs::create_dir(&dir).unwrap();
    let mut rt = taskbar_fixture(dir.join("launch.json"), 864.);
    rt.update(|s, _| {
        s.prefs.show_phone = true;
        s.files = sample_files();
    });
    for (hit, reveal) in [
        (Hit::App(1), false),
        (Hit::App(1), true),
        (Hit::File(0), false),
    ] {
        click(&mut rt, "task-start");
        assert_eq!(rt.state.shell.open, Some(1));
        rt.update(move |s, tx| s.activate(hit, reveal, tx));
        assert_eq!(rt.state.test_actions.last(), Some(&(hit, reveal)));
        assert_eq!(rt.state.shell.open, None);
        assert_eq!(rt.state.shell.start_alpha, None);
    }
    click(&mut rt, "task-start");
    click(&mut rt, "phone-action-0");
    assert_eq!(rt.state.phone.recorded.len(), 1);
    assert_eq!(rt.state.shell.open, None);
    click(&mut rt, "task-start");
    rt.update(|s, _| s.system(SystemAction::Folder(0)));
    assert_eq!(rt.state.system_log.last(), Some(&SystemAction::Folder(0)));
    assert_eq!(rt.state.shell.open, None);
    assert!(rt.state.workers.is_none() && !rt.state.interactive);
    std::fs::remove_dir_all(dir).unwrap();
}
#[test]
fn grouped_preview_hover_and_activation() {
    let path = std::env::temp_dir().join(adapters::store::new_id().unwrap());
    let mut rt = taskbar_fixture(path, 400.);
    let key = format!("task-{}", rt.state.apps[9].key);
    for (first, target) in [(2, 3), (3, 2)] {
        click(&mut rt, &key);
        settle(&mut rt);
        for id in [first, target] {
            let (x, y) = rt.find(&format!("thumb-{id}")).unwrap();
            rt.pointer_move(x, y);
            rt.frame(1. / 60.);
            assert_eq!(
                rt.state.shell.popup.as_ref().unwrap().hover_card,
                Some((id - 2) as usize)
            );
        }
        click(&mut rt, &format!("thumb-{target}"));
        assert_eq!(rt.state.shell.last_window_action, Some((target, 0)));
        assert!(rt.state.shell.popup.is_none());
        settle(&mut rt);
    }
}

#[test]
fn taskbar_controls_isolated() {
    let dir = std::env::temp_dir().join(adapters::store::new_id().unwrap());
    std::fs::create_dir(&dir).unwrap();
    taskbar_scenes(&dir);
    let mut rt = taskbar_fixture(dir.join("actions.json"), 400.);
    let k = format!("task-{}", rt.state.apps[9].key);
    context(&mut rt, &k);
    click(&mut rt, "menu-Unpin from taskbar");
    assert!(
        !rt.state
            .prefs
            .taskbar
            .taskbar_pins
            .contains(&rt.state.apps[9].key)
    );
    context(&mut rt, "task-start");
    click(&mut rt, "menu-Active monitor");
    assert_eq!(
        rt.state.prefs.taskbar.taskbar_monitor_mode,
        taskbar::TaskbarMonitorMode::ActiveMonitorOnly
    );
    use taskbar::Surface::*;
    for (id, kind) in [
        ("overflow", Overflow),
        ("quick", QuickSettings),
        ("calendar", Calendar),
        ("notifications", Notifications),
    ] {
        click(&mut rt, id);
        assert_eq!(rt.state.shell.popup.as_ref().map(|p| p.kind), Some(kind));
    }
    assert!(rt.state.workers.is_none() && !rt.state.interactive);
    std::fs::remove_dir_all(dir).unwrap();
}

pub(super) fn verification_catalog() -> (Vec<Entry>, [usize; 3], i32) {
    let apps = [
        ("Files", 3),
        ("Camera", 100),
        ("Photos", 72),
        ("Music", 71),
        ("Notebook", 55),
    ]
    .into_iter()
    .map(|(name, stock)| Entry {
        name: name.into(),
        identity: name.into(),
        path: String::new(),
        kind: 1000 + stock,
        aliases: vec![],
    })
    .collect();
    (apps, [5, 0, 0], 0)
}
pub(super) fn verify_taskbar(out: &Path) {
    let mut rt = taskbar_fixture(out.join("isolated-bar.json"), 720.);
    click(&mut rt, "task-start");
    assert_eq!(rt.state.shell.open, Some(1));
    click(&mut rt, "task-start");
    let key = format!("task-{}", rt.state.apps[9].key);
    context(&mut rt, &key);
    click(&mut rt, "menu-Unpin from taskbar");
    context(&mut rt, "task-start");
    click(&mut rt, "menu-Taskbar settings");
    settle(&mut rt);
    scroll_to(&mut rt, "select-Taskbar size");
    click(&mut rt, "select-Taskbar size");
    settle(&mut rt);
    click(&mut rt, "size-Compact");
    settle(&mut rt);
    assert_eq!(shell_rect(&rt, "taskbar")[3], 44.);
    click(&mut rt, "reset-layout");
    settle(&mut rt);
    assert_eq!(shell_rect(&rt, "taskbar")[3], 54.);
    scroll_to(&mut rt, "select-Pill style");
    click(&mut rt, "select-Pill style");
    settle(&mut rt);
    click(&mut rt, "choose-Separate pills");
    assert!(rt.state.prefs.taskbar.layout.grouping_mode() == taskbar::PillGrouping::Separate);
    assert_eq!(rt.state.shell.usage.active().count(), 4);
    assert!(!rt.state.save_failed && !rt.state.interactive && rt.state.workers.is_none());
}

#[test]
fn taskbar_drag_updates_rendered_order_and_disk() {
    let dir = std::env::temp_dir().join(adapters::store::new_id().unwrap());
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("drag.json");
    let mut rt = taskbar_fixture(path.clone(), 400.);
    let key = rt.state.prefs.taskbar.taskbar_pins[0].clone();
    let (x, y) = rt.find(&format!("task-{key}")).unwrap();
    rt.pointer_down(x, y);
    rt.pointer_move(x + 88., y);
    rt.frame(0.02);
    rt.pointer_up(x + 88., y);
    settle(&mut rt);
    assert_eq!(rt.state.prefs.taskbar.taskbar_pins[2], key);
    assert_eq!(Prefs::load(Some(path)).taskbar, rt.state.prefs.taskbar);
    std::fs::remove_dir_all(dir).unwrap();
}

fn record_sleeve() -> Pixels {
    // A bright synthetic record sleeve. The top and center cross white and cyan.
    let art = image::RgbaImage::from_fn(480, 480, |x, y| {
        let (u, v) = (x as f32 / 480., y as f32 / 480.);
        let r = ((u - 0.61).powi(2) + (v - 0.39).powi(2)).sqrt();
        let orbit = ((v - 0.39 + (u - 0.61) * 0.43) * 4.8).powi(2) + ((u - 0.61) * 2.).powi(2);
        image::Rgba(if (0.91..1.).contains(&orbit) && (v > 0.39 || r > 0.31) {
            [255, 255, 255, 255]
        } else if r < 0.31 {
            [
                255,
                (82. + 145. * (1. - r * 3.) + 45. * (30. * v + u * 12.).sin()) as u8,
                85,
                255,
            ]
        } else if (r * 36.).fract() < 0.03 {
            [252, 233, 184, 255]
        } else {
            [(30. + u * 98.) as u8, (248. - v * 190.) as u8, 238, 255]
        })
    });
    Pixels::from_rgba(480, 480, art.into_raw())
}

fn v16_scenes(out: &Path) {
    use adapters::{LivePayload, TileAction};
    let (state, _) = pinned_fixture(out.join("scrollbar.json"), 48);
    let mut rt = spec()
        .with_state(state)
        .headless_runtime((812., 724.), Env::new(false, 1.));
    settle(&mut rt);
    capture(&mut rt, out, "StartScrollbarRest");
    let rect = |rt: &Harness, k: &str| {
        rt.elements()
            .into_iter()
            .find(|e| !e.exiting && e.key.as_deref() == Some(k))
            .unwrap()
            .rect
    };
    let [x, y, w, h] = rect(&rt, "home-scrollbar");
    let x = x + w / 2.;
    rt.pointer_move(x, y + 24.);
    settle(&mut rt);
    capture(&mut rt, out, "StartScrollbarHover");
    assert_eq!(rect(&rt, "scroll-thumb")[2], 6.);
    rt.pointer_down(x, y + h - 5.);
    rt.pointer_up(x, y + h - 5.);
    settle(&mut rt);
    assert!((rt.state.editor.scroll.get()[1] - 80.).abs() < 1.);
    assert_ne!(focus(&rt), "home-scrollbar");
    let (_, cy) = rt.find("scroll-thumb").unwrap();
    rt.pointer_down(x, cy);
    rt.pointer_move(x - 25., cy + 80.);
    rt.frame(0.);
    rt.pointer_up(x - 25., cy + 80.);
    settle(&mut rt);
    assert!(rt.state.editor.scroll.get()[1] > 160.);
    key(&mut rt, Key::Text("Sample".into()));
    settle(&mut rt);
    let rev = rt.state.generation;
    merge(
        &mut rt,
        rev,
        Ok((0..8)
            .map(|i| FileHit {
                path: format!(r"C:\Samples\Sample-{i}.txt"),
                folder: false,
            })
            .collect()),
    );
    settle(&mut rt);
    let (x, y) = rt.find("results-scrollbar").unwrap();
    rt.pointer_move(x, y);
    settle(&mut rt);
    assert_eq!(rect(&rt, "scroll-thumb")[2], 6.);
    drop(rt);

    let dir = out.join("widgets");
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("state.json");
    let mut rt = taskbar_fixture(path.clone(), 768.);
    rt.update(|s, _| {
        s.live.http = std::sync::Arc::new(FixtureHttp {
            taskbar: true,
            ..Default::default()
        });
        s.live.wake = Some(std::sync::Arc::new(|| {}));
        s.live.fake = Some(adapters::spotify::Fake::playing(record_sleeve()));
        let weather = serde_json::json!({
            "provider": "Weather", "city": {"name": "Prague", "latitude": 50.08, "longitude": 14.42}
        });
        let music = serde_json::json!({
            "provider": "Spotify", "access": "demo-music", "expires": catalog::now() + 3600
        });
        for (provider, identity, grant) in [
            ("Weather", adapters::WEATHER, weather),
            ("Spotify", adapters::SPOTIFY, music),
        ] {
            let app = App::new(Entry {
                aliases: vec![],
                kind: 2,
                name: provider.into(),
                identity: identity.into(),
                path: identity.into(),
            });
            let id = s.prefs.pin(&app.key).unwrap();
            s.apps.push(app);
            let key = adapters::store::new_id().unwrap();
            s.live.store.put(&key, grant).unwrap();
            let tile = s
                .prefs
                .board
                .all_apps_mut()
                .find(|a| a.instance_id == id)
                .unwrap();
            tile.adapter = if provider == "Weather" {
                AdapterBinding::Weather(key)
            } else {
                AdapterBinding::Spotify(key)
            };
        }
        assert!(s.prefs.prepare(&s.apps));
    });
    let music = |s: &State| {
        s.prefs
            .apps()
            .find_map(|a| s.live.widget(a).filter(|v| v.provider == "Spotify"))
            .cloned()
    };
    wait_live(&mut rt, |s| {
        music(s).is_some_and(|v| v.actions.contains(&TileAction::SpotifySave))
            && s.prefs.apps().any(|a| {
                s.live
                    .widget(a)
                    .is_some_and(|v| matches!(v.payload, LivePayload::Weather(_)))
            })
    });
    assert!(rt.find("mini-toggle").is_some() && rt.find("widget-NowPlaying").is_some());
    capture(&mut rt, out, "TaskbarWidgetsGrouped");
    context(&mut rt, "task-start");
    click(&mut rt, "menu-Compact taskbar");
    rt.update(|s, _| {
        let r = &mut s.shell.right;
        r.controls.touch = true;
        r.controls.pen = true;
        r.controls.layouts[0].selected = false;
        r.controls.layouts[1].selected = true;
        r.tray[0].os_promoted = true;
        r.tray[1].os_promoted = true;
    });
    rt.pointer_move(200., 100.);
    capture(&mut rt, out, "TaskbarCompactLight");
    assert_eq!(shell_rect(&rt, "taskbar")[3], 44.);
    assert_eq!(shell_rect(&rt, "switcher")[3], 36.);
    assert_eq!(&shell_rect(&rt, "task-start")[2..], &[32., 32.]);
    for key in [
        "widget-Weather",
        "widget-Phone",
        "widget-AiUsage",
        "widget-NowPlaying",
        "calendar",
        "notifications",
        "quick",
        "overflow",
        "keyboard",
        "touch-keyboard",
        "pen-ink",
    ] {
        assert_eq!(shell_rect(&rt, key)[3], 30., "{key}");
    }
    rt.update(|s, _| s.prefs.dark = true);
    capture(&mut rt, out, "TaskbarCompactDark");
    rt.update(|s, _| s.prefs.dark = false);
    context(&mut rt, "task-start");
    click(&mut rt, "menu-Taskbar settings");
    rt.pointer_move(200., 100.);
    capture(&mut rt, out, "TaskbarSettingsV22");
    let original = rt.state.prefs.dark;
    for (dark, name) in [
        (false, "TaskbarSettingsV25Light"),
        (true, "TaskbarSettingsV25Dark"),
    ] {
        rt.update(move |s, _| s.prefs.dark = dark);
        capture(&mut rt, out, name);
    }
    rt.update(move |s, _| s.prefs.dark = original);
    click(&mut rt, "select-Taskbar size");
    capture(&mut rt, out, "TaskbarSizeDropdownV25");
    click(&mut rt, "size-Compact");
    settle(&mut rt);
    let [_, y, _, h] = shell_rect(&rt, "task-flyout");
    assert_eq!(y + h, shell_rect(&rt, "taskbar")[1] - 4.);
    scroll_to(&mut rt, "select-Taskbar size");
    click(&mut rt, "select-Taskbar size");
    settle(&mut rt);
    click(&mut rt, "size-Normal");
    settle(&mut rt);
    assert_eq!(shell_rect(&rt, "taskbar")[3], 54.);
    rt.update(|s, tx| {
        s.shell.dismiss();
        s.shell.right = taskbar::right::Right::fixture();
        let key = s.apps[8].key.clone();
        s.shell.windows[3].title = "Spotify".into();
        s.shell.windows[3].exe_path = r"C:\Fixture\Spotify.exe".into();
        s.show_surface(1, key, 704., taskbar::Surface::Preview, tx);
        s.shell
            .popup
            .as_mut()
            .unwrap()
            .synthetic
            .insert((4, 4), record_sleeve());
    });
    capture(&mut rt, out, "TaskbarPreviewMediaActions");
    for key in [
        "preview-heart",
        "preview-prev",
        "preview-toggle",
        "preview-next",
    ] {
        assert!(rt.find(key).is_some(), "{key}");
    }
    click(&mut rt, "preview-heart");
    wait_live(&mut rt, |s| {
        music(s).is_some_and(|v| v.actions.contains(&TileAction::SpotifyUnsave))
    });
    click(&mut rt, "preview-heart");
    wait_live(&mut rt, |s| {
        music(s).is_some_and(|v| v.actions.contains(&TileAction::SpotifySave))
    });
    rt.update(|s, _| {
        s.shell.dismiss();
        s.shell.windows[3].title = "Music".into();
        s.shell.windows[3].exe_path.clear();
    });
    rt.update(|s, _| {
        s.prefs.dark = true;
        s.prefs.taskbar.layout.set_separate_preset();
    });
    capture(&mut rt, out, "TaskbarWidgetsSeparateDark");
    rt.update(|s, _| {
        s.prefs.dark = false;
        s.prefs.taskbar.layout.set_grouped_preset();
    });
    settle(&mut rt);
    for widget in ["AiUsage", "Weather", "Phone", "NowPlaying"] {
        click(&mut rt, &format!("widget-{widget}"));
        assert!(rt.state.shell.popup.is_some());
        capture(&mut rt, out, &format!("TaskbarFlyout{widget}"));
        if widget == "AiUsage" {
            click(&mut rt, "usage-refresh");
            click(&mut rt, "widget-AiUsage");
            assert!(rt.state.shell.popup.is_none());
        }
        if widget == "Phone" {
            click(&mut rt, "mobile-0");
            assert!(rt.state.phone.recorded[0].starts_with("ms-phone:messages"));
        }
    }
    click(&mut rt, "player-heart");
    wait_live(&mut rt, |s| {
        music(s)
            .unwrap()
            .actions
            .contains(&TileAction::SpotifyUnsave)
    });
    click(&mut rt, "player-seek");
    wait_live(&mut rt, |s| {
        matches!(
            music(s).unwrap().payload,
            LivePayload::Spotify {
                position_ms: 99000..=101000,
                ..
            }
        )
    });
    click(&mut rt, "widget-NowPlaying");
    assert!(rt.state.shell.popup.is_none());
    click(&mut rt, "mini-toggle");
    wait_live(&mut rt, |s| {
        music(s).unwrap().actions.contains(&TileAction::SpotifyPlay)
    });
    assert!(rt.find("mini-toggle").is_some() && rt.find("widget-NowPlaying").is_some());
    context(&mut rt, "widget-Weather");
    click(&mut rt, "menu-Taskbar settings");
    assert!(matches!(
        rt.state.shell.popup.as_ref().map(|p| p.kind),
        Some(taskbar::Surface::Settings)
    ));
    capture(&mut rt, out, "TaskbarFlyoutSettings");
    scroll_to(&mut rt, "reorder-AiUsage");
    let (x, y) = rt.find("reorder-Weather").unwrap();
    let (_, to) = rt.find("reorder-AiUsage").unwrap();
    rt.pointer_down(x, y);
    rt.pointer_move(x, to + 8.);
    rt.frame(0.02);
    assert!(rt.state.shell.settings_drag.is_some());
    capture(&mut rt, out, "TaskbarSettingsReorderV25");
    rt.pointer_up(x, to + 8.);
    settle(&mut rt);
    assert_eq!(
        rt.state.prefs.taskbar.layout.left[0][0],
        taskbar::TaskbarModule::AiUsage
    );
    scroll_to(&mut rt, "enable-AiUsage");
    click(&mut rt, "enable-AiUsage");
    settle(&mut rt);
    assert!(rt.find("widget-AiUsage").is_none());
    scroll_to(&mut rt, "select-Pill style");
    click(&mut rt, "select-Pill style");
    settle(&mut rt);
    click(&mut rt, "choose-Separate pills");
    scroll_to(&mut rt, "select-Show windows on");
    click(&mut rt, "select-Show windows on");
    settle(&mut rt);
    click(&mut rt, "choose-Active monitor only");
    assert!(rt.state.prefs.taskbar.layout.grouping_mode() == taskbar::PillGrouping::Separate);
    assert_eq!(
        rt.state.prefs.taskbar.taskbar_monitor_mode,
        taskbar::TaskbarMonitorMode::ActiveMonitorOnly
    );
    assert_eq!(Prefs::load(Some(path)).taskbar, rt.state.prefs.taskbar);
    assert!(rt.state.workers.is_none() && !rt.state.interactive);
}
#[test]
fn v16_widget_and_scrollbar_input() {
    let dir = std::env::temp_dir().join(adapters::store::new_id().unwrap());
    std::fs::create_dir(&dir).unwrap();
    v16_scenes(&dir);
    std::fs::remove_dir_all(dir).unwrap();
}

fn v17_scenes(out: &Path) {
    let mut rt = taskbar_fixture(out.join("right.json"), 540.);
    let hover = format!("task-{}", rt.state.apps[3].key);
    let (x, y) = rt.find(&hover).unwrap();
    let rect = |key: &str| {
        rt.elements()
            .into_iter()
            .find(|e| !e.exiting && e.key.as_deref() == Some(key))
            .unwrap()
            .rect
    };
    let [start_x, start_y, sw, sh] = rect("task-start");
    let [left, top, w, h] = rect(&hover);
    assert_eq!((sw, sh, w, h), (40., 40., 40., 40.));
    assert_eq!((left - start_x, top - start_y), (88., 0.));
    rt.pointer_move(x, y);
    capture(&mut rt, out, "TaskbarCenterPolishLight");
    click(&mut rt, "quick");
    capture(&mut rt, out, "TaskbarFlyoutQuickSettings");
    click(&mut rt, "dark");
    assert!(rt.state.prefs.dark);
    rt.pointer_move(200., 120.);
    capture(&mut rt, out, "TaskbarFlyoutQuickSettingsDark");
    click(&mut rt, "dark");
    click(&mut rt, "output");
    capture(&mut rt, out, "TaskbarSoundOutput");
    click(&mut rt, "choice-1");
    assert!(rt.state.shell.right.controls.outputs[1].selected);
    click(&mut rt, "output-back");
    let (x, y) = rt.find("brightness").unwrap();
    rt.pointer_down(x, y);
    rt.pointer_move(x + 26., y);
    rt.frame(0.02);
    rt.pointer_up(x + 26., y);
    settle(&mut rt);
    assert!((62..=65).contains(&rt.state.shell.right.brightness.unwrap()));
    click(&mut rt, "mute");
    assert!(rt.state.shell.right.controls.muted);
    click(&mut rt, "mute");
    let (x, y) = rt.find("volume").unwrap();
    rt.pointer_down(x, y);
    rt.pointer_move(x - 48., y);
    rt.frame(0.02);
    rt.pointer_up(x - 48., y);
    settle(&mut rt);
    assert!((23..=26).contains(&rt.state.shell.right.controls.volume.unwrap()));
    click(&mut rt, "keyboard");
    click(&mut rt, "choice-1");
    assert!(rt.state.shell.right.controls.layouts[1].selected);
    click(&mut rt, "keyboard");
    click(&mut rt, "choice-0");
    click(&mut rt, "calendar");
    capture(&mut rt, out, "TaskbarFlyoutCalendar");
    capture(&mut rt, out, "TaskbarCalendarWin11");
    assert!(rt.find("agenda").is_some() && rt.find("clear-all").is_none());
    click(&mut rt, "next-month");
    click(&mut rt, "day-2027-1-12");
    assert_eq!(
        rt.state.shell.right.selected,
        Some(taskbar::right::Day(2027, 1, 12))
    );
    click(&mut rt, "prev-month");
    click(&mut rt, "today");
    assert_eq!(rt.state.shell.right.selected, None);
    click(&mut rt, "notifications");
    let (x, y) = rt.find("dismiss-0").unwrap();
    rt.pointer_move(x - 60., y);
    capture(&mut rt, out, "TaskbarFlyoutNotifications");
    rt.update(|s, _| {
        s.shell.right.grouped_fixture();
        let mut card = phone_card::synthetic();
        card.recent[2].title = "Messages".into();
        card.recent[2].preview = Some(phone_card::NotificationPreview {
            heading: "Studio".into(),
            body: "See you at ten.".into(),
            time: "20:21".into(),
            counter: String::new(),
        });
        s.phone.card = Some(card.into());
    });
    capture(&mut rt, out, "TaskbarNotificationsWin11");
    let first = rt.state.notices()[0].id;
    let (x, y) = rt.find("notice-Toast(42)").unwrap();
    rt.pointer_down(x, y);
    rt.pointer_move(x + 100., y + 3.);
    rt.frame(0.02);
    assert_eq!(rt.state.shell.right.notice_offset(first).0, 100.);
    capture(&mut rt, out, "TaskbarNotificationSwiping");
    rt.pointer_up(x + 100., y + 3.);
    settle(&mut rt);
    assert_eq!(rt.find("notice-Toast(42)"), Some((x, y)));
    assert_eq!(rt.state.shell.right.notice_offset(first), (0., 1.));
    let (x, y) = rt.find("notification-list-scrollbar").unwrap();
    rt.pointer_move(x, y);
    settle(&mut rt);
    assert!(
        rt.elements()
            .iter()
            .any(|e| e.key.as_deref() == Some("scroll-thumb") && e.rect[2] == 6.)
    );
    assert!(rt.find("dismiss-1").is_none());
    click(&mut rt, "expand-0");
    settle(&mut rt);
    assert!(rt.find("dismiss-1").is_some());
    let (x, y) = rt.find("notice-Toast(50)").unwrap();
    rt.pointer_down(x, y);
    rt.pointer_move(x + 9., y - 40.);
    rt.frame(0.02);
    rt.pointer_up(x + 9., y - 40.);
    settle(&mut rt);
    assert!(rt.state.shell.right.scrollbar.offset_y() > 0.);
    rt.update(|_, tx| tx.scroll_to_instant("notification-list", 0., 0.));
    settle(&mut rt);
    let swipe = |rt: &mut Harness, key: &str| {
        let (x, y) = rt.find(key).unwrap();
        rt.pointer_down(x, y);
        rt.pointer_move(x + 112., y);
        rt.frame(0.02);
        rt.pointer_up(x + 112., y);
        settle(rt);
        assert!(rt.find(key).is_none());
    };
    swipe(&mut rt, "notice-Toast(50)");
    assert_eq!(rt.state.notices()[0].id, first);
    click(&mut rt, "expand-0");
    settle(&mut rt);
    assert!(rt.find("dismiss-1").is_none());
    swipe(&mut rt, "notice-Toast(42)");
    assert!(rt.find("notice-Toast(51)").is_some());
    assert!(rt.find("prev-month").is_none() && rt.find("clear-all").is_some());
    click(&mut rt, "overflow");
    capture(&mut rt, out, "TaskbarFlyoutOverflow");
    click(&mut rt, "tray-0");
    assert!(rt.state.shell.popup.is_none());
    click(&mut rt, "quick");
    click(&mut rt, "dnd");
    click(&mut rt, "notifications");
    assert!(rt.state.shell.right.dnd);
    click(&mut rt, "notify-dnd");
    assert!(!rt.state.shell.right.dnd);
    let count = rt.state.notices().len();
    click(&mut rt, "dismiss-0");
    assert_eq!(rt.state.notices().len() + 1, count);
    click(&mut rt, "clear-all");
    assert!(rt.state.notices().is_empty());
    // Let the shared scene finish shrinking from the maximum panel height.
    settle(&mut rt);
    capture(&mut rt, out, "TaskbarNotificationsEmptyCompact");
    let [_, top, _, h] = shell_rect(&rt, "task-flyout");
    assert_eq!(h, 148.);
    assert_eq!(top + h, shell_rect(&rt, "taskbar")[1] - 4.);
    assert!(rt.find("notification-list-scrollbar").is_none());
    assert!(rt.state.private_test && !rt.state.interactive && rt.state.workers.is_none());
}
#[test]
fn taskbar_right_rendered_interactions() {
    let dir = std::env::temp_dir().join(adapters::store::new_id().unwrap());
    std::fs::create_dir(&dir).unwrap();
    v17_scenes(&dir);
    std::fs::remove_dir_all(dir).unwrap();
}

fn v18_scenes(out: &Path) {
    use taskbar::{ModuleVisibility, Section, TaskbarModule::*};
    let path = out.join("modular-bar.json");
    let mut rt = taskbar_fixture(path.clone(), 768.);
    rt.update(|s, _| {
        let c = &mut s.shell.right.controls;
        c.layouts.swap(0, 1);
        c.layouts[0].selected = true;
        c.layouts[1].selected = false;
        c.touch = true;
        c.pen = true;
    });
    settle(&mut rt);
    context(&mut rt, "calendar");
    click(&mut rt, "clock-1");
    assert!(!rt.state.prefs.taskbar.clock.show_year);
    click(&mut rt, "menu-Taskbar settings");
    settle(&mut rt);
    scroll_to(&mut rt, "visibility-Phone");
    click(&mut rt, "visibility-Phone");
    click(&mut rt, "show-Primary monitor only");
    assert_eq!(
        rt.state.prefs.taskbar.module_visibility[&Phone],
        ModuleVisibility::PrimaryOnly
    );
    click(&mut rt, "menu-Back");
    rt.pointer_move(210., 110.);
    capture(&mut rt, out, "TaskbarSettingsModular");
    click(&mut rt, "edit-layout");
    settle(&mut rt);
    assert!(rt.state.shell.edit_mode);
    let (x, y) = rt.find("drag-Clock").unwrap();
    let (to, _) = rt.find("drag-Apps").unwrap();
    rt.pointer_down(x, y);
    rt.pointer_move(to + 90., y);
    rt.frame(0.02);
    assert_eq!(
        rt.state
            .shell
            .drop_target
            .map(|d| (d.monitor, d.module, d.section, d.slot.unwrap())),
        Some((1, Clock, Section::Center, 1))
    );
    capture(&mut rt, out, "TaskbarEditMode");
    rt.pointer_up(to + 90., y);
    settle(&mut rt);
    assert_eq!(rt.state.prefs.taskbar.layout.center, [vec![Apps, Clock]]);
    context(&mut rt, "drag-AiUsage");
    click(&mut rt, "menu-Move to Right");
    settle(&mut rt);
    assert_eq!(
        rt.state
            .prefs
            .taskbar
            .layout
            .right
            .last()
            .and_then(|a| a.last()),
        Some(&AiUsage)
    );
    click(&mut rt, "edit-done");
    context(&mut rt, "calendar");
    click(&mut rt, "clock-0");
    assert_eq!(Prefs::load(Some(path)).taskbar, rt.state.prefs.taskbar);
    click(&mut rt, "menu-Edit taskbar");
    key(&mut rt, Key::Escape);
    assert!(!rt.state.shell.edit_mode);
    capture(&mut rt, out, "TaskbarRearrangedLayout");
    context(&mut rt, "task-start");
    click(&mut rt, "menu-Edit taskbar");
    context(&mut rt, "drag-Phone");
    click(&mut rt, "menu-Split into own pill");
    settle(&mut rt);
    assert_eq!(
        rt.state.prefs.taskbar.layout.right.last(),
        Some(&vec![Phone])
    );
    click(&mut rt, "edit-done");
    capture(&mut rt, out, "TaskbarComposablePillsV25");
    context(&mut rt, "task-start");
    click(&mut rt, "menu-Edit taskbar");
    context(&mut rt, "drag-Phone");
    click(&mut rt, "menu-Merge with left pill");
    settle(&mut rt);
    assert_eq!(rt.state.prefs.taskbar.layout.right.len(), 1);
    click(&mut rt, "edit-done");
    rt.update(|s, _| {
        s.prefs.taskbar.reset_layout();
        s.prefs.taskbar.clock.show_seconds = false;
    });
    capture(&mut rt, out, "TaskbarCompactClockNoYear");
    click(&mut rt, "keyboard");
    capture(&mut rt, out, "TaskbarFlyoutInputWin11");
    click(&mut rt, "choice-1");
    assert_eq!(
        rt.state
            .shell
            .right
            .controls
            .layouts
            .iter()
            .find(|l| l.selected)
            .unwrap()
            .metadata()
            .0,
        "ENG"
    );
    assert!(!rt.state.interactive && rt.state.workers.is_none());
}
#[test]
fn modular_taskbar_rendered_controls() {
    let dir = std::env::temp_dir().join(adapters::store::new_id().unwrap());
    std::fs::create_dir(&dir).unwrap();
    v18_scenes(&dir);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn empty_zone_drop_and_module_menu_visibility() {
    use taskbar::{Section, TaskbarModule::*};
    let dir = std::env::temp_dir().join(adapters::store::new_id().unwrap());
    std::fs::create_dir(&dir).unwrap();
    let mut rt = taskbar_fixture(dir.join("bar.json"), 720.);
    context(&mut rt, "task-start");
    click(&mut rt, "menu-Edit taskbar");
    context(&mut rt, "drag-Apps");
    click(&mut rt, "menu-Hide module");
    settle(&mut rt);
    assert!(rt.state.prefs.taskbar.layout.center.is_empty());
    let (x, y) = rt.find("drag-Weather").unwrap();
    rt.pointer_down(x, y);
    rt.pointer_move(680., y);
    rt.frame(0.02);
    assert_eq!(
        rt.state
            .shell
            .drop_target
            .map(|d| (d.monitor, d.module, d.section, d.slot.unwrap())),
        Some((1, Weather, Section::Center, 0))
    );
    rt.pointer_up(680., y);
    settle(&mut rt);
    assert_eq!(rt.state.prefs.taskbar.layout.center, [vec![Weather]]);
    context(&mut rt, "drag-Weather");
    click(&mut rt, "menu-Show on");
    click(&mut rt, "monitor-0");
    settle(&mut rt);
    assert!(rt.find("drag-Weather").is_none());
    click(&mut rt, "show-All monitors");
    click(&mut rt, "menu-Back");
    click(&mut rt, "menu-Reset default layout");
    settle(&mut rt);
    assert_eq!(
        rt.state.prefs.taskbar.layout,
        taskbar::TaskbarLayout::default()
    );
    assert!(rt.find("drag-Apps").is_some() && rt.find("drag-Weather").is_some());
    std::fs::remove_dir_all(dir).unwrap();
}

fn v19_scenes(out: &Path) {
    use taskbar::right::TrayItem;
    let path = out.join("tray-settings.json");
    let mut rt = taskbar_fixture(path.clone(), 768.);
    rt.update(|s, _| {
        let r = &mut s.shell.right;
        r.controls.layouts[0].selected = false;
        r.controls.layouts[1].selected = true;
        r.tray = vec![
            TrayItem::new("Windows Update pending", false),
            TrayItem::new("Microphone in use", false),
        ];
        for (name, stock) in [
            ("OneDrive", 201),
            ("Bitwarden", 202),
            ("Windows Security", 81),
            ("Studio", 71),
            ("Teams", 96),
            ("Photos", 72),
            ("Camera", 100),
            ("Drive", 8),
            ("Files", 3),
            ("Notebook", 57),
        ] {
            let b = fixture_icon(stock);
            let mut item = TrayItem::new(name, stock == 201);
            item.icon = Some(Pixels::from_rgba(
                24,
                24,
                rune::downsample_rgba(64, 64, &b.rgba, 24, 24).unwrap(),
            ));
            r.tray.push(item);
        }
        s.prefs.taskbar.set_promoted("bitwarden", true);
        s.prefs.taskbar.set_promoted("studio", false);
    });
    capture(&mut rt, out, "TaskbarPromotedTrayLight");
    click(&mut rt, "keyboard");
    capture(&mut rt, out, "TaskbarInputCleanRightPill");
    click(&mut rt, "keyboard");
    rt.update(|s, _| s.prefs.dark = true);
    capture(&mut rt, out, "TaskbarPromotedTrayDark");
    rt.update(|s, _| s.prefs.dark = false);
    click(&mut rt, "overflow");
    rt.pointer_move(220., 120.);
    capture(&mut rt, out, "TaskbarOverflowDraggable");
    let (x, y) = rt.find("tray-studio").unwrap();
    let (to, bar) = rt.find("overflow").unwrap();
    rt.pointer_down(x, y);
    rt.pointer_move(to, bar);
    rt.frame(0.02);
    assert_eq!(rt.state.shell.right.tray_drop, Some((1, true)));
    rt.pointer_up(to, bar);
    settle(&mut rt);
    assert!(
        rt.state
            .prefs
            .taskbar
            .tray_promoted
            .iter()
            .any(|k| k == "studio")
    );
    assert!(rt.state.prefs.taskbar.tray_demoted.is_empty());
    let (x, y) = rt.find("tray-microphone").unwrap();
    let (to, _) = rt.find("overflow").unwrap();
    rt.pointer_down(x, y);
    rt.pointer_move(to, y);
    rt.frame(0.02);
    assert_eq!(rt.state.shell.right.tray_drop, Some((1, false)));
    rt.pointer_up(to, y);
    settle(&mut rt);
    assert_eq!(rt.state.prefs.taskbar.tray_demoted, ["microphone"]);
    assert!(rt.find("tray-microphone").is_none());
    click(&mut rt, "overflow");
    context(&mut rt, "tray-microphone");
    click(&mut rt, "tray-action-Pin to taskbar");
    settle(&mut rt);
    context(&mut rt, "tray-studio");
    click(&mut rt, "tray-action-Move to hidden icons");
    settle(&mut rt);
    assert_eq!(rt.state.prefs.taskbar.tray_demoted, ["studio"]);
    context(&mut rt, "widget-Weather");
    click(&mut rt, "menu-Taskbar settings");
    settle(&mut rt);
    let [_, top, _, height] = rt
        .elements()
        .into_iter()
        .find(|e| !e.exiting && e.key.as_deref() == Some("task-flyout"))
        .unwrap()
        .rect;
    assert!(top >= 0. && top + height <= 768. - 54.);
    capture(&mut rt, out, "TaskbarSettingsV19");
    assert!(rt.state.prefs.taskbar.quick_settings_native && rt.state.prefs.taskbar.systray_native);
    capture(&mut rt, out, "TaskbarSettingsV20_2");
    assert!(rt.state.prefs.taskbar.replace_shell);
    capture(&mut rt, out, "TaskbarSettingsV21");
    click(&mut rt, "replace-shell");
    assert!(!rt.state.prefs.taskbar.replace_shell);
    assert!(!Prefs::load(Some(path.clone())).taskbar.replace_shell);
    click(&mut rt, "replace-shell");
    assert!(rt.state.prefs.taskbar.replace_shell);
    scroll_to(&mut rt, "select-Systray overflow");
    click(&mut rt, "select-Systray overflow");
    settle(&mut rt);
    click(&mut rt, "provider-1-1");
    assert!(!rt.state.prefs.taskbar.systray_native);
    click(&mut rt, "reset-layout");
    assert!(rt.state.prefs.taskbar.systray_native);
    scroll_to(&mut rt, "select-Quick settings");
    click(&mut rt, "select-Quick settings");
    settle(&mut rt);
    click(&mut rt, "provider-0-1");
    scroll_to(&mut rt, "select-Systray overflow");
    click(&mut rt, "select-Systray overflow");
    settle(&mut rt);
    click(&mut rt, "provider-1-1");
    scroll_to(&mut rt, "select-Input switcher");
    click(&mut rt, "select-Input switcher");
    settle(&mut rt);
    click(&mut rt, "provider-2-0");
    assert!(rt.state.prefs.taskbar.input_switcher_native);
    click(&mut rt, "keyboard");
    assert!(rt.find("choice-1").is_some());
    assert!(
        !rt.state.prefs.taskbar.quick_settings_native && !rt.state.prefs.taskbar.systray_native
    );
    assert_eq!(Prefs::load(Some(path)).taskbar, rt.state.prefs.taskbar);
    click(&mut rt, "quick");
    assert!(rt.find("mute").is_some());
    click(&mut rt, "overflow");
    click(&mut rt, "windows-tray");
    assert!(rt.find("tray-studio").is_some());
    assert!(rt.state.private_test && !rt.state.interactive && rt.state.workers.is_none());
}

#[test]
fn v19_rendered_tray_and_providers() {
    let dir = std::env::temp_dir().join(adapters::store::new_id().unwrap());
    std::fs::create_dir(&dir).unwrap();
    v19_scenes(&dir);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn compact_drag_pitch_edit_mode_and_reset() {
    use taskbar::TaskbarSize;
    let dir = std::env::temp_dir().join(adapters::store::new_id().unwrap());
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("compact.json");
    let mut rt = taskbar_fixture(path.clone(), 768.);
    context(&mut rt, "task-start");
    click(&mut rt, "menu-Taskbar settings");
    settle(&mut rt);
    scroll_to(&mut rt, "select-Taskbar size");
    click(&mut rt, "select-Taskbar size");
    settle(&mut rt);
    click(&mut rt, "size-Compact");
    settle(&mut rt);
    assert_eq!(
        Prefs::load(Some(path.clone())).taskbar.size,
        TaskbarSize::Compact
    );
    click(&mut rt, "edit-layout");
    settle(&mut rt);
    assert_eq!(shell_rect(&rt, "drag-Apps")[3], 32.);
    assert_eq!(shell_rect(&rt, "edit-done")[3], 28.);
    click(&mut rt, "edit-done");
    settle(&mut rt);
    let key = rt.state.prefs.taskbar.taskbar_pins[0].clone();
    let (x, y) = rt.find(&format!("task-{key}")).unwrap();
    // 55 DIP crosses two compact slots but only one normal slot.
    rt.pointer_down(x, y);
    rt.pointer_move(x + 55., y);
    rt.frame(0.02);
    rt.pointer_up(x + 55., y);
    settle(&mut rt);
    assert_eq!(rt.state.prefs.taskbar.taskbar_pins[2], key);
    context(&mut rt, "task-start");
    click(&mut rt, "menu-Taskbar settings");
    settle(&mut rt);
    click(&mut rt, "reset-layout");
    settle(&mut rt);
    assert_eq!(shell_rect(&rt, "taskbar")[3], 54.);
    assert_eq!(Prefs::load(Some(path)).taskbar.size, TaskbarSize::Normal);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
#[ignore]
fn generate_readme_showcase() {
    use adapters::Status as LiveStatus;
    use board::TileSize::*;
    use serde_json::json;
    use std::sync::Arc;
    use taskbar::TaskbarModule::*;

    let out = std::path::absolute("target/showcase-preview").unwrap();
    let _ = std::fs::remove_dir_all(&out);
    std::fs::create_dir_all(&out).unwrap();
    let dir = out.join("work");
    std::fs::create_dir_all(&dir).unwrap();

    // Extract real icons from installed Windows 11 apps while keeping all names & content 100% synthetic.
    let real_entries: Vec<(Entry, Option<windows::Bitmap>)> = windows::in_apartment(|| {
        let (entries, _, _) = windows::catalog();
        entries
            .into_iter()
            .map(|e| {
                let icon = e.icon();
                (e, icon)
            })
            .collect()
    });
    let find_icon = |needles: &[&str]| -> Option<windows::Bitmap> {
        for needle in needles {
            let n = needle.to_ascii_lowercase();
            if let Some((_, Some(bmp))) = real_entries.iter().find(|(e, b)| {
                b.is_some()
                    && (e.name.to_ascii_lowercase() == n
                        || e.name.to_ascii_lowercase().contains(&n)
                        || e.identity.to_ascii_lowercase().contains(&n))
            }) {
                return Some(windows::Bitmap {
                    w: bmp.w,
                    h: bmp.h,
                    rgba: bmp.rgba.clone(),
                    advertised: bmp.advertised,
                });
            }
        }
        None
    };

    let mut s = State::new(Prefs::load(Some(dir.join("state.json"))), true);
    s.prefs.initialized = true;
    s.collapsed = false;
    s.prefs.show_phone = true;
    s.prefs.window_cols = Some(6);
    s.prefs.window_height = Some(776.);
    s.shell.enabled = true;
    s.system_accent = 0x0078d4;
    s.phone.card = Some(phone_card::synthetic().into());
    s.shell.showcase_acrylic = true;
    // The live tiles show the real date, so the clock above them has to match.
    let [year, month, _, day, hour, minute, ..] = adapters::http::time(catalog::now(), true);
    s.shell.clock = [hour, minute, day, month, year];
    s.shell.right = taskbar::right::Right::fixture();
    s.live.http = Arc::new(FixtureHttp {
        showcase: true,
        ..Default::default()
    });
    s.live.wake = Some(Arc::new(|| {}));

    // Exact requested taskbar pill composition:
    // Left: [Weather], [Phone + AI Usage], [Now Playing]
    // Center: [Apps]
    // Right: [Tray + Input + Quick], [Clock + Notifications]
    s.prefs.taskbar.layout = taskbar::TaskbarLayout {
        left: vec![vec![Weather], vec![Phone, AiUsage], vec![NowPlaying]],
        center: vec![vec![Apps]],
        right: vec![
            vec![Overflow, Input, QuickStatus],
            vec![Clock, Notifications],
        ],
    };

    // Curated non-repetitive app roster with real Windows 11 icons.
    let specs: &[(&str, &str, i32, &[&str], i32, u32)] = &[
        // 0..5: Live-capable apps
        (
            "Weather",
            adapters::WEATHER,
            2,
            &["bingweather", "weather", "počasí"],
            104,
            0x1069b2,
        ),
        ("Spotify", adapters::SPOTIFY, 2, &["spotify"], 71, 0x126951),
        (
            "Outlook",
            adapters::OUTLOOK,
            2,
            &["outlookforwindows", "outlook"],
            96,
            0x0067b9,
        ),
        (
            "Calendar",
            adapters::CALENDAR,
            2,
            &["calendar", "kalendář"],
            55,
            0x404c97,
        ),
        (
            "To-do or not to do",
            "C:\\Fixture\\todo-desktop.exe\n",
            0,
            &["to-do or not to do", "microsoft.todos", "to do"],
            55,
            0x00675b,
        ),
        (
            "Photos",
            adapters::PHOTOS,
            2,
            &["windows.photos", "photos", "fotky"],
            72,
            0x16659e,
        ),
        // 6..17: Distinct everyday Windows apps (no duplicates!)
        (
            "File Explorer",
            "Microsoft.Windows.Explorer",
            2,
            &["microsoft.windows.explorer", "file explorer", "průzkumník"],
            3,
            0xb8860b,
        ),
        (
            "Microsoft Edge",
            "MSEdge",
            2,
            &["msedge", "microsoft edge"],
            13,
            0x0078d4,
        ),
        (
            "Visual Studio Code",
            "Microsoft.VisualStudioCode",
            2,
            &["visual studio code", "vscode"],
            21,
            0x0066b8,
        ),
        (
            "Discord",
            "com.squirrel.Discord.Discord",
            2,
            &["discord"],
            77,
            0x5865f2,
        ),
        (
            "Microsoft Teams",
            "MSTeams_8wekyb3d8bbwe!MSTeams",
            2,
            &["msteams", "microsoft teams"],
            17,
            0x4b53bc,
        ),
        (
            "Terminal",
            "Microsoft.WindowsTerminal_8wekyb3d8bbwe!App",
            2,
            &["windowsterminal", "terminal"],
            27,
            0x2b2b2b,
        ),
        (
            "Calculator",
            "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App",
            2,
            &["windowscalculator", "calculator", "kalkulačka"],
            15,
            0x2b579a,
        ),
        (
            "Settings",
            "windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel",
            2,
            &["immersivecontrolpanel", "settings", "nastavení"],
            21,
            0x3b6ea5,
        ),
        (
            "Paint",
            "Microsoft.Paint_8wekyb3d8bbwe!App",
            2,
            &["microsoft.paint", "paint", "malování"],
            70,
            0x107c41,
        ),
        (
            "Snipping Tool",
            "Microsoft.ScreenSketch_8wekyb3d8bbwe!App",
            2,
            &["screensketch", "snipping", "výstřižky"],
            74,
            0x6b3fa0,
        ),
        (
            "Notepad",
            "Microsoft.WindowsNotepad_8wekyb3d8bbwe!App",
            2,
            &["windowsnotepad", "notepad", "poznámkový"],
            1,
            0x0b6a9e,
        ),
        (
            "Microsoft Store",
            "Microsoft.WindowsStore_8wekyb3d8bbwe!App",
            2,
            &["windowsstore", "microsoft store"],
            14,
            0x0067b8,
        ),
        (
            "Clock",
            "Microsoft.WindowsAlarms_8wekyb3d8bbwe!App",
            2,
            &["windowsalarms", "clock", "hodiny"],
            16,
            0x2f5f98,
        ),
        (
            "Camera",
            "Microsoft.WindowsCamera_8wekyb3d8bbwe!App",
            2,
            &["windowscamera", "camera", "kamera"],
            74,
            0x2a6d82,
        ),
    ];

    for &(name, identity, kind, needles, stock, fallback_color) in specs {
        let mut a = App::new(Entry {
            aliases: vec![],
            kind,
            name: name.into(),
            identity: identity.into(),
            path: identity.into(),
        });
        if let Some(bmp) = find_icon(needles) {
            a.set_icon(bmp);
            // Keep rich Metro colors for live tiles & dark icons.
            if matches!(
                name,
                "Weather" | "Spotify" | "Outlook" | "Calendar" | "To-do or not to do" | "Photos"
            ) {
                a.color = fallback_color;
            }
        } else {
            sample_icon(&mut a, stock);
            a.color = fallback_color;
        }
        s.apps.push(a);
    }

    // Configure synthetic live tile grants for Weather, Spotify, Outlook Mail, Calendar, To-Do, Photos.
    let mut bindings = vec![];
    for (provider, app) in ["Weather", "Spotify", "Mail", "Calendar", "ToDo", "Photos"]
        .into_iter()
        .zip(&s.apps)
    {
        let key = adapters::store::new_id().unwrap();
        let grant = match provider {
            "Weather" => {
                json!({"provider":provider,"city":{"name":"Prague","latitude":50.08,"longitude":14.42}})
            }
            "Photos" => {
                let photos = dir.join("landscapes");
                std::fs::create_dir_all(&photos).unwrap();
                for i in [0, 1] {
                    let landscape = image::RgbaImage::from_fn(480, 240, |x, y| {
                        let (u, v) = (x as f32 / 480., y as f32 / 240.);
                        image::Rgba(if v > 0.82 + 0.07 * (u * 11.).sin() - u * 0.1 {
                            [16, 41, 70, 255]
                        } else if v > 0.69 + 0.07 * (u * 16.).cos() {
                            [39, 90, 120, 255]
                        } else if v > 0.53 + 0.11 * (u * 13.).sin() + 0.02 * (u * 90.).sin() {
                            [90, 128, 154, 255]
                        } else if (u - 0.66).powi(2) * 4. + (v - 0.32).powi(2) < 0.013 {
                            [255, 245, 206, 255]
                        } else {
                            [
                                (113. + v * 240.) as u8,
                                (175. + v * 45.) as u8,
                                (226. - v * 106.) as u8,
                                255,
                            ]
                        })
                    });
                    landscape
                        .save(photos.join(format!("hills-{i}.png")))
                        .unwrap();
                }
                adapters::photos::fixture(&photos)
            }
            "ToDo" => {
                let file = dir.join("tasks.json");
                let now = catalog::now();
                let tasks: Vec<_> = [
                    "Order art paper",
                    "Return library books",
                    "Book train tickets",
                    "Water the plants",
                    "Pick up prints",
                ]
                .into_iter()
                .zip([-9, -1, 0, 1, 6])
                .map(|(title, delta)| {
                    let [y, m, _, d, ..] =
                        adapters::http::time(now.checked_add_signed(delta * 86400).unwrap(), true);
                    json!({"title":title,"due_label":format!("{y:04}-{m:02}-{d:02}"),"overdue":delta<0})
                })
                .collect();
                std::fs::write(
                    &file,
                    json!({"schema":"windowsill.todo-summary.v1","generated_at":now,"views":[{"id":"my_day","label":"My Day","open_count":5,"overdue_count":2,"upcoming":tasks}]})
                        .to_string(),
                )
                .unwrap();
                json!({"provider":provider,"path":file,"view_id":"my_day","show_titles":true})
            }
            _ => json!({
                "provider": provider,
                "category": "Personal",
                "account": app.key,
                "access": match provider {
                    "Spotify" => "demo-music",
                    "Mail" => "demo-personal",
                    _ => "demo-calendar",
                },
                "expires": catalog::now() + 3600,
                "titles": true
            }),
        };
        s.live.store.put(&key, grant).unwrap();
        bindings.push(match provider {
            "Weather" => board::AdapterBinding::Weather(key),
            "Spotify" => board::AdapterBinding::Spotify(key),
            "Mail" => board::AdapterBinding::Mail(key),
            "Calendar" => board::AdapterBinding::Calendar(key),
            "ToDo" => board::AdapterBinding::ToDo(key),
            _ => board::AdapterBinding::Photos(key),
        });
    }

    // Build a flush 12x6 Start board mixing Large, Wide, Medium, Small tiles & Folders — zero repeats!
    let mut live_ids = vec![];
    let mut order = 0usize;
    let mut add_tile = |s: &mut State,
                        idx: usize,
                        size: TileSize,
                        x: u16,
                        y: u16,
                        adapter: Option<board::AdapterBinding>| {
        let mut tile = AppTile::plain(s.apps[idx].key.clone(), order);
        tile.instance_id = format!("hero-{order}");
        tile.size = size;
        tile.anchor = (x, y);
        tile.badge_mode = BadgeMode::Count;
        if let Some(binding) = adapter {
            tile.adapter = binding;
            live_ids.push(tile.instance_id.clone());
        }
        order += 1;
        s.prefs.first_items_mut().push(BoardItem::App(tile));
    };

    // Row 0..4: To-Do Large (4x4), Outlook Medium (2x2), Weather Medium (2x2), Spotify Wide (4x2)
    //           Calendar Wide (4x2), Photos Medium (2x2), 4 Small tiles (Discord, Terminal, Calculator, Settings)
    add_tile(&mut s, 4, Large, 0, 0, Some(bindings[4].clone()));
    add_tile(&mut s, 2, Medium, 4, 0, Some(bindings[2].clone()));
    add_tile(&mut s, 0, Medium, 6, 0, Some(bindings[0].clone()));
    add_tile(&mut s, 1, Wide, 8, 0, Some(bindings[1].clone()));
    add_tile(&mut s, 3, Wide, 4, 2, Some(bindings[3].clone()));
    add_tile(&mut s, 5, Medium, 8, 2, Some(bindings[5].clone()));
    add_tile(&mut s, 9, Small, 10, 2, None); // Discord
    add_tile(&mut s, 11, Small, 11, 2, None); // Terminal
    add_tile(&mut s, 12, Small, 10, 3, None); // Calculator
    add_tile(&mut s, 13, Small, 11, 3, None); // Settings
    // Row 4..6: Edge, File Explorer, VS Code, Teams + 2 Folders ("Creative", "Utilities")
    add_tile(&mut s, 7, Medium, 0, 4, None);
    add_tile(&mut s, 6, Medium, 2, 4, None);
    add_tile(&mut s, 8, Medium, 4, 4, None);
    add_tile(&mut s, 10, Medium, 6, 4, None);

    let make_folder =
        |label: &str, id: &str, x: u16, y: u16, ord: usize, children: &[usize], apps: &[App]| {
            BoardItem::Folder(board::FolderTile {
                color: board::FolderColor::Default,
                layout: board::Placement {
                    size: Medium,
                    order: ord,
                    anchor: (x, y),
                    instance_id: id.into(),
                },
                label: label.into(),
                children: children
                    .iter()
                    .enumerate()
                    .map(|(ci, &idx)| {
                        let mut c = AppTile::plain(apps[idx].key.clone(), ci);
                        c.instance_id = format!("{id}-c{ci}");
                        c
                    })
                    .collect(),
                last_focused_child: None,
            })
        };
    let f1 = make_folder(
        "Creative",
        "hero-folder-1",
        8,
        4,
        order,
        &[14, 15, 19, 18],
        &s.apps,
    );
    order += 1;
    let f2 = make_folder(
        "Utilities",
        "hero-folder-2",
        10,
        4,
        order,
        &[16, 17, 12, 13],
        &s.apps,
    );
    s.prefs.first_items_mut().push(f1);
    s.prefs.first_items_mut().push(f2);

    // Recent apps row
    for idx in [8, 6, 7] {
        let key = s.apps[idx].key.clone();
        s.prefs.opened(&key);
    }

    // Center taskbar pins (real Windows 11 icons, distinct & balanced)
    s.prefs.taskbar.taskbar_pins = [6, 7, 2, 9, 10, 1, 8, 11]
        .into_iter()
        .map(|i| s.apps[i].key.clone())
        .collect();
    for (hwnd, idx, title, fg) in [
        (1, 6, "File Explorer", false),
        (2, 7, "Microsoft Edge", true),
        (3, 2, "Outlook", false),
        (4, 9, "Discord", false),
        (5, 1, "Spotify", false),
        (6, 8, "Visual Studio Code", false),
        (7, 11, "Windows Terminal", false),
    ] {
        s.shell.windows.push(taskbar::Window {
            hwnd,
            pid: hwnd as u32,
            title: title.into(),
            aumid: Some(s.apps[idx].source.identity.clone()),
            monitor_id: 1,
            is_foreground: fg,
            ..Default::default()
        });
    }

    // Canonical Windows notification badges on taskbar & Start tiles (Outlook=3, Terminal=2, Teams=1, Discord=Dot)
    s.shell.right.app_badges.insert(
        adapters::OUTLOOK.to_ascii_lowercase(),
        attention::Mark::Count(3),
    );
    s.shell.right.app_badges.insert(
        "microsoft.windowsterminal_8wekyb3d8bbwe!app".into(),
        attention::Mark::Count(2),
    );
    s.shell.right.app_badges.insert(
        "msteams_8wekyb3d8bbwe!msteams".into(),
        attention::Mark::Count(1),
    );
    s.shell
        .right
        .app_badges
        .insert("com.squirrel.discord.discord".into(), attention::Mark::Dot);

    assert!(s.prefs.prepare(&s.apps));
    s.loading = false;
    s.live.fake = Some(adapters::spotify::Fake::playing(record_sleeve()));

    let mut spec = spec();
    spec.view = shell_scene;
    spec.min_size = None;
    let mut rt = spec
        .with_state(s)
        .headless_runtime((1440., 860.), Env::new(false, 1.5));
    settle(&mut rt);

    let save_png = |rt: &mut Harness, name: &str| {
        settle(rt);
        let im = rt.capture_subtree_pixels("workspace").unwrap();
        let (w, h) = im.size();
        image::save_buffer(
            out.join(format!("{name}.png")),
            &im.rgba(),
            w,
            h,
            image::ColorType::Rgba8,
        )
        .unwrap();
    };

    // Showcase concentric multi-limit rings on Hero Light & Dark and the updated AI Usage flyout!
    rt.update(|s, _| s.prefs.taskbar.ai_pill_style = taskbar::AiPillStyle::ConcentricRings);

    // Open Start so all 6 live tiles subscribe and populate Weather + Music pills!
    click(&mut rt, "task-start");
    wait_live(&mut rt, |s| {
        live_ids.iter().all(|id| {
            s.live
                .view(s.prefs.app(id).unwrap())
                .is_some_and(|v| v.status == LiveStatus::Active)
        }) && live_ids.iter().any(|id| {
            matches!(
                s.live.view(s.prefs.app(id).unwrap()).map(|v| &v.payload),
                Some(adapters::LivePayload::Spotify { saved: Some(_), .. })
            )
        })
    });
    rt.pointer_move(20., 20.);
    save_png(&mut rt, "HeroLight");

    rt.update(|s, _| s.prefs.dark = true);
    save_png(&mut rt, "HeroDark");

    // Updated Native Fluent AI Usage flyout (Dark mode): concentric Multi rings + Single ring selector preview
    rt.update(|s, _| {
        s.prefs.dark = true;
        s.shell.open = None;
        s.shell.clock = [1, 5, 16, 12, 2026];
    });
    settle(&mut rt);
    click(&mut rt, "widget-AiUsage");
    rt.pointer_move(20., 20.);
    save_png(&mut rt, "AiUsageDark");

    usage_view(&mut rt, "usage-Rings");
    rt.pointer_move(20., 20.);
    save_png(&mut rt, "AiUsageSingleDark");
    usage_view(&mut rt, "usage-Multi");

    // Calendar, Notifications & Taskbar Settings (Dark mode) with the same real-icon taskbar!
    rt.update(|s, _| {
        s.prefs.dark = true;
        s.shell.dismiss();
        s.shell.clock = [14, 38, 16, 12, 2026];
    });
    settle(&mut rt);
    click(&mut rt, "calendar");
    rt.pointer_move(20., 20.);
    save_png(&mut rt, "CalendarDark");

    click(&mut rt, "notifications");
    rt.pointer_move(20., 20.);
    save_png(&mut rt, "NotificationsDark");

    context(&mut rt, "task-start");
    click(&mut rt, "menu-Taskbar settings");
    rt.pointer_move(20., 20.);
    save_png(&mut rt, "SettingsDark");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn start_search_resets_when_menu_closes() {
    let mut s = State::new(Prefs::default(), true);
    s.shell.enabled = true;
    let mut spec = spec();
    spec.view = shell_scene;
    spec.min_size = None;
    let mut rt = spec
        .with_state(s)
        .headless_runtime((1440., 860.), Env::new(false, 1.));
    settle(&mut rt);

    click(&mut rt, "task-start");
    settle(&mut rt);
    assert!(rt.state.shell.open.is_some());

    // Type a search query inside Start
    rt.update(|s, tx| {
        s.field.insert("note");
        s.refresh(tx);
    });
    settle(&mut rt);
    assert_eq!(rt.state.query(), "note");
    assert!(rt.state.searching());

    // Close Start via the Start button -> search resets back to Start menu home
    click(&mut rt, "task-start");
    settle(&mut rt);
    assert!(rt.state.shell.open.is_none());
    assert!(rt.state.query().is_empty());
    assert!(!rt.state.searching());
    assert!(rt.state.matches.is_empty());

    // Reopen Start and verify it shows Start home, then close via hide_start() (blur/launch)
    click(&mut rt, "task-start");
    settle(&mut rt);
    assert!(rt.state.query().is_empty());
    rt.update(|s, tx| {
        s.field.insert("mail");
        s.refresh(tx);
    });
    settle(&mut rt);
    assert_eq!(rt.state.query(), "mail");

    rt.update(|s, _| s.shell.hide_start());
    settle(&mut rt);
    assert!(rt.state.shell.open.is_none());
    assert!(rt.state.query().is_empty());
    assert!(!rt.state.searching());
}

#[test]
fn ai_usage_limit_picker_and_concentric_mode() {
    let mut s = State::new(Prefs::default(), true);
    s.shell.enabled = true;
    let mut spec = spec();
    spec.view = shell_scene;
    spec.min_size = None;
    let mut rt = spec
        .with_state(s)
        .headless_runtime((1440., 860.), Env::new(false, 1.));
    settle(&mut rt);

    click(&mut rt, "widget-AiUsage");
    settle(&mut rt);

    // Default style is single ring showing longest limit (Codex Weekly = idx 1)
    assert_eq!(
        rt.state.prefs.taskbar.ai_pill_style,
        taskbar::AiPillStyle::Rings
    );
    assert!(rt.state.prefs.taskbar.ai_usage_selected.is_empty());

    // Pick 5h Session (idx 0) for Codex
    click(&mut rt, "usage-pick-Codex-0");
    settle(&mut rt);
    assert_eq!(
        rt.state
            .prefs
            .taskbar
            .ai_usage_selected
            .get("Codex")
            .map(String::as_str),
        Some("5h Session")
    );

    // Clicking Weekly (longest, idx 1) clears custom override back to default
    click(&mut rt, "usage-pick-Codex-1");
    settle(&mut rt);
    assert!(
        !rt.state
            .prefs
            .taskbar
            .ai_usage_selected
            .contains_key("Codex")
    );

    // Toggle Multi (concentric rings) mode and back to Rings
    usage_view(&mut rt, "usage-Multi");
    settle(&mut rt);
    assert_eq!(
        rt.state.prefs.taskbar.ai_pill_style,
        taskbar::AiPillStyle::ConcentricRings
    );
    usage_view(&mut rt, "usage-Rings");
    settle(&mut rt);
    assert_eq!(
        rt.state.prefs.taskbar.ai_pill_style,
        taskbar::AiPillStyle::Rings
    );
}
