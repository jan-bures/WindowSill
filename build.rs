fn main() {
    println!("cargo:rerun-if-changed=native");
    println!("cargo:rerun-if-changed=assets/windowsill.ico");
    embed_icon("assets/windowsill.ico");
    cc::Build::new()
        .cpp(true)
        .flag("/std:c++20")
        .flag("/EHsc")
        .flag("/utf-8")
        .define("UNICODE", None)
        .define("_UNICODE", None)
        .define("NOMINMAX", None)
        .file("native/windows.cpp")
        .file("native/taskbar.cpp")
        .file("native/dwm_preview.cpp")
        .file("native/shell_hook.cpp")
        .file("native/shell_replace.cpp")
        .file("native/jumplist.cpp")
        .file("native/system_controls.cpp")
        .file("native/systray.cpp")
        .file("native/notifications.cpp")
        .file("native/todo_sqlite.cpp")
        .file("native/fold.cpp")
        .file("native/security.cpp")
        .file("native/photos.cpp")
        .file("native/media.cpp")
        .file("native/net.cpp")
        .compile("desktop");
    for lib in [
        "dwmapi",
        "dxva2",
        "iphlpapi",
        "uiautomationcore",
        "ole32",
        "oleaut32",
        "uuid",
        "shell32",
        "msi",
        "Bthprops",
        "secur32",
        "powrprof",
        "shlwapi",
        "gdi32",
        "user32",
        "comctl32",
        "propsys",
        "oledb",
        "advapi32",
        "crypt32",
        "winhttp",
        "bcrypt",
        "windowscodecs",
        "windowsapp",
    ] {
        println!("cargo:rustc-link-lib={lib}");
    }
}

fn embed_icon(ico_path: &str) {
    let ico = std::fs::read(ico_path).expect("failed to read application icon");
    assert!(ico.len() >= 6, "invalid ICO header");
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    assert!(count > 0 && ico.len() >= 6 + count * 16, "truncated ICO directory");

    let mut res = Vec::new();
    // Standard 32-bit .res file signature (empty resource entry).
    push_res_entry(&mut res, 0, 0, 0, &[]);

    let mut group = Vec::with_capacity(6 + count * 14);
    group.extend_from_slice(&ico[0..6]);
    for i in 0..count {
        let dir = &ico[6 + i * 16..6 + (i + 1) * 16];
        let bytes = u32::from_le_bytes([dir[8], dir[9], dir[10], dir[11]]) as usize;
        let offset = u32::from_le_bytes([dir[12], dir[13], dir[14], dir[15]]) as usize;
        assert!(offset + bytes <= ico.len(), "truncated ICO image entry");
        let id = (i + 1) as u16;
        push_res_entry(&mut res, 3, id, 0x1010, &ico[offset..offset + bytes]); // RT_ICON
        group.extend_from_slice(&dir[0..12]);
        group.extend_from_slice(&id.to_le_bytes());
    }
    push_res_entry(&mut res, 14, 1, 0x1030, &group); // RT_GROUP_ICON, ID 1

    let out_dir = std::path::PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR missing"));
    let res_path = out_dir.join("windowsill.res");
    std::fs::write(&res_path, res).expect("failed to write windowsill.res");
    println!("cargo:rustc-link-arg-bin=window-sill={}", res_path.display());
}

fn push_res_entry(buf: &mut Vec<u8>, res_type: u16, res_id: u16, flags: u16, data: &[u8]) {
    buf.extend_from_slice(&(data.len() as u32).to_le_bytes());
    buf.extend_from_slice(&32u32.to_le_bytes());
    buf.extend_from_slice(&0xFFFFu16.to_le_bytes());
    buf.extend_from_slice(&res_type.to_le_bytes());
    buf.extend_from_slice(&0xFFFFu16.to_le_bytes());
    buf.extend_from_slice(&res_id.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes()); // DataVersion
    buf.extend_from_slice(&flags.to_le_bytes()); // MemoryFlags
    buf.extend_from_slice(&0u16.to_le_bytes()); // LanguageId (neutral)
    buf.extend_from_slice(&0u32.to_le_bytes()); // Version
    buf.extend_from_slice(&0u32.to_le_bytes()); // Characteristics
    buf.extend_from_slice(data);
    while buf.len() % 4 != 0 {
        buf.push(0);
    }
}
