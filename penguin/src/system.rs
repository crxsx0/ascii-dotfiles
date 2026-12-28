//! Asks the system whether it's worth animating right now.
use std::{
    env, fs,
    io::{Read, Write},
    os::unix::net::UnixStream,
    path::PathBuf,
    time::Duration,
};

/// True on a laptop running on battery.
pub fn on_battery() -> bool {
    let Ok(supplies) = fs::read_dir("/sys/class/power_supply") else { return false };
    supplies
        .flatten()
        .filter(|s| s.file_name().to_string_lossy().starts_with("BAT"))
        .any(|s| fs::read_to_string(s.path().join("status")).is_ok_and(|t| t.trim() == "Discharging"))
}

/// True if a fullscreen window covers the figure. False outside Hyprland.
/// The lock screen shows the figure on top of everything, so it never counts as covered.
pub fn covered() -> bool {
    let says = |request, text| ask(request).is_some_and(|json| json.contains(text));
    says("j/activeworkspace", "\"hasfullscreen\": true") && !says("j/locked", "\"locked\": true")
}

/// Sends a request to Hyprland and returns its answer.
fn ask(request: &str) -> Option<String> {
    let path = PathBuf::from(env::var_os("XDG_RUNTIME_DIR")?)
        .join("hypr")
        .join(env::var_os("HYPRLAND_INSTANCE_SIGNATURE")?)
        .join(".socket.sock");
    let mut socket = UnixStream::connect(path).ok()?;
    socket.set_read_timeout(Some(Duration::from_millis(200))).ok()?;
    socket.write_all(request.as_bytes()).ok()?;
    let mut reply = String::new();
    socket.read_to_string(&mut reply).ok()?;
    Some(reply)
}
