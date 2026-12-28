//! Reads the time and the state of the machine.
use std::{env, fs, io::{Read, Write}, os::unix::net::UnixStream, path::PathBuf, time::Duration};

pub struct Now {
    pub year: i32,
    pub month: usize, // 0-11
    pub day: i32,
    pub weekday: usize, // 0 = monday
    pub hour: i32,
    pub minute: i32,
}

pub fn now() -> Now {
    // SAFETY: both calls only write to the locals we hand them
    let tm = unsafe {
        let time = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&time, &mut tm);
        tm
    };
    Now {
        year: tm.tm_year + 1900,
        month: tm.tm_mon as usize,
        day: tm.tm_mday,
        weekday: (tm.tm_wday as usize + 6) % 7,
        hour: tm.tm_hour,
        minute: tm.tm_min,
    }
}

pub fn days_in_month(year: i32, month: usize) -> i32 {
    match month {
        1 if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 => 29,
        1 => 28,
        3 | 5 | 8 | 10 => 30,
        _ => 31,
    }
}

/// CPU usage since the previous call, in percent.
#[derive(Default)]
pub struct Cpu {
    busy: u64,
    total: u64,
}

impl Cpu {
    pub fn percent(&mut self) -> u64 {
        let stat = fs::read_to_string("/proc/stat").unwrap_or_default();
        let times: Vec<u64> = stat
            .lines()
            .next()
            .unwrap_or("")
            .split_whitespace()
            .skip(1)
            .take(8) // guest time is already part of user time
            .filter_map(|n| n.parse().ok())
            .collect();
        let total: u64 = times.iter().sum();
        let idle: u64 = times.iter().skip(3).take(2).sum(); // idle + iowait
        let busy = total - idle;
        let (d_busy, d_total) = (busy.saturating_sub(self.busy), total.saturating_sub(self.total));
        (self.busy, self.total) = (busy, total);
        (100 * d_busy).checked_div(d_total).unwrap_or(0).min(100)
    }
}

pub fn ram_percent() -> u64 {
    let info = fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let field = |name: &str| -> u64 {
        info.lines()
            .find_map(|l| l.strip_prefix(name)?.split_whitespace().next()?.parse().ok())
            .unwrap_or(0)
    };
    let total = field("MemTotal:");
    (100 * total.saturating_sub(field("MemAvailable:"))).checked_div(total).unwrap_or(0)
}

/// How full the disk that holds the home folder is.
pub fn disk_percent() -> u64 {
    let home = env::var("HOME").unwrap_or_else(|_| "/".into());
    let Ok(s) = rustix::fs::statvfs(home.as_str()) else { return 0 };
    let used = s.f_blocks - s.f_bfree;
    (100 * used).div_ceil((used + s.f_bavail).max(1))
}

pub fn uptime() -> String {
    let text = fs::read_to_string("/proc/uptime").unwrap_or_default();
    let minutes = text.split('.').next().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0) / 60;
    let (days, hours, minutes) = (minutes / 1440, minutes / 60 % 24, minutes % 60);
    if days > 0 { format!("{days}d {hours}h {minutes}m") } else { format!("{hours}h {minutes}m") }
}

/// True if the active workspace has a fullscreen window. False outside Hyprland.
pub fn fullscreen() -> bool {
    let reply = || -> Option<String> {
        let path = PathBuf::from(env::var_os("XDG_RUNTIME_DIR")?)
            .join("hypr")
            .join(env::var_os("HYPRLAND_INSTANCE_SIGNATURE")?)
            .join(".socket.sock");
        let mut socket = UnixStream::connect(path).ok()?;
        socket.set_read_timeout(Some(Duration::from_millis(200))).ok()?;
        socket.write_all(b"j/activeworkspace").ok()?;
        let mut text = String::new();
        socket.read_to_string(&mut text).ok()?;
        Some(text)
    };
    reply().is_some_and(|json| json.contains("\"hasfullscreen\": true"))
}
