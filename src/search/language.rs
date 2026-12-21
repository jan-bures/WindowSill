//! Resolve only known Windows search resources. Localized text never supplies a launch target.
use super::{SETTINGS, SettingAction};
use std::sync::OnceLock;

#[link(name = "shlwapi")]
unsafe extern "system" {
    fn SHLoadIndirectString(
        source: *const u16,
        out: *mut u16,
        size: u32,
        reserved: *mut std::ffi::c_void,
    ) -> i32;
    fn GetUserDefaultUILanguage() -> u16;
}

#[derive(Default)]
struct Terms {
    names: Vec<String>,
    keywords: Vec<String>,
}

static TERMS: OnceLock<Vec<Terms>> = OnceLock::new();

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::rank_settings;

    #[test]
    fn bilingual_settings_keep_the_same_launch_targets() {
        load_settings_language();
        let top = |q: &str| SETTINGS[rank_settings(q)[0].index].action;
        assert_eq!(top("resolution"), SettingAction::Uri("ms-settings:display"));
        assert_eq!(fold("HLAVNÍ PANEL"), "hlavni panel");
        assert_eq!(fold("zařízení"), "zarizeni");
        for entry in SETTINGS {
            if let SettingAction::Uri(uri) = entry.action {
                assert!(!resources(uri).is_empty(), "{uri}");
            }
        }
        if unsafe { GetUserDefaultUILanguage() } & 0x3ff == 5 {
            for (query, english) in [
                ("nastavení obrazovky", "resolution"),
                ("nastaveni zvuku", "sound"),
                ("hlavni panel", "taskbar"),
                ("správce zařízení", "device manager"),
                ("aktualizace", "windows update"),
                ("nastavení monitoru", "resolution"),
            ] {
                assert_eq!(top(query), top(english), "{query}");
            }
        }
    }
}

pub(super) fn terms(index: usize) -> &'static [String] {
    TERMS.get().map_or(&[], |all| all[index].keywords.as_slice())
}

pub(super) fn names(index: usize) -> &'static [String] {
    TERMS.get().map_or(&[], |all| all[index].names.as_slice())
}

pub(super) fn fold(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .filter_map(|c| {
            Some(match c {
                'á' | 'à' | 'ä' | 'â' | 'ã' | 'å' => 'a',
                'č' | 'ç' => 'c',
                'ď' => 'd',
                'é' | 'ě' | 'è' | 'ê' | 'ë' => 'e',
                'í' | 'ì' | 'î' | 'ï' => 'i',
                'ň' | 'ñ' => 'n',
                'ó' | 'ö' | 'ô' | 'ò' | 'õ' => 'o',
                'ř' => 'r',
                'š' => 's',
                'ť' => 't',
                'ú' | 'ů' | 'ü' | 'ù' | 'û' => 'u',
                'ý' | 'ÿ' => 'y',
                'ž' => 'z',
                '\u{300}'..='\u{30f}' => return None,
                _ => c,
            })
        })
        .collect()
}

fn resource(id: &str, field: &str) -> Option<String> {
    let source: Vec<u16> = format!(
        "@{{windows?ms-resource://Windows.UI.SettingsAppThreshold/SearchResources/{id}/{field}}}\0"
    )
    .encode_utf16()
    .collect();
    let mut buf = [0u16; 4096];
    // Both buffers live through the synchronous call. The capacity is in UTF-16 units.
    let hr = unsafe {
        SHLoadIndirectString(
            source.as_ptr(),
            buf.as_mut_ptr(),
            buf.len() as u32,
            std::ptr::null_mut(),
        )
    };
    if hr != 0 {
        return None;
    }
    let text = String::from_utf16_lossy(&buf[..buf.iter().position(|&c| c == 0)?]);
    (!text.is_empty() && !text.starts_with('@')).then_some(text)
}

// Run once on the background search worker, never during a keystroke.
pub(crate) fn load_settings_language() {
    TERMS.get_or_init(|| {
        let czech = unsafe { GetUserDefaultUILanguage() } & 0x3ff == 5;
        SETTINGS
            .iter()
            .map(|entry| {
                let mut terms = Terms::default();
                if let SettingAction::Uri(uri) = entry.action {
                    for &id in resources(uri) {
                        for field in ["Description", "HighKeywords"] {
                            if let Some(text) = resource(id, field) {
                                let words = if field == "Description" {
                                    &mut terms.names
                                } else {
                                    &mut terms.keywords
                                };
                                words.extend(
                                    text.split(';')
                                        .map(str::trim)
                                        .filter(|s| !s.is_empty())
                                        .map(fold),
                                );
                            }
                        }
                    }
                }
                if czech {
                    terms.names.extend(
                        czech_aliases(entry.action)
                            .split(';')
                            .filter(|s| !s.is_empty())
                            .map(fold),
                    );
                }
                terms.keywords.sort_unstable();
                terms.keywords.dedup();
                terms
            })
            .collect()
    });
}

fn resources(uri: &str) -> &'static [&'static str] {
    match uri {
        "ms-settings:display" => &[
            "SettingsPagePCSystemDisplay",
            "SystemSettings_Display_Resolution",
        ],
        "ms-settings:nightlight" => &["SystemSettings_Display_BlueLightSettings"],
        "ms-settings:display-advancedgraphics" => &["SystemSettings_AdvancedGraphics_AppList"],
        "ms-settings:sound" => &["SettingsPageAudio"],
        "ms-settings:apps-volume" => &["SystemSettings_Audio_MixerLink"],
        "ms-settings:notifications" => &["SettingsPageAppsNotifications"],
        "ms-settings:quiethours" => &["SettingsPageFocus"],
        "ms-settings:powersleep" => &["SettingsPagePowerAndBattery"],
        "ms-settings:storagesense" => &["SettingsPageStorageSenseStorageOverview"],
        "ms-settings:crossdevice" => &["SettingsPageSharedExperiences"],
        "ms-settings:multitasking" => &["SettingsPageMultiTasking"],
        "ms-settings:clipboard" => &["SettingsPageClipboard"],
        "ms-settings:remotedesktop" => &["SettingsPageRemoteDesktop"],
        "ms-settings:activation" => &["SettingsPageActivate"],
        "ms-settings:troubleshoot" => &["SettingsPageTroubleshoot"],
        "ms-settings:recovery" => &["SettingsPageRestoreRestore"],
        "ms-settings:about" => &["SettingsPageAbout"],
        "ms-settings:bluetooth" => &["SettingsPageDevices"],
        "ms-settings:printers" => &["SettingsPageDevicesPrinters"],
        "ms-settings:mobile-devices" => &["SettingsPageDevicesMobileDevices"],
        "ms-settings:camera" => &["SettingsPageDevicesCameras"],
        "ms-settings:mousetouchpad" => &[
            "SystemSettings_Input_Mouse_SetCursorSpeed",
            "SystemSettings_Input_Mouse_SetButtonConfiguration",
        ],
        "ms-settings:devices-touchpad" => &["SettingsPageDevicesTouchpad"],
        "ms-settings:pen" => &["SettingsPageDevicesPen"],
        "ms-settings:autoplay" => &["SettingsPagePCSystemAutoPlay"],
        "ms-settings:usb" => &["SettingsPageUsb"],
        "ms-settings:network-status" => &["SettingsPageNetworkManageAdapterOptions"],
        "ms-settings:network-wifi" => &["SettingsPageNetworkWiFi"],
        "ms-settings:network-ethernet" => &["SettingsPageNetworkEthernet"],
        "ms-settings:network-vpn" => &["SettingsPageNetworkVPN"],
        "ms-settings:network-mobilehotspot" => &["SettingsPageNetworkMobileHotspot"],
        "ms-settings:network-airplanemode" => &["SettingsPageNetworkAirplaneMode"],
        "ms-settings:network-proxy" => &["SettingsPageNetworkProxy"],
        "ms-settings:personalization" => &["SettingsPagePersonalization60813048"],
        "ms-settings:personalization-background" => &["SettingsPageBackground"],
        "ms-settings:colors" => &["SettingsPageColors"],
        "ms-settings:themes" => &["SettingsPageThemes"],
        "ms-settings:lockscreen" => &["SettingsPageLockScreen"],
        "ms-settings:personalization-start" => &["SettingsPageStart"],
        "ms-settings:taskbar" => &["SettingsPageTaskbar"],
        "ms-settings:fonts" => &["SettingsPageFonts"],
        "ms-settings:appsfeatures" => &["SettingsPageInstalledApps"],
        "ms-settings:defaultapps" => &["SettingsPageAppsDefaults"],
        "ms-settings:startupapps" => &["SettingsPageStartup"],
        "ms-settings:optionalfeatures" => &["SettingsPageOptionalFeatures"],
        "ms-settings:yourinfo" => &["SettingsPageAccountsPicture"],
        "ms-settings:signinoptions" => &["SettingsPageSignInOptions"],
        "ms-settings:emailandaccounts" => &["SettingsPageAccountsEmailApp"],
        "ms-settings:otherusers" => &["SettingsPageOtherUsers"],
        "ms-settings:workplace" => &["SettingsPageWorkAccess"],
        "ms-settings:backup" => &["SettingsPageRestoreOneBackup"],
        "ms-settings:dateandtime" => &["SettingsPageTimeRegionDateTime"],
        "ms-settings:regionlanguage" => &[
            "SettingsPageTimeRegionLanguage",
            "SystemSettings_Language_Display_Language_Dropdown",
        ],
        "ms-settings:typing" => &["SettingsPageTimeRegionSpelling"],
        "ms-settings:gaming-gamemode" => &["SettingsPageGameMode"],
        "ms-settings:gaming-gamebar" => &["SettingsPageGameBar"],
        "ms-settings:gaming-gamedvr" => &["SettingsPageGameDVR"],
        "ms-settings:easeofaccess-display" => &["SettingsPageEaseOfAccessTextSize"],
        "ms-settings:easeofaccess-mousepointer" => &["SettingsPageEaseOfAccessMousePointer"],
        "ms-settings:easeofaccess-magnifier" => &["SettingsPageEaseOfAccessMagnifier"],
        "ms-settings:easeofaccess-colorfilter" => &["SettingsPageEaseOfAccessColorFilter"],
        "ms-settings:easeofaccess-highcontrast" => &["SettingsPageEaseOfAccessHighContrast"],
        "ms-settings:easeofaccess-narrator" => &["SettingsPageEaseOfAccessNarrator"],
        "ms-settings:windowsdefender" => &["SettingsPageWindowsDefender"],
        "ms-settings:developers" => &["Settings_DeveloperModeGroup"],
        "ms-settings:privacy" => &["SettingsPagePrivacyGeneral"],
        "ms-settings:privacy-location" => &["SettingsPagePrivacyLocation"],
        "ms-settings:privacy-microphone" => &["SettingsPagePrivacyMicrophone"],
        "ms-settings:privacy-webcam" => &["SettingsPagePrivacyWebcam"],
        "ms-settings:windowsupdate" => &["SettingsPageRestoreMusUpdate"],
        "ms-settings:windowsupdate-history" => &["SystemSettings_MusUpdate_UpdateHistoryLink"],
        _ => &[],
    }
}

// Common short forms, and classic tools without modern Settings resources.
fn czech_aliases(action: SettingAction) -> &'static str {
    match action {
        SettingAction::Uri(uri) => match uri {
            "ms-settings:display" => "obrazovka;displej;rozlišení;jas;monitor",
            "ms-settings:sound" => "zvuk;hlasitost",
            "ms-settings:apps-volume" => "směšovač hlasitosti",
            "ms-settings:nightlight" => "noční osvětlení",
            "ms-settings:taskbar" => "hlavní panel",
            "ms-settings:regionlanguage" => "jazyk;oblast;jazyk a oblast",
            "ms-settings:network-status" => "síť;síť a internet;připojení k internetu",
            "ms-settings:mousetouchpad" => "myš;nastavení myši",
            "ms-settings:typing" => "klávesnice;psaní",
            "ms-settings:personalization" => "přizpůsobení",
            "ms-settings:powersleep" => "napájení;baterie;režim spánku",
            "ms-settings:appsfeatures" => "aplikace;odinstalovat program",
            "ms-settings:windowsupdate" => "aktualizace",
            "ms-settings:privacy" => "soukromí;zabezpečení",
            _ => "",
        },
        SettingAction::SystemTool("control.exe", "") => "ovládací panely",
        SettingAction::SystemTool(exe, _) => match exe {
            "rundll32.exe" => "proměnné prostředí",
            "sysdm.cpl" => "vlastnosti systému",
            "devmgmt.msc" => "správce zařízení",
            "diskmgmt.msc" => "správa disků",
            "services.msc" => "služby",
            "eventvwr.msc" => "prohlížeč událostí",
            "taskschd.msc" => "plánovač úloh",
            "compmgmt.msc" => "správa počítače",
            "regedit.exe" => "editor registru",
            "taskmgr.exe" => "správce úloh",
            "resmon.exe" => "monitor prostředků",
            "perfmon.exe" => "sledování výkonu",
            "msinfo32.exe" => "systémové informace",
            "msconfig.exe" => "konfigurace systému",
            "dxdiag.exe" => "diagnostický nástroj directx",
            "winver.exe" => "verze windows",
            "cleanmgr.exe" => "vyčištění disku",
            "mstsc.exe" => "připojení ke vzdálené ploše",
            "charmap.exe" => "mapa znaků",
            "optionalfeatures.exe" => "funkce systému windows",
            "ncpa.cpl" => "síťová připojení",
            "mmsys.cpl" => "zvuky",
            "appwiz.cpl" => "programy a funkce",
            "powercfg.cpl" => "možnosti napájení",
            "firewall.cpl" => "brána firewall",
            "control.exe" => "správce pověření",
            "gpedit.msc" => "editor místních zásad skupiny",
            "main.cpl" => "vlastnosti myši",
            "intl.cpl" => "oblast a jazyk",
            _ => "",
        },
    }
}
