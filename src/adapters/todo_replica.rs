//! Projection of confirmed desktop events. No outbox, bearer token or network access.
use super::todo::{self, Export, Summary, Task};
use serde_json::{Value, json};
use std::{
    env,
    ffi::c_void,
    fs,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
};

unsafe extern "C" {
    fn fm_local_date() -> i32;
    fn fm_read_todo_replica(
        path: *const u16,
        file: *mut [u32; 3],
        sink: unsafe extern "C" fn(*mut c_void, i32, i64, *const u8, i32) -> i32,
        ctx: *mut c_void,
    ) -> i32;
}
fn today() -> String {
    let n = unsafe { fm_local_date() };
    format!("{:04}-{:02}-{:02}", n / 10000, n / 100 % 100, n % 100)
}
#[derive(Default)]
struct Rows {
    bytes: usize,
    snapshot: Option<(i64, Vec<u8>)>,
    events: Vec<(i64, Vec<u8>)>,
}
unsafe extern "C" fn copy_row(
    ctx: *mut c_void,
    snapshot: i32,
    seq: i64,
    data: *const u8,
    len: i32,
) -> i32 {
    // All pointers are borrowed synchronously for this callback only.
    let rows = unsafe { &mut *ctx.cast::<Rows>() };
    if len <= 0 || rows.bytes + len as usize > 128 * 1024 * 1024 || rows.events.len() >= 100_000 {
        return 0;
    }
    rows.bytes += len as usize;
    let row = (
        seq,
        unsafe { std::slice::from_raw_parts(data, len as usize) }.to_vec(),
    );
    if snapshot != 0 {
        rows.snapshot = Some(row)
    } else {
        rows.events.push(row)
    }
    1
}
fn replay(state: &mut Value, p: &Value) -> Option<()> {
    let op = p["op"].as_str()?;
    let entity = matches!(op, "created" | "withdrawn");
    let target = if entity { &p["entity"] } else { &p["target"] };
    let map = match target["kind"].as_str()? {
        "collection" => "collections",
        "list" => "lists",
        "task" => "tasks",
        _ => return Some(()),
    };
    let rows = state[map].as_object_mut()?;
    if entity {
        let data = &target["data"];
        let id = data["id"].as_str()?;
        if op == "created" {
            rows.insert(id.into(), data.clone());
        } else {
            rows.remove(id);
        }
        return Some(());
    }
    let item = rows.get_mut(target["id"].as_str()?)?;
    match op {
        "deleted" => item["deleted"] = p.get("tombstone")?.clone(),
        "restored" => item["deleted"] = Value::Null,
        "updated" => {
            for change in p["changes"].as_array()? {
                let field = match (map, change["field"].as_str()?) {
                    ("tasks", "task_list") => "list",
                    ("lists", "list_collection") => "collection",
                    (_, f @ "position")
                    | ("lists" | "collections", f @ "name")
                    | (
                        "tasks",
                        f @ ("title" | "due" | "my_day" | "completed_at" | "merged_into"
                        | "priority" | "status"),
                    ) => f,
                    _ => continue,
                };
                item[field] = change.get("new")?.clone();
            }
        }
        _ => return None,
    }
    Some(())
}
fn load(path: &Path, date: &str) -> Option<Export> {
    let path: Vec<_> = path.to_str()?.encode_utf16().chain([0]).collect();
    let mut rows = Rows::default();
    let mut file = [0; 3];
    if unsafe {
        fm_read_todo_replica(
            path.as_ptr(),
            &mut file,
            copy_row,
            std::ptr::from_mut(&mut rows).cast(),
        )
    } != 1
    {
        return None;
    }
    let (mut cursor, mut state) = match rows.snapshot {
        Some((cursor, bytes)) => (cursor, serde_json::from_slice(&bytes).ok()?),
        None => (0, json!({"collections":{},"lists":{},"tasks":{}})),
    };
    for (seq, bytes) in rows.events {
        if seq != cursor.checked_add(1)? {
            return None;
        }
        let event: Value = serde_json::from_slice(&bytes).ok()?;
        replay(&mut state, &event["payload"])?;
        cursor = seq;
    }
    project(&state, file, date)
}
fn project(state: &Value, file: [u32; 3], date: &str) -> Option<Export> {
    let collections = state["collections"].as_object()?;
    let mut lists: Vec<_> = state["lists"]
        .as_object()?
        .iter()
        .filter(|(_, l)| {
            l["deleted"].is_null()
                && (l["collection"].is_null()
                    || l["collection"]
                        .as_str()
                        .and_then(|k| collections.get(k))
                        .is_some_and(|c| c["deleted"].is_null()))
        })
        .collect();
    lists.sort_by_key(|(_, l)| l["position"].as_str());
    let mut views = vec![];
    let mut add = |id: &str, label: &str| {
        views.push((
            id.to_owned(),
            Summary {
                file,
                label: label.chars().filter(|c| !c.is_control()).take(64).collect(),
                open_count: 0,
                overdue_count: 0,
                upcoming: vec![],
            },
        ));
    };
    add("my_day", "My Day");
    add("planned", "Planned");
    add("all", "All tasks");
    let mut indices = std::collections::HashMap::new();
    for (i, (id, list)) in lists.into_iter().enumerate() {
        add(id, list["name"].as_str()?);
        indices.insert(id.as_str(), i + 3);
    }
    let mut tasks: Vec<_> = state["tasks"]
        .as_object()?
        .values()
        .filter(|t| {
            t["deleted"].is_null()
                && t["merged_into"].is_null()
                && t["completed_at"].is_null()
                && t["list"].as_str().is_some_and(|k| indices.contains_key(k))
        })
        .collect();
    tasks.sort_by_key(|t| (t["due"].as_str().unwrap_or("~"), t["position"].as_str()));
    for t in tasks {
        let due = t["due"].as_str();
        let overdue = due.is_some_and(|d| d < date);
        let mut count = |i: usize| {
            let v = &mut views[i].1;
            v.open_count += 1;
            v.overdue_count += u32::from(overdue);
            if v.upcoming.len() < 5 {
                v.upcoming.push(Task {
                    title: t["title"]
                        .as_str()
                        .unwrap_or("")
                        .chars()
                        .filter(|c| !c.is_control())
                        .take(200)
                        .collect(),
                    due_label: due.map(|d| {
                        if d == date {
                            "Today".into()
                        } else {
                            d.to_owned()
                        }
                    }),
                    overdue,
                });
            }
        };
        if t["my_day"] == date || due.is_some_and(|d| d <= date) {
            count(0)
        }
        if due.is_some() {
            count(1)
        }
        count(2);
        count(indices[t["list"].as_str()?]);
    }
    Some(Export {
        generated_at: crate::catalog::now(),
        views,
    })
}

#[derive(PartialEq)]
pub(super) struct Source {
    date: String,
    summaries: Vec<PathBuf>,
    db: Option<PathBuf>,
    stamps: Vec<Option<(u64, u64)>>,
}
fn stamp(path: &Path) -> Option<(u64, u64)> {
    let m = fs::symlink_metadata(path).ok()?;
    (m.is_file() && m.file_attributes() & (0x400 | 0x1000 | 0x40000 | 0x400000) == 0)
        .then(|| (m.last_write_time(), m.file_size()))
}
impl Source {
    pub fn discover(simulated: bool) -> Option<Self> {
        let dir = |key| env::var_os(key).map(|p| PathBuf::from(p).join("to-do-or-not-to-do"));
        let (config, local) = match env::var_os("TODO_DESKTOP_HOME") {
            Some(p) if !p.is_empty() => (PathBuf::from(&p), PathBuf::from(p)),
            _ if simulated || cfg!(test) => return None,
            _ => (dir("APPDATA")?, dir("LOCALAPPDATA")?),
        };
        Self::at(&config, &local)
    }
    fn at(config: &Path, local: &Path) -> Option<Self> {
        let summaries = vec![
            local.join("tile-summary.json"),
            local.join("windowsill-summary.json"),
            local.join("fluent-metro-summary.json"),
        ];
        let mut stamps: Vec<_> = summaries.iter().map(|p| stamp(p)).collect();
        let cfg = config.join("config.json");
        stamps.push(stamp(&cfg));
        let db = (|| {
            stamp(&config.join("device-token.bin"))?;
            let config = todo::read_json(cfg.to_str()?)?.0;
            let pairing = config["pairing"].as_str()?;
            if pairing.len() != 32 || !pairing.bytes().all(|c| matches!(c,b'0'..=b'9'|b'a'..=b'f'))
            {
                return None;
            }
            let root = local.join("pairings").join(pairing);
            for name in ["recovery.json", "start-fresh.json"] {
                if root.join(name).try_exists().ok()? {
                    return None;
                }
            }
            let db = root.join("cache.sqlite");
            stamps.push(stamp(&root.join("cache.sqlite-wal")));
            stamps.push(Some(stamp(&db)?));
            Some(db)
        })();
        Some(Self {
            date: today(),
            summaries,
            db,
            stamps,
        })
    }
    pub fn read(&self, now: u64) -> Option<(Export, bool)> {
        for path in &self.summaries {
            if let Some(export) = path.to_str().and_then(todo::read)
                && todo::fresh(export.generated_at, now)
            {
                return Some((export, false));
            }
        }
        Some((load(self.db.as_ref()?, &self.date)?, true))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        ffi::{CString, c_char},
        ptr::null_mut,
    };
    // Only the fixture writer links the SQLite import library. The shipped
    // reader dynamically resolves its restricted API from System32.
    #[link(name = "winsqlite3", kind = "raw-dylib")]
    unsafe extern "C" {
        fn sqlite3_open_v2(
            name: *const c_char,
            db: *mut *mut c_void,
            flags: i32,
            vfs: *const c_char,
        ) -> i32;
        fn sqlite3_exec(
            db: *mut c_void,
            sql: *const c_char,
            cb: *mut c_void,
            arg: *mut c_void,
            error: *mut *mut c_char,
        ) -> i32;
        fn sqlite3_close_v2(db: *mut c_void) -> i32;
    }
    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let parent = env::var_os("TODO_DESKTOP_HOME")
                .map(PathBuf::from)
                .filter(|p| p.starts_with(env::temp_dir()))
                .unwrap_or_else(env::temp_dir);
            let dir = parent.join(crate::adapters::store::new_id().unwrap());
            crate::smoke::install_profile(&dir);
            Self(dir)
        }
        fn source(&self) -> Source {
            Source::at(&self.0, &self.0).unwrap()
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }
    #[test]
    fn wal_snapshot_tail_and_no_snapshot_handles_are_short_lived() {
        let fixture = Fixture::new();
        let db_path = fixture.source().db.unwrap();
        let path = CString::new(db_path.to_str().unwrap()).unwrap();
        let mut db = null_mut();
        assert_eq!(
            unsafe { sqlite3_open_v2(path.as_ptr(), &mut db, 2, null_mut()) },
            0
        );
        let write = |sql: &str| {
            let sql = CString::new(sql).unwrap();
            assert_eq!(
                unsafe { sqlite3_exec(db, sql.as_ptr(), null_mut(), null_mut(), null_mut()) },
                0
            );
        };
        let before = fixture.source();
        write(
            r#"PRAGMA journal_mode=WAL; PRAGMA wal_autocheckpoint=0;
        INSERT INTO events VALUES(507,'{"payload":{"op":"updated","target":{"kind":"task","id":"d"},"changes":[{"field":"my_day","new":"2026-03-04"}]}}');"#,
        );
        assert!(db_path.with_file_name("cache.sqlite-wal").is_file());
        assert!(fixture.source() != before);
        let date = "2026-03-04";
        let export = load(&db_path, date).unwrap();
        assert_eq!(export.views.len(), 4);
        for ((key, v), (id, count, late)) in export.views.iter().zip([
            ("my_day", 4, 3),
            ("planned", 4, 3),
            ("all", 5, 3),
            ("desk", 5, 3),
        ]) {
            assert_eq!(
                (key.as_str(), v.open_count, v.overdue_count),
                (id, count, late)
            );
        }
        let rows = &export.views[0].1.upcoming;
        assert!(
            rows[0].title == "Check spacing"
                && rows[1].title == "Sketch the layout"
                && rows[2].overdue
                && !rows[3].overdue
        );
        assert_eq!(
            load(&db_path, "2026-03-05").unwrap().views[0].1.open_count,
            3
        );
        write(
            r#"DELETE FROM snapshot;DELETE FROM events;
        INSERT INTO events VALUES
        (1,'{"payload":{"op":"created","entity":{"kind":"collection","data":{"id":"c","name":"Design"}}}}'),
        (2,'{"payload":{"op":"created","entity":{"kind":"list","data":{"id":"l","name":"Office","collection":"c"}}}}'),
        (3,'{"payload":{"op":"created","entity":{"kind":"task","data":{"id":"t","list":"l","title":"Sample","due":"2026-03-04"}}}}');"#,
        );
        let export = load(&db_path, date).unwrap();
        assert_eq!(
            (
                export.views[0].1.open_count,
                export.views[0].1.overdue_count
            ),
            (1, 0)
        );
        write(
            r#"INSERT INTO events VALUES(4,'{"payload":{"op":"deleted","target":{"kind":"collection","id":"c"},"tombstone":{}}}');"#,
        );
        assert_eq!(load(&db_path, date).unwrap().views[2].1.open_count, 0);
        write(
            r#"INSERT INTO events VALUES(6,'{"payload":{"op":"restored","target":{"kind":"collection","id":"c"}}}');"#,
        );
        assert!(load(&db_path, date).is_none());
        write("DELETE FROM events WHERE seq=6; PRAGMA user_version=1;");
        assert!(load(&db_path, date).is_none());
        write("PRAGMA user_version=2;");
        assert_eq!(unsafe { sqlite3_close_v2(db) }, 0);
        assert!(load(&db_path, date).is_some());
        fs::remove_file(db_path).unwrap();
    }
    #[test]
    fn pairing_signout_recovery_and_summary_precedence() {
        let f = Fixture::new();
        let db = f.source().db.unwrap();
        for marker in ["recovery.json", "start-fresh.json"] {
            let marker = db.with_file_name(marker);
            fs::write(&marker, b"{}").unwrap();
            assert!(f.source().db.is_none());
            fs::remove_file(marker).unwrap();
        }
        let cfg = f.0.join("config.json");
        let valid = fs::read(&cfg).unwrap();
        for bad in [
            "../escape",
            "0123456789ABCDEF0123456789ABCDEF",
            "0123456789abcdef",
        ] {
            fs::write(&cfg, json!({"pairing":bad}).to_string()).unwrap();
            assert!(f.source().db.is_none());
        }
        fs::write(cfg, valid).unwrap();
        fs::remove_file(f.0.join("device-token.bin")).unwrap();
        assert!(f.source().db.is_none());
        let now = crate::catalog::now();
        for (file, count) in [("windowsill-summary.json", 2), ("tile-summary.json", 1)] {
            fs::write(f.0.join(file),json!({"schema":"windowsill.todo-summary.v1","generated_at":now,
                "views":[{"id":"my_day","label":"My Day","open_count":count,"overdue_count":0,"upcoming":[]}]}).to_string()).unwrap();
            let (export, replica) = f.source().read(now).unwrap();
            assert!(!replica);
            assert_eq!(export.views[0].1.open_count, count);
        }
    }
}
