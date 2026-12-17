//! Only the encrypted map ever reaches the filesystem, including temporary files.
//! The store itself holds no plaintext cache. Each reader owns a short-lived grant.
use serde_json::{Map, Value};
use std::{fs, io, os::windows::fs::OpenOptionsExt, path::PathBuf};
unsafe extern "C" {
    fn fm_protect(seal: i32, bytes: *const u8, len: u32, dest: *mut u8, cap: u32) -> u32;
    fn fm_binding_id(out: *mut u128) -> i32;
}
pub fn new_id() -> Option<String> {
    let mut id = 0;
    (unsafe { fm_binding_id(&mut id) } == 1).then(|| format!("{id:032x}"))
}
fn crypt(bytes: &[u8], seal: bool) -> Option<Vec<u8>> {
    if bytes.is_empty() || bytes.len() > 4 * 1024 * 1024 {
        return None;
    }
    let mut out = vec![0; bytes.len() + 4096];
    let n = unsafe {
        fm_protect(
            seal.into(),
            bytes.as_ptr(),
            bytes.len() as u32,
            out.as_mut_ptr(),
            out.len() as u32,
        )
    };
    out.truncate(n as usize);
    (n > 0 && out.len() <= 4 * 1024 * 1024).then_some(out)
}

#[derive(Clone)]
pub struct Store(pub Option<PathBuf>);
impl Store {
    fn read(&self) -> Option<Map<String, Value>> {
        let path = self.0.as_ref()?;
        match fs::read(path) {
            Ok(raw) => serde_json::from_slice(&crypt(&raw, false)?).ok(),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Some(Map::new()),
            _ => None,
        }
    }
    pub fn get(&self, id: &str) -> Option<Value> {
        self.read()?.remove(id)
    }
    fn update(&self, id: &str, grant: Option<Value>, expected: Option<&Value>) -> Option<()> {
        static WRITER: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _writer = WRITER.lock().ok()?;
        let path = self.0.as_ref()?;
        fs::create_dir_all(path.parent()?).ok()?;
        // Serialize read-modify-replace across instances. A busy writer fails visibly.
        let _lock = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .share_mode(0)
            .open(path.with_extension("lock"))
            .ok()?;
        let mut map = self.read()?;
        if expected.is_some() && map.get(id) != expected {
            return None;
        }
        if let Some(value) = grant {
            map.insert(id.to_owned(), value);
        } else if map.remove(id).is_none() {
            return Some(());
        }
        let encrypted = crypt(&serde_json::to_vec(&map).ok()?, true)?;
        crate::catalog::atomic_write(path, &encrypted, true).ok()
    }
    pub fn put(&self, id: &str, grant: Value) -> Option<()> {
        self.update(id, Some(grant), None)
    }
    // A delayed token refresh cannot recreate a revoked or replaced binding.
    pub fn replace(&self, id: &str, old: &Value, new: &Value) -> Option<()> {
        self.update(id, Some(new.clone()), Some(old))
    }
    pub fn disconnect(&self, id: &str) -> Option<()> {
        self.update(id, None, None)
    }
}

#[test]
fn roundtrip_and_delete() {
    use serde_json::json;
    let id = new_id().unwrap();
    let dir = std::env::temp_dir().join(&id);
    let path = dir.join("grants.bin");
    let store = Store(Some(path.clone()));
    let value = json!({"folder":r"C:\private\fixture","token":"test-secret-123"});
    store.put(&id, value.clone()).unwrap();
    store.put("other", json!(true)).unwrap();
    let bytes = fs::read(&path).unwrap();
    for secret in ["private", "fixture", "test-secret-123"] {
        assert!(!bytes.windows(secret.len()).any(|w| w == secret.as_bytes()));
    }
    assert!(store.get(&id) == Some(value));
    store.disconnect(&id).unwrap();
    assert!(store.get(&id).is_none());
    assert_eq!(store.get("other"), Some(json!(true)));
    store.disconnect("other").unwrap();
    assert!(store.read().unwrap().is_empty());
    fs::remove_file(path.with_extension("lock")).unwrap();
    fs::remove_file(path).unwrap();
    fs::remove_dir(dir).unwrap();
}
