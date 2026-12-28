//! Reads widgets.conf: `key = value` lines; lines starting with # are ignored.
//! Then the `widgets.key = value` lines of the current profile, which win.
use ab_glyph::FontVec;
use std::{collections::HashMap, env, fs, path::PathBuf, time::SystemTime};

const DEFAULTS: &str = include_str!("../widgets.conf");

pub struct Config(HashMap<String, String>);

fn path(file: &str) -> PathBuf {
    env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(".config"))
        .join(file)
}

const SETTINGS: &str = "widgets/widgets.conf";
const PROFILE: &str = "ascii-profile/desktop.conf";

/// Modification times, used to detect edits. None if the settings can't be read.
pub fn modified() -> Option<(SystemTime, Option<SystemTime>)> {
    let time = |file| fs::metadata(path(file)).and_then(|m| m.modified()).ok();
    Some((time(SETTINGS)?, time(PROFILE)))
}

impl Config {
    pub fn load() -> Self {
        let mut values = HashMap::new();
        let user = fs::read_to_string(path(SETTINGS)).unwrap_or_default();
        let profile = fs::read_to_string(path(PROFILE)).unwrap_or_default();
        let profile = profile.lines().filter_map(|l| l.strip_prefix("widgets."));
        for line in DEFAULTS.lines().chain(user.lines()).chain(profile) {
            if line.trim_start().starts_with('#') {
                continue;
            }
            if let Some((key, value)) = line.split_once('=') {
                values.insert(key.trim().to_string(), value.trim().to_string());
            }
        }
        Config(values)
    }

    pub fn text(&self, key: &str) -> &str {
        self.0.get(key).map_or("", String::as_str)
    }

    pub fn font(&self, key: &str) -> Result<FontVec, Box<dyn std::error::Error>> {
        let path = self.text(key);
        let data = fs::read(path).map_err(|e| format!("can't read {key} {path}: {e}"))?;
        Ok(FontVec::try_from_vec(data)?)
    }

    pub fn number(&self, key: &str, default: f32) -> f32 {
        self.text(key).parse().unwrap_or(default)
    }

    /// `x, y`, or None if the widget is off.
    pub fn position(&self, key: &str) -> Option<(f32, f32)> {
        let (x, y) = self.text(key).split_once(',')?;
        Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
    }
}
