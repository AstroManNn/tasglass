fn main() {
    println!("cargo:rerun-if-changed=ui/app.slint");
    println!("cargo:rerun-if-changed=ui/theme.slint");
    println!("cargo:rerun-if-changed=ui/dock.slint");
    println!("cargo:rerun-if-changed=ui/control_center.slint");
    println!("cargo:rerun-if-changed=ui/calendar.slint");
    println!("cargo:rerun-if-changed=ui/notifications.slint");
    println!("cargo:rerun-if-changed=ui/settings.slint");
    println!("cargo:rerun-if-changed=ui/context_menu.slint");
    println!("cargo:rerun-if-changed=shaders/liquid_glass.wgsl");
    println!("cargo:rerun-if-changed=packaging/app.manifest");

    slint_build::compile("ui/app.slint").expect("Не удалось скомпилировать интерфейс Slint");

    #[cfg(target_os = "windows")]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_manifest_file("packaging/app.manifest");
        res.set("ProductName", "Liquid Glass Taskbar");
        res.set(
            "FileDescription",
            "Нативная macOS-подобная панель задач Liquid Glass для Windows 11",
        );
        if let Err(err) = res.compile() {
            println!("cargo:warning=Не удалось встроить ресурсы Windows: {err}");
        }
    }
}
