//! One outstanding wallpaper job. Dropping the receiver invalidates late results on reset.
use super::*;
use std::sync::mpsc::{self, Receiver, TryRecvError};

unsafe extern "C" {
    fn fm_accent() -> u32;
    fn fm_accents(shades: *mut u32);
    fn fm_pick_background(path: *mut u16) -> i32;
    fn fm_decode_background(path: *const u16, dest: *mut u8, capacity: u32) -> i32;
}
pub fn accent() -> u32 {
    unsafe { fm_accent() }
}
/// The shades Windows uses for accent fills in light and dark mode.
pub fn accents() -> [u32; 2] {
    let mut shades = crate::ui::ACCENTS;
    unsafe { fm_accents(shades.as_mut_ptr()) };
    shades
}
type ResultImage = Result<Option<(String, Pixels)>, ()>;
fn read(path: Option<String>) -> ResultImage {
    let path = match path {
        Some(path) => path,
        None => {
            let mut buf = vec![0u16; 32768];
            match unsafe { fm_pick_background(buf.as_mut_ptr()) } {
                0 => return Ok(None),
                1 => String::from_utf16(&buf[..buf.iter().position(|&v| v == 0).ok_or(())?])
                    .map_err(|_| ())?,
                _ => return Err(()),
            }
        }
    };
    if path.contains('\0') || path.len() > 4 * 32768 {
        return Err(());
    }
    let wide: Vec<_> = path.encode_utf16().chain([0]).collect();
    let mut rgba = vec![0; 1920 * 1920 * 4];
    let size =
        unsafe { fm_decode_background(wide.as_ptr(), rgba.as_mut_ptr(), rgba.len() as u32) } as u32;
    let (w, h) = (size >> 16, size & 65535);
    if w == 0 || h == 0 || w > 1920 || h > 1920 {
        return Err(());
    }
    rgba.truncate((w * h * 4) as usize);
    Ok(Some((path, Pixels::from_rgba(w, h, rgba))))
}
#[derive(Default)]
pub struct Background {
    pub pixels: Option<Pixels>,
    job: Option<(bool, Receiver<ResultImage>)>,
}
impl State {
    pub fn load_background(&mut self, choose: bool) {
        if self.private_test || cfg!(test) {
            return;
        }
        let path = if choose {
            None
        } else {
            Some(match self.prefs.tile_image.clone() {
                Some(p) => p,
                None => return,
            })
        };
        let (send, recv) = mpsc::channel();
        self.background.job = Some((choose, recv));
        std::thread::spawn(move || {
            let result = windows::in_apartment(|| read(path));
            let _ = send.send(result);
        });
    }
    pub fn poll_background(&mut self, tx: &mut Tx) -> bool {
        let Some((choose, rx)) = &self.background.job else {
            return false;
        };
        let choose = *choose;
        let result = match rx.try_recv() {
            Err(TryRecvError::Empty) => {
                tx.wake_after(std::time::Duration::from_millis(60));
                return false;
            }
            Err(_) => Err(()),
            Ok(r) => r,
        };
        self.background.job = None;
        match result {
            Ok(Some((path, pixels))) => {
                self.background.pixels = Some(pixels);
                if choose {
                    self.prefs.tile_image = Some(path);
                    self.prefs.tile_style = board::TileStyle::BackgroundImage;
                    self.save();
                }
            }
            Ok(None) => return false,
            Err(()) => self.notice = Some("Couldn’t load the local tile image".into()),
        }
        true
    }
}
#[test]
fn bounded_local_wallpaper() {
    let p = std::env::current_dir()
        .unwrap()
        .join("assets")
        .join("silk.png")
        .to_str()
        .unwrap()
        .to_owned();
    windows::in_apartment(|| {
        let (_, px) = read(Some(p.clone())).unwrap().unwrap();
        let (w, h) = px.size();
        assert!(w.min(h) > 0 && w.max(h) <= 1920);
        for bad in [
            format!("{p}.missing"),
            format!("{p}\0bad"),
            "relative.png".into(),
            r"\\example\share\pic.jpg".into(),
        ] {
            assert!(read(Some(bad)).is_err());
        }
    });
}
