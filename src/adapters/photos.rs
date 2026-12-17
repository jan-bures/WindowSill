use super::*;
use TileAction::*;
use serde_json::json;
use std::ffi::c_void;
type Stamp = [u32; 6];
unsafe extern "C" {
    fn fm_pictures(path: *mut u16) -> i32;
    fn fm_pick_photos(path: *mut u16, out: *mut Stamp) -> i32;
    fn fm_photo_root(path: *const u16, out: *mut Stamp) -> i32;
    fn fm_photo_list(
        path: *const u16,
        expected: *const Stamp,
        emit: unsafe extern "C" fn(*mut c_void, *const u16) -> i32,
        ctx: *mut c_void,
    ) -> i32;
    fn fm_photo_file(
        path: *const u16,
        expected: *const Stamp,
        leaf: *const u16,
        stamp: *mut Stamp,
        op: i32,
        rgba: *mut u8,
        bound: u32,
    ) -> i32;
    fn fm_photo_watch(path: *const u16, expected: *const Stamp) -> *mut c_void;
    fn fm_photo_changed(h: *mut c_void) -> i32;
    fn fm_photo_unwatch(h: *mut c_void);
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn grant(path: &str, stamp: Stamp) -> Value {
    json!({"provider":"Photos","root":path,"stamp":stamp,"still":false,"rotate":false})
}
pub fn pick() -> Result<Option<Value>, ()> {
    crate::windows::in_apartment(|| {
        let mut path = vec![0; 32768];
        let mut stamp = [0; 6];
        match unsafe { fm_pick_photos(path.as_mut_ptr(), &mut stamp) } {
            0 => Ok(None),
            1 => Ok(Some(grant(
                &String::from_utf16(path.split(|c| *c == 0).next().unwrap()).map_err(|_| ())?,
                stamp,
            ))),
            _ => Err(()),
        }
    })
}
pub fn fixture(path: &std::path::Path) -> Value {
    let mut stamp = [0; 6];
    let path = path.to_str().unwrap();
    assert_eq!(unsafe { fm_photo_root(wide(path).as_ptr(), &mut stamp) }, 1);
    grant(path, stamp)
}
struct Watch(*mut c_void);
impl Drop for Watch {
    fn drop(&mut self) {
        unsafe { fm_photo_unwatch(self.0) }
    }
}
struct Folder {
    path: Vec<u16>,
    stamp: Stamp,
    watch: Watch,
    current: Option<(Vec<u16>, Stamp)>,
}
unsafe extern "C" fn collect(ctx: *mut c_void, s: *const u16) -> i32 {
    // FindFirst/NextFileW borrows the name only until this callback returns.
    unsafe {
        let rows = &mut *ctx.cast::<Vec<Vec<u16>>>();
        let mut len = 0;
        while *s.add(len) != 0 {
            len += 1
        }
        rows.push(std::slice::from_raw_parts(s, len + 1).to_owned());
        (rows.len() < 16384).into()
    }
}
impl Folder {
    fn from_grant(grant: &Value) -> Option<Self> {
        let path = grant["root"].as_str()?;
        if path.contains('\0') {
            return None;
        }
        let path = wide(path);
        let stamp = serde_json::from_value(grant["stamp"].clone()).ok()?;
        let watch = Watch(unsafe { fm_photo_watch(path.as_ptr(), &stamp) });
        Some(Self {
            path,
            stamp,
            watch,
            current: None,
        })
    }
    fn files(&self) -> Vec<Vec<u16>> {
        let mut files = Vec::<Vec<u16>>::new();
        unsafe {
            fm_photo_list(
                self.path.as_ptr(),
                &self.stamp,
                collect,
                std::ptr::from_mut(&mut files).cast(),
            )
        };
        files.sort();
        files
    }
    fn available(&self) -> bool {
        let mut stamp = [0; 6];
        unsafe {
            fm_photo_root(self.path.as_ptr(), &mut stamp) == 1 && stamp[..3] == self.stamp[..3]
        }
    }
    fn decode(&self, name: &[u16], bound: u32) -> Option<(Stamp, Pixels)> {
        let mut bytes = vec![0; 512 * 512 * 4];
        let mut stamp = [0; 6];
        let packed = unsafe {
            fm_photo_file(
                self.path.as_ptr(),
                &self.stamp,
                name.as_ptr(),
                &mut stamp,
                0,
                bytes.as_mut_ptr(),
                bound,
            )
        };
        Some((stamp, pixels(packed, bytes)?))
    }
    fn check(&self, op: i32) -> bool {
        let Some((name, mut stamp)) = self.current.as_ref().map(|(name, stamp)| (name, *stamp))
        else {
            return false;
        };
        unsafe {
            fm_photo_file(
                self.path.as_ptr(),
                &self.stamp,
                name.as_ptr(),
                &mut stamp,
                op,
                std::ptr::null_mut(),
                0,
            ) == 1
        }
    }
    // Keep only the selected leaf and identity on the worker. Validate a second
    // decodable image before offering Next, even if other files have valid extensions.
    fn select(
        &mut self,
        next: bool,
        detail: Detail,
        rotate: bool,
        cancel: &AtomicBool,
    ) -> Option<(Pixels, bool)> {
        let old = self.current.take();
        let mut files = self.files();
        if let Some((name, _)) = old
            && let Ok(i) = files.binary_search(&name)
        {
            files.rotate_left(i + usize::from(next));
        }
        let mut selected = None;
        let mut multiple = false;
        for name in files {
            if cancel.load(Ordering::Acquire) {
                return None;
            }
            let bound = if selected.is_some() {
                32
            } else {
                match detail {
                    Detail::Still => 104,
                    Detail::Compact => 220,
                    Detail::Full => 512,
                }
            };
            if let Some((stamp, image)) = self.decode(&name, bound) {
                if selected.is_some() {
                    multiple = true;
                    break;
                }
                selected = Some(image);
                self.current = Some((name, stamp));
                if detail != Detail::Full && !rotate {
                    break;
                }
            }
        }
        Some((selected?, multiple))
    }
}
pub(super) fn run(worker: &Worker, grant: &Value) {
    let detail = worker.demand.detail;
    if detail == Detail::Still && grant["still"] != true {
        return;
    }
    let rotate = detail != Detail::Still && !worker.demand.reduced && grant["rotate"] == true;
    let mut resolved;
    let grant = if grant["root"].is_null() {
        let mut path = vec![0; 32768];
        let mut stamp = [0; 6];
        if worker.simulated
            || cfg!(test)
            || unsafe { fm_pictures(path.as_mut_ptr()) } != 1
            || unsafe { fm_photo_root(path.as_ptr(), &mut stamp) } != 1
        {
            return;
        }
        let Ok(root) = String::from_utf16(path.split(|c| *c == 0).next().unwrap()) else {
            return;
        };
        resolved = grant.clone();
        resolved["root"] = json!(root);
        resolved["stamp"] = json!(stamp);
        &resolved
    } else {
        grant
    };
    let Some(mut folder) = Folder::from_grant(grant) else {
        worker.publish(Update::Failed { transient: false });
        return;
    };
    let mut refresh = true;
    let mut multiple = false;
    let mut due = Instant::now() + Duration::from_secs(60);
    let mut validate = Instant::now();
    let mut heartbeat = Instant::now();
    let mut last_item = heartbeat;
    let mut action = None;
    while !worker.cancelled() {
        let now = Instant::now();
        let changed = unsafe { fm_photo_changed(folder.watch.0) != 0 };
        if changed || now >= validate {
            if folder.current.is_some() && !folder.check(1) {
                worker.publish(Update::Replace(worker.snapshot(Status::Inactive)));
                folder.current = None;
                refresh = true;
                if action.is_some() {
                    worker.publish(Update::ActionFailed)
                }
                action = None;
            }
            if folder.current.is_none() && !folder.available() {
                worker.publish(Update::Failed { transient: false });
                return;
            }
            if folder.watch.0.is_null() && now >= heartbeat {
                folder.watch =
                    Watch(unsafe { fm_photo_watch(folder.path.as_ptr(), &folder.stamp) });
                refresh = true;
            }
            validate = now + Duration::from_secs(1);
        }
        let next = action == Some(PhotoNext) || (rotate && multiple && now >= due);
        if matches!(action, Some(PhotoOpenCurrent | PhotoOpenFolder))
            && !worker.cancelled()
            && !folder.check(if action == Some(PhotoOpenCurrent) {
                2
            } else {
                3
            })
        {
            worker.publish(Update::ActionFailed);
            refresh = true;
        }
        if changed || refresh || next {
            let result = folder.select(next, detail, rotate, &worker.cancel);
            let mut view = worker.snapshot(Status::Inactive);
            last_item = view.checked_at;
            multiple = false;
            if let Some((art, more)) = result
                && folder.check(1)
            {
                multiple = more;
                view.status = Status::Active;
                view.payload = LivePayload::Photos {
                    still: detail == Detail::Still,
                };
                view.artwork = Some(art);
                if detail == Detail::Full {
                    view.actions.push(PhotoOpenCurrent);
                    if multiple {
                        view.actions.push(PhotoNext)
                    }
                    view.actions.push(PhotoOpenFolder);
                }
            }
            worker.publish(Update::Replace(view));
            refresh = false;
            due = Instant::now() + Duration::from_secs(60);
            heartbeat = Instant::now() + Duration::from_secs(20);
        } else if now >= heartbeat {
            worker.publish(Update::Validated(now));
            heartbeat = now + Duration::from_secs(20);
        }
        action = match worker.commands.recv_timeout(Duration::from_millis(150)) {
            Ok((cmd, at)) if at >= last_item => Some(cmd),
            Ok(_) => {
                worker.publish(Update::ActionFailed);
                None
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            _ => None,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_decode_cycle_and_revoke() {
        use std::fs;
        unsafe extern "C" {
            fn fm_photo_safe(flags: u32) -> i32;
        }
        for flag in [0x400, 0x1000, 0x40000, 0x400000, 0x10] {
            assert_eq!(unsafe { fm_photo_safe(flag) }, 0);
        }
        let id = store::new_id().unwrap();
        let dir = std::env::temp_dir().join(&id);
        fs::create_dir(&dir).unwrap();
        let root = dir.join("private-folder");
        fs::create_dir(&root).unwrap();
        let png = |p: &std::path::Path, c| {
            image::RgbaImage::from_pixel(800, 400, image::Rgba([c, 7, 9, 255]))
                .save(p)
                .unwrap()
        };
        png(&dir.join("outside.png"), 1);
        png(&root.join("a.png"), 2);
        png(&root.join("c.png"), 3);
        fs::write(root.join("b.png"), b"invalid").unwrap();
        let grant = fixture(&root);
        let mut folder = Folder::from_grant(&grant).unwrap();
        let cancel = AtomicBool::new(false);
        crate::windows::in_apartment(|| {
            assert!(folder.decode(&wide(r"..\outside.png"), 512).is_none());
            assert!(folder.decode(&wide("b.png"), 512).is_none());
            for (next, color) in [(false, 2), (true, 3), (true, 2)] {
                let (im, more) = folder.select(next, Detail::Full, false, &cancel).unwrap();
                assert!(more);
                assert_eq!(im.size(), (512, 256));
                assert_eq!(im.rgba()[0], color);
            }
            for name in ["a.png", "b.png", "c.png"] {
                fs::remove_file(root.join(name)).unwrap()
            }
            assert!(!folder.check(1));
            fs::remove_dir(&root).unwrap();
            assert!(
                folder.select(false, Detail::Full, false, &cancel).is_none()
                    && folder.current.is_none()
            );
        });
        drop(folder);
        let mut b = crate::board::BoardState::default();
        let mut a = AppTile::plain("0123456789abcdef".into(), 0);
        a.adapter = AdapterBinding::Photos(id);
        b.first_items_mut().push(crate::board::BoardItem::App(a));
        let state = dir.join("state.json");
        fs::write(&state, b.json().to_string()).unwrap();
        let raw = fs::read_to_string(&state).unwrap();
        assert!(!raw.contains("private-folder") && !raw.contains(".png") && !raw.contains('\\'));
        fs::remove_file(state).unwrap();
        fs::remove_file(dir.join("outside.png")).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
