use super::*;

#[derive(Clone)]
pub struct TrayItem {
    // Only the normalized key is persisted. Revalidate runtime ID and full
    // accessible name against Explorer before forwarding any activation.
    pub key: String,
    pub label: String,
    pub exe_path: Option<String>,
    pub icon: Option<Pixels>,
    pub os_promoted: bool,
    pub urgent: bool,
    pub(super) runtime: String,
}

impl PartialEq for TrayItem {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
            && self.label == other.label
            && self.runtime == other.runtime
            && self.exe_path == other.exe_path
            && self.os_promoted == other.os_promoted
            && self.urgent == other.urgent
            && self.icon.is_some() == other.icon.is_some()
    }
}

fn identity(label: &str) -> String {
    let line = label.trim().lines().next().unwrap_or_default();
    let name = [" - ", " – ", " — ", ": "]
        .into_iter()
        .fold(line, |s, sep| {
            s.split_once(sep).map_or(s, |(first, _)| first)
        });
    name.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

impl TrayItem {
    pub fn new(label: &str, main: bool) -> Self {
        let lower = label.to_lowercase();
        let attention = if lower.contains("windows update") || lower.contains("aktualizace windows")
        {
            Some("windows update")
        } else if lower.contains("microphone") || lower.contains("mikrofon") {
            Some("microphone")
        } else if lower.contains("location")
            && (lower.contains("in use") || lower.contains("using"))
            || lower.contains("používá polohu")
        {
            Some("location")
        } else {
            None
        };
        Self {
            key: attention.map_or_else(|| identity(label), str::to_owned),
            label: label.to_owned(),
            os_promoted: main || attention.is_some(),
            urgent: attention.is_some(),
            exe_path: None,
            icon: None,
            runtime: String::new(),
        }
    }

    pub fn promoted(&self, prefs: &TaskbarPrefs) -> bool {
        prefs.tray_promoted.contains(&self.key)
            || self.os_promoted && !prefs.tray_demoted.contains(&self.key)
    }

    pub(super) fn match_metadata(&mut self, entries: &[Metadata]) {
        let name = identity(&self.label);
        let mut best = 0;
        let mut found: Option<&Metadata> = None;
        let mut promoted = false;
        for entry in entries {
            let score = if !entry.tip.is_empty() && entry.tip == name {
                2
            } else if entry.stem.len() >= 3
                && (entry.stem == name
                    || name
                        .strip_prefix(&entry.stem)
                        .is_some_and(|tail| tail.starts_with(' ')))
            {
                1
            } else {
                continue;
            };
            if score > best {
                best = score;
                found = Some(entry);
                promoted = entry.promoted;
            } else if score == best {
                if found.is_some_and(|m| !m.path.eq_ignore_ascii_case(&entry.path)) {
                    found = None;
                }
                promoted |= entry.promoted;
            }
        }
        if let Some(entry) = found {
            self.exe_path = Some(entry.path.clone());
            self.os_promoted |= promoted;
        }
    }
}

#[derive(Clone)]
pub(super) struct Metadata {
    path: String,
    tip: String,
    stem: String,
    promoted: bool,
}
impl Metadata {
    pub(super) fn new(path: String, tip: &str, promoted: bool) -> Self {
        let stem = std::path::Path::new(&path)
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();
        Self {
            path,
            tip: identity(tip),
            stem,
            promoted,
        }
    }
}

#[test]
fn metadata_prefers_tooltips_and_avoids_ambiguous_stems() {
    let mut item = TrayItem::new("OneDrive - Syncing\n3 files", false);
    let mut entries = vec![
        Metadata::new(r"C:\OneDrive.exe".into(), "", false),
        Metadata::new(r"D:\OneDrive.exe".into(), "", true),
    ];
    item.match_metadata(&entries);
    assert!(item.exe_path.is_none());
    entries.push(Metadata::new(
        r"D:\Client.exe".into(),
        " ONEDRIVE: Ready ",
        true,
    ));
    item.match_metadata(&entries);
    assert_eq!(item.key, "onedrive");
    assert_eq!(item.exe_path.as_deref(), Some(r"D:\Client.exe"));
    assert!(item.os_promoted);
}

pub(super) fn language_button(item: &TrayItem) -> bool {
    let name = item.label.trim();
    let file = item
        .exe_path
        .as_deref()
        .unwrap_or("")
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or("");
    (file.is_empty() || file.eq_ignore_ascii_case("explorer.exe"))
        && (2..=3).contains(&name.len())
        && name.bytes().all(|c| c.is_ascii_uppercase())
}
#[test]
fn shell_buttons_are_not_notify_icons() {
    unsafe extern "C" {
        fn tb_chrome(a: *const u16, c: *const u16, n: *const u16) -> i32;
    }
    let chrome = |a: &str, c: &str, n: &str| {
        let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<_>>();
        unsafe { tb_chrome(wide(a).as_ptr(), wide(c).as_ptr(), wide(n).as_ptr()) != 0 }
    };
    for id in [
        "LanguageButton",
        "InputIndicator",
        "SystemTray.InputIndicator",
        "TrayInputIndicator",
        "SystemTray.ClockButton",
        "SystemTray.QuickSettingsButton",
        "SystemTray.LanguageTextBlock",
        "SystemTray.OmniButton",
        "SystemTray.ChevronIconView",
        "SystemTray.ShowDesktopButton",
        "SystemTray.PenWorkspaceButton",
        "NotificationChevron",
    ] {
        assert!(chrome(id, "SystemTray.NormalButton", "") && chrome("", id, ""));
    }
    for n in [
        "Indikátor vstupu",
        "Input Switcher",
        "Přepínač vstupu",
        "Quick settings",
        "Windows Ink",
        "Touch keyboard",
        "Dotyková klávesnice",
        "Notification Center",
        "Show desktop",
    ] {
        assert!(chrome("", "SystemTray.NormalButton", n))
    }
    for n in ["CES", "ENG", "DEU", "EN"] {
        let mut item = TrayItem::new(n, true);
        assert!(language_button(&item));
        item.exe_path = Some(r"C:\Windows\Explorer.EXE".into());
        assert!(language_button(&item));
        item.exe_path = Some(r"C:\Tools\VPN.exe".into());
        assert!(!language_button(&item));
    }
    for n in [
        "Windows Update",
        "Mic",
        "Microphone",
        "OneDrive",
        "Bitwarden",
        "Steam",
        "Discord",
    ] {
        assert!(
            !chrome("", "SystemTray.NormalButton", n) && !language_button(&TrayItem::new(n, true))
        );
    }
}
