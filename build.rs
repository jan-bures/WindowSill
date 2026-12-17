fn main() {
    println!("cargo:rerun-if-changed=native");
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
