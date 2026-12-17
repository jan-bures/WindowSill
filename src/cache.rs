//! Disposable inventory and straight RGBA artwork. A generation mismatch,
//! truncated index, or stale pin falls back to normal enumeration.
use super::*;
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    fs::File,
    io::{self, Read, Seek, SeekFrom},
    path::Path,
};

pub fn dir(p: &Prefs) -> Option<PathBuf> {
    Some(p.path.as_ref()?.parent()?.join("cache"))
}

pub fn save(dir: &Path, apps: &[App]) -> io::Result<()> {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u64;
    let mut pixels = stamp.to_le_bytes().to_vec();
    let mut rows = Vec::with_capacity(apps.len());
    for a in apps {
        let e = &a.source;
        let offset = pixels.len();
        let (w, h) = if let Some(px) = &a.icon {
            pixels.extend(px.source.rgba());
            px.source.size()
        } else {
            (0, 0)
        };
        rows.push(json!([
            e.kind,
            e.name,
            e.path,
            e.identity,
            e.aliases,
            a.key,
            a.color,
            offset,
            w,
            h,
            a.aumid.as_deref().unwrap_or("")
        ]));
    }
    let index = serde_json::to_vec(&json!([2, stamp, rows]))?;
    catalog::atomic_write(&dir.join("icons-v2.bin"), &pixels, true)?;
    catalog::atomic_write(&dir.join("catalog-v2.bin"), &index, true)
}
pub fn load(dir: &Path, p: &Prefs) -> Option<Vec<App>> {
    read(dir, p, false)
}
pub fn read(dir: &Path, p: &Prefs, all: bool) -> Option<Vec<App>> {
    if p.damaged || !p.initialized {
        return None;
    }
    let mut raw = Vec::new();
    File::open(dir.join("catalog-v2.bin"))
        .ok()?
        .take(16 << 20)
        .read_to_end(&mut raw)
        .ok()?;
    let data: Value = serde_json::from_slice(&raw).ok()?;
    let mut file = File::open(dir.join("icons-v2.bin")).ok()?;
    let mut header = [0; 8];
    file.read_exact(&mut header).ok()?;
    if data[0] != 2 || data[1].as_u64()? != u64::from_le_bytes(header) {
        return None;
    }
    let len = file.metadata().ok()?.len();
    let mut priority: HashSet<_> = p.keys().into_iter().collect();
    priority.extend(p.taskbar.taskbar_pins.iter().cloned());
    priority.extend(p.recent.iter().map(|r| r.0.clone()));
    let mut apps = Vec::new();
    let mut seen = HashSet::new();
    let mut pos = 8;
    let string = |v: &Value| v.as_str().filter(|s| !s.contains('\0')).map(str::to_owned);
    for r in data[2].as_array()? {
        let source = Entry {
            kind: r[0].as_i64()?.try_into().ok()?,
            name: string(&r[1])?,
            path: string(&r[2])?,
            identity: string(&r[3])?,
            aliases: serde_json::from_value(r[4].clone()).ok()?,
        };
        let mut a = App::new(source);
        if let Some(id) = r.get(10).and_then(string).filter(|s| !s.is_empty()) {
            a.aumid = Some(id);
        }
        if r[5] != a.key || !seen.insert(a.key.clone()) || r[7].as_u64()? != pos {
            return None;
        }
        a.color = r[6].as_u64()?.try_into().ok()?;
        let (w, h) = (r[8].as_u64()?, r[9].as_u64()?);
        if w > 256 || h > 256 || (w == 0) != (h == 0) {
            return None;
        }
        let size = w * h * 4;
        if pos + size > len {
            return None;
        }
        a.art_missing = size == 0;
        if size != 0 && (all || apps.len() < 48 || priority.contains(&a.key)) {
            let mut rgba = vec![0; size as usize];
            file.seek(SeekFrom::Start(pos)).ok()?;
            file.read_exact(&mut rgba).ok()?;
            a.icon = Some(Pixels::from_rgba(w as u32, h as u32, rgba).into());
        }
        pos += size;
        apps.push(a);
    }
    if pos != len
        || apps.is_empty()
        || p.apps()
            .any(|tile| !apps.iter().any(|a| a.key == tile.key && a.icon.is_some()))
    {
        return None;
    }
    Some(apps)
}

#[test]
fn roundtrip_and_interrupted_pair() {
    let dir = std::env::temp_dir().join(format!(
        "fm-cache-{}-{}",
        std::process::id(),
        catalog::now()
    ));
    std::fs::create_dir(&dir).unwrap();
    let mut p = Prefs::default();
    p.initialized = true;
    let mut a = App::new(Entry {
        kind: 2,
        name: "Example".into(),
        path: "Foo!App".into(),
        identity: "Foo!App".into(),
        aliases: vec![],
    });
    a.set_icon(Bitmap {
        advertised: false,
        w: 2,
        h: 2,
        rgba: vec![188; 16],
    });
    p.pin(&a.key).unwrap();
    save(&dir, &[a]).unwrap();
    assert_eq!(
        load(&dir, &p).unwrap()[0]
            .icon
            .as_ref()
            .unwrap()
            .source
            .rgba(),
        vec![188; 16]
    );
    std::fs::write(dir.join("icons-v2.bin"), [0; 8]).unwrap();
    assert!(load(&dir, &p).is_none());
    for name in ["catalog-v2.bin", "icons-v2.bin"] {
        std::fs::remove_file(dir.join(name)).unwrap()
    }
    std::fs::remove_dir(dir).unwrap();
}
