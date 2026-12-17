//! Read only the chosen local summary or the active desktop replica.
use super::*;
use crate::attention::{AttentionKey, AttentionRecord, AttentionState};
use serde_json::json;

const SCHEMA: &str = "windowsill.todo-summary.v1";
const LEGACY_SCHEMA: &str = "fluent-metro.todo-summary.v1";
const TTL: u64 = 15 * 60;
const INTERVAL: Duration = Duration::from_secs(60);

unsafe extern "C" {
    fn fm_pick_todo(path: *mut u16) -> i32;
    fn fm_read_todo(path: *const u16, dest: *mut u8, capacity: u32, identity: *mut [u32; 3])
    -> u32;
}

// Compare civil dates as UTC midnights so local DST days still differ by one.
pub fn due_label(raw: &str, today: &str) -> String {
    let day = |s: &str| {
        (s.len() == 10)
            .then(|| http::timestamp(&format!("{s}T00:00:00Z")))
            .flatten()
    };
    let (Some(d), Some(t)) = (day(raw), day(today)) else {
        return raw.into();
    };
    match d as i64 - t as i64 {
        0 => "Today".into(),
        86400 => "Tomorrow".into(),
        -86400 => "Yesterday".into(),
        _ => {
            let [y, m, _, n, ..] = http::time(d, false);
            let month = [
                "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
            ][m as usize - 1];
            if today[..4] == raw[..4] {
                format!("{month} {n}")
            } else {
                format!("{month} {n}, {y}")
            }
        }
    }
}
#[test]
fn civil_due_dates() {
    for (d, v) in [
        ("2026-12-16", "Today"),
        ("2026-12-17", "Tomorrow"),
        ("2026-12-15", "Yesterday"),
        ("2026-12-07", "Dec 7"),
        ("2027-01-04", "Jan 4, 2027"),
        ("12:00", "12:00"),
    ] {
        assert_eq!(due_label(d, "2026-12-16"), v)
    }
    assert_eq!(due_label("2027-01-01", "2026-12-31"), "Tomorrow")
}
#[derive(Clone)]
pub struct Task {
    pub title: String,
    pub due_label: Option<String>,
    pub overdue: bool,
}
#[derive(Clone)]
pub struct Summary {
    pub(super) file: [u32; 3],
    pub label: String,
    pub open_count: u32,
    pub overdue_count: u32,
    pub upcoming: Vec<Task>,
}
impl Summary {
    pub fn signal(&self, compact: bool) -> String {
        match (self.open_count, compact) {
            (0, true) => "All clear".into(),
            (0, false) => "No open tasks".into(),
            (n, true) => format!("{n} open"),
            (n, false) => format!("{n} open · {} overdue", self.overdue_count),
        }
    }
}
pub(super) struct Export {
    pub(super) generated_at: u64,
    pub(super) views: Vec<(String, Summary)>,
}

fn text(v: &Value, max: usize) -> Option<&str> {
    let s = v.as_str()?;
    (!s.trim().is_empty() && s.chars().count() <= max && !s.chars().any(char::is_control))
        .then_some(s)
}
#[cfg(test)]
fn parse(bytes: &[u8], file: [u32; 3]) -> Option<Export> {
    parse_doc(serde_json::from_slice(bytes).ok()?, file)
}
fn parse_doc(doc: Value, file: [u32; 3]) -> Option<Export> {
    if doc["schema"] != SCHEMA && doc["schema"] != LEGACY_SCHEMA {
        return None;
    }
    let generated_at = doc["generated_at"].as_u64()?;
    let rows = doc["views"].as_array()?;
    if !(1..=32).contains(&rows.len()) {
        return None;
    }
    let mut ids = HashSet::new();
    let mut views = Vec::new();
    for row in rows {
        let id = text(&row["id"], 64)?;
        let label = text(&row["label"], 64)?;
        let open_count = u32::try_from(row["open_count"].as_u64()?).ok()?;
        let overdue_count = u32::try_from(row["overdue_count"].as_u64()?).ok()?;
        let items = row["upcoming"].as_array()?;
        if !ids.insert(id)
            || overdue_count > open_count
            || items.len() > 32
            || items.len() > open_count as usize
        {
            return None;
        }
        let mut upcoming = Vec::new();
        for item in items {
            let due_label = match item.get("due_label") {
                None => None,
                Some(v) => Some(text(v, 48)?.to_owned()),
            };
            upcoming.push(Task {
                title: text(&item["title"], 200)?.to_owned(),
                due_label,
                overdue: item["overdue"].as_bool()?,
            });
        }
        if upcoming.iter().filter(|t| t.overdue).count() > overdue_count as usize {
            return None;
        }
        views.push((
            id.to_owned(),
            Summary {
                file,
                label: label.to_owned(),
                open_count,
                overdue_count,
                upcoming,
            },
        ));
    }
    Some(Export {
        generated_at,
        views,
    })
}

pub(super) fn read(path: &str) -> Option<Export> {
    let (doc, file) = read_json(path)?;
    parse_doc(doc, file)
}
pub(super) fn read_json(path: &str) -> Option<(Value, [u32; 3])> {
    if path.contains('\0') || path.len() > 4 * 32768 {
        return None;
    }
    let wide: Vec<_> = path.encode_utf16().chain([0]).collect();
    let mut bytes = vec![0; 256 * 1024];
    let mut file = [0; 3];
    let len = unsafe {
        fm_read_todo(
            wide.as_ptr(),
            bytes.as_mut_ptr(),
            bytes.len() as u32,
            &mut file,
        )
    };
    Some((
        serde_json::from_slice(bytes.get(..len as usize)?).ok()?,
        file,
    ))
}

// Picker replies carry view identities only. Nothing is granted until a choice.
pub fn choices(path: &str) -> Option<Value> {
    let export = read(path)?;
    let views: Vec<_> = export
        .views
        .into_iter()
        .map(|(id, v)| json!({"id":id,"label":v.label}))
        .collect();
    Some(json!({"path":path, "views":views}))
}
pub fn pick(cancel: &AtomicBool) -> Result<Option<Value>, ()> {
    crate::windows::in_apartment(|| {
        if cancel.load(Ordering::Acquire) {
            return Ok(None);
        }
        let mut wide = vec![0; 32768];
        match unsafe { fm_pick_todo(wide.as_mut_ptr()) } {
            0 => Ok(None),
            1 if cancel.load(Ordering::Acquire) => Ok(None),
            1 => {
                let path =
                    String::from_utf16(wide.split(|c| *c == 0).next().unwrap()).map_err(|_| ())?;
                choices(&path).map(Some).ok_or(())
            }
            _ => Err(()),
        }
    })
}
pub fn grant(selection: &Value, index: usize) -> Option<Value> {
    let id = selection["views"].as_array()?.get(index)?["id"].as_str()?;
    Some(
        json!({"provider":"ToDo", "path":selection["path"].as_str()?, "view_id":id, "show_titles":false}),
    )
}

pub(super) fn fresh(at: u64, now: u64) -> bool {
    at <= now.saturating_add(60) && now.saturating_sub(at) < TTL
}
#[cfg(test)]
fn snapshot(
    key: &AdapterBinding,
    generation: u64,
    grant: Option<Value>,
    limit: usize,
    now: u64,
) -> TileSnapshot {
    project(key, generation, grant, limit, now, None)
}
fn project(
    key: &AdapterBinding,
    generation: u64,
    grant: Option<Value>,
    limit: usize,
    now: u64,
    source: Option<&todo_replica::Source>,
) -> TileSnapshot {
    let mut v = TileSnapshot::empty(
        key,
        generation,
        Status::Error {
            message: "Summary unavailable",
            retry_eligible: true,
        },
    );
    v.actions = vec![TileAction::OpenApp, TileAction::RefreshTile];
    let Some(g) = grant.filter(|g| g["provider"] == "ToDo") else {
        return v;
    };
    let Some(id) = text(&g["view_id"], 64) else {
        return v;
    };
    let automatic = g["path"].is_null();
    let result = if automatic {
        source.and_then(|s| s.read(now))
    } else {
        g["path"].as_str().and_then(read).map(|e| (e, false))
    };
    let Some((export, replica)) = result else {
        if automatic {
            v.status = Status::Inactive;
        }
        return v;
    };
    v.views = export
        .views
        .iter()
        .map(|(key, s)| (key.clone(), s.label.clone()))
        .collect();
    let selected = export
        .views
        .iter()
        .position(|(key, _)| key == id)
        .or_else(|| {
            automatic.then(|| {
                export
                    .views
                    .iter()
                    .position(|(k, _)| k == "my_day")
                    .unwrap_or(0)
            })
        });
    let Some((key, mut summary)) = selected.and_then(|i| export.views.into_iter().nth(i)) else {
        return v;
    };
    v.subject_id = Some(key);
    if !fresh(export.generated_at, now) {
        v.status = Status::Stale;
        return v;
    }
    summary
        .upcoming
        .truncate(if g["show_titles"] == true { limit } else { 0 });
    let age = now.saturating_sub(export.generated_at);
    v.source_time = (!replica).then_some(export.generated_at);
    v.expires_at = v.checked_at + Duration::from_secs(TTL - age);
    v.status = Status::Active;
    v.payload = LivePayload::ToDo(summary);
    v
}
fn state(v: &TileSnapshot) -> AttentionState {
    match &v.payload {
        LivePayload::ToDo(s) if v.status == Status::Active => match s.open_count {
            0 => AttentionState::Clear,
            n => AttentionState::Count(n),
        },
        _ => AttentionState::Unknown,
    }
}
pub(super) fn publish(v: &TileSnapshot, attention: &mut Attention) {
    attention.remove(v.provider, &v.binding_id);
    if let LivePayload::ToDo(s) = &v.payload {
        attention.todo_source(&v.binding_id, s.file);
    }
    if let Some(id) = &v.subject_id {
        attention.publish(
            AttentionKey {
                provider: v.provider.into(),
                binding_id: v.binding_id.clone(),
                subject_id: id.clone(),
            },
            AttentionRecord {
                state: state(v),
                checked_at: v.checked_at,
                expires_at: v.expires_at,
                disclosure_allowed: true,
            },
        );
    }
}
pub(super) fn run(worker: &Worker, store: &store::Store) {
    let limit = worker
        .demand
        .views
        .iter()
        .map(|(_, size)| match size {
            TileSize::Large => 5,
            TileSize::Wide => 2,
            _ => 0,
        })
        .max()
        .unwrap_or(0);
    let mut previous = None;
    let mut force = true;
    let mut expires = None;
    let grant = super::options(store, &worker.key);
    while !worker.cancelled() {
        let auto = grant.as_ref().is_some_and(|g| g["path"].is_null());
        let source = if auto {
            todo_replica::Source::discover(worker.simulated)
        } else {
            None
        };
        let now = crate::catalog::now();
        if force || !auto || previous != source || expires.is_some_and(|at| !fresh(at, now)) {
            if worker.cancelled() {
                break;
            }
            let view = project(
                &worker.key,
                worker.generation,
                grant.clone(),
                limit,
                now,
                source.as_ref(),
            );
            expires = view.source_time;
            // Retry transient failures, but don't reopen an unchanged healthy database.
            previous = if view.status == Status::Active {
                source
            } else {
                None
            };
            worker.publish(Update::Replace(view));
        } else if expires.is_none() {
            worker.publish(Update::Validated(Instant::now()));
        }
        force = match worker.commands.recv_timeout(if auto {
            Duration::from_secs(5)
        } else {
            INTERVAL
        }) {
            Ok(_) => true,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(_) => false,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        attention::Mark,
        board::{BadgeMode, BoardItem, BoardState},
    };
    use std::{fs, path::PathBuf};
    const NOW: u64 = 1765830000;

    fn sample() -> Value {
        json!({"schema":SCHEMA, "generated_at":NOW, "ignored":"not retained",
            "views":[{"id":"today","label":"Today","open_count":3,"overdue_count":1,
                "upcoming":[{"title":"Synthetic drawing","due_label":"14:00","overdue":false,"extra":"not retained"}]},
                {"id":"later","label":"Later","open_count":0,"overdue_count":0,"upcoming":[]}]})
    }
    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(store::new_id().unwrap());
            fs::create_dir(&dir).unwrap();
            let f = Self(dir.join("synthetic.json"));
            f.write(&sample());
            f
        }
        fn path(&self) -> &str {
            self.0.to_str().unwrap()
        }
        fn write(&self, v: &Value) {
            fs::write(&self.0, v.to_string()).unwrap();
        }
        fn grant(&self, i: usize) -> Value {
            grant(&choices(self.path()).unwrap(), i).unwrap()
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
            fs::remove_dir(self.0.parent().unwrap()).unwrap();
        }
    }
    fn tile(id: &str) -> AppTile {
        let mut a = AppTile::plain("0123456789abcdef".into(), 0);
        a.adapter = AdapterBinding::ToDo(id.into());
        a.badge_mode = BadgeMode::Count;
        a
    }
    #[test]
    fn only_desktop_target_is_eligible() {
        let mut entry = Entry {
            aliases: vec![],
            kind: 0,
            name: "Sample".into(),
            path: "Sample.lnk".into(),
            identity: "C:\\Sample\\TODO-DESKTOP.EXE\n--demo".into(),
        };
        for kind in [0, 1] {
            entry.kind = kind;
            assert_eq!(supported(&entry), Some("ToDo"));
        }
        entry.name = "To-do or not to do".into();
        entry.identity = "C:\\Sample\\other.exe\nC:\\Sample\\todo-desktop.exe".into();
        assert_eq!(supported(&entry), None);
        entry.kind = 2;
        entry.identity = "Microsoft.Todos_8wekyb3d8bbwe!App".into();
        entry.path = entry.identity.clone();
        assert!(!supports(&entry, "ToDo"));
        assert!(oauth::scope("ToDo", true).is_err());
    }
    #[test]
    fn projection_titles_and_layout_privacy() {
        let f = Fixture::new();
        let selection = choices(f.path()).unwrap();
        assert_eq!(
            selection["views"],
            json!([{"id":"today","label":"Today"},{"id":"later","label":"Later"}])
        );
        assert!(grant(&selection, 2).is_none());
        let mut g = f.grant(0);
        assert_eq!(
            g,
            json!({"provider":"ToDo","path":f.path(),"view_id":"today","show_titles":false})
        );
        let a = tile("grant");
        for (show, limit, rows) in [(false, 5, 0), (true, 0, 0), (true, 2, 1)] {
            g["show_titles"] = json!(show);
            let v = snapshot(&a.adapter, 1, Some(g.clone()), limit, NOW);
            let LivePayload::ToDo(s) = &v.payload else {
                panic!()
            };
            assert_eq!(s.signal(true), "3 open");
            assert_eq!(s.upcoming.len(), rows);
            assert_eq!(state(&v), AttentionState::Count(3));
        }
        let mut board = BoardState::default();
        board.first_items_mut().push(BoardItem::App(a));
        let raw = board.json().to_string();
        for secret in [
            "synthetic.json",
            "Synthetic drawing",
            "today",
            "14:00",
            "open_count",
            "show_titles",
            "\\",
        ] {
            assert!(!raw.contains(secret));
        }
        assert_eq!(BoardState::parse(&board.json()).unwrap(), board);
    }
    #[test]
    fn reject_invalid_contract() {
        for (field, bad) in [
            ("/schema", json!("other")),
            ("/generated_at", json!(-1)),
            ("/views", json!([])),
            ("/views/1/id", json!("today")),
            ("/views/0/label", json!("a".repeat(65))),
            ("/views/0/open_count", json!(0)),
            ("/views/0/overdue_count", json!(4)),
            ("/views/0/upcoming/0/title", json!("task\ntext")),
            ("/views/0/upcoming/0/overdue", json!(1)),
            ("/views/0/upcoming/0/due_label", json!("a".repeat(49))),
            (
                "/views/0/upcoming",
                json!(vec![sample()["views"][0]["upcoming"][0].clone(); 33]),
            ),
        ] {
            let mut input = sample();
            *input.pointer_mut(field).unwrap() = bad;
            assert!(parse(input.to_string().as_bytes(), [0; 3]).is_none());
        }
        for field in ["open_count", "overdue_count", "id", "label", "upcoming"] {
            let mut input = sample();
            input["views"][0].as_object_mut().unwrap().remove(field);
            assert!(parse(input.to_string().as_bytes(), [0; 3]).is_none());
        }
        let mut no_due = sample();
        no_due["views"][0]["upcoming"][0]
            .as_object_mut()
            .unwrap()
            .remove("due_label");
        assert!(parse(no_due.to_string().as_bytes(), [0; 3]).is_some());
    }
    #[test]
    fn zero_expiry_and_failed_refresh_are_distinct() {
        let f = Fixture::new();
        let a = tile("grant");
        let g = f.grant(0);
        let mut feed = Attention::default();
        let mut update = |g, at, expected| {
            let v = snapshot(&a.adapter, 1, g, 5, at);
            publish(&v, &mut feed);
            assert_eq!(state(&v), expected);
            assert_eq!(
                feed.mark(&a, Instant::now()),
                if expected == AttentionState::Count(3) {
                    Some(Mark::Count(3))
                } else {
                    None
                }
            );
            if expected == AttentionState::Unknown {
                assert!(matches!(v.payload, LivePayload::Empty));
                assert!(v.warning().is_some() && v.actions.contains(&TileAction::RefreshTile));
            }
            v
        };
        use AttentionState::{Clear, Count, Unknown};
        let zero = update(Some(f.grant(1)), NOW, Clear);
        let LivePayload::ToDo(s) = zero.payload else {
            panic!()
        };
        assert_eq!(s.signal(true), "All clear");
        assert_eq!(s.signal(false), "No open tasks");
        let mut v = update(Some(g.clone()), NOW + 899, Count(3));
        assert_eq!(
            v.expires_at.duration_since(v.checked_at),
            Duration::from_secs(1)
        );
        assert!(v.expire(v.expires_at));
        assert_eq!(state(&v), Unknown);
        assert!(v.actions.contains(&TileAction::RefreshTile));
        assert_eq!(
            update(Some(g.clone()), NOW + 900, Unknown)
                .warning()
                .unwrap(),
            "Update expired"
        );
        update(Some(g.clone()), NOW - 61, Unknown);
        update(None, NOW, Unknown);
        let mut missing = g.clone();
        missing["view_id"] = json!("absent");
        update(Some(missing), NOW, Unknown);
        update(Some(g.clone()), NOW, Count(3));
        fs::write(&f.0, b"{").unwrap();
        update(Some(g.clone()), NOW, Unknown);
        fs::remove_file(&f.0).unwrap();
        update(Some(g), NOW, Unknown);
    }
    #[test]
    fn local_json_only_bounded_and_no_reparse() {
        let f = Fixture::new();
        for path in [
            r"\\example.invalid\share\synthetic.json",
            r"\\?\C:\synthetic.json",
            r"relative.json",
            r"C:\..\synthetic.json",
            "C:\\synthetic.json\0.json",
        ] {
            assert!(read(path).is_none());
        }
        let dir = f.0.parent().unwrap();
        let other = dir.join("other.txt");
        fs::copy(&f.0, &other).unwrap();
        assert!(read(other.to_str().unwrap()).is_none());
        fs::remove_file(other).unwrap();
        // Exercise the same native attribute predicate used for each opened component.
        unsafe extern "C" {
            fn fm_photo_safe(attrs: u32) -> i32;
        }
        for flag in [0x400, 0x1000, 0x40000, 0x400000] {
            assert_eq!(unsafe { fm_photo_safe(flag) }, 0);
        }
        let link = dir.join("link.json");
        if std::os::windows::fs::symlink_file(&f.0, &link).is_ok() {
            assert!(read(link.to_str().unwrap()).is_none());
            fs::remove_file(link).unwrap();
        }
        let mut bytes = sample().to_string().into_bytes();
        bytes.resize(256 * 1024, b' ');
        fs::write(&f.0, &bytes).unwrap();
        assert!(read(f.path()).is_some());
        bytes.push(b' ');
        fs::write(&f.0, &bytes).unwrap();
        assert!(read(f.path()).is_none());
    }
    #[test]
    fn folder_deduplicates_views_with_independent_grants() {
        let f = Fixture::new();
        let mut b = BoardState::default();
        let ids: Vec<_> = (0..3)
            .map(|i| b.pin(&format!("{i:016x}")).unwrap())
            .collect();
        let folder = b.create(&ids[0], &ids[1]).unwrap();
        b.add(&ids[2], &folder, 2).unwrap();
        let folder = b.folder_mut(&folder).unwrap();
        for (i, a) in folder.children.iter_mut().enumerate() {
            a.adapter = AdapterBinding::ToDo(format!("binding{i}"));
        }
        let mut feed = Attention::default();
        let mut doc = sample();
        for (first, second, expected) in [(3, 0, 1), (3, 2, 2), (0, 2, 1), (0, 0, 0)] {
            doc["views"][0]["open_count"] = json!(first);
            if first == 0 {
                doc["views"][0]["overdue_count"] = json!(0);
                doc["views"][0]["upcoming"] = json!([]);
            }
            doc["views"][1]["open_count"] = json!(second);
            f.write(&doc);
            for (a, i) in folder.children.iter().zip([0, 0, 1]) {
                let v = snapshot(&a.adapter, 1, Some(f.grant(i)), 0, NOW);
                publish(&v, &mut feed);
            }
            let now = Instant::now();
            assert_eq!(feed.distinct(folder, now), expected);
            assert_eq!(
                feed.folder(folder, now),
                (expected > 0).then_some(Mark::Dot)
            );
        }
    }
}
