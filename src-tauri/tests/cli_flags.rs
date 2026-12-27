#[test]
fn information_flags_exit_before_the_desktop_starts() {
    for flag in ["--help", "-h", "--version", "-V"] {
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_orbit"))
            .arg(flag)
            .env_remove("DISPLAY")
            .env_remove("WAYLAND_DISPLAY")
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(0));
        let expected = if flag.ends_with('h') || flag == "--help" {
            "Usage: orbit"
        } else {
            env!("CARGO_PKG_VERSION")
        };
        assert!(String::from_utf8(output.stdout).unwrap().contains(expected));
    }
}
