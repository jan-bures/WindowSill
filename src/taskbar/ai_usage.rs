mod sources;

use serde_json::Value;
use std::{sync::mpsc, time::Duration};

#[derive(Debug)]
pub struct Window {
    pub name: String,
    pub used: u32,
    pub remaining_seconds: Option<u64>,
    pub reset_local: String,
    pub pace: String,
}
#[derive(Debug)]
pub struct Provider {
    pub name: String,
    pub status: String,
    pub reason: Option<String>,
    pub windows: Vec<Window>,
}
impl Window {
    pub fn percent(&self, left: bool) -> u32 {
        if left { 100 - self.used } else { self.used }
    }
    pub fn duration_seconds(&self) -> Option<u64> {
        let lower = self.name.to_ascii_lowercase();
        match lower.as_str() {
            "monthly" => Some(30 * 86_400),
            "weekly" | "weekly (all)" => Some(7 * 86_400),
            s if s.starts_with("weekly") || s.contains("(weekly)") => Some(7 * 86_400),
            "daily" => Some(86_400),
            s if s.contains("(daily)") => Some(86_400),
            "5h session" => Some(5 * 3_600),
            s if s.contains("(5h)") => Some(5 * 3_600),
            s if s.contains("(monthly)") => Some(30 * 86_400),
            _ => parse_duration_seconds(&lower),
        }
    }
    pub fn even_pace_percent(&self, elapsed: u64, left: bool) -> Option<u32> {
        let total = self.duration_seconds()?;
        let rem = self.remaining_seconds?.saturating_sub(elapsed);
        if total == 0 || rem == 0 || rem >= total {
            return None;
        }
        let rem_pct = ((rem as f64 / total as f64) * 100.0)
            .round()
            .clamp(1.0, 99.0) as u32;
        Some(if left { rem_pct } else { 100 - rem_pct })
    }
    pub fn duration_rank(&self) -> (u64, u8) {
        let lower = self.name.to_ascii_lowercase();
        let generality = match lower.as_str() {
            "monthly" | "weekly" | "weekly (all)" | "daily" | "5h session" => 2,
            s if s.starts_with("weekly") => 1,
            _ => 0,
        };
        let secs = self
            .duration_seconds()
            .or(self.remaining_seconds)
            .unwrap_or(0);
        (secs, generality)
    }
    pub fn reset(&self, elapsed: u64) -> String {
        match (self.remaining_seconds, self.reset_local.as_str()) {
            (Some(seconds), local) => {
                let time = countdown(seconds.saturating_sub(elapsed));
                if local.is_empty() {
                    format!("Resets in {time}")
                } else {
                    format!("Resets in {time} · {local}")
                }
            }
            (None, "") if self.used == 0 => "Not started".into(),
            (None, "") => "Reset unavailable".into(),
            (None, local) => format!("Resets {local}"),
        }
    }
}
impl Provider {
    pub fn longest_window_index(&self) -> Option<usize> {
        self.windows
            .iter()
            .enumerate()
            .max_by(|(ia, a), (ib, b)| a.duration_rank().cmp(&b.duration_rank()).then(ib.cmp(ia)))
            .map(|(i, _)| i)
    }
    pub fn selected_window_index(&self, preferred: Option<&str>) -> Option<usize> {
        if let Some(name) = preferred
            && let Some(i) = self
                .windows
                .iter()
                .position(|w| w.name.eq_ignore_ascii_case(name))
        {
            return Some(i);
        }
        self.longest_window_index()
    }
    pub fn concentric_order(&self) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.windows.len()).collect();
        order.sort_by(|&a, &b| {
            self.windows[b]
                .duration_rank()
                .cmp(&self.windows[a].duration_rank())
                .then(a.cmp(&b))
        });
        order.truncate(3);
        order
    }
}
fn parse_duration_seconds(lower: &str) -> Option<u64> {
    for token in lower.split(|c: char| !c.is_ascii_alphanumeric()) {
        if token.len() < 2 {
            continue;
        }
        let (num, unit) = token.split_at(token.len() - 1);
        let Ok(n) = num.parse::<u64>() else { continue };
        let mult = match unit {
            "d" => 86_400,
            "h" => 3_600,
            "m" => 60,
            _ => continue,
        };
        return Some(n.saturating_mul(mult));
    }
    None
}
pub fn tier(used: u32) -> u8 {
    match used {
        85.. => 2,
        60.. => 1,
        _ => 0,
    }
}
fn window_name(value: &str) -> String {
    let v = value.trim();
    match v.to_ascii_lowercase().trim_end_matches("_window") {
        "300 min" | "300m" | "session" | "5h" => "5h Session",
        "1440 min" | "1440m" | "24h" | "daily" => "Daily",
        "weekly all models" => "Weekly (All)",
        "weekly fable" => "Weekly (Fable)",
        "weekly opus" => "Weekly (Opus)",
        "weekly sonnet" => "Weekly (Sonnet)",
        "weekly haiku" => "Weekly (Haiku)",
        "10080 min" | "10080m" | "7d" | "weekly" => "Weekly",
        "monthly" | "30d" | "cycle" | "" => "Monthly",
        "gemini-3-pro" | "gemini_3_pro" => "Gemini 3 Pro",
        "gemini-3-flash" | "gemini_3_flash" => "Gemini 3 Flash",
        _ => v,
    }
    .into()
}
fn countdown(seconds: u64) -> String {
    let hours = seconds / 3600;
    let mins = seconds % 3600 / 60;
    if hours >= 24 {
        format!("{}d {}h", hours / 24, hours % 24)
    } else if hours > 0 {
        format!("{hours}h {mins}m")
    } else if seconds < 60 && seconds > 0 {
        "<1m".into()
    } else {
        format!("{mins}m")
    }
}
fn usable(status: &str) -> bool {
    matches!(
        status.to_ascii_lowercase().as_str(),
        "ok" | "known" | "active" | "stale"
    )
}

// reset_local already contains local wall time. Do not shift it by its offset again.
fn reset_label(value: &str, today: [u16; 5]) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let Some(prefix) = value.get(..16).filter(|s| s.is_ascii()) else {
        return value.into();
    };
    let number = |range| prefix.get(range).and_then(|s: &str| s.parse::<u16>().ok());
    if &prefix[4..5] == "-"
        && &prefix[7..8] == "-"
        && &prefix[10..11] == "T"
        && &prefix[13..14] == ":"
        && let (Some(year), Some(month @ 1..=12), Some(day @ 1..=31), Some(0..=23), Some(0..=59)) = (
            number(0..4),
            number(5..7),
            number(8..10),
            number(11..13),
            number(14..16),
        )
        && day <= super::right::Day(year.into(), month, day).days()
    {
        let clock = &prefix[11..];
        if today[2..] == [day, month, year] {
            return clock.into();
        }
        return format!("{} {day} {clock}", MONTHS[month as usize - 1]);
    }
    value.into()
}
fn parse(bytes: &[u8], today: [u16; 5]) -> Option<Vec<Provider>> {
    let data: Value = serde_json::from_slice(bytes).ok()?;
    let mut providers = vec![];
    for p in data.as_array()? {
        let Some(id) = p["provider"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let name = match id.to_ascii_lowercase().as_str() {
            "claude" => "Claude",
            "codex" | "openai" => "Codex",
            "antigravity" => "Antigravity",
            "opencode-go" | "opencode_go" | "opencode go" | "opencode" => "OpenCode Go",
            "devin" => "Devin",
            "grok" | "grok-build" | "grok_build" | "grok build" | "xai" => "Grok Build",
            _ => {
                providers.push(Provider {
                    name: id.to_owned(),
                    status: "unknown".into(),
                    reason: p["reason"]
                        .as_str()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned),
                    windows: vec![],
                });
                continue;
            }
        }
        .to_owned();
        let status = p["status"].as_str().unwrap_or("ok");
        let mut windows = vec![];
        if usable(status) {
            for w in p["windows"].as_array().into_iter().flatten() {
                if !w["status"].is_null() && !w["status"].as_str().is_some_and(usable) {
                    continue;
                }
                let v = &w["used_percent"];
                let Some(used) = v
                    .as_f64()
                    .or_else(|| v.as_str()?.trim().trim_end_matches('%').parse().ok())
                    .filter(|v| v.is_finite() && *v >= 0.)
                else {
                    continue;
                };
                windows.push(Window {
                    name: window_name(
                        w["window"]
                            .as_str()
                            .or_else(|| w["model"].as_str())
                            .unwrap_or("cycle"),
                    ),
                    used: used.round().min(100.) as u32,
                    remaining_seconds: w["remaining_seconds"]
                        .as_f64()
                        .filter(|v| *v >= 0.)
                        .map(|v| v as u64),
                    reset_local: w["reset_local"]
                        .as_str()
                        .map(|s| reset_label(s, today))
                        .unwrap_or_default(),
                    pace: w["pace"]
                        .as_str()
                        .unwrap_or("")
                        .trim()
                        .to_ascii_lowercase()
                        .replace('_', " "),
                });
            }
        }
        providers.push(Provider {
            name,
            status: if usable(status) && windows.is_empty() {
                "Unavailable".into()
            } else {
                status.replace('_', " ")
            },
            reason: p["reason"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
            windows,
        });
    }
    providers.sort_by_key(|p| {
        if !p.windows.is_empty() {
            0
        } else if p.status.eq_ignore_ascii_case("not installed") {
            2
        } else {
            1
        }
    });
    Some(providers)
}

struct Worker {
    refresh: mpsc::SyncSender<()>,
    updates: mpsc::Receiver<Vec<Provider>>,
}
#[derive(Default)]
pub struct Usage {
    worker: Option<Worker>,
    sampled: std::collections::HashMap<String, std::time::Instant>,
    pub providers: Vec<Provider>,
    pub updated: Option<String>,
    pub failed: bool,
    pub loading: bool,
}
impl Usage {
    pub fn active(&self) -> impl Iterator<Item = &Provider> {
        self.providers.iter().filter(|p| !p.windows.is_empty())
    }

    pub fn elapsed(&self, p: &Provider) -> u64 {
        self.sampled
            .get(&p.name)
            .map_or(0, |at| at.elapsed().as_secs())
    }
    fn accept(&mut self, mut next: Vec<Provider>, now: std::time::Instant) {
        for old in &mut self.providers {
            if old.windows.is_empty()
                || !self
                    .sampled
                    .get(&old.name)
                    .is_some_and(|&at| now.saturating_duration_since(at) < Duration::from_secs(900))
            {
                continue;
            }
            if !next.iter().any(|p| p.name == old.name) {
                next.push(Provider {
                    name: old.name.clone(),
                    status: "unknown".into(),
                    reason: None,
                    windows: vec![],
                })
            }
        }
        for p in &mut next {
            if !p.windows.is_empty() {
                self.sampled.insert(p.name.clone(), now);
            } else if self
                .sampled
                .get(&p.name)
                .is_some_and(|&at| now.saturating_duration_since(at) < Duration::from_secs(900))
                && let Some(old) = self
                    .providers
                    .iter_mut()
                    .find(|old| old.name == p.name && !old.windows.is_empty())
            {
                p.windows = std::mem::take(&mut old.windows);
                p.status = "stale".into();
            }
        }
        next.sort_by_key(|p| {
            if !p.windows.is_empty() {
                0
            } else if p.status.eq_ignore_ascii_case("not installed") {
                2
            } else {
                1
            }
        });
        self.providers = next;
    }
    pub fn refresh(&mut self) {
        if let Some(worker) = &self.worker
            && !self.loading
        {
            self.loading = worker.refresh.try_send(()).is_ok();
        }
    }
    pub(super) fn poll(&mut self, active: bool, wake: &rune::Waker, clock: [u16; 5]) -> bool {
        if !active || cfg!(test) {
            if self.worker.is_some() {
                *self = Self::default();
                return true;
            }
            return false;
        }
        if self.worker.is_none() {
            let (refresh, manual) = mpsc::sync_channel(1);
            let (tx, updates) = mpsc::channel();
            let wake = wake.clone();
            std::thread::spawn(move || {
                let mut pace = sources::PaceTracker::new();
                loop {
                    if tx.send(sources::query_all(&mut pace)).is_err() {
                        break;
                    }
                    wake();
                    if let Err(mpsc::RecvTimeoutError::Disconnected) =
                        manual.recv_timeout(Duration::from_secs(300))
                    {
                        break;
                    }
                }
            });
            self.worker = Some(Worker { refresh, updates });
            self.loading = true;
            return true;
        }
        let Ok(next) = self.worker.as_ref().unwrap().updates.try_recv() else {
            return false;
        };
        self.loading = false;
        let any_live = next.iter().any(|p| !p.windows.is_empty());
        let had_live = self.providers.iter().any(|p| !p.windows.is_empty());
        self.failed = !any_live && had_live;
        self.accept(next, std::time::Instant::now());
        if any_live || !had_live {
            self.updated = Some(format!("{:02}:{:02}", clock[0], clock[1]));
        }
        true
    }
    pub fn fixture() -> Self {
        let window = |name: &str, used: f64, remaining: u64, local: &str| {
            serde_json::json!({
                "window":name,"used_percent":used,"remaining_seconds":remaining,"reset_local":local,
                "pace": if used >= 85. {"fast"} else {"on_track"}
            })
        };
        let rows = serde_json::json!([
            {"provider":"claude","status":"unknown"},
            {"provider":"codex","windows":[window("300m",58.,6660,"02:56"),window("10080m",6.1617,517680,"Dec 22 00:53")]},
            {"provider":"antigravity","windows":[window("Gemini 3 Pro",27.634,4380,"02:18"),window("Gemini 3 Flash",6.1617,2640,"01:49"),window("Claude Sonnet / Opus",100.,517680,"Dec 22 00:53")]},
            {"provider":"opencode-go","windows":[window("daily",49.,46800,"14:05"),window("cycle",69.,1378500,"Jan 1 00:00")]},
            {"provider":"devin","status":"stale","windows":[window("cycle",92.,1378500,"Jan 1 00:00")]}
        ]);
        Self {
            providers: parse(&serde_json::to_vec(&rows).unwrap(), [1, 5, 16, 12, 2026]).unwrap(),
            updated: Some("01:05".into()),
            ..Default::default()
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn parse(input: &[u8]) -> Option<Vec<Provider>> {
        super::parse(input, [14, 38, 16, 12, 2026])
    }
    #[test]
    fn known_and_stale_usage_feed_the_bars() {
        let providers = parse(br#"[
        {"provider":"codex","status":"known","windows":[
        {"window":"5h","status":"KNOWN","used_percent":42.5,"reset_local":"2026-12-16T16:30:00+01:00"},
        {"window":"7d","status":"stale","used_percent":79,"reset_local":"2026-12-18T09:00:00+01:00"},
        {"status":"unknown","used_percent":100}]},
        {"provider":"claude","status":"Stale","windows":[
        {"status":"ok","used_percent":94},{"status":null,"used_percent":0},{"used_percent":55},
        {"used_percent":"NaN"},{"used_percent":"inf"}]},
        {"provider":"devin","status":"unknown","windows":[{"used_percent":99}]}]"#).unwrap();
        let usage = Usage {
            providers,
            ..Default::default()
        };
        let w = &usage.providers[0].windows;
        assert_eq!(w.len(), 2);
        assert_eq!((w[0].used, w[0].reset_local.as_str()), (43, "16:30"));
        assert_eq!((w[1].used, w[1].reset_local.as_str()), (79, "Dec 18 09:00"));
        assert_eq!(usage.providers[1].windows.len(), 3);
        assert!(usage.providers[2].windows.is_empty());
        assert_eq!(usage.active().count(), 2);
        assert_eq!(tier(usage.providers[1].windows[0].used), 2);
    }
    #[test]
    fn short_and_invalid_resets_are_preserved() {
        for value in [
            "16:30",
            "Fri 09:00",
            "2026-02-31T12:30:00Z",
            "2026-12-16T25:30:00Z",
        ] {
            assert_eq!(reset_label(value, [0; 5]), value);
        }
    }
    #[test]
    fn partial_and_error_rows() {
        let input=br#"[null,{"provider":"claude","status":"ok","windows":[{"used_percent":"42.5","pace":null,"remaining_seconds":5400},{"used_percent":null},{"status":"error","used_percent":99}]},{"provider":"codex","windows":[{"used_percent":55}]},{"provider":"devin","status":"unconfigured","windows":[{"used_percent":100}]},{"provider":"unknown","windows":null}]"#;
        let s = Usage {
            providers: parse(input).unwrap(),
            ..Default::default()
        };
        assert_eq!(s.active().count(), 2);
        assert_eq!(s.providers[0].windows.len(), 1);
        assert_eq!(s.providers[0].windows[0].reset(0), "Resets in 1h 30m");
        assert_eq!(s.providers[2].status, "unconfigured");
        assert!(s.providers[3].windows.is_empty());
    }
    #[test]
    fn unknown_providers_do_not_take_a_slot_and_percentages_are_bounded() {
        let providers=parse(br#"[{"provider":"unknown","windows":[{"used_percent":47}]},
          {"provider":"other","windows":[{"used_percent":23}]},
          {"provider":"antigravity","windows":[{"model":"gemini-3-pro","used_percent":"102.5%"}]}]"#).unwrap();
        let usage = Usage {
            providers,
            ..Default::default()
        };
        assert_eq!(usage.active().count(), 1);
        let w = &usage.providers[0].windows[0];
        assert_eq!(w.name, "Gemini 3 Pro");
        assert_eq!((w.used, w.percent(true)), (100, 0));
    }
    #[test]
    fn empty_and_malformed() {
        assert!(parse(b"[]").unwrap().is_empty());
        assert!(parse(b"{}").is_none());
        assert!(parse(b"[invalid").is_none());
        assert_eq!(Usage::default().active().count(), 0);
    }
    #[test]
    fn summary_and_pace() {
        let u = Usage::fixture();
        assert_eq!(
            u.active().map(|p| p.name.as_str()).collect::<Vec<_>>(),
            ["Codex", "Antigravity", "OpenCode Go", "Devin"]
        );
        assert_eq!(u.providers.last().unwrap().name, "Claude");
        assert_eq!([0, 59, 60, 84, 85, 100].map(tier), [0, 0, 1, 1, 2, 2]);
    }
    #[test]
    fn aliases_and_model_names() {
        assert_eq!(window_name("10080 min"), "Weekly");
        assert_eq!(window_name("session"), "5h Session");
        assert_eq!(window_name("weekly all models"), "Weekly (All)");
        assert_eq!(window_name("weekly Fable"), "Weekly (Fable)");
        for (aliases, title) in [
            ("300m 5h 5h_window", "5h Session"),
            ("1440m 24h daily", "Daily"),
            ("10080m 7d weekly", "Weekly"),
            ("monthly 30d cycle", "Monthly"),
        ] {
            for v in aliases.split_whitespace() {
                assert_eq!(window_name(v), title)
            }
        }
        assert_eq!(window_name("Claude Sonnet / Opus"), "Claude Sonnet / Opus");
    }
    #[test]
    fn percentages_and_resets() {
        let u = Usage::fixture();
        let w = &u.providers[1].windows;
        assert_eq!((w[0].percent(false), w[0].percent(true)), (28, 72));
        assert_eq!(w[1].used, 6);
        assert_eq!(w[2].percent(true), 0);
        assert_eq!(w[2].reset(0), "Resets in 5d 23h · Dec 22 00:53");
        assert_eq!(w[1].reset(60), "Resets in 43m · 01:49");
        assert_eq!([6660, 2640, 0].map(countdown), ["1h 51m", "44m", "0m"]);
    }
    #[test]
    fn longest_window_is_default_and_concentric_orders_longest_first() {
        let u = Usage::fixture();
        // Codex: 5h Session (idx 0) vs Weekly (idx 1) -> Weekly wins by default
        assert_eq!(u.providers[0].longest_window_index(), Some(1));
        assert_eq!(u.providers[0].selected_window_index(None), Some(1));
        assert_eq!(
            u.providers[0].selected_window_index(Some("5h Session")),
            Some(0)
        );
        assert_eq!(
            u.providers[0].selected_window_index(Some("missing")),
            Some(1)
        );
        assert_eq!(u.providers[0].concentric_order(), vec![1, 0]);
        // Antigravity: Claude Sonnet / Opus (517680s, idx 2) > Gemini 3 Pro (4380s, idx 0) > Flash (2640s, idx 1)
        assert_eq!(u.providers[1].longest_window_index(), Some(2));
        assert_eq!(u.providers[1].concentric_order(), vec![2, 0, 1]);
        // OpenCode Go: Daily (idx 0) vs Monthly (idx 1) -> Monthly wins
        assert_eq!(u.providers[2].longest_window_index(), Some(1));
        assert_eq!(u.providers[2].concentric_order(), vec![1, 0]);
        // Devin: Monthly only
        assert_eq!(u.providers[3].longest_window_index(), Some(0));
        assert_eq!(u.providers[3].concentric_order(), vec![0]);
        // Grok Build alias parses cleanly
        let grok = parse(
            br#"[{"provider":"grok-build","status":"known","windows":[{"window":"weekly","used_percent":45.135,"remaining_seconds":114975,"reset_local":"2026-12-18T17:44:40+01:00"}]}]"#,
        )
        .unwrap();
        assert_eq!(grok[0].name, "Grok Build");
        assert_eq!(grok[0].windows[0].name, "Weekly");
        assert_eq!(grok[0].windows[0].used, 45);
    }

    #[test]
    fn even_pace_percent_matches_window_duration_and_mode() {
        // Codex Weekly (7d = 168h) with 2d 14h (62h) remaining => 37% left, 63% used.
        let codex_weekly = Window {
            name: "Weekly".into(),
            used: 78,
            remaining_seconds: Some(62 * 3600),
            reset_local: "Dec 22 00:53".into(),
            pace: String::new(),
        };
        assert_eq!(codex_weekly.even_pace_percent(0, true), Some(37));
        assert_eq!(codex_weekly.even_pace_percent(0, false), Some(63));

        // Antigravity parenthesized "(weekly)" and "(5h)" windows both resolve durations.
        let agy_weekly = Window {
            name: "Gemini Models (weekly)".into(),
            used: 72,
            remaining_seconds: Some(12 * 3600 + 53 * 60),
            reset_local: "22:51".into(),
            pace: String::new(),
        };
        assert_eq!(agy_weekly.duration_seconds(), Some(7 * 86_400));
        assert_eq!(agy_weekly.even_pace_percent(0, true), Some(8));
        assert_eq!(agy_weekly.even_pace_percent(0, false), Some(92));

        let agy_5h = Window {
            name: "Gemini Models (5h)".into(),
            used: 3,
            remaining_seconds: Some(4 * 3600 + 9 * 60),
            reset_local: "14:07".into(),
            pace: String::new(),
        };
        assert_eq!(agy_5h.duration_seconds(), Some(5 * 3600));
        assert_eq!(agy_5h.even_pace_percent(0, true), Some(83));
        assert_eq!(agy_5h.even_pace_percent(0, false), Some(17));

        // Missing or expired reset returns None.
        let not_started = Window {
            name: "5h Session".into(),
            used: 0,
            remaining_seconds: None,
            reset_local: String::new(),
            pace: String::new(),
        };
        assert_eq!(not_started.even_pace_percent(0, true), None);
        assert_eq!(agy_5h.even_pace_percent(5 * 3600, true), None);
    }
}

#[test]
fn unknown_does_not_extend_original_sample_lifetime() {
    let now = std::time::Instant::now();
    let mut usage = Usage::default();
    usage.accept(
        parse(
            br#"[{"provider":"claude","windows":[{"used_percent":0}]}]"#,
            [0; 5],
        )
        .unwrap(),
        now,
    );
    assert_eq!(usage.providers[0].windows[0].reset(0), "Not started");
    for seconds in [100, 899, 900] {
        usage.accept(parse(br#"[{"provider":"claude","status":"unknown"},{"provider":"codex","windows":[{"used_percent":42}]}]"#,[0;5]).unwrap(),now+Duration::from_secs(seconds));
        let p = usage.providers.iter().find(|p| p.name == "Claude").unwrap();
        assert_eq!(p.status, if seconds < 900 { "stale" } else { "unknown" });
        assert_eq!(p.windows.is_empty(), seconds == 900);
    }
}
