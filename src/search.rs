use std::collections::{HashMap, HashSet};
use std::path::Path;
mod language;
pub(crate) use language::load_settings_language;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SettingAction {
    Uri(&'static str),
    SystemTool(&'static str, &'static str),
}

#[derive(Clone, Copy)]
pub struct SettingEntry {
    pub title: &'static str,
    pub category: &'static str,
    pub keywords: &'static [&'static str],
    pub glyph: char,
    pub action: SettingAction,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SettingHit {
    pub index: usize,
    pub score: (u8, usize),
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CommandEntry {
    pub app_id: Option<String>,
    pub name: String,
    pub stem: String,
    pub folded_name: String,
    pub path: String,
    pub dir: String,
    pub priority: u8,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CommandHit {
    pub name: String,
    pub path: String,
    pub dir: String,
    pub args: Option<String>,
    pub score: (u8, usize),
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum QuickHit {
    Calc {
        expr: String,
        value: String,
        formatted: String,
    },
    Path {
        display: String,
        path: String,
        folder: bool,
    },
    Run {
        command: String,
        display: String,
        subtitle: String,
        resolved_path: Option<String>,
        resolved_args: Option<String>,
        promoted: bool,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SearchSection {
    Promoted,
    Apps,
    Settings,
    Commands,
    FallbackRun,
}

pub struct SearchOutcome {
    pub matches: Vec<usize>,
    pub settings: Vec<SettingHit>,
    pub commands: Vec<CommandHit>,
    pub quick: Vec<QuickHit>,
    pub promoted_len: usize,
    pub sections: Vec<SearchSection>,
}

const fn uri(
    title: &'static str,
    category: &'static str,
    glyph: char,
    target: &'static str,
    keywords: &'static [&'static str],
) -> SettingEntry {
    SettingEntry {
        title,
        category,
        keywords,
        glyph,
        action: SettingAction::Uri(target),
    }
}

const fn tool(
    title: &'static str,
    category: &'static str,
    glyph: char,
    exe: &'static str,
    args: &'static str,
    keywords: &'static [&'static str],
) -> SettingEntry {
    SettingEntry {
        title,
        category,
        keywords,
        glyph,
        action: SettingAction::SystemTool(exe, args),
    }
}

pub const SETTINGS: &[SettingEntry] = &[
    // System
    uri(
        "Display settings",
        "System · Settings",
        '\u{e7f4}',
        "ms-settings:display",
        &[
            "display",
            "monitor",
            "monitors",
            "screen",
            "resolution",
            "refresh rate",
            "hz",
            "scale",
            "scaling",
            "dpi",
            "hdr",
            "brightness",
            "orientation",
            "dual monitor",
        ],
    ),
    uri(
        "Night light",
        "System · Settings",
        '\u{e708}',
        "ms-settings:nightlight",
        &["night light", "blue light", "warm", "color temperature"],
    ),
    uri(
        "Graphics settings",
        "System · Settings",
        '\u{e7f4}',
        "ms-settings:display-advancedgraphics",
        &["graphics", "gpu", "hardware acceleration", "vrr", "directx"],
    ),
    uri(
        "Sound settings",
        "System · Settings",
        '\u{e767}',
        "ms-settings:sound",
        &[
            "sound",
            "audio",
            "volume",
            "speakers",
            "headphones",
            "microphone",
            "mic",
            "output",
            "input",
            "mixer",
        ],
    ),
    uri(
        "Volume mixer",
        "System · Settings",
        '\u{e9e9}',
        "ms-settings:apps-volume",
        &["volume mixer", "app volume", "audio mixer"],
    ),
    uri(
        "Notifications",
        "System · Settings",
        '\u{ea8f}',
        "ms-settings:notifications",
        &[
            "notifications",
            "do not disturb",
            "dnd",
            "alerts",
            "banners",
            "toast",
        ],
    ),
    uri(
        "Focus",
        "System · Settings",
        '\u{e708}',
        "ms-settings:quiethours",
        &["focus", "focus assist", "quiet hours", "pomodoro"],
    ),
    uri(
        "Power & battery",
        "System · Settings",
        '\u{e83f}',
        "ms-settings:powersleep",
        &[
            "power",
            "battery",
            "sleep",
            "screen timeout",
            "energy",
            "hibernate",
            "lid",
        ],
    ),
    uri(
        "Storage",
        "System · Settings",
        '\u{eda2}',
        "ms-settings:storagesense",
        &[
            "storage",
            "disk space",
            "storage sense",
            "temporary files",
            "cleanup",
            "drive",
            "free space",
        ],
    ),
    uri(
        "Nearby sharing",
        "System · Settings",
        '\u{e72d}',
        "ms-settings:crossdevice",
        &["nearby sharing", "share", "airdrop"],
    ),
    uri(
        "Multitasking",
        "System · Settings",
        '\u{e7c4}',
        "ms-settings:multitasking",
        &[
            "multitasking",
            "snap windows",
            "snap layouts",
            "alt tab",
            "virtual desktops",
        ],
    ),
    uri(
        "Clipboard",
        "System · Settings",
        '\u{e77f}',
        "ms-settings:clipboard",
        &["clipboard", "clipboard history", "copy paste"],
    ),
    uri(
        "Remote Desktop",
        "System · Settings",
        '\u{e8af}',
        "ms-settings:remotedesktop",
        &["remote desktop", "rdp", "remote"],
    ),
    uri(
        "Activation",
        "System · Settings",
        '\u{e8d7}',
        "ms-settings:activation",
        &["activation", "product key", "license", "windows key"],
    ),
    uri(
        "Troubleshoot",
        "System · Settings",
        '\u{e90f}',
        "ms-settings:troubleshoot",
        &["troubleshoot", "troubleshooter", "fix problems"],
    ),
    uri(
        "Recovery",
        "System · Settings",
        '\u{e777}',
        "ms-settings:recovery",
        &[
            "recovery",
            "reset this pc",
            "advanced startup",
            "bios",
            "uefi",
            "reinstall",
        ],
    ),
    uri(
        "About",
        "System · Settings",
        '\u{e946}',
        "ms-settings:about",
        &[
            "about",
            "system info",
            "specs",
            "specifications",
            "ram",
            "cpu",
            "device name",
            "rename pc",
            "windows version",
        ],
    ),
    // Bluetooth & devices
    uri(
        "Bluetooth & devices",
        "Bluetooth & devices · Settings",
        '\u{e702}',
        "ms-settings:bluetooth",
        &[
            "bluetooth",
            "devices",
            "pair",
            "wireless headphones",
            "controller",
            "add device",
        ],
    ),
    uri(
        "Printers & scanners",
        "Bluetooth & devices · Settings",
        '\u{e749}',
        "ms-settings:printers",
        &["printers", "printer", "scanners", "scanner", "print"],
    ),
    uri(
        "Mobile devices",
        "Bluetooth & devices · Settings",
        '\u{e8ea}',
        "ms-settings:mobile-devices",
        &["mobile devices", "phone link", "android", "iphone", "phone"],
    ),
    uri(
        "Cameras",
        "Bluetooth & devices · Settings",
        '\u{e722}',
        "ms-settings:camera",
        &["cameras", "webcam"],
    ),
    uri(
        "Mouse",
        "Bluetooth & devices · Settings",
        '\u{e962}',
        "ms-settings:mousetouchpad",
        &["mouse", "pointer speed", "scroll", "cursor speed", "dpi"],
    ),
    uri(
        "Touchpad",
        "Bluetooth & devices · Settings",
        '\u{efa5}',
        "ms-settings:devices-touchpad",
        &["touchpad", "trackpad", "gestures"],
    ),
    uri(
        "Pen & Windows Ink",
        "Bluetooth & devices · Settings",
        '\u{ee56}',
        "ms-settings:pen",
        &["pen", "stylus", "windows ink"],
    ),
    uri(
        "AutoPlay",
        "Bluetooth & devices · Settings",
        '\u{e768}',
        "ms-settings:autoplay",
        &["autoplay", "removable drive"],
    ),
    uri(
        "USB",
        "Bluetooth & devices · Settings",
        '\u{e88e}',
        "ms-settings:usb",
        &["usb", "usb4"],
    ),
    // Network & internet
    uri(
        "Network & internet",
        "Network & internet · Settings",
        '\u{e774}',
        "ms-settings:network-status",
        &["network", "internet", "connection", "ip address", "dns"],
    ),
    uri(
        "Wi-Fi",
        "Network & internet · Settings",
        '\u{e701}',
        "ms-settings:network-wifi",
        &["wifi", "wi-fi", "wireless", "wlan", "ssid"],
    ),
    uri(
        "Ethernet",
        "Network & internet · Settings",
        '\u{e839}',
        "ms-settings:network-ethernet",
        &["ethernet", "lan", "wired network"],
    ),
    uri(
        "VPN",
        "Network & internet · Settings",
        '\u{e705}',
        "ms-settings:network-vpn",
        &["vpn", "virtual private network"],
    ),
    uri(
        "Mobile hotspot",
        "Network & internet · Settings",
        '\u{e701}',
        "ms-settings:network-mobilehotspot",
        &["hotspot", "mobile hotspot", "tethering"],
    ),
    uri(
        "Airplane mode",
        "Network & internet · Settings",
        '\u{e709}',
        "ms-settings:network-airplanemode",
        &["airplane mode", "flight mode"],
    ),
    uri(
        "Proxy",
        "Network & internet · Settings",
        '\u{e774}',
        "ms-settings:network-proxy",
        &["proxy", "http proxy", "pac"],
    ),
    // Personalization
    uri(
        "Personalization",
        "Personalization · Settings",
        '\u{e771}',
        "ms-settings:personalization",
        &["personalization", "appearance", "customize"],
    ),
    uri(
        "Background",
        "Personalization · Settings",
        '\u{eb9f}',
        "ms-settings:personalization-background",
        &["background", "wallpaper", "desktop background", "spotlight"],
    ),
    uri(
        "Colors",
        "Personalization · Settings",
        '\u{e790}',
        "ms-settings:colors",
        &[
            "colors",
            "colour",
            "dark mode",
            "light mode",
            "accent color",
            "transparency",
        ],
    ),
    uri(
        "Themes",
        "Personalization · Settings",
        '\u{e771}',
        "ms-settings:themes",
        &["themes", "theme", "desktop icons", "sounds"],
    ),
    uri(
        "Lock screen",
        "Personalization · Settings",
        '\u{ee3f}',
        "ms-settings:lockscreen",
        &["lock screen", "screen saver"],
    ),
    uri(
        "Start settings",
        "Personalization · Settings",
        '\u{e713}',
        "ms-settings:personalization-start",
        &["start menu settings", "start settings"],
    ),
    uri(
        "Taskbar settings",
        "Personalization · Settings",
        '\u{e713}',
        "ms-settings:taskbar",
        &["taskbar", "taskbar settings", "system tray", "auto hide"],
    ),
    uri(
        "Fonts",
        "Personalization · Settings",
        '\u{e8d2}',
        "ms-settings:fonts",
        &["fonts", "font", "typeface"],
    ),
    // Apps
    uri(
        "Installed apps",
        "Apps · Settings",
        '\u{e71d}',
        "ms-settings:appsfeatures",
        &[
            "installed apps",
            "apps & features",
            "uninstall",
            "remove program",
            "add or remove programs",
        ],
    ),
    uri(
        "Default apps",
        "Apps · Settings",
        '\u{e71d}',
        "ms-settings:defaultapps",
        &[
            "default apps",
            "default browser",
            "file associations",
            "open with",
        ],
    ),
    uri(
        "Startup apps",
        "Apps · Settings",
        '\u{e7e8}',
        "ms-settings:startupapps",
        &["startup", "startup apps", "autostart", "boot apps"],
    ),
    uri(
        "Optional features",
        "Apps · Settings",
        '\u{e71d}',
        "ms-settings:optionalfeatures",
        &["optional features", "openssh", "rsat"],
    ),
    // Accounts
    uri(
        "Accounts",
        "Accounts · Settings",
        '\u{e77b}',
        "ms-settings:yourinfo",
        &["accounts", "your info", "user profile", "microsoft account"],
    ),
    uri(
        "Sign-in options",
        "Accounts · Settings",
        '\u{e8d7}',
        "ms-settings:signinoptions",
        &[
            "sign-in options",
            "pin",
            "password",
            "windows hello",
            "fingerprint",
            "passkey",
            "security key",
        ],
    ),
    uri(
        "Email & accounts",
        "Accounts · Settings",
        '\u{e715}',
        "ms-settings:emailandaccounts",
        &["email and accounts", "microsoft accounts"],
    ),
    uri(
        "Other users",
        "Accounts · Settings",
        '\u{e716}',
        "ms-settings:otherusers",
        &["other users", "add user", "local account", "family"],
    ),
    uri(
        "Access work or school",
        "Accounts · Settings",
        '\u{e821}',
        "ms-settings:workplace",
        &["work or school", "azure ad", "entra", "domain join"],
    ),
    uri(
        "Windows backup",
        "Accounts · Settings",
        '\u{e753}',
        "ms-settings:backup",
        &["backup", "windows backup", "sync settings"],
    ),
    // Time & language
    uri(
        "Date & time",
        "Time & language · Settings",
        '\u{e823}',
        "ms-settings:dateandtime",
        &["date", "time", "clock", "timezone", "time zone", "ntp"],
    ),
    uri(
        "Language & region",
        "Time & language · Settings",
        '\u{f2b7}',
        "ms-settings:regionlanguage",
        &[
            "language",
            "region",
            "keyboard layout",
            "input language",
            "locale",
        ],
    ),
    uri(
        "Typing",
        "Time & language · Settings",
        '\u{e765}',
        "ms-settings:typing",
        &[
            "typing",
            "keyboard",
            "autocorrect",
            "spell check",
            "touch keyboard",
        ],
    ),
    // Gaming
    uri(
        "Game Mode",
        "Gaming · Settings",
        '\u{e7fc}',
        "ms-settings:gaming-gamemode",
        &["game mode", "gaming"],
    ),
    uri(
        "Game Bar",
        "Gaming · Settings",
        '\u{e7fc}',
        "ms-settings:gaming-gamebar",
        &["game bar", "xbox game bar"],
    ),
    uri(
        "Captures",
        "Gaming · Settings",
        '\u{e722}',
        "ms-settings:gaming-gamedvr",
        &["captures", "game dvr", "screen recording"],
    ),
    // Accessibility
    uri(
        "Accessibility",
        "Accessibility · Settings",
        '\u{e776}',
        "ms-settings:easeofaccess-display",
        &[
            "accessibility",
            "ease of access",
            "text size",
            "visual effects",
        ],
    ),
    uri(
        "Mouse pointer & touch",
        "Accessibility · Settings",
        '\u{e8b0}',
        "ms-settings:easeofaccess-mousepointer",
        &["mouse pointer", "cursor size", "cursor color"],
    ),
    uri(
        "Magnifier",
        "Accessibility · Settings",
        '\u{e71e}',
        "ms-settings:easeofaccess-magnifier",
        &["magnifier", "zoom"],
    ),
    uri(
        "Color filters",
        "Accessibility · Settings",
        '\u{e790}',
        "ms-settings:easeofaccess-colorfilter",
        &["color filters", "colorblind", "grayscale"],
    ),
    uri(
        "Contrast themes",
        "Accessibility · Settings",
        '\u{e793}',
        "ms-settings:easeofaccess-highcontrast",
        &["contrast themes", "high contrast"],
    ),
    uri(
        "Narrator",
        "Accessibility · Settings",
        '\u{e7f3}',
        "ms-settings:easeofaccess-narrator",
        &["narrator", "screen reader"],
    ),
    // Privacy & security
    uri(
        "Windows Security",
        "Privacy & security · Settings",
        '\u{e83d}',
        "ms-settings:windowsdefender",
        &[
            "windows security",
            "defender",
            "windows defender",
            "antivirus",
            "virus",
            "malware",
            "threat protection",
        ],
    ),
    uri(
        "For developers",
        "Privacy & security · Settings",
        '\u{e943}',
        "ms-settings:developers",
        &[
            "for developers",
            "developer mode",
            "dev mode",
            "sudo",
            "end task",
            "symlinks",
        ],
    ),
    uri(
        "Privacy & security",
        "Privacy & security · Settings",
        '\u{e72e}',
        "ms-settings:privacy",
        &["privacy", "permissions", "telemetry"],
    ),
    uri(
        "Location privacy",
        "Privacy & security · Settings",
        '\u{e707}',
        "ms-settings:privacy-location",
        &["location", "gps", "location services"],
    ),
    uri(
        "Microphone privacy",
        "Privacy & security · Settings",
        '\u{e720}',
        "ms-settings:privacy-microphone",
        &["microphone privacy", "mic permissions"],
    ),
    uri(
        "Camera privacy",
        "Privacy & security · Settings",
        '\u{e722}',
        "ms-settings:privacy-webcam",
        &["camera privacy", "webcam permissions"],
    ),
    // Windows Update
    uri(
        "Windows Update",
        "Windows Update · Settings",
        '\u{e895}',
        "ms-settings:windowsupdate",
        &[
            "windows update",
            "update",
            "updates",
            "check for updates",
            "patch",
        ],
    ),
    uri(
        "Update history",
        "Windows Update · Settings",
        '\u{e81c}',
        "ms-settings:windowsupdate-history",
        &["update history", "uninstall updates"],
    ),
    // Classic Control Panel & System Tools
    tool(
        "Control Panel",
        "Windows tool",
        '\u{e713}',
        "control.exe",
        "",
        &["control panel", "control"],
    ),
    tool(
        "Edit environment variables",
        "System · Control Panel",
        '\u{e943}',
        "rundll32.exe",
        "sysdm.cpl,EditEnvironmentVariables",
        &[
            "environment variables",
            "env",
            "path",
            "edit path",
            "system variables",
            "user variables",
        ],
    ),
    tool(
        "System Properties",
        "Control Panel",
        '\u{e946}',
        "sysdm.cpl",
        "",
        &[
            "system properties",
            "sysdm",
            "advanced system settings",
            "virtual memory",
            "pagefile",
        ],
    ),
    tool(
        "Device Manager",
        "Windows tool",
        '\u{e950}',
        "devmgmt.msc",
        "",
        &["device manager", "devmgmt", "drivers", "hardware"],
    ),
    tool(
        "Disk Management",
        "Windows tool",
        '\u{eda2}',
        "diskmgmt.msc",
        "",
        &[
            "disk management",
            "diskmgmt",
            "partitions",
            "format drive",
            "volumes",
        ],
    ),
    tool(
        "Services",
        "Windows tool",
        '\u{e713}',
        "services.msc",
        "",
        &["services", "windows services", "daemon"],
    ),
    tool(
        "Event Viewer",
        "Windows tool",
        '\u{e9d5}',
        "eventvwr.msc",
        "",
        &["event viewer", "eventvwr", "event logs", "crash logs"],
    ),
    tool(
        "Task Scheduler",
        "Windows tool",
        '\u{e823}',
        "taskschd.msc",
        "",
        &["task scheduler", "taskschd", "scheduled tasks", "cron"],
    ),
    tool(
        "Computer Management",
        "Windows tool",
        '\u{e7f4}',
        "compmgmt.msc",
        "",
        &["computer management", "compmgmt"],
    ),
    tool(
        "Registry Editor",
        "Windows tool",
        '\u{e943}',
        "regedit.exe",
        "",
        &["registry editor", "regedit", "registry"],
    ),
    tool(
        "Task Manager",
        "Windows tool",
        '\u{e9d9}',
        "taskmgr.exe",
        "",
        &["task manager", "taskmgr", "processes", "cpu usage"],
    ),
    tool(
        "Resource Monitor",
        "Windows tool",
        '\u{e9d9}',
        "resmon.exe",
        "",
        &["resource monitor", "resmon", "network monitor", "disk io"],
    ),
    tool(
        "Performance Monitor",
        "Windows tool",
        '\u{e9d9}',
        "perfmon.exe",
        "",
        &["performance monitor", "perfmon"],
    ),
    tool(
        "System Information",
        "Windows tool",
        '\u{e946}',
        "msinfo32.exe",
        "",
        &["system information", "msinfo32", "bios version"],
    ),
    tool(
        "System Configuration",
        "Windows tool",
        '\u{e713}',
        "msconfig.exe",
        "",
        &["system configuration", "msconfig", "safe mode", "boot"],
    ),
    tool(
        "DirectX Diagnostic Tool",
        "Windows tool",
        '\u{e7fc}',
        "dxdiag.exe",
        "",
        &["dxdiag", "directx"],
    ),
    tool(
        "About Windows",
        "Windows tool",
        '\u{e946}',
        "winver.exe",
        "",
        &["winver", "windows build", "about windows"],
    ),
    tool(
        "Disk Cleanup",
        "Windows tool",
        '\u{e74d}',
        "cleanmgr.exe",
        "",
        &["disk cleanup", "cleanmgr"],
    ),
    tool(
        "Remote Desktop Connection",
        "Windows tool",
        '\u{e8af}',
        "mstsc.exe",
        "",
        &["mstsc", "rdp client", "remote desktop connection"],
    ),
    tool(
        "Character Map",
        "Windows tool",
        '\u{e8d2}',
        "charmap.exe",
        "",
        &["character map", "charmap", "symbols", "unicode"],
    ),
    tool(
        "Turn Windows features on or off",
        "Control Panel",
        '\u{e71d}',
        "optionalfeatures.exe",
        "",
        &[
            "windows features",
            "turn windows features on or off",
            "wsl",
            "hyper-v",
            "sandbox",
        ],
    ),
    tool(
        "Network Connections",
        "Control Panel",
        '\u{e839}',
        "ncpa.cpl",
        "",
        &[
            "network connections",
            "ncpa",
            "network adapters",
            "change adapter options",
        ],
    ),
    tool(
        "Classic Sound (Playback & Recording)",
        "Control Panel",
        '\u{e767}',
        "mmsys.cpl",
        "",
        &["mmsys", "sound control panel", "playback devices"],
    ),
    tool(
        "Programs and Features",
        "Control Panel",
        '\u{e71d}',
        "appwiz.cpl",
        "",
        &["programs and features", "appwiz", "uninstall classic"],
    ),
    tool(
        "Power Options",
        "Control Panel",
        '\u{e83f}',
        "powercfg.cpl",
        "",
        &[
            "power options",
            "power plan",
            "powercfg",
            "high performance",
        ],
    ),
    tool(
        "Windows Defender Firewall",
        "Control Panel",
        '\u{e83d}',
        "firewall.cpl",
        "",
        &["firewall", "windows firewall", "ports", "inbound rules"],
    ),
    tool(
        "Credential Manager",
        "Control Panel",
        '\u{e8d7}',
        "control.exe",
        "/name Microsoft.CredentialManager",
        &["credential manager", "saved passwords", "credentials"],
    ),
    tool(
        "Group Policy Editor",
        "Windows tool",
        '\u{e713}',
        "gpedit.msc",
        "",
        &["group policy", "gpedit", "local group policy"],
    ),
    tool(
        "Mouse Properties",
        "Control Panel",
        '\u{e962}',
        "main.cpl",
        "",
        &[
            "mouse properties",
            "main.cpl",
            "enhance pointer precision",
            "mouse acceleration",
        ],
    ),
    tool(
        "Region Settings",
        "Control Panel",
        '\u{f2b7}',
        "intl.cpl",
        "",
        &["region settings", "intl", "date format", "decimal symbol"],
    ),
];

fn match_text(text: &str, needle: &str) -> Option<(u8, usize)> {
    if text == needle {
        return Some((0, 0));
    }
    if text.starts_with(needle) {
        return Some((1, text.len()));
    }
    if let Some(at) = text.find(needle) {
        if text[..at].ends_with(|c: char| !c.is_alphanumeric()) {
            return Some((2, at));
        }
        if needle.chars().count() >= 2 {
            return Some((3, at));
        }
    }
    let words: Vec<&str> = needle.split_whitespace().collect();
    if words.len() > 1 {
        let target_words: Vec<&str> = text
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .collect();
        if words
            .iter()
            .all(|w| target_words.iter().any(|tw| tw.starts_with(w)))
        {
            return Some((2, 40 + text.len()));
        }
    }
    None
}

pub fn rank_settings(q: &str) -> Vec<SettingHit> {
    let needle = language::fold(q.trim());
    if needle.is_empty() {
        return vec![];
    }
    let mut hits = Vec::new();
    for (index, entry) in SETTINGS.iter().enumerate() {
        let title = entry.title.to_lowercase();
        let mut best = match_text(&title, &needle);
        for name in language::names(index) {
            if let Some(score) = match_text(name, &needle) {
                best = Some(best.map_or(score, |old| old.min(score)));
            }
        }
        let localized = language::terms(index);
        for kw in entry
            .keywords
            .iter()
            .copied()
            .chain(localized.iter().map(String::as_str))
        {
            if let Some((tier, sub)) = match_text(kw, &needle) {
                // Exact keyword match ranks alongside exact/prefix; keyword prefix slightly below title prefix.
                let adjusted = match tier {
                    0 => (0, 2 + title.len()),
                    1 => (1, 100 + sub),
                    2 => (2, 100 + sub),
                    _ => (3, 100 + sub),
                };
                if best.is_none_or(|b| adjusted < b) {
                    best = Some(adjusted);
                }
            }
        }
        // Also allow matching multi-word queries split across title + keywords/category.
        if best.is_none() {
            let words: Vec<&str> = needle.split_whitespace().collect();
            if words.len() > 1 {
                let mut pool = title.clone();
                pool.push(' ');
                pool.push_str(&entry.category.to_lowercase());
                for &kw in entry.keywords {
                    pool.push(' ');
                    pool.push_str(kw);
                }
                for kw in language::names(index).iter().chain(localized) {
                    pool.push(' ');
                    pool.push_str(kw);
                }
                let pool_words: Vec<&str> = pool
                    .split(|c: char| !c.is_alphanumeric())
                    .filter(|w| !w.is_empty())
                    .collect();
                if words
                    .iter()
                    .all(|w| pool_words.iter().any(|pw| pw.starts_with(w)))
                {
                    best = Some((2, 160 + title.len()));
                }
            }
        }
        if let Some(score) = best {
            hits.push(SettingHit { index, score });
        }
    }
    hits.sort_by_key(|h| (h.score, SETTINGS[h.index].title));
    hits.truncate(6);
    hits
}

fn ext_priority(ext_lower: &str) -> Option<u8> {
    match ext_lower {
        "exe" => Some(0),
        "msc" => Some(1),
        "cpl" => Some(2),
        "com" => Some(3),
        "cmd" => Some(4),
        "bat" => Some(5),
        "ps1" => Some(6),
        _ => None,
    }
}

pub fn scan_commands() -> Vec<CommandEntry> {
    let mut allowed_exts: HashSet<String> = ["exe", "msc", "cpl", "com", "cmd", "bat"]
        .into_iter()
        .map(str::to_owned)
        .collect();
    if let Ok(pathext) = std::env::var("PATHEXT") {
        for raw in pathext.split(';') {
            let ext = raw.trim().trim_start_matches('.').to_ascii_lowercase();
            if ext_priority(&ext).is_some() {
                allowed_exts.insert(ext);
            }
        }
    }

    let mut dirs = Vec::new();
    let mut seen_dirs = HashSet::new();
    if let Ok(path_env) = std::env::var("PATH") {
        for raw in path_env.split(';') {
            let clean = raw.trim().trim_matches('"').trim_end_matches('\\');
            if clean.is_empty() || clean.starts_with("\\\\") {
                continue;
            }
            if seen_dirs.insert(clean.to_ascii_lowercase()) {
                dirs.push(clean.to_owned());
            }
        }
    }
    // Ensure System32 is always covered even with a trimmed user PATH.
    if let Ok(windir) = std::env::var("SystemRoot") {
        let sys32 = format!("{}\\System32", windir.trim_end_matches('\\'));
        if seen_dirs.insert(sys32.to_ascii_lowercase()) {
            dirs.push(sys32);
        }
    }

    let mut by_stem: HashMap<String, CommandEntry> = HashMap::new();
    for dir in dirs {
        let Ok(read) = std::fs::read_dir(&dir) else {
            continue;
        };
        for item in read.flatten() {
            let path = item.path();
            let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
                continue;
            };
            let ext_low = ext.to_ascii_lowercase();
            if !allowed_exts.contains(&ext_low) {
                continue;
            }
            let Some(prio) = ext_priority(&ext_low) else {
                continue;
            };
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if stem.is_empty() {
                continue;
            }
            let stem_low = stem.to_ascii_lowercase();
            let candidate = CommandEntry {
                app_id: None,
                name: name.to_owned(),
                stem: stem_low.clone(),
                folded_name: name.to_ascii_lowercase(),
                path: path.to_string_lossy().into_owned(),
                dir: dir.clone(),
                priority: prio,
            };
            match by_stem.get(&stem_low) {
                // Earlier PATH directory wins unless the SAME directory has a higher-priority extension (e.g. .exe over .cmd).
                Some(existing)
                    if !(existing.dir.eq_ignore_ascii_case(&dir) && prio < existing.priority) => {}
                _ => {
                    by_stem.insert(stem_low, candidate);
                }
            }
        }
    }

    // Also include Windows Registry App Paths (e.g. winword.exe, excel.exe, chrome.exe, msedge.exe).
    for (reg_name, reg_path) in crate::windows::app_paths() {
        let clean = reg_path.trim().trim_matches('"');
        if clean.is_empty() || clean.starts_with("\\\\") || !Path::new(clean).is_file() {
            continue;
        }
        let p = Path::new(clean);
        let name = if reg_name.contains('.') {
            reg_name
        } else {
            p.file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(&reg_name)
                .to_owned()
        };
        let stem = Path::new(&name)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(&name)
            .to_ascii_lowercase();
        if stem.is_empty() || by_stem.contains_key(&stem) {
            continue;
        }
        let dir = p
            .parent()
            .map(|d| d.to_string_lossy().into_owned())
            .unwrap_or_default();
        by_stem.insert(
            stem.clone(),
            CommandEntry {
                app_id: None,
                folded_name: name.to_ascii_lowercase(),
                name,
                stem,
                path: clean.to_owned(),
                dir,
                priority: 1,
            },
        );
    }

    let mut list: Vec<_> = by_stem.into_values().collect();
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let aliases = Path::new(&local).join(r"Microsoft\WindowsApps");
        for entry in &mut list {
            let path = Path::new(&entry.path);
            if path.starts_with(&aliases) {
                entry.app_id = crate::windows::execution_alias_id(path);
            }
        }
    }
    list.sort_by(|a, b| a.stem.cmp(&b.stem).then(a.priority.cmp(&b.priority)));
    list
}

fn split_command_head(q: &str) -> (&str, Option<&str>) {
    let trimmed = q.trim();
    if let Some(rest) = trimmed.strip_prefix('"')
        && let Some(end) = rest.find('"')
    {
        let head = &rest[..end];
        let tail = rest[end + 1..].trim();
        return (head, (!tail.is_empty()).then_some(tail));
    }
    match trimmed.split_once(char::is_whitespace) {
        Some((head, tail)) => {
            let tail = tail.trim();
            (head, (!tail.is_empty()).then_some(tail))
        }
        None => (trimmed, None),
    }
}

pub fn rank_commands(
    index: &[CommandEntry],
    q: &str,
    matched_app_paths: &HashSet<String>,
) -> (Vec<CommandHit>, Option<QuickHit>) {
    let trimmed = q.trim();
    if trimmed.is_empty() {
        return (vec![], None);
    }
    let (head, tail) = split_command_head(trimmed);
    let head_low = head.to_ascii_lowercase();

    // If user typed `command args...` where `command` is an exact PATH/App Paths executable,
    // promote it as an immediate Run action.
    if let Some(args) = tail {
        if let Some(entry) = index
            .iter()
            .find(|c| c.stem == head_low || c.folded_name == head_low)
        {
            return (
                vec![],
                Some(QuickHit::Run {
                    command: trimmed.to_owned(),
                    display: format!("Run {trimmed}"),
                    subtitle: format!("Command · {}", entry.path),
                    resolved_path: Some(entry.path.clone()),
                    resolved_args: Some(args.to_owned()),
                    promoted: true,
                }),
            );
        }
        return (vec![], None);
    }

    let needle = head_low;
    let explicit_ext = needle.contains('.');
    let mut scored = Vec::new();
    for entry in index {
        if !explicit_ext
            && (matched_app_paths.contains(&entry.path.to_ascii_lowercase())
                || entry
                    .app_id
                    .as_ref()
                    .is_some_and(|id| matched_app_paths.contains(&id.to_ascii_lowercase())))
        {
            continue;
        }
        let s = if entry.stem == needle || entry.folded_name == needle {
            Some((0u8, usize::from(entry.priority)))
        } else if entry.stem.starts_with(&needle) || entry.folded_name.starts_with(&needle) {
            Some((1, entry.stem.len() * 8 + usize::from(entry.priority)))
        } else if needle.len() >= 2 {
            if let Some(at) = entry.stem.find(&needle) {
                let tier = if entry.stem[..at].ends_with(|c: char| !c.is_alphanumeric()) {
                    2
                } else {
                    3
                };
                Some((tier, at * 16 + entry.stem.len()))
            } else {
                None
            }
        } else {
            None
        };
        if let Some(score) = s {
            scored.push(CommandHit {
                name: entry.name.clone(),
                path: entry.path.clone(),
                dir: entry.dir.clone(),
                args: None,
                score,
            });
        }
    }
    scored.sort_by(|a, b| a.score.cmp(&b.score).then(a.name.cmp(&b.name)));
    scored.truncate(6);
    (scored, None)
}

pub fn expand_env_vars(input: &str) -> String {
    let mut s = input.to_owned();
    if s == "~" || s.starts_with("~\\") || s.starts_with("~/") {
        if let Ok(home) = std::env::var("USERPROFILE") {
            s = format!("{home}{}", &s[1..]);
        }
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s.as_str();
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        if let Some(end) = after.find('%') {
            let var = &after[..end];
            if !var.is_empty()
                && var
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'(' || b == b')')
                && let Ok(val) = std::env::var(var)
            {
                out.push_str(&val);
                rest = &after[end + 1..];
                continue;
            }
            out.push('%');
            out.push_str(var);
            out.push('%');
            rest = &after[end + 1..];
        } else {
            out.push_str(&rest[start..]);
            return out;
        }
    }
    out.push_str(rest);
    out
}

fn looks_like_local_path(q: &str) -> bool {
    let bytes = q.as_bytes();
    if bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/')
    {
        return true;
    }
    if q == "~" || q.starts_with("~\\") || q.starts_with("~/") {
        return true;
    }
    q.starts_with('%') && q[1..].contains('%')
}

pub fn resolve_local_path(q: &str) -> Option<QuickHit> {
    let trimmed = q.trim().trim_matches('"');
    if trimmed.is_empty() || trimmed.starts_with("\\\\") || !looks_like_local_path(trimmed) {
        return None;
    }
    let expanded = expand_env_vars(trimmed).replace('/', "\\");
    if expanded.starts_with("\\\\") {
        return None;
    }
    let p = Path::new(&expanded);
    let meta = std::fs::metadata(p).ok()?;
    let folder = meta.is_dir();
    Some(QuickHit::Path {
        display: trimmed.to_owned(),
        path: expanded,
        folder,
    })
}

fn is_explicit_run_uri(q: &str) -> Option<(&'static str, String)> {
    let trimmed = q.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_whitespace) {
        return None;
    }
    let low = trimmed.to_ascii_lowercase();
    if low.starts_with("ms-settings:") && trimmed.len() > "ms-settings:".len() {
        return Some(("Windows Settings URI", trimmed.to_owned()));
    }
    if low.starts_with("shell:") && trimmed.len() > "shell:".len() {
        return Some(("Windows Shell folder", trimmed.to_owned()));
    }
    if (low.starts_with("https://") && trimmed.len() > "https://".len() + 2)
        || (low.starts_with("http://") && trimmed.len() > "http://".len() + 2)
    {
        return Some(("Open URL in browser", trimmed.to_owned()));
    }
    None
}

// Lightweight recursive-descent calculator for Start search.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Tok {
    Num(f64),
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Caret,
    LParen,
    RParen,
}

fn tokenize_calc(input: &str) -> Option<(Vec<Tok>, bool)> {
    let mut tokens = Vec::new();
    let mut has_op_or_radix = false;
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        match c {
            '+' => {
                tokens.push(Tok::Plus);
                has_op_or_radix = true;
                i += 1;
            }
            '-' | '−' => {
                tokens.push(Tok::Minus);
                has_op_or_radix = true;
                i += 1;
            }
            '*' | '×' => {
                tokens.push(Tok::Star);
                has_op_or_radix = true;
                i += 1;
            }
            '/' | '÷' => {
                tokens.push(Tok::Slash);
                has_op_or_radix = true;
                i += 1;
            }
            '%' => {
                tokens.push(Tok::Percent);
                has_op_or_radix = true;
                i += 1;
            }
            '^' => {
                tokens.push(Tok::Caret);
                has_op_or_radix = true;
                i += 1;
            }
            '(' => {
                tokens.push(Tok::LParen);
                i += 1;
            }
            ')' => {
                tokens.push(Tok::RParen);
                i += 1;
            }
            '0' if i + 1 < chars.len() && matches!(chars[i + 1], 'x' | 'X' | 'b' | 'B') => {
                let radix = if matches!(chars[i + 1], 'x' | 'X') {
                    16
                } else {
                    2
                };
                i += 2;
                let mut digits = String::new();
                while i < chars.len() && (chars[i].is_digit(radix) || chars[i] == '_') {
                    if chars[i] != '_' {
                        digits.push(chars[i]);
                    }
                    i += 1;
                }
                if digits.is_empty() {
                    return None;
                }
                let val = u128::from_str_radix(&digits, radix).ok()?;
                tokens.push(Tok::Num(val as f64));
                has_op_or_radix = true;
            }
            '0'..='9' | '.' => {
                let mut num = String::new();
                let mut saw_dot = false;
                while i < chars.len()
                    && (chars[i].is_ascii_digit()
                        || chars[i] == '.'
                        || chars[i] == '_'
                        || chars[i] == ',')
                {
                    if chars[i] == '.' {
                        if saw_dot {
                            return None;
                        }
                        saw_dot = true;
                        num.push('.');
                    } else if chars[i].is_ascii_digit() {
                        num.push(chars[i]);
                    }
                    i += 1;
                }
                let val = num.parse::<f64>().ok()?;
                tokens.push(Tok::Num(val));
            }
            'a'..='z' | 'A'..='Z' => {
                let start = i;
                while i < chars.len() && chars[i].is_ascii_alphabetic() {
                    i += 1;
                }
                let word: String = chars[start..i].iter().collect();
                match word.to_ascii_lowercase().as_str() {
                    "pi" => {
                        tokens.push(Tok::Num(std::f64::consts::PI));
                        has_op_or_radix = true;
                    }
                    "e" => {
                        tokens.push(Tok::Num(std::f64::consts::E));
                        has_op_or_radix = true;
                    }
                    _ => return None,
                }
            }
            _ => return None,
        }
    }
    Some((tokens, has_op_or_radix))
}

struct CalcParser<'a> {
    toks: &'a [Tok],
    pos: usize,
}
impl<'a> CalcParser<'a> {
    fn peek(&self) -> Option<Tok> {
        self.toks.get(self.pos).copied()
    }
    fn expr(&mut self) -> Option<f64> {
        let mut lhs = self.term()?;
        while let Some(op) = self.peek() {
            match op {
                Tok::Plus => {
                    self.pos += 1;
                    lhs += self.term()?;
                }
                Tok::Minus => {
                    self.pos += 1;
                    lhs -= self.term()?;
                }
                _ => break,
            }
        }
        Some(lhs)
    }
    fn term(&mut self) -> Option<f64> {
        let mut lhs = self.power()?;
        while let Some(op) = self.peek() {
            match op {
                Tok::Star => {
                    self.pos += 1;
                    lhs *= self.power()?;
                }
                Tok::Slash => {
                    self.pos += 1;
                    let rhs = self.power()?;
                    if rhs == 0. {
                        return None;
                    }
                    lhs /= rhs;
                }
                Tok::Percent => {
                    self.pos += 1;
                    let rhs = self.power()?;
                    if rhs == 0. {
                        return None;
                    }
                    lhs %= rhs;
                }
                _ => break,
            }
        }
        Some(lhs)
    }
    fn power(&mut self) -> Option<f64> {
        let base = self.unary()?;
        if self.peek() == Some(Tok::Caret) {
            self.pos += 1;
            let exp = self.power()?;
            return Some(base.powf(exp));
        }
        Some(base)
    }
    fn unary(&mut self) -> Option<f64> {
        match self.peek()? {
            Tok::Plus => {
                self.pos += 1;
                self.unary()
            }
            Tok::Minus => {
                self.pos += 1;
                Some(-self.unary()?)
            }
            _ => self.primary(),
        }
    }
    fn primary(&mut self) -> Option<f64> {
        match self.peek()? {
            Tok::Num(v) => {
                self.pos += 1;
                Some(v)
            }
            Tok::LParen => {
                self.pos += 1;
                let v = self.expr()?;
                if self.peek() != Some(Tok::RParen) {
                    return None;
                }
                self.pos += 1;
                Some(v)
            }
            _ => None,
        }
    }
}

fn format_number(val: f64) -> (String, String) {
    let val = if val == 0. { 0. } else { val };
    if val.fract() == 0. && val.abs() < 1e15 {
        let n = val as i64;
        let raw = n.to_string();
        let neg = n < 0;
        let digits: Vec<char> = n.unsigned_abs().to_string().chars().collect();
        let mut pretty = String::new();
        if neg {
            pretty.push('-');
        }
        for (idx, ch) in digits.iter().enumerate() {
            if idx > 0 && (digits.len() - idx) % 3 == 0 {
                pretty.push(',');
            }
            pretty.push(*ch);
        }
        return (raw, pretty);
    }
    let raw = format!("{val:.10}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_owned();
    (raw.clone(), raw)
}

pub fn eval_calc(q: &str) -> Option<QuickHit> {
    let trimmed = q.trim();
    if trimmed.is_empty() || trimmed.len() > 128 {
        return None;
    }
    let (toks, has_op_or_radix) = tokenize_calc(trimmed)?;
    if !has_op_or_radix || toks.is_empty() {
        return None;
    }
    // Avoid treating a bare negative number like "-5" or single constant "e" as a calculation.
    if toks.len() == 1
        && matches!(toks[0], Tok::Num(_))
        && !trimmed.starts_with("0x")
        && !trimmed.starts_with("0X")
        && !trimmed.starts_with("0b")
        && !trimmed.starts_with("0B")
    {
        return None;
    }
    if toks.len() == 2
        && matches!(toks[0], Tok::Minus | Tok::Plus)
        && matches!(toks[1], Tok::Num(_))
    {
        return None;
    }
    let mut parser = CalcParser {
        toks: &toks,
        pos: 0,
    };
    let val = parser.expr()?;
    if parser.pos != toks.len() || !val.is_finite() {
        return None;
    }
    let (value, formatted) = format_number(val);
    Some(QuickHit::Calc {
        expr: trimmed.to_owned(),
        value,
        formatted,
    })
}

pub fn evaluate(
    apps: &[crate::catalog::App],
    commands_index: &[CommandEntry],
    q: &str,
    extras: bool,
) -> SearchOutcome {
    let trimmed = q.trim();
    if trimmed.is_empty() {
        return SearchOutcome {
            matches: vec![],
            settings: vec![],
            commands: vec![],
            quick: vec![],
            promoted_len: 0,
            sections: vec![],
        };
    }

    let app_scored = crate::catalog::ranked_scored(apps, trimmed);
    let mut matches: Vec<usize> = app_scored.iter().take(6).map(|(id, _)| *id).collect();
    let mut best_app = app_scored.first().map(|(_, s)| *s);

    if !extras {
        return SearchOutcome {
            matches,
            settings: vec![],
            commands: vec![],
            quick: vec![],
            promoted_len: 0,
            sections: vec![SearchSection::Apps],
        };
    }

    let mut quick = Vec::new();
    if let Some(calc) = eval_calc(trimmed) {
        quick.push(calc);
    }
    if let Some(path_hit) = resolve_local_path(trimmed) {
        quick.push(path_hit);
    }
    if let Some((subtitle, uri_str)) = is_explicit_run_uri(trimmed) {
        quick.push(QuickHit::Run {
            command: uri_str.clone(),
            display: format!("Open {uri_str}"),
            subtitle: subtitle.to_owned(),
            resolved_path: None,
            resolved_args: None,
            promoted: true,
        });
    }

    // A bare command can be the best app match even if its display name
    // doesn't match the query (pwsh -> PowerShell). Never drop arguments.
    let equivalent = commands_index
        .iter()
        .find(|c| c.stem.eq_ignore_ascii_case(trimmed))
        .and_then(|cmd| {
            apps.iter()
                .position(|app| {
                    let identity = app.source.identity.trim_end_matches('\n');
                    identity.eq_ignore_ascii_case(&cmd.path)
                        || cmd
                            .app_id
                            .as_deref()
                            .is_some_and(|id| identity.eq_ignore_ascii_case(id))
                })
                .map(|id| (id, cmd))
        });
    if let Some((id, _)) = equivalent {
        matches.retain(|&other| other != id);
        matches.insert(0, id);
        matches.truncate(6);
        best_app = Some((0, 0));
    }
    let mut matched_app_paths: HashSet<String> = matches
        .iter()
        .filter_map(|&id| {
            let target = apps[id].source.identity.trim().trim_matches('"');
            (!target.is_empty()).then(|| target.to_ascii_lowercase())
        })
        .collect();

    if let Some((_, cmd)) = equivalent {
        matched_app_paths.insert(cmd.path.to_ascii_lowercase());
    }
    let settings = rank_settings(trimmed);
    let (commands, promoted_cmd_run) = rank_commands(commands_index, trimmed, &matched_app_paths);
    if let Some(run_hit) = promoted_cmd_run {
        quick.push(run_hit);
    }

    let promoted_len = quick.len();

    // Always allow acting as a Run dialog unless we already promoted an explicit Run/Path/Calc
    // or there is already an exact no-arg Command match for the query.
    let needle_low = trimmed.to_ascii_lowercase();
    let exact_command = equivalent.is_some()
        || commands.first().is_some_and(|c| {
            c.args.is_none()
                && (c.name.eq_ignore_ascii_case(trimmed)
                    || Path::new(&c.name)
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .is_some_and(|s| s.eq_ignore_ascii_case(&needle_low)))
        });
    let has_promoted_run_or_path = quick
        .iter()
        .any(|h| matches!(h, QuickHit::Run { .. } | QuickHit::Path { .. }));
    let has_calc = quick.iter().any(|h| matches!(h, QuickHit::Calc { .. }));
    if !has_promoted_run_or_path && !exact_command && !has_calc {
        quick.push(QuickHit::Run {
            command: trimmed.to_owned(),
            display: format!("Run \"{trimmed}\""),
            subtitle: "Run command".to_owned(),
            resolved_path: None,
            resolved_args: None,
            promoted: false,
        });
    }

    let mut sections = Vec::new();
    if promoted_len > 0 {
        sections.push(SearchSection::Promoted);
    }

    // Order Apps, Settings, and Commands by their best match tier so an exact setting
    // ("display", "bluetooth") or exact PATH command ("cmd", "regedit", "pwsh") ranks
    // above a noisy fuzzy app match, while exact Apps still win ties.
    let mut primary: Vec<((u8, u8, usize), SearchSection)> = Vec::new();
    if let Some((tier, sub)) = best_app {
        primary.push(((tier, 0, sub), SearchSection::Apps));
    }
    if let Some(s) = settings.first() {
        primary.push(((s.score.0, 1, s.score.1), SearchSection::Settings));
    }
    if let Some(c) = commands.first() {
        primary.push(((c.score.0, 2, c.score.1), SearchSection::Commands));
    }
    primary.sort_by_key(|(k, _)| *k);
    for (_, sec) in primary {
        sections.push(sec);
    }

    if quick.len() > promoted_len {
        sections.push(SearchSection::FallbackRun);
    }

    SearchOutcome {
        matches,
        settings,
        commands,
        quick,
        promoted_len,
        sections,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::App;
    use crate::windows::Entry;

    fn sample_app(name: &str, exe: &str) -> App {
        App::new(Entry {
            aliases: vec![],
            kind: 0,
            name: name.into(),
            path: format!(r"C:\Start\{name}.lnk"),
            identity: exe.into(),
        })
    }

    fn sample_cmd(name: &str, dir: &str) -> CommandEntry {
        let stem = Path::new(name)
            .file_stem()
            .unwrap()
            .to_str()
            .unwrap()
            .to_ascii_lowercase();
        CommandEntry {
            app_id: None,
            name: name.into(),
            stem,
            folded_name: name.to_ascii_lowercase(),
            path: format!(r"{dir}\{name}"),
            dir: dir.into(),
            priority: 0,
        }
    }

    #[test]
    fn settings_match_titles_and_keywords() {
        let disp = rank_settings("resolution");
        assert!(!disp.is_empty());
        assert_eq!(SETTINGS[disp[0].index].title, "Display settings");

        let env = rank_settings("env");
        assert_eq!(SETTINGS[env[0].index].title, "Edit environment variables");

        let bt = rank_settings("bluetooth");
        assert_eq!(SETTINGS[bt[0].index].title, "Bluetooth & devices");

        let upd = rank_settings("windows update");
        assert_eq!(SETTINGS[upd[0].index].title, "Windows Update");
    }

    #[test]
    fn packaged_alias_prefers_the_exact_app_and_keeps_arguments() {
        let id = "Microsoft.PowerShell_8wekyb3d8bbwe!App";
        let apps = [
            sample_app("Other", "Microsoft.PowerShell_8wekyb3d8bbwe!Other"),
            sample_app("PowerShell", id),
        ];
        let mut cmd = sample_cmd("pwsh.exe", r"C:\WindowsApps");
        cmd.app_id = Some(id.into());
        let cmds = [cmd];
        let result = evaluate(&apps, &cmds, "PWSH", true);
        assert_eq!(result.matches.first(), Some(&1));
        assert_eq!(result.sections.first(), Some(&SearchSection::Apps));
        assert!(result.commands.is_empty() && result.quick.is_empty());
        let args = evaluate(&apps, &cmds, "pwsh -NoProfile", true);
        assert!(
            matches!(&args.quick[0], QuickHit::Run { resolved_args: Some(a), .. } if a == "-NoProfile")
        );
        let missing = evaluate(&apps[..1], &cmds, "pwsh", true);
        assert_eq!(missing.commands[0].name, "pwsh.exe");
    }

    #[test]
    fn installed_powershell_alias() {
        let Some(local) = std::env::var_os("LOCALAPPDATA") else {
            return;
        };
        let alias = Path::new(&local)
            .join(r"Microsoft\WindowsApps\Microsoft.PowerShell_8wekyb3d8bbwe\pwsh.exe");
        if alias.symlink_metadata().is_ok() {
            assert_eq!(
                crate::windows::execution_alias_id(&alias).as_deref(),
                Some("Microsoft.PowerShell_8wekyb3d8bbwe!App")
            );
        }
    }

    #[test]
    fn path_commands_rank_exact_dedup_apps_and_promote_args() {
        let cmds = vec![
            sample_cmd("cmd.exe", r"C:\Windows\System32"),
            sample_cmd("code.cmd", r"C:\VSCode\bin"),
            sample_cmd("notepad.exe", r"C:\Windows\System32"),
            sample_cmd("ping.exe", r"C:\Windows\System32"),
        ];
        let apps = vec![
            sample_app("Notepad", r"C:\Windows\System32\notepad.exe"),
            sample_app("Visual Studio Code", r"C:\VSCode\Code.exe"),
        ];

        // Exact PATH command beats unrelated apps and omits redundant Run fallback.
        let out = evaluate(&apps, &cmds, "cmd", true);
        assert_eq!(out.sections[0], SearchSection::Commands);
        assert_eq!(out.commands[0].name, "cmd.exe");
        assert!(!out.sections.contains(&SearchSection::FallbackRun));

        // App matching the same exe path deduplicates the PATH command unless .exe is typed.
        let out = evaluate(&apps, &cmds, "notepad", true);
        assert_eq!(out.sections[0], SearchSection::Apps);
        assert!(out.commands.is_empty());

        let out_ext = evaluate(&apps, &cmds, "notepad.exe", true);
        assert_eq!(out_ext.commands.len(), 1);
        assert_eq!(out_ext.commands[0].name, "notepad.exe");

        // Command with arguments promotes straight to Run at top.
        let out_args = evaluate(&apps, &cmds, "ping 1.1.1.1", true);
        assert_eq!(out_args.sections[0], SearchSection::Promoted);
        assert!(matches!(
            &out_args.quick[0],
            QuickHit::Run {
                promoted: true,
                resolved_path: Some(p),
                resolved_args: Some(a),
                ..
            } if p.ends_with("ping.exe") && a == "1.1.1.1"
        ));
    }

    #[test]
    fn fallback_run_available_for_unknown_or_arbitrary_commands() {
        let apps = vec![sample_app("Camera", r"C:\Apps\Camera.exe")];
        let out = evaluate(&apps, &[], "customtool --flag", true);
        assert_eq!(out.sections, vec![SearchSection::FallbackRun]);
        assert!(matches!(
            out.quick.last(),
            Some(QuickHit::Run {
                promoted: false,
                command,
                ..
            }) if command == "customtool --flag"
        ));

        // Even when an app matches, user can tap Down to Run.
        let out2 = evaluate(&apps, &[], "cam", true);
        assert_eq!(out2.sections[0], SearchSection::Apps);
        assert_eq!(out2.sections.last(), Some(&SearchSection::FallbackRun));
    }

    #[test]
    fn inline_calculator_evaluates_expressions_and_ignores_plain_numbers() {
        assert!(eval_calc("2026").is_none());
        assert!(eval_calc("-5").is_none());
        assert!(eval_calc("camera").is_none());
        assert!(eval_calc("1/0").is_none());

        assert!(matches!(
            eval_calc("1920 * 1080"),
            Some(QuickHit::Calc { value, formatted, .. }) if value == "2073600" && formatted == "2,073,600"
        ));
        assert!(matches!(
            eval_calc("(2 + 3) * 4 - 2^3"),
            Some(QuickHit::Calc { value, .. }) if value == "12"
        ));
        assert!(matches!(
            eval_calc("0xff"),
            Some(QuickHit::Calc { value, .. }) if value == "255"
        ));
    }

    #[test]
    fn exact_setting_beats_noisy_fuzzy_app_match() {
        // "Discord Play" fuzzy-matches "display" via d-i-s-p-l-a-y, but Display settings is exact/prefix.
        let apps = vec![sample_app("Discord Play", r"C:\Apps\Discord.exe")];
        let out = evaluate(&apps, &[], "display", true);
        assert_eq!(out.sections[0], SearchSection::Settings);
        assert_eq!(SETTINGS[out.settings[0].index].title, "Display settings");
    }

    #[test]
    fn explicit_shell_and_settings_uris_promote_to_top() {
        let out = evaluate(&[], &[], "shell:startup", true);
        assert_eq!(out.sections, vec![SearchSection::Promoted]);
        assert!(matches!(
            &out.quick[0],
            QuickHit::Run { promoted: true, command, .. } if command == "shell:startup"
        ));

        let out2 = evaluate(&[], &[], "ms-settings:display", true);
        assert_eq!(out2.sections[0], SearchSection::Promoted);
    }
}
