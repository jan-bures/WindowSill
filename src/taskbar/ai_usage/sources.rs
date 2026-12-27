//! Built-in local AI subscription usage and pacing engine.
//!
//! Queries HTTPS status endpoints via WinHTTP (pinned origins, no redirects,
//! 2 MiB cap) for Claude, OpenCode Go, Devin, and Grok Build, JSON-RPC over
//! stdio for Codex, and the installed `agy` CLI for Antigravity. Raw CLI
//! output, credentials, and account identifiers are never logged or persisted.

use super::{Provider, Window, window_name};
use crate::adapters::http;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    env, fs,
    io::{BufRead, BufReader, Read, Write},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const MAX_OUTPUT_BYTES: usize = 2 * 1024 * 1024;
const CLAUDE_USAGE_URL: &str = "https://api.anthropic.com/api/oauth/usage";
const CLAUDE_USER_AGENT: &str = "claude-cli/2.1.358 (external, cli)";
const OPENCODE_DEFAULT_ORIGIN: &str = "https://opencode.ai";
const DEVIN_API_ORIGIN: &str = "https://server.codeium.com";
const DEVIN_STATUS_URL: &str =
    "https://server.codeium.com/exa.seat_management_pb.SeatManagementService/GetUserStatus";
const GROK_USAGE_URL: &str =
    "https://api2.cursor.sh/aiserver.v1.DashboardService/GetCurrentPeriodUsage";
const GROK_PLAN_URL: &str =
    "https://api2.cursor.sh/aiserver.v1.DashboardService/GetPlanInfo";
const GROK_USER_AGENT: &str = "grok-cli/2.0.15";

#[derive(Debug, Clone)]
struct RawWindow {
    name: String,
    used_exact: f64,
    reset_epoch: Option<i64>,
    exhausted: bool,
}

#[derive(Debug, Clone)]
struct RawProvider {
    name: &'static str,
    status: String,
    reason: Option<String>,
    windows: Vec<RawWindow>,
}

impl RawProvider {
    fn issue(name: &'static str, status: &'static str, reason: impl Into<String>) -> Self {
        Self {
            name,
            status: status.into(),
            reason: Some(reason.into()),
            windows: vec![],
        }
    }
    fn not_installed(name: &'static str, cli: &str) -> Self {
        Self::issue(
            name,
            "not installed",
            format!("{cli} CLI not found on PATH"),
        )
    }
    fn sign_in(name: &'static str, reason: impl Into<String>) -> Self {
        Self::issue(name, "sign in", reason)
    }
    fn unavailable(name: &'static str, reason: impl Into<String>) -> Self {
        Self::issue(name, "unavailable", reason)
    }
    fn known(name: &'static str, windows: Vec<RawWindow>) -> Self {
        if windows.is_empty() {
            Self::unavailable(name, "No active usage windows reported")
        } else {
            Self {
                name,
                status: "known".into(),
                reason: None,
                windows,
            }
        }
    }
}

#[derive(Debug, Clone)]
struct Observation {
    provider: String,
    window: String,
    reset_epoch: i64,
    observed_at: i64,
    used: f64,
}

pub(super) struct PaceTracker {
    cache_path: Option<PathBuf>,
    history: Vec<Observation>,
}

impl PaceTracker {
    pub(super) fn new() -> Self {
        let cache_path = env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .map(|d| d.join("WindowSill").join("usage_observations.json"));
        let history = cache_path
            .as_deref()
            .and_then(load_observations)
            .unwrap_or_default();
        Self {
            cache_path,
            history,
        }
    }

    #[cfg(test)]
    fn in_memory() -> Self {
        Self {
            cache_path: None,
            history: vec![],
        }
    }

    fn apply_and_record(
        &mut self,
        raw: Vec<RawProvider>,
        now: i64,
        today: [u16; 5],
    ) -> Vec<Provider> {
        self.history
            .retain(|o| now.saturating_sub(o.observed_at) <= 3600 && o.observed_at <= now + 60);
        let mut additions = Vec::new();
        let mut out = Vec::with_capacity(raw.len());

        for p in raw {
            let mut windows = Vec::with_capacity(p.windows.len());
            for w in p.windows {
                let display_name = window_name(&w.name);
                let used_clamped = w.used_exact.clamp(0.0, 100.0);
                let pace = if w.exhausted || used_clamped >= 100.0 {
                    "exhausted".into()
                } else if let Some(reset_epoch) = w.reset_epoch {
                    let prior = self
                        .history
                        .iter()
                        .filter(|o| {
                            o.provider == p.name
                                && o.window == display_name
                                && o.reset_epoch == reset_epoch
                                && (60..=3600).contains(&(now - o.observed_at))
                                && o.used >= 0.0
                                && o.used <= used_clamped
                        })
                        .min_by_key(|o| o.observed_at);
                    if let Some(a) = prior {
                        let dt = (now - a.observed_at) as f64;
                        let rate = (used_clamped - a.used) / dt;
                        if rate > 0.0 {
                            let end = now as f64 + (100.0 - used_clamped) / rate;
                            if end < reset_epoch as f64 {
                                "runs out before reset".into()
                            } else {
                                "lasts until reset".into()
                            }
                        } else {
                            "lasts until reset".into()
                        }
                    } else {
                        String::new()
                    }
                } else {
                    String::new()
                };

                if let Some(reset_epoch) = w.reset_epoch {
                    additions.push(Observation {
                        provider: p.name.into(),
                        window: display_name.clone(),
                        reset_epoch,
                        observed_at: now,
                        used: used_clamped,
                    });
                }

                let remaining_seconds =
                    w.reset_epoch.filter(|&r| r > now).map(|r| (r - now) as u64);
                let reset_local = w
                    .reset_epoch
                    .map(|r| format_reset_local(r, today))
                    .unwrap_or_default();

                windows.push(Window {
                    name: display_name,
                    used: used_clamped.round().min(100.0) as u32,
                    remaining_seconds,
                    reset_local,
                    pace,
                });
            }
            let status = if windows.is_empty() && p.status == "known" {
                "unavailable".into()
            } else {
                p.status
            };
            out.push(Provider {
                name: p.name.into(),
                status,
                reason: p.reason,
                windows,
            });
        }

        self.history.extend(additions);
        if self.history.len() > 2000 {
            let drain = self.history.len() - 2000;
            self.history.drain(..drain);
        }
        if let Some(path) = &self.cache_path {
            save_observations(path, &self.history);
        }
        out.sort_by_key(|p| {
            if !p.windows.is_empty() {
                0
            } else if p.status.eq_ignore_ascii_case("not installed") {
                2
            } else {
                1
            }
        });
        out
    }
}

fn load_observations(path: &Path) -> Option<Vec<Observation>> {
    let raw = fs::read_to_string(path).ok()?;
    let arr = serde_json::from_str::<Value>(&raw)
        .ok()?
        .as_array()?
        .clone();
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let (Some(provider), Some(window), Some(reset_epoch), Some(observed_at), Some(used)) = (
            item["provider"].as_str(),
            item["window"].as_str(),
            item["reset_epoch"].as_i64(),
            item["observed_at"].as_i64(),
            item["used"].as_f64(),
        ) else {
            continue;
        };
        if used.is_finite() && (0.0..=100.0).contains(&used) {
            out.push(Observation {
                provider: provider.into(),
                window: window.into(),
                reset_epoch,
                observed_at,
                used,
            });
        }
    }
    Some(out)
}

fn save_observations(path: &Path, history: &[Observation]) {
    let Some(parent) = path.parent() else { return };
    if fs::create_dir_all(parent).is_err() {
        return;
    }
    let rows: Vec<Value> = history
        .iter()
        .map(|o| {
            json!({
                "provider": o.provider,
                "window": o.window,
                "reset_epoch": o.reset_epoch,
                "observed_at": o.observed_at,
                "used": o.used,
            })
        })
        .collect();
    let Ok(bytes) = serde_json::to_vec(&rows) else {
        return;
    };
    let tmp = path.with_extension("json.tmp");
    if fs::write(&tmp, bytes).is_ok() {
        let _ = fs::rename(&tmp, path);
    }
}

pub(super) fn query_all(pace: &mut PaceTracker) -> Vec<Provider> {
    let home = user_home();
    let now = utc_now();
    let today = super::super::desktop::clock();

    let raw = thread::scope(|scope| {
        let h_claude = scope.spawn(|| claude_usage(home.as_deref(), now));
        let h_codex = scope.spawn(move || codex_usage(now));
        let h_agy = scope.spawn(|| antigravity_usage(home.as_deref(), now));
        let h_opencode = scope.spawn(|| opencode_go_usage(home.as_deref(), now));
        let h_devin = scope.spawn(|| devin_usage(home.as_deref(), now));
        let h_grok = scope.spawn(|| grok_usage(home.as_deref(), now));

        vec![
            h_claude
                .join()
                .unwrap_or_else(|_| RawProvider::unavailable("Claude", "Claude check failed")),
            h_codex
                .join()
                .unwrap_or_else(|_| RawProvider::unavailable("Codex", "Codex check failed")),
            h_agy.join().unwrap_or_else(|_| {
                RawProvider::unavailable("Antigravity", "Antigravity check failed")
            }),
            h_opencode.join().unwrap_or_else(|_| {
                RawProvider::unavailable("OpenCode Go", "OpenCode check failed")
            }),
            h_devin
                .join()
                .unwrap_or_else(|_| RawProvider::unavailable("Devin", "Devin check failed")),
            h_grok.join().unwrap_or_else(|_| {
                RawProvider::unavailable("Grok Build", "Grok Build check failed")
            }),
        ]
    });

    pace.apply_and_record(raw, utc_now(), today)
}

fn utc_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn user_home() -> Option<PathBuf> {
    env::var_os("USERPROFILE")
        .or_else(|| env::var_os("HOME"))
        .map(PathBuf::from)
}

fn format_reset_local(epoch: i64, today: [u16; 5]) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    if epoch <= 0 {
        return String::new();
    }
    let [year, month, _, day, hour, min, _, _] = http::time(epoch as u64, true);
    if !(1..=12).contains(&month) {
        return String::new();
    }
    if today[2..] == [day, month, year] {
        format!("{hour:02}:{min:02}")
    } else {
        format!("{} {day} {hour:02}:{min:02}", MONTHS[month as usize - 1])
    }
}

fn parse_iso8601_utc(raw: &str) -> Option<i64> {
    let s = raw.trim();
    if !s.is_ascii() || s.len() < 19 {
        return None;
    }
    let (base, offset_secs) = if let Some(b) = s.strip_suffix('Z').or_else(|| s.strip_suffix('z')) {
        (b, 0i64)
    } else {
        let sign_pos = s[19..].rfind(['+', '-']).map(|p| p + 19)?;
        let (b, tz) = s.split_at(sign_pos);
        let sign = if tz.starts_with('-') { -1i64 } else { 1i64 };
        let tz = &tz[1..];
        let (hh, mm) = if let Some((h, m)) = tz.split_once(':') {
            (h.parse::<i64>().ok()?, m.parse::<i64>().ok()?)
        } else if tz.len() == 4 {
            (tz[..2].parse::<i64>().ok()?, tz[2..].parse::<i64>().ok()?)
        } else {
            return None;
        };
        if !(0..=23).contains(&hh) || !(0..=59).contains(&mm) {
            return None;
        }
        (b, sign * (hh * 3600 + mm * 60))
    };
    let utc = http::timestamp(base)? as i64;
    Some(utc - offset_secs)
}

#[cfg(test)]
fn local_wall_to_epoch(year: u16, month: u16, day: u16, hour: u16, minute: u16) -> Option<i64> {
    let wall = [year, month, 0, day, hour, minute, 0, 0];
    let target = http::system_timestamp(&wall)?;
    // Two fixed-point steps invert SystemTimeToTzSpecificLocalTimeEx with exact Windows DST rules.
    let mut guess = target;
    for _ in 0..2 {
        let local = http::time(guess.max(0) as u64, true);
        let local_as_utc = http::system_timestamp(&local)?;
        let offset = local_as_utc - guess;
        guess = target - offset;
    }
    Some(guess)
}

fn find_on_path(names: &[&str]) -> Option<PathBuf> {
    let path_var = env::var_os("PATH")?;
    for dir in env::split_paths(&path_var) {
        if dir.as_os_str().is_empty() {
            continue;
        }
        for name in names {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn build_command(exe: &Path, args: &[&str]) -> Command {
    let is_batch = exe
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"));
    let mut cmd = if is_batch {
        let mut c = Command::new("cmd.exe");
        c.arg("/D").arg("/C").arg(exe);
        c
    } else {
        Command::new(exe)
    };
    cmd.args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null());
    cmd
}

fn read_bounded<R: Read>(mut reader: R) -> Vec<u8> {
    let mut out = Vec::new();
    let _ = reader
        .by_ref()
        .take(MAX_OUTPUT_BYTES as u64)
        .read_to_end(&mut out);
    out
}

fn terminate_child(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

fn run_with_timeout(
    mut cmd: Command,
    timeout: Duration,
    cancel_on_stderr: Option<&'static [&'static str]>,
) -> Option<(i32, Vec<u8>, bool)> {
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().ok()?;
    let stdout = child.stdout.take()?;
    let stderr = child.stderr.take()?;

    let out_handle = thread::spawn(move || read_bounded(stdout));
    let flagged = Arc::new(AtomicBool::new(false));
    let flagged_err = Arc::clone(&flagged);
    let err_handle = thread::spawn(move || {
        if let Some(needles) = cancel_on_stderr {
            let mut reader = BufReader::new(stderr);
            let mut line = Vec::new();
            let mut total = 0usize;
            while total < MAX_OUTPUT_BYTES {
                line.clear();
                match reader.read_until(b'\n', &mut line) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        total += n;
                        let text = String::from_utf8_lossy(&line);
                        if needles.iter().any(|needle| text.contains(needle)) {
                            flagged_err.store(true, Ordering::SeqCst);
                            break;
                        }
                    }
                }
            }
        } else {
            let _ = read_bounded(stderr);
        }
    });

    let deadline = Instant::now() + timeout;
    let status = loop {
        if flagged.load(Ordering::SeqCst) {
            terminate_child(&mut child);
            break None;
        }
        match child.try_wait() {
            Ok(Some(st)) => break Some(st),
            Ok(None) => {
                if Instant::now() >= deadline {
                    terminate_child(&mut child);
                    break None;
                }
                thread::sleep(Duration::from_millis(30));
            }
            Err(_) => {
                terminate_child(&mut child);
                break None;
            }
        }
    };

    let bytes = out_handle.join().unwrap_or_default();
    let _ = err_handle.join();
    if flagged.load(Ordering::SeqCst) {
        return Some((1, vec![], true));
    }
    let code = status?.code().unwrap_or(1);
    Some((code, bytes, false))
}

fn json_number(v: &Value) -> Option<f64> {
    if v.is_boolean() {
        return None;
    }
    v.as_f64().filter(|n| n.is_finite())
}

// ---------------------------------------------------------------------------
// 1. Claude (`claude -p --no-session-persistence /usage`)
// ---------------------------------------------------------------------------

#[cfg(test)]
fn parse_month(mon: &str) -> Option<u16> {
    match mon {
        "Jan" => Some(1),
        "Feb" => Some(2),
        "Mar" => Some(3),
        "Apr" => Some(4),
        "May" => Some(5),
        "Jun" => Some(6),
        "Jul" => Some(7),
        "Aug" => Some(8),
        "Sep" => Some(9),
        "Oct" => Some(10),
        "Nov" => Some(11),
        "Dec" => Some(12),
        _ => None,
    }
}

#[cfg(test)]
fn parse_claude_reset(text: &str, now: i64) -> Option<i64> {
    // Format: "Nov 19, 9:59am (Europe/Prague)" or "Nov 19, 10am (UTC)"
    let text = text.trim();
    let (before_zone, zone_part) = text.rsplit_once(" (")?;
    let zone = zone_part.strip_suffix(')')?;
    if zone.is_empty() {
        return None;
    }
    let (date_part, time_part) = before_zone.split_once(", ")?;
    let (mon_str, day_str) = date_part.split_once(' ')?;
    let month = parse_month(mon_str)?;
    let day: u16 = day_str.parse().ok()?;
    if !(1..=31).contains(&day) {
        return None;
    }
    let (time_digits, is_pm) = if let Some(t) = time_part.strip_suffix("am") {
        (t, false)
    } else if let Some(t) = time_part.strip_suffix("pm") {
        (t, true)
    } else {
        return None;
    };
    let (hour_raw, minute) = if let Some((h, m)) = time_digits.split_once(':') {
        (h.parse::<u16>().ok()?, m.parse::<u16>().ok()?)
    } else {
        (time_digits.parse::<u16>().ok()?, 0u16)
    };
    if !(1..=12).contains(&hour_raw) || minute > 59 {
        return None;
    }
    let hour = (hour_raw % 12) + if is_pm { 12 } else { 0 };
    let is_utc = matches!(zone, "UTC" | "Etc/UTC" | "GMT");
    let current_year = http::time(now.max(0) as u64, !is_utc)[0];

    for year in [current_year, current_year + 1] {
        let epoch = if is_utc {
            http::system_timestamp(&[year, month, 0, day, hour, minute, 0, 0])?
        } else {
            local_wall_to_epoch(year, month, day, hour, minute)?
        };
        if epoch >= now - 60 {
            return Some(epoch);
        }
    }
    None
}

#[cfg(test)]
fn parse_claude(text: &str, now: i64) -> Option<RawProvider> {
    let mut windows = Vec::new();
    for raw_line in text.lines() {
        let line = raw_line.trim();
        let (name, rest) = if let Some(r) = line.strip_prefix("Current session: ") {
            ("session".to_owned(), r)
        } else if let Some(after) = line.strip_prefix("Current week (") {
            let (model, r) = after.split_once("): ")?;
            if !matches!(model, "all models" | "Fable" | "Opus" | "Sonnet" | "Haiku") {
                return None;
            }
            (format!("weekly {model}"), r)
        } else if line.starts_with("Current week") || line.starts_with("Current session") {
            return None;
        } else {
            continue;
        };

        let (pct_str, tail) = rest.split_once("% used")?;
        let used: f64 = pct_str.trim().parse().ok()?;
        if !used.is_finite() || !(0.0..=100.0).contains(&used) {
            return None;
        }

        let mut reset_epoch = None;
        let tail = tail.trim();
        if !tail.is_empty() {
            // Split on middle dot (U+00B7) or bullet (U+2022) segments.
            let mut segments = tail
                .split(['·', '•'])
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let mut found_reset = false;
            for seg in &mut segments {
                if let Some(reset_text) = seg.strip_prefix("resets ") {
                    let ts = parse_claude_reset(reset_text, now)?;
                    if ts <= now {
                        return None;
                    }
                    reset_epoch = Some(ts);
                    found_reset = true;
                } else if found_reset {
                    return None;
                }
            }
        }

        windows.push(RawWindow {
            name,
            used_exact: used,
            reset_epoch,
            exhausted: used >= 100.0,
        });
    }
    if windows.is_empty() {
        return None;
    }
    Some(RawProvider::known("Claude", windows))
}

fn claude_auth_diagnostic(home: Option<&Path>, now: i64) -> Option<RawProvider> {
    let dir = env::var_os("CLAUDE_CONFIG_DIR")
        .map(PathBuf::from)
        .or_else(|| home.map(|h| h.join(".claude")))?;
    let path = dir.join(".credentials.json");
    let Ok(raw) = fs::read_to_string(path) else {
        return Some(RawProvider::sign_in(
            "Claude",
            "Not signed in — run `claude` to log in",
        ));
    };
    let Ok(val) = serde_json::from_str::<Value>(&raw) else {
        return Some(RawProvider::sign_in(
            "Claude",
            "Stored login unreadable — run `claude` to sign in",
        ));
    };
    let Some(oauth) = val.get("claudeAiOauth").and_then(Value::as_object) else {
        return Some(RawProvider::sign_in(
            "Claude",
            "Not signed in — run `claude` to log in",
        ));
    };
    let has_token = oauth
        .get("accessToken")
        .and_then(Value::as_str)
        .is_some_and(|s| !s.is_empty());
    if !has_token {
        return Some(RawProvider::sign_in(
            "Claude",
            "Not signed in — run `claude` to log in",
        ));
    }
    if let Some(exp_ms) = oauth.get("expiresAt").and_then(json_number)
        && (exp_ms / 1000.0) <= now as f64
    {
        return Some(RawProvider::sign_in(
            "Claude",
            "Login expired — run `claude` to refresh",
        ));
    }
    None
}

fn claude_used_percent(obj: &serde_json::Map<String, Value>, keys: &[&str]) -> Option<f64> {
    for &key in keys {
        if let Some(v) = obj.get(key).filter(|v| !v.is_null()) {
            let used = json_number(v)?;
            if !(0.0..=100.0).contains(&used) {
                return None;
            }
            return Some(used);
        }
    }
    None
}

fn push_claude_window(
    windows: &mut Vec<RawWindow>,
    seen: &mut Vec<String>,
    label: String,
    used: f64,
    reset_val: Option<&Value>,
    now: i64,
) -> Option<()> {
    if seen.iter().any(|s| s == &label) {
        return Some(());
    }
    let reset_epoch = match reset_val.and_then(Value::as_str).map(str::trim) {
        Some(s) if !s.is_empty() => {
            let ts = parse_iso8601_utc(s)?;
            if ts <= now {
                if used == 0.0 {
                    None
                } else {
                    return None;
                }
            } else {
                Some(ts)
            }
        }
        Some(_) | None => None,
    };
    seen.push(label.clone());
    windows.push(RawWindow {
        name: label,
        used_exact: used,
        reset_epoch,
        exhausted: used >= 100.0,
    });
    Some(())
}

fn parse_claude_api(result: &Value, now: i64) -> Option<RawProvider> {
    let obj = result.as_object()?;
    let mut windows: Vec<RawWindow> = Vec::new();
    let mut seen: Vec<String> = Vec::new();

    if let Some(fh) = obj.get("five_hour").and_then(Value::as_object) {
        let used = claude_used_percent(fh, &["utilization_precise", "utilization"])?;
        push_claude_window(&mut windows, &mut seen, "session".into(), used, fh.get("resets_at"), now)?;
    }

    if let Some(limits) = obj.get("limits").and_then(Value::as_array) {
        for entry in limits {
            let e = entry.as_object()?;
            let kind = e.get("kind").and_then(Value::as_str);
            let group = e.get("group").and_then(Value::as_str);
            let label = if matches!(kind, Some("session" | "five_hour"))
                || matches!(group, Some("session" | "five_hour"))
            {
                "session".to_owned()
            } else if kind == Some("weekly_all")
                || (group == Some("weekly") && e.get("scope").is_none_or(Value::is_null))
            {
                "weekly all models".to_owned()
            } else if kind == Some("weekly_scoped") {
                let Some(scope) = e.get("scope").and_then(Value::as_object) else {
                    continue;
                };
                if scope.get("surface").is_some_and(|v| !v.is_null()) {
                    continue;
                }
                let Some(display) = scope
                    .get("model")
                    .and_then(Value::as_object)
                    .and_then(|m| m.get("display_name"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                else {
                    continue;
                };
                if !matches!(display, "Fable" | "Opus" | "Sonnet" | "Haiku") {
                    continue;
                }
                format!("weekly {display}")
            } else {
                continue;
            };
            let used = claude_used_percent(
                e,
                &["percent_precise", "percent", "utilization_precise", "utilization"],
            )?;
            push_claude_window(&mut windows, &mut seen, label, used, e.get("resets_at"), now)?;
        }
    }

    if !seen.iter().any(|s| s == "session")
        && obj.get("five_hour").is_some_and(Value::is_null)
    {
        seen.push("session".into());
        windows.insert(
            0,
            RawWindow {
                name: "session".into(),
                used_exact: 0.0,
                reset_epoch: None,
                exhausted: false,
            },
        );
    }

    if !windows.iter().any(|w| w.name.starts_with("weekly ")) {
        for (key, label) in [
            ("seven_day", "weekly all models"),
            ("seven_day_opus", "weekly Opus"),
            ("seven_day_sonnet", "weekly Sonnet"),
            ("seven_day_haiku", "weekly Haiku"),
        ] {
            if let Some(item) = obj.get(key).and_then(Value::as_object) {
                let used = claude_used_percent(item, &["utilization_precise", "utilization"])?;
                push_claude_window(&mut windows, &mut seen, label.into(), used, item.get("resets_at"), now)?;
            }
        }
    }

    if windows.is_empty() {
        return None;
    }
    Some(RawProvider::known("Claude", windows))
}

fn claude_credentials_path(home: Option<&Path>) -> Option<PathBuf> {
    let dir = env::var_os("CLAUDE_CONFIG_DIR")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| home.map(|h| h.join(".claude")))?;
    let path = dir.join(".credentials.json");
    path.is_file().then_some(path)
}

fn claude_usage_response(resp: Result<http::Response, http::Error>, now: i64) -> RawProvider {
    match resp {
        Ok(r) if r.status == 200 => serde_json::from_str::<Value>(&r.body)
            .ok()
            .and_then(|v| parse_claude_api(&v, now))
            .unwrap_or_else(|| {
                RawProvider::unavailable("Claude", "Claude returned invalid usage data")
            }),
        Ok(r) if matches!(r.status, 401 | 403) => {
            RawProvider::sign_in("Claude", "Login expired — run `claude` to refresh")
        }
        Ok(r) if matches!(r.status, 429 | 503) => {
            RawProvider::unavailable("Claude", "Claude API rate limited — retry later")
        }
        _ => RawProvider::unavailable("Claude", "Claude usage request failed"),
    }
}

fn claude_usage(home: Option<&Path>, now: i64) -> RawProvider {
    let Some(cred_path) = claude_credentials_path(home) else {
        if find_on_path(&["claude.exe", "claude.cmd", "claude"]).is_some() {
            return RawProvider::sign_in("Claude", "Not signed in — run `claude` to log in");
        }
        return RawProvider::not_installed("Claude", "claude");
    };
    if let Some(auth) = claude_auth_diagnostic(home, now) {
        return auth;
    }
    let Ok(raw) = fs::read_to_string(cred_path) else {
        return RawProvider::unavailable("Claude", "Claude credentials could not be read");
    };
    let Ok(val) = serde_json::from_str::<Value>(&raw) else {
        return RawProvider::sign_in("Claude", "Stored login unreadable — run `claude` to sign in");
    };
    let Some(token) = val
        .get("claudeAiOauth")
        .and_then(|o| o.get("accessToken"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|t| !t.is_empty() && t.bytes().all(|b| b.is_ascii_graphic()))
    else {
        return RawProvider::sign_in("Claude", "Not signed in — run `claude` to log in");
    };
    let auth = format!("Bearer {token}");
    let headers = [
        ("Authorization", auth.as_str()),
        ("anthropic-beta", "oauth-2025-04-20"),
        ("User-Agent", CLAUDE_USER_AGENT),
    ];
    claude_usage_response(http::get_raw(CLAUDE_USAGE_URL, &headers), now)
}

// ---------------------------------------------------------------------------
// 2. Codex (`codex app-server --stdio` JSON-RPC)
// ---------------------------------------------------------------------------

fn parse_codex(result: &Value, now: i64) -> Option<RawProvider> {
    let limits = result.get("rateLimits")?.as_object()?;
    let mut windows = Vec::new();
    for slot in ["primary", "secondary"] {
        let Some(w) = limits.get(slot) else { continue };
        if w.is_null() {
            continue;
        }
        let obj = w.as_object()?;
        let minutes = json_number(obj.get("windowDurationMins")?)?;
        let used = json_number(obj.get("usedPercent")?)?;
        let resets_at = json_number(obj.get("resetsAt")?)?;
        if minutes <= 0.0 || !(0.0..=100.0).contains(&used) || resets_at <= now as f64 {
            return None;
        }
        windows.push(RawWindow {
            name: format!("{} min", minutes.round() as u64),
            used_exact: used,
            reset_epoch: Some(resets_at.round() as i64),
            exhausted: used >= 100.0,
        });
    }
    if windows.is_empty() {
        return None;
    }
    Some(RawProvider::known("Codex", windows))
}

fn codex_usage(now: i64) -> RawProvider {
    let Some(exe) = find_on_path(&["codex.exe", "codex.cmd", "codex"]) else {
        return RawProvider::not_installed("Codex", "codex");
    };
    let mut cmd = build_command(&exe, &["app-server", "--stdio"]);
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let Ok(mut child) = cmd.spawn() else {
        return RawProvider::unavailable("Codex", "Failed to start Codex CLI");
    };
    let Some(mut stdin) = child.stdin.take() else {
        terminate_child(&mut child);
        return RawProvider::unavailable("Codex", "Failed to start Codex CLI");
    };
    let Some(stdout) = child.stdout.take() else {
        drop(stdin);
        terminate_child(&mut child);
        return RawProvider::unavailable("Codex", "Failed to start Codex CLI");
    };

    let (tx, rx) = mpsc::channel::<Option<Value>>();
    let reader = thread::spawn(move || {
        let mut buf = BufReader::new(stdout);
        let mut line = String::new();
        let mut total = 0usize;
        while total < MAX_OUTPUT_BYTES {
            line.clear();
            match buf.read_line(&mut line) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    total += n;
                    let parsed = serde_json::from_str::<Value>(&line).ok();
                    if tx.send(parsed).is_err() {
                        break;
                    }
                }
            }
        }
        let _ = tx.send(None);
    });

    let init = json!({
        "id": 1,
        "method": "initialize",
        "params": { "clientInfo": { "name": "WindowSill", "version": env!("CARGO_PKG_VERSION") } }
    });
    let mut result_val = None;
    let mut auth_error = false;
    let mut timed_out = false;
    if writeln!(stdin, "{init}").is_ok() && stdin.flush().is_ok() {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
                timed_out = true;
                break;
            };
            let msg = match rx.recv_timeout(remaining) {
                Ok(Some(m)) => m,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    timed_out = true;
                    break;
                }
                _ => break,
            };
            let Some(obj) = msg.as_object() else { break };
            if obj.get("id").and_then(Value::as_i64) == Some(1) {
                if obj.contains_key("error") {
                    break;
                }
                let initialized = json!({ "method": "initialized" });
                let req = json!({
                    "id": 2,
                    "method": "account/rateLimits/read",
                    "params": { "excludeResetCreditDetails": true }
                });
                if writeln!(stdin, "{initialized}").is_err()
                    || writeln!(stdin, "{req}").is_err()
                    || stdin.flush().is_err()
                {
                    break;
                }
            } else if obj.get("id").and_then(Value::as_i64) == Some(2) {
                if let Some(err) = obj.get("error") {
                    let msg_lower = err
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    auth_error = msg_lower.contains("auth")
                        || msg_lower.contains("login")
                        || msg_lower.contains("sign in")
                        || msg_lower.contains("unauthorized")
                        || msg_lower.contains("token");
                } else {
                    result_val = obj.get("result").cloned();
                }
                break;
            }
        }
    }

    drop(stdin);
    let stop_by = Instant::now() + Duration::from_secs(2);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < stop_by => thread::sleep(Duration::from_millis(25)),
            _ => {
                terminate_child(&mut child);
                break;
            }
        }
    }
    let _ = reader.join();

    if let Some(v) = result_val {
        return parse_codex(&v, now)
            .unwrap_or_else(|| RawProvider::unavailable("Codex", "No Codex rate-limit windows"));
    }
    if auth_error {
        RawProvider::sign_in("Codex", "Not signed in — run `codex login`")
    } else if timed_out {
        RawProvider::unavailable("Codex", "Codex CLI timed out")
    } else {
        RawProvider::unavailable("Codex", "Codex usage request failed — check login")
    }
}

// ---------------------------------------------------------------------------
// 3. Antigravity (`agy -p /usage --output-format json`)
// ---------------------------------------------------------------------------

fn parse_antigravity(result: &Value, now: i64) -> Option<RawProvider> {
    if result.get("status")?.as_str()? != "SUCCESS" {
        return None;
    }
    let command = result.get("command")?.as_object()?;
    if command.get("name")?.as_str()? != "usage" {
        return None;
    }
    let groups = command.get("data")?.get("groups")?.as_array()?;
    let mut windows = Vec::new();
    for group in groups {
        let g = group.as_object()?;
        let name = g.get("name")?.as_str()?.trim();
        if name.is_empty() || name.chars().any(char::is_control) {
            return None;
        }
        let buckets = g.get("buckets")?.as_array()?;
        for bucket in buckets {
            let b = bucket.as_object()?;
            let Some(period) = b.get("window").and_then(Value::as_str) else {
                continue;
            };
            if !matches!(period, "5h" | "weekly") {
                continue;
            }
            let Some(remaining) = b.get("remaining_fraction").and_then(json_number) else {
                continue;
            };
            if !(0.0..=1.0).contains(&remaining) {
                continue;
            }
            let reset_epoch = match b.get("reset_time").and_then(Value::as_str) {
                Some(s) if !s.is_empty() => {
                    let Some(ts) = parse_iso8601_utc(s).filter(|&ts| ts > now) else {
                        continue;
                    };
                    Some(ts)
                }
                _ => None,
            };
            let used = ((1.0 - remaining) * 100.0).clamp(0.0, 100.0);
            windows.push(RawWindow {
                name: format!("{name} ({period})"),
                used_exact: used,
                reset_epoch,
                exhausted: used >= 100.0,
            });
        }
    }
    if windows.is_empty() {
        return None;
    }
    Some(RawProvider::known("Antigravity", windows))
}

fn antigravity_executable(home: Option<&Path>) -> Option<PathBuf> {
    if let Some(exe) = find_on_path(&["agy.exe", "agy.cmd", "agy"]) {
        return Some(exe);
    }
    if let Some(local) = env::var_os("LOCALAPPDATA") {
        let candidate = PathBuf::from(local).join("agy").join("bin").join("agy.exe");
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    let arch = if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x64"
    };
    let mut roots = Vec::new();
    if let Some(t3) = env::var_os("T3CODE_HOME") {
        roots.push(PathBuf::from(t3));
    }
    if let Some(h) = home {
        roots.push(h.join(".t3"));
    }
    for root in roots {
        let managed = root
            .join("tools")
            .join("antigravity-acp")
            .join(format!("win32-{arch}"));
        let Ok(raw) = fs::read_to_string(managed.join("active.json")) else {
            continue;
        };
        let Ok(val) = serde_json::from_str::<Value>(&raw) else {
            continue;
        };
        let Some(release_id) = val.get("releaseId").and_then(Value::as_str) else {
            continue;
        };
        if release_id.len() == 64
            && release_id
                .bytes()
                .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        {
            let candidate = managed.join("versions").join(release_id).join("agy.exe");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn antigravity_env(source: &HashMap<String, String>) -> HashMap<String, String> {
    let mut env_map: HashMap<String, String> = source
        .iter()
        .filter(|(k, _)| {
            let up = k.to_ascii_uppercase();
            !up.starts_with("ANTIGRAVITY_")
                && !up.starts_with("AGY_ACP_")
                && up != "AGY_CLI_FORCE_FILE_TOKEN_STORAGE"
        })
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();

    let gemini_key = env_map
        .keys()
        .find(|k| k.eq_ignore_ascii_case("GEMINI_HOME"))
        .cloned();
    if let Some(gk) = gemini_key {
        let gh = PathBuf::from(&env_map[&gk]);
        let app_data = source
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("ANTIGRAVITY_APP_DATA_DIR"))
            .map(|(_, v)| PathBuf::from(v));
        let is_acp_parent = app_data
            .as_deref()
            .and_then(Path::parent)
            .is_some_and(|p| p == gh.as_path());
        let acp_only = gh.join("antigravity-acp").is_dir() && !gh.join("antigravity-cli").is_dir();
        if is_acp_parent || acp_only {
            env_map.remove(&gk);
        }
    }
    env_map
}

fn parse_semver(raw: &str) -> Option<(u32, u32, u32)> {
    let mut parts = raw.trim().split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

unsafe extern "C" {
    fn fm_read_generic_credential(target: *const u16, dest: *mut u8, cap: u32, used: *mut u32)
        -> i32;
}

fn antigravity_has_windows_keyring_token() -> bool {
    let wide: Vec<u16> = "gemini:antigravity".encode_utf16().chain([0]).collect();
    let mut buf = vec![0u8; 8 * 1024];
    let mut used = 0u32;
    let rc = unsafe {
        fm_read_generic_credential(wide.as_ptr(), buf.as_mut_ptr(), buf.len() as u32, &mut used)
    };
    buf.fill(0);
    rc == 1
}

#[derive(Clone, PartialEq, Eq)]
struct BinarySig {
    path: PathBuf,
    len: u64,
    modified: SystemTime,
}

fn binary_signature(path: &Path) -> Option<BinarySig> {
    let meta = fs::metadata(path).ok()?;
    Some(BinarySig {
        path: path.to_path_buf(),
        len: meta.len(),
        modified: meta.modified().ok()?,
    })
}

fn agy_version_cache() -> &'static Mutex<Option<BinarySig>> {
    static CACHE: OnceLock<Mutex<Option<BinarySig>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

fn antigravity_usage(home: Option<&Path>, now: i64) -> RawProvider {
    let Some(exe) = antigravity_executable(home) else {
        return RawProvider::not_installed("Antigravity", "agy");
    };
    let source_env: HashMap<String, String> = env::vars().collect();
    let mut clean_env = antigravity_env(&source_env);
    clean_env.insert("AGY_CLI_DISABLE_AUTO_UPDATE".into(), "true".into());
    let has_file_token = home.is_some_and(|h| {
        h.join(".gemini")
            .join("antigravity-cli")
            .join("antigravity-oauth-token")
            .is_file()
    });
    if !has_file_token && antigravity_has_windows_keyring_token() {
        clean_env.retain(|k, _| {
            !k.eq_ignore_ascii_case("SSH_CLIENT")
                && !k.eq_ignore_ascii_case("SSH_CONNECTION")
                && !k.eq_ignore_ascii_case("SSH_TTY")
        });
    }

    let sig = binary_signature(&exe);
    let version_verified = sig.as_ref().is_some_and(|s| {
        agy_version_cache()
            .lock()
            .ok()
            .and_then(|g| g.as_ref().map(|cached| cached == s))
            .unwrap_or(false)
    });
    if !version_verified {
        let mut ver_cmd = build_command(&exe, &["--version"]);
        ver_cmd.env_clear().envs(&clean_env);
        let Some((code, stdout, _)) = run_with_timeout(ver_cmd, Duration::from_secs(15), None) else {
            return RawProvider::unavailable("Antigravity", "Antigravity CLI timed out");
        };
        let version = String::from_utf8_lossy(&stdout);
        if code != 0 || parse_semver(&version).is_none_or(|v| v < (1, 5, 14)) {
            return RawProvider::issue(
                "Antigravity",
                "update",
                "Antigravity CLI 1.5.14 or newer is required",
            );
        }
        if let Some(s) = sig
            && let Ok(mut guard) = agy_version_cache().lock()
        {
            *guard = Some(s);
        }
    }

    let mut cmd = build_command(
        &exe,
        &[
            "--settings",
            r#"{"disableSlashCommands":false}"#,
            "--log-file",
            "NUL",
            "-p",
            "/usage",
            "--output-format",
            "json",
        ],
    );
    cmd.env_clear().envs(&clean_env);
    let Some((code, stdout, auth_required)) = run_with_timeout(
        cmd,
        Duration::from_secs(60),
        Some(&["Authentication required", "Please sign in"]),
    ) else {
        return RawProvider::unavailable("Antigravity", "Antigravity CLI timed out");
    };
    if auth_required {
        return RawProvider::sign_in("Antigravity", "Not signed in — run `agy` to sign in");
    }
    if code != 0 {
        return RawProvider::unavailable("Antigravity", "agy /usage failed — check sign-in");
    }
    serde_json::from_slice::<Value>(&stdout)
        .ok()
        .and_then(|v| parse_antigravity(&v, now))
        .unwrap_or_else(|| {
            RawProvider::unavailable("Antigravity", "agy /usage returned invalid quota data")
        })
}

// ---------------------------------------------------------------------------
// 4. OpenCode Go (read-only SQLite credential + direct HTTPS GET /zen/go/v1/usage)
// ---------------------------------------------------------------------------

unsafe extern "C" {
    fn fm_read_opencode_credential(path: *const u16, dest: *mut u8, cap: u32, used: *mut u32)
        -> i32;
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct OpenCodeCredential {
    token: String,
    org_id: Option<String>,
    origin: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum OpenCodeCredResult {
    Ready(OpenCodeCredential),
    Expired,
    Invalid,
}

fn opencode_origin(server: Option<&str>) -> Option<String> {
    let raw = match server.map(str::trim).filter(|s| !s.is_empty()) {
        Some(s) => s,
        None => return Some(OPENCODE_DEFAULT_ORIGIN.into()),
    };
    let rest = raw.strip_prefix("https://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    if authority.is_empty()
        || authority.contains('@')
        || authority.contains('\\')
        || authority.chars().any(char::is_control)
    {
        return None;
    }
    let host = match authority.split_once(':') {
        Some((h, port)) if port == "443" => h,
        Some(_) => return None,
        None => authority,
    };
    if host.is_empty()
        || !host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.'))
    {
        return None;
    }
    Some(format!("https://{host}"))
}

fn parse_opencode_credential(value: &Value, now: i64) -> OpenCodeCredResult {
    let Some(obj) = value.as_object() else {
        return OpenCodeCredResult::Invalid;
    };
    let kind = obj.get("type").and_then(Value::as_str);
    let token = match kind {
        Some("oauth") => {
            if let Some(expires_ms) = obj.get("expires").and_then(json_number)
                && expires_ms <= (now as f64) * 1000.0
            {
                return OpenCodeCredResult::Expired;
            }
            obj.get("access").and_then(Value::as_str)
        }
        Some("key") | Some("api") => obj.get("key").and_then(Value::as_str),
        None => obj
            .get("access")
            .and_then(Value::as_str)
            .or_else(|| obj.get("key").and_then(Value::as_str)),
        Some(_) => None,
    };
    let Some(token) = token.map(str::trim).filter(|t| {
        !t.is_empty() && t.bytes().all(|b| b.is_ascii_graphic())
    }) else {
        return OpenCodeCredResult::Invalid;
    };
    let meta = obj.get("metadata").and_then(Value::as_object);
    let org_id = meta
        .and_then(|m| m.get("orgID"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_graphic()))
        .map(str::to_owned);
    let Some(origin) = opencode_origin(meta.and_then(|m| m.get("server")).and_then(Value::as_str))
    else {
        return OpenCodeCredResult::Invalid;
    };
    OpenCodeCredResult::Ready(OpenCodeCredential {
        token: token.to_owned(),
        org_id,
        origin,
    })
}

fn parse_opencode_reset(v: &Value) -> Option<i64> {
    if let Some(s) = v.as_str() {
        return parse_iso8601_utc(s);
    }
    let n = json_number(v)?;
    if n <= 0.0 {
        return None;
    }
    if n > 1e11 {
        Some((n / 1000.0).round() as i64)
    } else {
        Some(n.round() as i64)
    }
}

fn parse_opencode_go(result: &Value, now: i64) -> Option<RawProvider> {
    let usage = result.as_object()?.get("usage")?.as_object()?;
    let specs = [
        ("rolling", "5h"),
        ("weekly", "weekly"),
        ("monthly", "monthly"),
    ];
    let mut windows = Vec::with_capacity(3);
    for (key, label) in specs {
        let meter = usage.get(key)?.as_object()?;
        let used = json_number(meter.get("percent")?)?;
        if !(0.0..=100.0).contains(&used) {
            return None;
        }
        let limited = if let Some(status) = meter.get("status") {
            status.as_str()? == "rate-limited"
        } else {
            meter.get("limited")?.as_bool()?
        };
        let reset_epoch = parse_opencode_reset(meter.get("resetsAt")?)?;
        windows.push(RawWindow {
            name: label.into(),
            used_exact: used,
            reset_epoch: (reset_epoch > now).then_some(reset_epoch),
            exhausted: limited || used >= 100.0,
        });
    }
    Some(RawProvider::known("OpenCode Go", windows))
}

fn opencode_db_path_from(xdg_data_home: Option<&Path>, home: Option<&Path>) -> Option<PathBuf> {
    if let Some(xdg) = xdg_data_home.filter(|p| !p.as_os_str().is_empty()) {
        return Some(xdg.join("opencode").join("opencode.db"));
    }
    Some(
        home?
            .join(".local")
            .join("share")
            .join("opencode")
            .join("opencode.db"),
    )
}

fn opencode_db_path(home: Option<&Path>) -> Option<PathBuf> {
    let xdg = env::var_os("XDG_DATA_HOME").map(PathBuf::from);
    opencode_db_path_from(xdg.as_deref(), home)
}

fn read_opencode_credential_file(db_path: &Path) -> Result<Option<Value>, ()> {
    let wide: Vec<u16> = db_path
        .as_os_str()
        .to_string_lossy()
        .encode_utf16()
        .chain([0])
        .collect();
    let mut buf = vec![0u8; 64 * 1024];
    let mut used = 0u32;
    let rc = unsafe {
        fm_read_opencode_credential(wide.as_ptr(), buf.as_mut_ptr(), buf.len() as u32, &mut used)
    };
    match rc {
        1 => {
            buf.truncate(used as usize);
            serde_json::from_slice::<Value>(&buf).map(Some).map_err(|_| ())
        }
        0 => Ok(None),
        _ => Err(()),
    }
}

fn opencode_executable(home: Option<&Path>) -> Option<PathBuf> {
    if let Some(exe) = find_on_path(&["opencode.exe", "opencode.cmd", "opencode"]) {
        return Some(exe);
    }
    let candidate = home?.join(".opencode").join("bin").join("opencode.exe");
    candidate.is_file().then_some(candidate)
}

fn opencode_usage_response(resp: Result<http::Response, http::Error>, now: i64) -> RawProvider {
    match resp {
        Ok(r) if r.status == 200 => serde_json::from_str::<Value>(&r.body)
            .ok()
            .and_then(|v| parse_opencode_go(&v, now))
            .unwrap_or_else(|| {
                RawProvider::unavailable("OpenCode Go", "OpenCode returned invalid usage data")
            }),
        Ok(r) if r.status == 401 => {
            RawProvider::sign_in("OpenCode Go", "Login expired — run `opencode auth login`")
        }
        Ok(r) if r.status == 403 => {
            RawProvider::issue("OpenCode Go", "no plan", "No active OpenCode Go subscription")
        }
        Ok(r) if matches!(r.status, 429 | 503) => {
            RawProvider::unavailable("OpenCode Go", "OpenCode API rate limited — retry later")
        }
        _ => RawProvider::unavailable("OpenCode Go", "OpenCode usage request failed"),
    }
}

fn opencode_go_usage(home: Option<&Path>, now: i64) -> RawProvider {
    let Some(db_path) = opencode_db_path(home).filter(|p| p.is_file()) else {
        if opencode_executable(home).is_some() {
            return RawProvider::sign_in(
                "OpenCode Go",
                "Not signed in — run `opencode auth login`",
            );
        }
        return RawProvider::not_installed("OpenCode Go", "opencode");
    };
    let cred_value = match read_opencode_credential_file(&db_path) {
        Ok(Some(v)) => v,
        Ok(None) => {
            return RawProvider::sign_in(
                "OpenCode Go",
                "Not signed in — run `opencode auth login`",
            );
        }
        Err(()) => {
            return RawProvider::unavailable(
                "OpenCode Go",
                "OpenCode credentials could not be read",
            );
        }
    };
    let cred = match parse_opencode_credential(&cred_value, now) {
        OpenCodeCredResult::Ready(c) => c,
        OpenCodeCredResult::Expired => {
            return RawProvider::sign_in(
                "OpenCode Go",
                "Login expired — run `opencode auth login`",
            );
        }
        OpenCodeCredResult::Invalid => {
            return RawProvider::sign_in(
                "OpenCode Go",
                "Not signed in — run `opencode auth login`",
            );
        }
    };
    let url = format!("{}/zen/go/v1/usage", cred.origin);
    let auth = format!("Bearer {}", cred.token);
    let mut headers = vec![("Authorization", auth.as_str())];
    if let Some(org_id) = cred.org_id.as_deref() {
        headers.push(("x-opencode-org-id", org_id));
    }
    opencode_usage_response(http::get_raw(&url, &headers), now)
}

// ---------------------------------------------------------------------------
// 5. Devin (pinned HTTPS POST to SeatManagementService/GetUserStatus)
// ---------------------------------------------------------------------------

fn parse_devin_toml(raw: &str) -> Option<(String, Option<String>)> {
    let mut api_key = None;
    let mut server_url = None;
    let mut in_section = false;
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            in_section = true;
            continue;
        }
        if in_section {
            continue;
        }
        let Some((k, v)) = trimmed.split_once('=') else {
            continue;
        };
        let key = k.trim();
        if !matches!(key, "windsurf_api_key" | "api_server_url") {
            continue;
        }
        let val = parse_toml_string(v.trim())?;
        if key == "windsurf_api_key" {
            api_key = Some(val);
        } else {
            server_url = Some(val);
        }
    }
    let key = api_key?.trim().to_owned();
    if key.is_empty() {
        return None;
    }
    Some((key, server_url))
}

fn parse_toml_string(v: &str) -> Option<String> {
    if let Some(rest) = v.strip_prefix('"') {
        let mut out = String::new();
        let mut chars = rest.chars();
        while let Some(c) = chars.next() {
            match c {
                '"' => return Some(out),
                '\\' => match chars.next()? {
                    '\\' => out.push('\\'),
                    '"' => out.push('"'),
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    _ => return None,
                },
                _ => out.push(c),
            }
        }
        None
    } else if let Some(rest) = v.strip_prefix('\'') {
        let end = rest.find('\'')?;
        Some(rest[..end].to_owned())
    } else {
        None
    }
}

fn devin_reset_unix(v: &Value) -> Option<Option<i64>> {
    if v.is_null() {
        return Some(None);
    }
    let ts = if let Some(s) = v.as_str() {
        if s.is_empty() || s.len() > 12 || !s.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        s.parse::<i64>().ok()?
    } else {
        let n = json_number(v)?;
        if n < 0.0 {
            return None;
        }
        n.round() as i64
    };
    Some((ts != 0).then_some(ts))
}

fn parse_devin(result: &Value, now: i64) -> Option<RawProvider> {
    let plan_status = result.get("userStatus")?.get("planStatus")?.as_object()?;
    let plan_info = match plan_status.get("planInfo") {
        None | Some(Value::Null) => None,
        Some(v) => Some(v.as_object()?),
    };
    let hide_daily = match plan_info.and_then(|p| p.get("hideDailyQuota")) {
        None => false,
        Some(v) => v.as_bool()?,
    };
    let hide_weekly = match plan_info.and_then(|p| p.get("hideWeeklyQuota")) {
        None => false,
        Some(v) => v.as_bool()?,
    };
    let billing_strategy = match plan_info.and_then(|p| p.get("billingStrategy")) {
        None | Some(Value::Null) => None,
        Some(v) => Some(v.as_str()?),
    };

    let specs = [
        (
            "daily",
            "dailyQuotaRemainingPercent",
            "dailyQuotaResetAtUnix",
            hide_daily,
        ),
        (
            "weekly",
            "weeklyQuotaRemainingPercent",
            "weeklyQuotaResetAtUnix",
            hide_weekly,
        ),
    ];
    let mut windows = Vec::new();
    for (label, pct_key, reset_key, hidden) in specs {
        if hidden {
            continue;
        }
        let pct_val = plan_status.get(pct_key).filter(|v| !v.is_null());
        let reset_val = plan_status.get(reset_key).filter(|v| !v.is_null());
        if pct_val.is_none() && reset_val.is_none() {
            continue;
        }
        let reset = match reset_val {
            Some(v) => devin_reset_unix(v)?,
            None => None,
        };
        if let Some(ts) = reset
            && ts <= now
        {
            return None;
        }
        let remaining = if let Some(v) = pct_val {
            json_number(v)?
        } else if billing_strategy == Some("BILLING_STRATEGY_QUOTA") && reset.is_some() {
            // Proto3 JSON omits zero scalar values (0% remaining == 100% used).
            0.0
        } else {
            return None;
        };
        if !(0.0..=100.0).contains(&remaining) {
            return None;
        }
        let used = (100.0 - remaining).clamp(0.0, 100.0);
        windows.push(RawWindow {
            name: label.into(),
            used_exact: used,
            reset_epoch: reset,
            exhausted: used >= 100.0,
        });
    }
    if windows.is_empty() {
        if billing_strategy.is_some_and(|b| b != "BILLING_STRATEGY_QUOTA") {
            return Some(RawProvider::issue(
                "Devin",
                "no plan",
                "Devin plan has no percentage quota",
            ));
        }
        return None;
    }
    Some(RawProvider::known("Devin", windows))
}

fn devin_credentials_path(home: Option<&Path>) -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(appdata) = env::var_os("APPDATA") {
        candidates.push(
            PathBuf::from(appdata)
                .join("devin")
                .join("credentials.toml"),
        );
    }
    if let Some(h) = home {
        candidates.push(
            h.join("AppData")
                .join("Roaming")
                .join("devin")
                .join("credentials.toml"),
        );
        candidates.push(h.join(".config").join("devin").join("credentials.toml"));
    }
    candidates.into_iter().find(|p| p.is_file())
}

fn devin_usage(home: Option<&Path>, now: i64) -> RawProvider {
    let Some(cred_path) = devin_credentials_path(home) else {
        if find_on_path(&["devin.exe", "devin.cmd", "devin"]).is_some() {
            return RawProvider::sign_in("Devin", "Not signed in — run `devin auth login`");
        }
        return RawProvider::not_installed("Devin", "devin");
    };
    let Ok(raw_toml) = fs::read_to_string(cred_path) else {
        return RawProvider::unavailable("Devin", "Devin credentials could not be read");
    };
    let Some((api_key, server_url)) = parse_devin_toml(&raw_toml) else {
        return RawProvider::sign_in("Devin", "Missing API key — run `devin auth login`");
    };
    if let Some(url) = server_url
        && url.trim_end_matches('/') != DEVIN_API_ORIGIN
    {
        return RawProvider::unavailable("Devin", "Custom Devin API server URL is not supported");
    }
    let body = json!({
        "metadata": {
            "api_key": api_key,
            "ide_name": "chisel",
            "ide_version": "1.0.0",
            "extension_name": "chisel",
            "extension_version": "1.0.0",
        }
    })
    .to_string();
    // Pinned HTTPS origin, redirects disabled by fm_http.
    match http::post_json(DEVIN_STATUS_URL, &body) {
        Ok(v) => {
            if v.get("userStatus")
                .and_then(|u| u.get("planStatus"))
                .is_some_and(Value::is_null)
            {
                return RawProvider::issue("Devin", "no plan", "No active Devin plan");
            }
            parse_devin(&v, now)
                .unwrap_or_else(|| RawProvider::unavailable("Devin", "Devin status format changed"))
        }
        Err(http::Error::Reauth) => {
            RawProvider::sign_in("Devin", "Login expired — run `devin auth login`")
        }
        Err(http::Error::Throttle(_)) => {
            RawProvider::unavailable("Devin", "Devin API rate limited — retry later")
        }
        Err(_) => RawProvider::unavailable("Devin", "Devin status request failed"),
    }
}

// ---------------------------------------------------------------------------
// 6. Grok Build (`grok usage --json`)
// ---------------------------------------------------------------------------

#[cfg(test)]
fn parse_grok(result: &Value, now: i64) -> Option<RawProvider> {
    if result.get("status")?.as_str()? != "ok" {
        return None;
    }
    let period = result
        .get("period")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("weekly")
        .to_ascii_lowercase();
    let used = json_number(result.get("usedPercent")?)?;
    if !(0.0..=100.0).contains(&used) {
        return None;
    }
    let reset_epoch = match result.get("resetsAt").and_then(Value::as_str) {
        Some(s) if !s.trim().is_empty() => {
            let ts = parse_iso8601_utc(s)?;
            (ts > now).then_some(ts)
        }
        _ => None,
    };
    Some(RawProvider::known(
        "Grok Build",
        vec![RawWindow {
            name: period,
            used_exact: used,
            reset_epoch,
            exhausted: used >= 100.0,
        }],
    ))
}

fn grok_executable(home: Option<&Path>) -> Option<PathBuf> {
    if let Some(exe) = find_on_path(&["grok.exe", "grok.cmd", "grok"]) {
        return Some(exe);
    }
    let candidate = home?.join(".grok").join("bin").join("grok.exe");
    candidate.is_file().then_some(candidate)
}

fn grok_auth_path(home: Option<&Path>) -> Option<PathBuf> {
    let candidate = home?.join(".grok").join("auth.json");
    candidate.is_file().then_some(candidate)
}

fn grok_epoch_seconds(v: Option<&Value>) -> Option<i64> {
    let v = v.filter(|v| !v.is_null())?;
    let ts = if let Some(s) = v.as_str() {
        let trimmed = s.trim();
        if trimmed.is_empty()
            || trimmed.len() > 16
            || !trimmed.bytes().all(|b| b.is_ascii_digit())
        {
            return None;
        }
        trimmed.parse::<i64>().ok()?
    } else {
        let n = json_number(v)?;
        if n <= 0.0 {
            return None;
        }
        n.round() as i64
    };
    if ts <= 0 {
        return None;
    }
    Some(if ts >= 100_000_000_000 { ts / 1000 } else { ts })
}

fn parse_grok_api(current_usage: &Value, plan_info: Option<&Value>, now: i64) -> Option<RawProvider> {
    let obj = current_usage.as_object()?;
    let Some(plan_usage) = obj.get("planUsage").and_then(Value::as_object) else {
        return Some(RawProvider::issue(
            "Grok Build",
            "no plan",
            "No personal Grok Build usage limit data",
        ));
    };
    let used = if let Some(pct) = plan_usage.get("totalPercentUsed").and_then(json_number) {
        pct
    } else {
        let spend = plan_usage.get("includedSpend").and_then(json_number)?;
        let limit = plan_usage.get("limit").and_then(json_number)?;
        if limit <= 0.0 {
            return None;
        }
        (spend / limit) * 100.0
    };
    if !(0.0..=100.0).contains(&used) {
        return None;
    }
    let plan = plan_info
        .and_then(|v| v.get("planInfo"))
        .and_then(Value::as_object);
    let period_raw = plan
        .and_then(|p| p.get("includedUsagePeriod"))
        .and_then(Value::as_str);
    let period = if period_raw == Some("INCLUDED_USAGE_PERIOD_MONTHLY") {
        "monthly"
    } else {
        "weekly"
    };
    let billing_end = grok_epoch_seconds(obj.get("billingCycleEnd"));
    let plan_reset = grok_epoch_seconds(plan.and_then(|p| p.get("includedUsageResetsAt")));
    let plan_billing_end = grok_epoch_seconds(plan.and_then(|p| p.get("billingCycleEnd")));
    let reset_epoch = if period == "weekly" {
        plan_reset.or(billing_end)
    } else {
        billing_end.or(plan_billing_end)
    }
    .filter(|&ts| ts > now);

    Some(RawProvider::known(
        "Grok Build",
        vec![RawWindow {
            name: period.into(),
            used_exact: used,
            reset_epoch,
            exhausted: used >= 100.0,
        }],
    ))
}

fn grok_usage(home: Option<&Path>, now: i64) -> RawProvider {
    let Some(auth_path) = grok_auth_path(home) else {
        if grok_executable(home).is_some() {
            return RawProvider::sign_in("Grok Build", "Not signed in — run `grok login`");
        }
        return RawProvider::not_installed("Grok Build", "grok");
    };
    let Ok(raw_auth) = fs::read_to_string(auth_path) else {
        return RawProvider::unavailable("Grok Build", "Grok Build credentials could not be read");
    };
    let Ok(val) = serde_json::from_str::<Value>(&raw_auth) else {
        return RawProvider::sign_in("Grok Build", "Stored login unreadable — run `grok login`");
    };
    let Some(session) = val.get("cursor::session").and_then(Value::as_object) else {
        return RawProvider::sign_in("Grok Build", "Not signed in — run `grok login`");
    };
    let Some(token) = session
        .get("key")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|t| !t.is_empty() && t.bytes().all(|b| b.is_ascii_graphic()))
    else {
        return RawProvider::sign_in("Grok Build", "Not signed in — run `grok login`");
    };
    if let Some(exp) = session
        .get("expires_at")
        .and_then(Value::as_str)
        .and_then(parse_iso8601_utc)
        && exp <= now
    {
        return RawProvider::sign_in("Grok Build", "Login expired — run `grok login`");
    }

    let auth = format!("Bearer {token}");
    let headers = [
        ("Authorization", auth.as_str()),
        ("Connect-Protocol-Version", "1"),
        ("User-Agent", GROK_USER_AGENT),
    ];
    let current = match http::post_raw(GROK_USAGE_URL, "{}", &headers) {
        Ok(r) if r.status == 200 => match serde_json::from_str::<Value>(&r.body) {
            Ok(v) => v,
            Err(_) => {
                return RawProvider::unavailable("Grok Build", "Grok Build returned invalid data");
            }
        },
        Ok(r) if matches!(r.status, 401 | 403) => {
            return RawProvider::sign_in("Grok Build", "Login expired — run `grok login`");
        }
        Ok(r) if matches!(r.status, 429 | 503) => {
            return RawProvider::unavailable("Grok Build", "Grok Build API rate limited — retry later");
        }
        _ => return RawProvider::unavailable("Grok Build", "Grok Build usage request failed"),
    };
    let plan_info = match http::post_raw(GROK_PLAN_URL, "{}", &headers) {
        Ok(r) if r.status == 200 => serde_json::from_str::<Value>(&r.body).ok(),
        Ok(r) if matches!(r.status, 401 | 403) => {
            return RawProvider::sign_in("Grok Build", "Login expired — run `grok login`");
        }
        _ => None,
    };
    parse_grok_api(&current, plan_info.as_ref(), now)
        .unwrap_or_else(|| RawProvider::unavailable("Grok Build", "Grok Build returned invalid data"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_claude_and_resets() {
        let now = parse_iso8601_utc("2026-11-15T12:00:00Z").unwrap();
        let sample = "\
Current session: 0% used
Current week (all models): 60% used · day 7 of 7 · resets Nov 19, 9:59am (UTC)
Current week (Fable): 2.5% used · resets Nov 19, 10am (UTC)";
        let p = parse_claude(sample, now).unwrap();
        assert_eq!(p.name, "Claude");
        assert_eq!(p.windows.len(), 3);
        assert_eq!(p.windows[0].name, "session");
        assert!(p.windows[0].reset_epoch.is_none());
        assert_eq!(p.windows[1].name, "weekly all models");
        assert_eq!(p.windows[1].used_exact, 60.0);
        assert_eq!(
            p.windows[1].reset_epoch,
            parse_iso8601_utc("2026-11-19T09:59:00Z")
        );
        assert_eq!(p.windows[2].name, "weekly Fable");
        assert_eq!(
            p.windows[2].reset_epoch,
            parse_iso8601_utc("2026-11-19T10:00:00Z")
        );
        assert!(parse_claude("Current week (all models): sixty percent", now).is_none());
        assert!(parse_claude("Current week (UnknownModel): 10% used", now).is_none());
    }

    #[test]
    fn parse_codex_and_fail_closed() {
        let now = 2000;
        let ok = json!({
            "accountId": "private-should-never-appear",
            "rateLimits": {
                "primary": { "usedPercent": 18.4, "windowDurationMins": 300, "resetsAt": 4000 },
                "secondary": { "usedPercent": 73, "windowDurationMins": 10080, "resetsAt": 8000 }
            }
        });
        let p = parse_codex(&ok, now).unwrap();
        assert_eq!(p.windows.len(), 2);
        assert_eq!(p.windows[0].name, "300 min");
        assert_eq!(p.windows[1].name, "10080 min");
        assert!(
            parse_codex(
                &json!({"rateLimits": {"primary": {"usedPercent": 101, "windowDurationMins": 300, "resetsAt": 4000}}}),
                now
            )
            .is_none()
        );
        assert!(parse_codex(&json!({"rateLimits": {}}), now).is_none());
    }

    #[test]
    fn parse_antigravity_groups_and_env_scrubbing() {
        let now = parse_iso8601_utc("2026-11-22T11:00:00Z").unwrap();
        let report = json!({
            "status": "SUCCESS",
            "command": {
                "name": "usage",
                "data": {
                    "groups": [
                        {
                            "name": "Gemini Models",
                            "buckets": [
                                {"window": "5h", "remaining_fraction": 0.875, "reset_time": "2026-11-22T12:00:00Z"},
                                {"window": "weekly", "remaining_fraction": 1.0}
                            ]
                        },
                        {
                            "name": "Gemini 4 Argon",
                            "buckets": [
                                {"window": "weekly", "remaining_fraction": 0.0, "reset_time": "2026-11-26T12:00:00Z"}
                            ]
                        }
                    ]
                }
            }
        });
        let p = parse_antigravity(&report, now).unwrap();
        assert_eq!(p.windows.len(), 3);
        assert!((p.windows[0].used_exact - 12.5).abs() < 1e-6);
        assert!(p.windows[1].reset_epoch.is_none());
        assert!(p.windows[2].exhausted);
        assert!(
            parse_antigravity(&json!({"status": "SUCCESS", "response": "100%"}), now).is_none()
        );

        let mut env_map = HashMap::new();
        env_map.insert("PATH".into(), "C:\\Windows".into());
        env_map.insert("ANTIGRAVITY_TOKEN".into(), "secret".into());
        env_map.insert("AGY_ACP_PORT".into(), "1234".into());
        env_map.insert("ANTIGRAVITY_APP_DATA_DIR".into(), "C:\\acp\\app".into());
        env_map.insert("GEMINI_HOME".into(), "C:\\acp".into());
        let cleaned = antigravity_env(&env_map);
        assert!(cleaned.contains_key("PATH"));
        assert!(!cleaned.contains_key("ANTIGRAVITY_TOKEN"));
        assert!(!cleaned.contains_key("AGY_ACP_PORT"));
        assert!(!cleaned.contains_key("GEMINI_HOME"));
    }

    #[test]
    fn parse_opencode_devin_and_grok() {
        let now = parse_iso8601_utc("2026-12-20T02:00:00Z").unwrap();
        let oc = json!({
            "usage": {
                "rolling": { "status": "ok", "percent": 4, "resetsAt": "2026-12-20T03:23:20.000Z" },
                "weekly": { "status": "ok", "percent": 63, "resetsAt": (now + 86400) * 1000 },
                "monthly": { "status": "rate-limited", "percent": 100, "resetsAt": "2027-01-06T02:23:50.000Z" }
            }
        });
        let p = parse_opencode_go(&oc, now).unwrap();
        assert_eq!(p.windows.len(), 3);
        assert_eq!(p.windows[0].name, "5h");
        assert_eq!(p.windows[0].used_exact, 4.0);
        assert_eq!(
            p.windows[0].reset_epoch,
            parse_iso8601_utc("2026-12-20T03:23:20.000Z")
        );
        assert!(!p.windows[0].exhausted);
        assert_eq!(p.windows[1].name, "weekly");
        assert_eq!(p.windows[1].reset_epoch, Some(now + 86400));
        assert_eq!(p.windows[2].name, "monthly");
        assert!(p.windows[2].exhausted);

        let oc_rate_limited_under_100 = json!({
            "usage": {
                "rolling": { "status": "rate-limited", "percent": 92, "resetsAt": "2026-12-20T03:23:20.000Z" },
                "weekly": { "status": "ok", "percent": 50, "resetsAt": "2026-12-21T00:00:00.000Z" },
                "monthly": { "status": "ok", "percent": 30, "resetsAt": "2027-01-06T02:23:50.000Z" }
            }
        });
        let limited = parse_opencode_go(&oc_rate_limited_under_100, now).unwrap();
        assert!(limited.windows[0].exhausted);
        assert!(!limited.windows[1].exhausted);

        let oc_401 = opencode_usage_response(
            Ok(http::Response {
                status: 401,
                retry: String::new(),
                body: String::new(),
            }),
            now,
        );
        assert_eq!(oc_401.status, "sign in");
        assert!(oc_401.windows.is_empty());
        assert!(oc_401.reason.as_deref().unwrap().contains("opencode auth login"));

        let oc_403 = opencode_usage_response(
            Ok(http::Response {
                status: 403,
                retry: String::new(),
                body: String::new(),
            }),
            now,
        );
        assert_eq!(oc_403.status, "no plan");
        assert!(oc_403.windows.is_empty());

        let oc_200 = opencode_usage_response(
            Ok(http::Response {
                status: 200,
                retry: String::new(),
                body: oc.to_string(),
            }),
            now,
        );
        assert_eq!(oc_200.status, "known");
        assert_eq!(oc_200.windows.len(), 3);

        let (key, url) = parse_devin_toml(
            "# comment\nwindsurf_api_key = \"synthetic-key\"\napi_server_url = 'https://server.codeium.com/'\n[other]\nwindsurf_api_key = \"ignored\"\n",
        )
        .unwrap();
        assert_eq!(key, "synthetic-key");
        assert_eq!(url.as_deref(), Some("https://server.codeium.com/"));

        let devin = json!({
            "userStatus": {
                "planStatus": {
                    "planInfo": {
                        "billingStrategy": "BILLING_STRATEGY_QUOTA",
                        "hideDailyQuota": false,
                        "hideWeeklyQuota": false
                    },
                    "dailyQuotaResetAtUnix": (now + 7200).to_string(),
                    "weeklyQuotaRemainingPercent": 50,
                    "weeklyQuotaResetAtUnix": now + 100_000
                }
            }
        });
        let dp = parse_devin(&devin, now).unwrap();
        assert_eq!(dp.windows.len(), 2);
        // Omitted dailyQuotaRemainingPercent on BILLING_STRATEGY_QUOTA with reset => 100% used.
        assert_eq!(dp.windows[0].used_exact, 100.0);
        assert!(dp.windows[0].exhausted);
        assert_eq!(dp.windows[1].used_exact, 50.0);

        let grok = json!({
            "status": "ok",
            "period": "weekly",
            "usedPercent": 83.12,
            "resetsAt": "2027-01-01T00:00:00Z"
        });
        let gp = parse_grok(&grok, now).unwrap();
        assert_eq!(gp.name, "Grok Build");
        assert_eq!(gp.windows[0].name, "weekly");
        assert!((gp.windows[0].used_exact - 83.12).abs() < 1e-6);
    }

    #[test]
    fn opencode_credentials_origin_path_and_readonly_sqlite() {
        let now = 1_797_700_000;
        assert_eq!(
            opencode_origin(Some("https://opencode.ai/console")).as_deref(),
            Some("https://opencode.ai")
        );
        assert_eq!(opencode_origin(None).as_deref(), Some("https://opencode.ai"));
        assert_eq!(opencode_origin(Some("http://opencode.ai/console")), None);
        assert_eq!(opencode_origin(Some("https://user@opencode.ai")), None);
        assert_eq!(opencode_origin(Some("https://opencode.ai:8443/console")), None);

        assert_eq!(
            opencode_db_path_from(Some(Path::new(r"D:\xdg")), Some(Path::new(r"C:\Users\me"))),
            Some(PathBuf::from(r"D:\xdg\opencode\opencode.db"))
        );
        assert_eq!(
            opencode_db_path_from(None, Some(Path::new(r"C:\Users\me"))),
            Some(PathBuf::from(r"C:\Users\me\.local\share\opencode\opencode.db"))
        );

        let oauth = json!({
            "type": "oauth",
            "access": "tok_oauth_live",
            "expires": (now + 3600) * 1000,
            "metadata": { "server": "https://opencode.ai/console", "orgID": "org_123" }
        });
        assert_eq!(
            parse_opencode_credential(&oauth, now),
            OpenCodeCredResult::Ready(OpenCodeCredential {
                token: "tok_oauth_live".into(),
                org_id: Some("org_123".into()),
                origin: "https://opencode.ai".into(),
            })
        );

        let expired = json!({
            "type": "oauth",
            "access": "tok_expired",
            "expires": (now - 10) * 1000,
            "metadata": { "server": "https://opencode.ai/console", "orgID": "org_123" }
        });
        assert_eq!(
            parse_opencode_credential(&expired, now),
            OpenCodeCredResult::Expired
        );

        let api_key = json!({
            "type": "key",
            "key": "sk_live_key",
            "metadata": { "orgID": "org_key" }
        });
        assert_eq!(
            parse_opencode_credential(&api_key, now),
            OpenCodeCredResult::Ready(OpenCodeCredential {
                token: "sk_live_key".into(),
                org_id: Some("org_key".into()),
                origin: "https://opencode.ai".into(),
            })
        );

        // Verify read-only SQLite credential lookup against a real WAL-mode database.
        #[link(name = "winsqlite3", kind = "raw-dylib")]
        unsafe extern "C" {
            fn sqlite3_open_v2(
                filename: *const std::ffi::c_char,
                db: *mut *mut std::ffi::c_void,
                flags: i32,
                vfs: *const std::ffi::c_char,
            ) -> i32;
            fn sqlite3_exec(
                db: *mut std::ffi::c_void,
                sql: *const std::ffi::c_char,
                cb: *mut std::ffi::c_void,
                arg: *mut std::ffi::c_void,
                err: *mut *mut std::ffi::c_char,
            ) -> i32;
            fn sqlite3_close_v2(db: *mut std::ffi::c_void) -> i32;
        }
        let dir = env::temp_dir().join(format!("windowsill-opencode-db-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("opencode.db");
        let c_path = std::ffi::CString::new(db_path.to_str().unwrap()).unwrap();
        let mut db = std::ptr::null_mut();
        assert_eq!(
            unsafe { sqlite3_open_v2(c_path.as_ptr(), &mut db, 6, std::ptr::null()) },
            0
        );
        let setup_sql = std::ffi::CString::new(
            "PRAGMA journal_mode = WAL;
             CREATE TABLE credential (
               id TEXT PRIMARY KEY,
               integration_id TEXT,
               label TEXT NOT NULL,
               value TEXT NOT NULL,
               active INTEGER,
               time_created INTEGER NOT NULL,
               time_updated INTEGER NOT NULL
             );
             INSERT INTO credential VALUES ('other', 'anthropic', 'a', '{\"type\":\"key\",\"key\":\"nope\"}', 1, 1, 500);
             INSERT INTO credential VALUES ('inactive', 'opencode', 'old', '{\"type\":\"key\",\"key\":\"old_tok\"}', 0, 1, 900);
             INSERT INTO credential VALUES ('active', 'opencode', 'me', '{\"type\":\"oauth\",\"access\":\"tok_db\",\"expires\":9999999999999,\"metadata\":{\"server\":\"https://opencode.ai/console\",\"orgID\":\"org_db\"}}', 1, 1, 200);",
        )
        .unwrap();
        assert_eq!(
            unsafe {
                sqlite3_exec(
                    db,
                    setup_sql.as_ptr(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                )
            },
            0
        );
        assert_eq!(unsafe { sqlite3_close_v2(db) }, 0);

        let loaded = read_opencode_credential_file(&db_path)
            .expect("sqlite read should succeed")
            .expect("active opencode row should be found");
        assert_eq!(
            parse_opencode_credential(&loaded, now),
            OpenCodeCredResult::Ready(OpenCodeCredential {
                token: "tok_db".into(),
                org_id: Some("org_db".into()),
                origin: "https://opencode.ai".into(),
            })
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn pace_tracker_computes_on_pace_fast_and_exhausted() {
        let mut tracker = PaceTracker::in_memory();
        let t0 = 1_797_000_000;
        let reset = t0 + 3600;
        let today = [12, 0, 18, 12, 2026];

        // First observation: pace unknown ("")
        let first = tracker.apply_and_record(
            vec![RawProvider::known(
                "Codex",
                vec![RawWindow {
                    name: "300 min".into(),
                    used_exact: 20.0,
                    reset_epoch: Some(reset),
                    exhausted: false,
                }],
            )],
            t0,
            today,
        );
        assert_eq!(first[0].windows[0].pace, "");

        // 10 minutes later, +5% used => 30%/hr => needs 2.67h to reach 100%, reset in 50m => lasts until reset.
        let second = tracker.apply_and_record(
            vec![RawProvider::known(
                "Codex",
                vec![RawWindow {
                    name: "300 min".into(),
                    used_exact: 25.0,
                    reset_epoch: Some(reset),
                    exhausted: false,
                }],
            )],
            t0 + 600,
            today,
        );
        assert_eq!(second[0].windows[0].pace, "lasts until reset");

        // 20 minutes later, +50% used from t0 (70% total) => 150%/hr => runs out in 12m < 40m left => runs out before reset.
        let third = tracker.apply_and_record(
            vec![RawProvider::known(
                "Codex",
                vec![RawWindow {
                    name: "300 min".into(),
                    used_exact: 70.0,
                    reset_epoch: Some(reset),
                    exhausted: false,
                }],
            )],
            t0 + 1200,
            today,
        );
        assert_eq!(third[0].windows[0].pace, "runs out before reset");
    }

    #[test]
    fn claude_auth_diagnostic_detects_missing_and_expired_logins() {
        let dir = env::temp_dir().join(format!("windowsill-claude-diag-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let claude_dir = dir.join(".claude");
        fs::create_dir_all(&claude_dir).unwrap();

        let missing = claude_auth_diagnostic(Some(&dir), 2000).unwrap();
        assert_eq!(missing.status, "sign in");
        assert!(missing.reason.as_deref().unwrap().contains("Not signed in"));

        fs::write(
            claude_dir.join(".credentials.json"),
            r#"{"claudeAiOauth":{"accessToken":"tok","expiresAt":1000000}}"#,
        )
        .unwrap();
        let expired = claude_auth_diagnostic(Some(&dir), 2000).unwrap();
        assert_eq!(expired.status, "sign in");
        assert!(expired.reason.as_deref().unwrap().contains("Login expired"));

        fs::write(
            claude_dir.join(".credentials.json"),
            r#"{"claudeAiOauth":{"accessToken":"tok","expiresAt":9000000}}"#,
        )
        .unwrap();
        assert!(claude_auth_diagnostic(Some(&dir), 2000).is_none());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn parse_claude_and_grok_direct_apis() {
        let now = parse_iso8601_utc("2026-12-27T12:00:00Z").unwrap();
        let claude_payload = json!({
            "five_hour": null,
            "seven_day": { "utilization": 5.0, "utilization_precise": 4.5, "resets_at": "2026-12-31T09:00:00+00:00" },
            "limits": [
                { "kind": "weekly_all", "group": "weekly", "percent": 5, "percent_precise": 4.5, "resets_at": "2026-12-31T09:00:00+00:00", "scope": null },
                { "kind": "weekly_scoped", "group": "weekly", "percent": 0, "percent_precise": 0.0, "resets_at": "2026-12-31T09:00:00+00:00", "scope": { "model": { "display_name": "Fable" }, "surface": null } },
                { "kind": "weekly_scoped", "group": "weekly", "percent": 15, "resets_at": "2026-12-31T09:00:00+00:00", "scope": { "model": null, "surface": "cowork" } }
            ]
        });
        let cp = parse_claude_api(&claude_payload, now).unwrap();
        assert_eq!(cp.name, "Claude");
        assert_eq!(cp.windows.len(), 3);
        assert_eq!(cp.windows[0].name, "session");
        assert_eq!(cp.windows[0].used_exact, 0.0);
        assert!(cp.windows[0].reset_epoch.is_none());
        assert_eq!(cp.windows[1].name, "weekly all models");
        assert!((cp.windows[1].used_exact - 4.5).abs() < 1e-6);
        assert_eq!(cp.windows[2].name, "weekly Fable");
        assert_eq!(cp.windows[2].used_exact, 0.0);

        let grok_usage = json!({
            "billingCycleEnd": ((now + 440_000) * 1000).to_string(),
            "planUsage": { "totalPercentUsed": 81.300108 }
        });
        let grok_plan = json!({
            "planInfo": {
                "includedUsagePeriod": "INCLUDED_USAGE_PERIOD_WEEKLY",
                "includedUsageResetsAt": ((now + 440_000) * 1000).to_string()
            }
        });
        let gp = parse_grok_api(&grok_usage, Some(&grok_plan), now).unwrap();
        assert_eq!(gp.name, "Grok Build");
        assert_eq!(gp.windows.len(), 1);
        assert_eq!(gp.windows[0].name, "weekly");
        assert!((gp.windows[0].used_exact - 81.300108).abs() < 1e-6);
        assert_eq!(gp.windows[0].reset_epoch, Some(now + 440_000));

        let mut env_map = HashMap::new();
        env_map.insert("PATH".into(), "C:\\Windows".into());
        env_map.insert("AGY_CLI_FORCE_FILE_TOKEN_STORAGE".into(), "1".into());
        let cleaned = antigravity_env(&env_map);
        assert!(cleaned.contains_key("PATH"));
        assert!(!cleaned.contains_key("AGY_CLI_FORCE_FILE_TOKEN_STORAGE"));
    }
}
