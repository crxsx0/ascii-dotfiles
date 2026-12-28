//! Reads <figure>.conf: `key = value` lines; lines starting with # are ignored.
use std::{collections::HashMap, env, fs, path::PathBuf, str::FromStr, time::SystemTime};

pub struct Config(HashMap<String, String>);

/// Which figure to draw: `penguin` by default, or the first argument.
pub fn figure() -> String {
    env::args().nth(1).unwrap_or_else(|| "penguin".into())
}

/// Path of the current figure's file with this extension.
pub fn file(extension: &str) -> PathBuf {
    env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(".config"))
        .join("penguin")
        .join(format!("{}.{extension}", figure()))
}

/// Modification times, used to detect edits. None if a file can't be read.
pub fn modified() -> Option<(SystemTime, SystemTime)> {
    let time = |extension: &str| fs::metadata(file(extension)).and_then(|m| m.modified()).ok();
    Some((time("conf")?, time("txt")?))
}

impl Config {
    pub fn load() -> Self {
        let text = fs::read_to_string(file("conf"))
            .unwrap_or_else(|_| include_str!("../penguin.conf").into());
        Config(
            text.lines()
                .filter(|l| !l.trim_start().starts_with('#'))
                .filter_map(|l| l.split_once('='))
                .map(|(k, v)| (k.trim().into(), v.trim().into()))
                .collect(),
        )
    }

    pub fn text(&self, key: &str) -> &str {
        self.0.get(key).map_or("", String::as_str)
    }

    pub fn number<T: FromStr>(&self, key: &str, default: T) -> T {
        self.text(key).parse().unwrap_or(default)
    }

    /// `x, y`
    pub fn point(&self, key: &str) -> Option<(f32, f32)> {
        let (x, y) = self.text(key).split_once(',')?;
        Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
    }

    /// #rrggbb -> [r, g, b]
    pub fn color(&self, key: &str, default: u32) -> [u8; 3] {
        let n = u32::from_str_radix(self.text(key).trim_start_matches('#'), 16).unwrap_or(default);
        [(n >> 16) as u8, (n >> 8) as u8, n as u8]
    }
}
