//! Independent fallback when the Start card is unavailable. The denied
//! Phone Link device getter is excluded from both feeds.
use super::*;
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

const INTERVAL: Duration = Duration::from_secs(20);
const EXPIRE: Duration = Duration::from_secs(45);
#[repr(C)]
#[derive(Clone, Copy)]
struct StatusRead {
    stage: i32,
    result: i32,
    battery: i32,
    charging: i32,
}
unsafe extern "C" {
    fn fm_fold_read(r: *mut StatusRead);
    fn fm_fold_bluetooth() -> i32;
}
#[derive(Clone, Copy)]
pub(super) struct Reading {
    pub battery: Option<u8>,
    pub charging: Option<bool>,
    pub bluetooth: Option<bool>,
    native: StatusRead,
    bt_code: i32,
    at: Instant,
}
impl Reading {
    fn decode(r: StatusRead, bt: i32) -> Self {
        Self {
            battery: (r.result == 0 && r.stage == 9 && (0..=100).contains(&r.battery))
                .then_some(r.battery as u8),
            charging: (r.result == 0
                && r.stage == 9
                && (0..=100).contains(&r.battery)
                && (0..=1).contains(&r.charging))
            .then_some(r.charging == 1),
            bluetooth: match bt {
                0 => Some(false),
                1 => Some(true),
                _ => None,
            },
            native: r,
            bt_code: bt,
            at: Instant::now(),
        }
    }
    fn sample() -> Self {
        let mut r = StatusRead {
            stage: 0,
            result: -1,
            battery: -1,
            charging: -1,
        };
        // SAFETY: the C++ adapter fills four signed 32-bit integers synchronously.
        // The Bluetooth call accepts no handles or inputs and never starts discovery.
        unsafe { fm_fold_read(&mut r) }
        Self::decode(r, unsafe { fm_fold_bluetooth() })
    }
    fn visible(self) -> bool {
        self.battery.is_some() || self.bluetooth.is_some()
    }
    fn terminal(self) -> bool {
        // Fail closed on broker errors, including access denial or a new package ABI.
        // No further work in this process after a failed enumeration.
        self.native.result < 0 || self.bt_code == -3
    }
    #[cfg(feature = "fold-status")]
    fn evidence(self) -> serde_json::Value {
        serde_json::json!({"cross_device_battery_percent":self.battery,"charging":self.charging,
            "cross_device_hresult":format!("0x{:08X}",self.native.result),
            "cross_device_stage":self.native.stage,
            "classic_bluetooth_connected":self.bluetooth,
            "classic_bluetooth_code":self.bt_code,
            "measured_unix_seconds":catalog::now()})
    }
}

#[derive(Default)]
pub(super) struct Feed {
    last: Option<Reading>,
    pending: Option<Receiver<Reading>>,
    stopped: bool,
    sequence: u32,
}
impl Feed {
    pub fn mock() -> Self {
        Self {
            last: Some(Reading::decode(
                StatusRead {
                    stage: 9,
                    result: 0,
                    battery: 78,
                    charging: 1,
                },
                1,
            )),
            ..Default::default()
        }
    }
    pub fn refresh(&mut self, tx: &mut Tx) {
        self.stopped = false;
        self.last = None;
        self.poll(tx);
    }
    pub fn current(&self) -> Option<Reading> {
        self.last.filter(|r| r.at.elapsed() < EXPIRE && r.visible())
    }
    pub fn poll(&mut self, tx: &mut Tx) -> bool {
        let mut changed = false;
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(next) => {
                    self.pending = None;
                    self.sequence += 1;
                    self.last = Some(next);
                    self.stopped = next.terminal();
                    changed = true;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.stopped = true;
                    self.pending = None;
                    self.last = None;
                    return true;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some(last) = self.last
            && last.at.elapsed() >= EXPIRE
        {
            self.last = None;
            changed = true;
        }
        if self.stopped {
            if let Some(last) = self.last {
                tx.wake_after(EXPIRE.saturating_sub(last.at.elapsed()));
            }
            return changed;
        }
        if self.pending.is_none() {
            if let Some(last) = self.last
                && last.at.elapsed() < INTERVAL
            {
                tx.wake_after(INTERVAL.saturating_sub(last.at.elapsed()));
                return changed;
            }
            let (send, recv) = mpsc::channel();
            self.pending = Some(recv);
            std::thread::spawn(move || {
                let _ = send.send(Reading::sample());
            });
        }
        tx.wake_after(Duration::from_millis(250));
        changed
    }
}

// Use the actual Rune entry point and live status worker, with app inventory,
// preference writes and search workers suppressed. Export only the card subtree.
#[cfg(feature = "fold-status")]
pub(super) fn verify(dir: &std::path::Path) {
    let mut state = State::new(Prefs::default(), false);
    state.fold = Feed::default();
    state.probe_phone = true;
    let mut rt = spec()
        .with_state(state)
        .headless_runtime((1060., 760.), rune::Env::new(false, 1.));
    let start = Instant::now();
    let mut samples = Vec::new();
    let mut last_time = start;
    let mut recorded = 0;
    rt.frame(0.);
    while start.elapsed() < Duration::from_secs(50) && recorded < 2 {
        std::thread::sleep(Duration::from_millis(100));
        rt.frame(last_time.elapsed().as_secs_f64());
        last_time = Instant::now();
        let feed = &rt.state.fold;
        if feed.sequence == recorded {
            continue;
        }
        recorded = feed.sequence;
        let stopped = feed.stopped;
        let r = feed.last.unwrap();
        samples.push(r.evidence());
        std::fs::write(
            dir.join("status.json"),
            serde_json::to_string_pretty(&samples).unwrap(),
        )
        .unwrap();
        if r.visible() {
            for _ in 0..15 {
                rt.frame(1. / 60.);
            }
            let px = rt.capture_subtree_pixels("fold-card").unwrap();
            let (w, h) = px.size();
            image::save_buffer(
                dir.join(format!("card-{recorded}.png")),
                &px.rgba(),
                w,
                h,
                image::ColorType::Rgba8,
            )
            .unwrap();
            let tree = rt.accessibility_json().to_string();
            assert!(tree.contains("fold-card"));
            if let Some(p) = r.battery {
                assert!(tree.contains(&format!("{p}%")));
            }
            if let Some(bt) = r.bluetooth {
                assert!(tree.contains(if bt { "Connected" } else { "Disconnected" }));
            }
        }
        if stopped {
            break;
        }
    }
    if recorded != 2 || !dir.join("card-1.png").exists() || !dir.join("card-2.png").exists() {
        std::process::exit(1);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_status_is_not_a_disconnect() {
        for n in [-1, -2, -3] {
            let r = Reading::decode(
                StatusRead {
                    stage: 8,
                    result: -1,
                    battery: 0,
                    charging: -1,
                },
                n,
            );
            assert!(!r.visible());
            assert!(r.terminal());
        }
    }
    #[test]
    fn validate_sources_independently() {
        for n in [-1, 0, 45, 100, 101] {
            let r = Reading::decode(
                StatusRead {
                    stage: 9,
                    result: 0,
                    battery: n,
                    charging: -1,
                },
                0,
            );
            assert_eq!(r.battery.is_some(), (0..=100).contains(&n));
            assert_eq!(r.bluetooth, Some(false));
        }
        let denied = Reading::decode(
            StatusRead {
                stage: 9,
                result: 0x80070005u32 as i32,
                battery: 34,
                charging: -1,
            },
            1,
        );
        assert!(denied.terminal());
        assert_eq!(denied.battery, None);
        assert_eq!(denied.bluetooth, Some(true));
    }
}
