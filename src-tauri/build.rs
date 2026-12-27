fn main() {
    let drive = tauri_build::InlinedPlugin::new().commands(&["drive_reply", "drive_cancel"]);
    tauri_build::try_build(tauri_build::Attributes::new().plugin("drive", drive))
        .expect("build Orbiter and Drive IPC permissions");
}
