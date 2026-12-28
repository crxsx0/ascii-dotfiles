//! Control center: toggles, volume, music, notifications and power.
//! Runs only while it is open. Closes with Esc or a click outside.
//!
//! It keeps no state of its own: it asks the usual tools (wpctl, nmcli, dunstctl,
//! hyprsunset, playerctl) and draws what they answer.
use std::{
    fs,
    os::fd::AsFd,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use ab_glyph::{Font, FontVec};
use memmap2::MmapMut;
use rustix::{
    event::{poll, PollFd, PollFlags, Timespec},
    fs::{ftruncate, memfd_create, MemfdFlags},
};
use wayland_client::{
    delegate_noop,
    globals::{registry_queue_init, GlobalListContents},
    protocol::{
        wl_buffer, wl_compositor, wl_keyboard, wl_pointer, wl_registry, wl_seat, wl_shm, wl_shm_pool, wl_surface,
    },
    Connection, Dispatch, QueueHandle, WEnum,
};
use wayland_protocols::wp::cursor_shape::v1::client::{
    wp_cursor_shape_device_v1::{Shape, WpCursorShapeDeviceV1},
    wp_cursor_shape_manager_v1::WpCursorShapeManagerV1,
};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1::{Layer, ZwlrLayerShellV1},
    zwlr_layer_surface_v1::{self, Anchor, KeyboardInteractivity, ZwlrLayerSurfaceV1},
};
use widgets::{
    canvas::{text_width, Canvas, Glass},
    config::Config,
};

type Error = Box<dyn std::error::Error>;

// Layout, in px on a 1080px tall screen
const WIDTH: f32 = 420.0;
const TOP: f32 = 40.0;
const RIGHT: f32 = 12.0;
const PAD: f32 = 20.0;
const GAP: f32 = 8.0;
const INNER: f32 = WIDTH - 2.0 * PAD;
const TOGGLE_H: f32 = 64.0;
const CARD_H: f32 = 78.0;
const MAX_CARDS: usize = 6;
const BAR: usize = 24; // characters in the volume bar
const TEXT: f32 = 15.0;

const DARK: u8 = 0x08;
const DIM: u8 = 0x8c;
const MUTED: u8 = 0xb4;
const LIGHT: u8 = 0xe1;

// ---------------------------------------------------------------- system state

/// Output of a command, or None if it is missing or fails.
fn ask(command: &str) -> Option<String> {
    let mut words = command.split_whitespace();
    let output = Command::new(words.next()?).args(words).stderr(Stdio::null()).output().ok()?;
    output.status.success().then(|| String::from_utf8_lossy(&output.stdout).trim().to_string())
}

/// Runs a shell command and waits for it.
fn run(command: &str) {
    let _ = Command::new("sh").args(["-c", command]).stdout(Stdio::null()).stderr(Stdio::null()).status();
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Toggle {
    Wifi,
    Silent,
    Night,
    Sound,
    Mic,
    Awake,
}

impl Toggle {
    const ALL: [Toggle; 6] =
        [Toggle::Wifi, Toggle::Silent, Toggle::Night, Toggle::Sound, Toggle::Mic, Toggle::Awake];

    fn label(self) -> &'static str {
        match self {
            Toggle::Wifi => "wifi",
            Toggle::Silent => "silent",
            Toggle::Night => "night",
            Toggle::Sound => "sound",
            Toggle::Mic => "mic",
            Toggle::Awake => "awake",
        }
    }

    fn icon(self, on: bool) -> &'static str {
        match (self, on) {
            (Toggle::Wifi, _) => "\u{f1eb}",
            (Toggle::Silent, true) => "\u{f1f6}",
            (Toggle::Silent, false) => "\u{f0f3}",
            (Toggle::Night, _) => "\u{f186}",
            (Toggle::Sound, true) => "\u{f028}",
            (Toggle::Sound, false) => "\u{f026}",
            (Toggle::Mic, true) => "\u{f130}",
            (Toggle::Mic, false) => "\u{f131}",
            (Toggle::Awake, _) => "\u{f0f4}",
        }
    }

    /// None hides the toggle: the tool behind it isn't available.
    fn read(self) -> Option<bool> {
        match self {
            Toggle::Wifi => ask("nmcli radio wifi").map(|s| s == "enabled"),
            Toggle::Silent => ask("dunstctl is-paused").map(|s| s == "true"),
            Toggle::Night => match ask("hyprctl hyprsunset identity get")?.as_str() {
                "true" => Some(false),
                "false" => Some(true),
                _ => None, // hyprsunset isn't running
            },
            Toggle::Sound => ask("wpctl get-volume @DEFAULT_AUDIO_SINK@").map(|s| !s.contains("MUTED")),
            Toggle::Mic => ask("wpctl get-volume @DEFAULT_AUDIO_SOURCE@").map(|s| !s.contains("MUTED")),
            // Awake = nothing will lock the screen on its own
            Toggle::Awake => ask("which hypridle").map(|_| ask("pgrep -x hypridle").is_none()),
        }
    }

    fn set(self, on: bool) {
        run(match (self, on) {
            (Toggle::Wifi, true) => "nmcli radio wifi on",
            (Toggle::Wifi, false) => "nmcli radio wifi off",
            (Toggle::Silent, true) => "dunstctl set-paused true",
            (Toggle::Silent, false) => "dunstctl set-paused false",
            (Toggle::Night, true) => "hyprctl hyprsunset temperature 4500",
            (Toggle::Night, false) => "hyprctl hyprsunset identity",
            (Toggle::Sound, true) => "wpctl set-mute @DEFAULT_AUDIO_SINK@ 0",
            (Toggle::Sound, false) => "wpctl set-mute @DEFAULT_AUDIO_SINK@ 1",
            (Toggle::Mic, true) => "wpctl set-mute @DEFAULT_AUDIO_SOURCE@ 0",
            (Toggle::Mic, false) => "wpctl set-mute @DEFAULT_AUDIO_SOURCE@ 1",
            (Toggle::Awake, true) => "pkill -x hypridle",
            (Toggle::Awake, false) => "setsid -f hypridle",
        });
    }
}

#[derive(PartialEq)]
struct Notification {
    id: i64,
    app: String,
    summary: String,
    body: String,
    age: String,
}

fn notifications() -> Vec<Notification> {
    let json: serde_json::Value =
        ask("dunstctl history").and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    let uptime = fs::read_to_string("/proc/uptime").unwrap_or_default();
    let uptime: i64 = uptime.split('.').next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let Some(list) = json["data"][0].as_array() else { return Vec::new() };
    list.iter()
        .map(|n| {
            let text = |key: &str| plain(n[key]["data"].as_str().unwrap_or(""));
            let minutes = (uptime - n["timestamp"]["data"].as_i64().unwrap_or(0) / 1_000_000).max(0) / 60;
            Notification {
                id: n["id"]["data"].as_i64().unwrap_or(0),
                app: text("appname").to_lowercase(),
                summary: text("summary"),
                body: text("body"),
                age: match minutes {
                    0 => "now".into(),
                    1..=59 => format!("{minutes}m"),
                    60..=1439 => format!("{}h", minutes / 60),
                    _ => format!("{}d", minutes / 1440),
                },
            }
        })
        .collect()
}

/// Strips markup and line breaks.
fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in text.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if in_tag => {}
            '\n' | '\t' => out.push(' '),
            _ => out.push(c),
        }
    }
    out.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

#[derive(PartialEq, Default)]
struct System {
    toggles: Vec<(Toggle, bool)>,
    volume: Option<u32>,
    song: Option<(String, bool)>, // title, playing
    notifications: Vec<Notification>,
}

impl System {
    fn read() -> Self {
        let volume = ask("wpctl get-volume @DEFAULT_AUDIO_SINK@")
            .and_then(|s| s.split_whitespace().nth(1)?.parse::<f32>().ok())
            .map(|v| (v * 100.0).round() as u32);
        let song = Command::new("playerctl")
            .args(["metadata", "--format", "{{status}}\t{{artist}}\t{{title}}"])
            .stderr(Stdio::null())
            .output()
            .ok()
            .filter(|o| o.status.success())
            .and_then(|o| {
                let line = String::from_utf8_lossy(&o.stdout).trim_end().to_string();
                let mut parts = line.splitn(3, '\t');
                let (status, artist, title) = (parts.next()?, parts.next()?, parts.next()?);
                let name = if artist.is_empty() { title.to_string() } else { format!("{artist} - {title}") };
                Some((name, status == "Playing"))
            });
        System {
            toggles: Toggle::ALL.into_iter().filter_map(|t| Some((t, t.read()?))).collect(),
            volume,
            song,
            notifications: notifications(),
        }
    }
}

// ------------------------------------------------------------------- interface

#[derive(Clone, Copy, PartialEq, Debug)]
enum Power {
    Lock,
    Logout,
    Restart,
    Shutdown,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Action {
    Toggle(Toggle),
    Volume,
    Previous,
    PlayPause,
    Next,
    Dismiss(i64),
    Clear,
    Power(Power),
}

#[derive(Clone, Copy)]
struct Rect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl Rect {
    fn contains(&self, (x, y): (f32, f32)) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

struct Ui {
    regular: FontVec,
    bold: FontVec,
    icons: FontVec,
    glass: Glass,
    scale: f32,
    system: System,
    scroll: usize,
    hover: Option<Action>,
    armed: Option<Power>, // clicked once, waiting for a second click
    hits: Vec<(Rect, Action)>,
}

/// Draws in layout units; the canvas is in real px.
struct Pen<'a, 'b> {
    canvas: &'a mut Canvas<'b>,
    scale: f32,
}

impl Pen<'_, '_> {
    fn text(&mut self, font: &FontVec, size: f32, x: f32, y: f32, gray: u8, text: &str) {
        let s = self.scale;
        // Skip what the font can't draw (emoji, mostly) instead of showing boxes
        let text: String = text.chars().filter(|&c| c == ' ' || font.glyph_id(c).0 != 0).collect();
        self.canvas.text(font, size * s, x * s, y * s, gray, &text);
    }

    fn fill(&mut self, r: Rect, gray: u8) {
        let s = self.scale;
        self.canvas.fill(r.x * s, r.y * s, r.w * s, r.h * s, gray);
    }

    fn frame(&mut self, r: Rect, gray: u8) {
        let s = self.scale;
        self.canvas.frame(r.x * s, r.y * s, r.w * s, r.h * s, gray);
    }
}

fn shorten(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.into();
    }
    text.chars().take(max.saturating_sub(3)).collect::<String>().trim_end().to_string() + "..."
}

impl Ui {
    fn cards(&self) -> usize {
        self.system.notifications.len().min(MAX_CARDS)
    }

    fn toggles_height(&self) -> f32 {
        self.system.toggles.len().div_ceil(3) as f32 * (TOGGLE_H + GAP)
    }

    fn height(&self) -> f32 {
        let volume = if self.system.volume.is_some() { 44.0 } else { 0.0 };
        let song = if self.system.song.is_some() { 74.0 } else { 0.0 };
        let list = if self.cards() == 0 { 40.0 } else { self.cards() as f32 * (CARD_H + GAP) };
        50.0 + self.toggles_height() + volume + song + 44.0 + list + 58.0
    }

    /// Draws everything and remembers where each action is.
    fn draw(&mut self, canvas: &mut Canvas) {
        canvas.glass(&self.glass);
        let mut pen = Pen { canvas, scale: self.scale };
        let mut hits = Vec::new();
        let cell = text_width(&self.regular, TEXT, "0");
        let hovered = |action: Action| self.hover == Some(action);
        // A word in brackets that inverts on hover
        let button = |pen: &mut Pen, hits: &mut Vec<(Rect, Action)>, x: f32, y: f32, label: &str, action: Action| {
            let label = format!("[{label}]");
            let w = label.chars().count() as f32 * cell;
            let on = hovered(action);
            if on {
                pen.fill(Rect { x: x - 2.0, y: y - 16.0, w: w + 4.0, h: 22.0 }, LIGHT);
            }
            pen.text(&self.regular, TEXT, x, y, if on { DARK } else { MUTED }, &label);
            hits.push((Rect { x: x - 4.0, y: y - 20.0, w: w + 8.0, h: 30.0 }, action));
            w
        };

        pen.text(&self.regular, TEXT, PAD, 30.0, DIM, "[ control center ]");
        let mut y = 50.0;

        // Toggles, three per row
        let w = (INNER - 2.0 * GAP) / 3.0;
        for (i, &(toggle, on)) in self.system.toggles.iter().enumerate() {
            let action = Action::Toggle(toggle);
            let rect = Rect {
                x: PAD + (i % 3) as f32 * (w + GAP),
                y: y + (i / 3) as f32 * (TOGGLE_H + GAP),
                w,
                h: TOGGLE_H,
            };
            if on {
                pen.fill(rect, if hovered(action) { 0xff } else { LIGHT });
            }
            pen.frame(rect, if hovered(action) { LIGHT } else { 0x5a });
            let (ink, label_ink) = if on { (DARK, DARK) } else { (LIGHT, MUTED) };
            pen.text(&self.icons, 20.0, rect.x + 12.0, rect.y + 29.0, ink, toggle.icon(on));
            pen.text(&self.regular, TEXT, rect.x + 12.0, rect.y + 52.0, label_ink, toggle.label());
            hits.push((rect, action));
        }
        y += self.toggles_height();

        if let Some(volume) = self.system.volume {
            let base = y + 26.0;
            let full = (volume as usize * BAR).div_ceil(100).min(BAR);
            let bar_x = PAD + 5.0 * cell;
            pen.text(&self.regular, TEXT, PAD, base, MUTED, "vol");
            pen.text(&self.regular, TEXT, bar_x - cell, base, DIM, "[");
            pen.text(&self.regular, TEXT, bar_x, base, LIGHT, &"#".repeat(full));
            pen.text(&self.regular, TEXT, bar_x + full as f32 * cell, base, DIM, &"-".repeat(BAR - full));
            pen.text(&self.regular, TEXT, bar_x + BAR as f32 * cell, base, DIM, "]");
            let value = format!("{volume}%");
            let value_x = WIDTH - PAD - value.len() as f32 * cell;
            pen.text(&self.regular, TEXT, value_x, base, LIGHT, &value);
            hits.push((Rect { x: bar_x, y, w: BAR as f32 * cell, h: 40.0 }, Action::Volume));
            y += 44.0;
        }

        if let Some((title, playing)) = &self.system.song {
            pen.text(&self.regular, TEXT, PAD, y + 24.0, LIGHT, &shorten(title, (INNER / cell) as usize));
            let mut x = PAD;
            for (label, action) in
                [("<<", Action::Previous), (if *playing { "||" } else { "|>" }, Action::PlayPause), (">>", Action::Next)]
            {
                x += button(&mut pen, &mut hits, x, y + 52.0, label, action) + 2.0 * cell;
            }
            y += 74.0;
        }

        // Notifications
        let count = self.system.notifications.len();
        pen.text(&self.regular, TEXT, PAD, y + 28.0, DIM, "[ notifications ]");
        if count > 0 {
            button(&mut pen, &mut hits, WIDTH - PAD - 7.0 * cell, y + 28.0, "clear", Action::Clear);
        }
        y += 44.0;
        if count == 0 {
            pen.text(&self.regular, TEXT, PAD, y + 22.0, DIM, "nothing new");
            y += 40.0;
        }
        let columns = ((INNER - 24.0) / cell) as usize;
        for n in self.system.notifications.iter().skip(self.scroll).take(MAX_CARDS) {
            let action = Action::Dismiss(n.id);
            let rect = Rect { x: PAD, y, w: INNER, h: CARD_H };
            pen.frame(rect, if hovered(action) { LIGHT } else { 0x5a });
            let corner = if hovered(action) { "[x]" } else { n.age.as_str() };
            let corner_x = WIDTH - PAD - 12.0 - corner.len() as f32 * cell;
            pen.text(&self.regular, TEXT, PAD + 12.0, y + 22.0, DIM, &shorten(&n.app, columns - 6));
            pen.text(&self.regular, TEXT, corner_x, y + 22.0, DIM, corner);
            pen.text(&self.bold, TEXT, PAD + 12.0, y + 43.0, LIGHT, &shorten(&n.summary, columns));
            pen.text(&self.regular, TEXT, PAD + 12.0, y + 64.0, MUTED, &shorten(&n.body, columns));
            hits.push((rect, action));
            y += CARD_H + GAP;
        }

        // Power
        let mut x = PAD;
        for (power, label) in [
            (Power::Lock, "lock"),
            (Power::Logout, "log out"),
            (Power::Restart, "restart"),
            (Power::Shutdown, "shut down"),
        ] {
            let label = if self.armed == Some(power) { "sure?" } else { label };
            x += button(&mut pen, &mut hits, x, y + 34.0, label, Action::Power(power)) + cell;
        }
        self.hits = hits;
    }

    fn at(&self, point: (f32, f32)) -> Option<(Rect, Action)> {
        self.hits.iter().find(|(rect, _)| rect.contains(point)).copied()
    }

    fn set_volume(&mut self, rect: Rect, x: f32) {
        let percent = ((x - rect.x) / rect.w * 100.0).clamp(0.0, 100.0).round() as u32;
        if self.system.volume != Some(percent) {
            self.system.volume = Some(percent);
            run(&format!("wpctl set-volume @DEFAULT_AUDIO_SINK@ {percent}%"));
        }
    }

    /// Returns true if the control center should close.
    fn click(&mut self, rect: Rect, action: Action, x: f32) -> bool {
        let armed = self.armed.take();
        match action {
            Action::Toggle(toggle) => {
                let on = self.system.toggles.iter().any(|&(t, on)| t == toggle && on);
                toggle.set(!on);
            }
            Action::Volume => {
                self.set_volume(rect, x);
                return false;
            }
            Action::Previous => run("playerctl previous"),
            Action::PlayPause => run("playerctl play-pause"),
            Action::Next => run("playerctl next"),
            Action::Dismiss(id) => run(&format!("dunstctl history-rm {id}")),
            Action::Clear => run("dunstctl history-clear"),
            // Give this window time to go away before locking
            Action::Power(Power::Lock) => {
                run("(sleep 0.3; pidof hyprlock || exec setsid -f hyprlock) &");
                return true;
            }
            Action::Power(power) if armed == Some(power) => {
                run(match power {
                    Power::Restart => "systemctl reboot",
                    Power::Shutdown => "systemctl poweroff",
                    _ => "hyprctl dispatch 'hl.dsp.exit()'",
                });
                return true;
            }
            Action::Power(power) => {
                self.armed = Some(power);
                return false;
            }
        }
        self.refresh();
        false
    }

    fn refresh(&mut self) -> bool {
        let system = System::read();
        let changed = system != self.system;
        self.system = system;
        self.scroll = self.scroll.min(self.system.notifications.len().saturating_sub(MAX_CARDS));
        changed
    }
}

// --------------------------------------------------------------------- wayland

enum Input {
    Move(f32, f32),
    Press,
    Release,
    Scroll(f64),
}

#[derive(Default)]
struct State {
    size: Option<(u32, u32)>,
    busy: bool,
    quit: bool,
    input: Vec<Input>,
    pointer: Option<wl_pointer::WlPointer>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    shapes: Option<WpCursorShapeManagerV1>,
    cursor: Option<WpCursorShapeDeviceV1>,
}

fn main() -> Result<(), Error> {
    let config = Config::load();
    let connection = Connection::connect_to_env()?;
    let (globals, mut queue) = registry_queue_init::<State>(&connection)?;
    let qh = queue.handle();
    let compositor: wl_compositor::WlCompositor = globals.bind(&qh, 4..=6, ())?;
    let shm: wl_shm::WlShm = globals.bind(&qh, 1..=1, ())?;
    let layer_shell: ZwlrLayerShellV1 = globals.bind(&qh, 1..=4, ())?;
    let mut state = State { shapes: globals.bind(&qh, 1..=1, ()).ok(), ..Default::default() };
    let _seat: wl_seat::WlSeat = globals.bind(&qh, 1..=5, ())?;

    // The surface covers the screen, mostly transparent, to notice clicks outside the panel
    let surface = compositor.create_surface(&qh, ());
    let layer = layer_shell.get_layer_surface(&surface, None, Layer::Overlay, "control-center".into(), &qh, ());
    layer.set_anchor(Anchor::all());
    layer.set_exclusive_zone(-1);
    layer.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
    surface.commit();
    while state.size.is_none() && !state.quit {
        queue.blocking_dispatch(&mut state)?;
    }
    let Some((screen_w, screen_h)) = state.size.map(|(w, h)| (w as usize, h as usize)) else { return Ok(()) };

    let bytes = screen_w * screen_h * 4;
    let memory = memfd_create("control-center", MemfdFlags::CLOEXEC)?;
    ftruncate(&memory, bytes as u64)?;
    let pool = shm.create_pool(memory.as_fd(), bytes as i32, &qh, ());
    let (w, h) = (screen_w as i32, screen_h as i32);
    let buffer = pool.create_buffer(0, w, h, w * 4, wl_shm::Format::Argb8888, &qh, ());
    // SAFETY: the memory is private to us and the compositor
    let mut screen = unsafe { MmapMut::map_mut(&memory)? };

    let scale = (screen_h as f32 / 1080.0).min(screen_w as f32 / 1920.0);
    let mut ui = Ui {
        regular: config.font("font")?,
        bold: config.font("font_bold")?,
        icons: config.font("font_icons")?,
        glass: Glass { tint: config.number("control_tint", 0.45), sheen: config.number("sheen", 0.12), radius: config.number("radius", 0.0) * scale },
        scale,
        system: System::read(),
        scroll: 0,
        hover: None,
        armed: None,
        hits: Vec::new(),
    };

    let panel_w = (WIDTH * scale).round() as usize;
    let left = screen_w - panel_w - (RIGHT * scale) as usize;
    let top = (TOP * scale) as usize;
    let mut panel = Vec::new();
    let mut drawn_h = 0;

    let mut mouse = (-1.0, -1.0);
    let mut dragging = None; // the volume bar, while the button is down
    let mut dirty = true;
    let mut next_refresh = Instant::now() + Duration::from_secs(2);

    loop {
        queue.dispatch_pending(&mut state)?;
        for input in std::mem::take(&mut state.input) {
            match input {
                Input::Move(x, y) => {
                    mouse = ((x - left as f32) / scale, (y - top as f32) / scale);
                    if let Some(bar) = dragging {
                        ui.set_volume(bar, mouse.0);
                        dirty = true;
                    }
                }
                Input::Press => {
                    let panel = Rect { x: 0.0, y: 0.0, w: WIDTH, h: ui.height() };
                    if !panel.contains(mouse) {
                        state.quit = true;
                    } else if let Some((rect, action)) = ui.at(mouse) {
                        if action == Action::Volume {
                            dragging = Some(rect);
                        }
                        state.quit |= ui.click(rect, action, mouse.0);
                        dirty = true;
                    }
                }
                Input::Release => dragging = None,
                Input::Scroll(delta) => {
                    let max = ui.system.notifications.len().saturating_sub(MAX_CARDS);
                    ui.scroll = if delta > 0.0 { (ui.scroll + 1).min(max) } else { ui.scroll.saturating_sub(1) };
                    dirty = true;
                }
            }
        }
        if state.quit {
            return Ok(());
        }
        if Instant::now() >= next_refresh && dragging.is_none() {
            dirty |= ui.refresh();
            next_refresh = Instant::now() + Duration::from_secs(2);
        }
        let hover = ui.at(mouse).map(|(_, action)| action);
        if hover != ui.hover {
            ui.hover = hover;
            dirty = true;
        }

        if dirty && !state.busy {
            dirty = false;
            let height = ((ui.height() * scale).round() as usize).min(screen_h - top);
            panel.resize(panel_w * height * 4, 0);
            ui.draw(&mut Canvas { pixels: &mut panel, width: panel_w, height });
            for y in 0..height.max(drawn_h) {
                let start = ((top + y) * screen_w + left) * 4;
                let row = &mut screen[start..start + panel_w * 4];
                if y < height {
                    row.copy_from_slice(&panel[y * panel_w * 4..(y + 1) * panel_w * 4]);
                } else {
                    row.fill(0); // the panel got shorter
                }
            }
            surface.attach(Some(&buffer), 0, 0);
            surface.damage_buffer(left as i32, top as i32, panel_w as i32, height.max(drawn_h) as i32);
            surface.commit();
            state.busy = true;
            drawn_h = height;
        }

        queue.flush()?;
        if let Some(guard) = queue.prepare_read() {
            let left = next_refresh.saturating_duration_since(Instant::now()).max(Duration::from_millis(1));
            let timeout = Timespec { tv_sec: left.as_secs() as _, tv_nsec: left.subsec_nanos() as _ };
            let readable = {
                let fd = guard.connection_fd();
                let mut fds = [PollFd::new(&fd, PollFlags::IN)];
                poll(&mut fds, Some(&timeout)).unwrap_or(0) > 0
            };
            if readable {
                guard.read()?;
            }
        }
    }
}

impl Dispatch<ZwlrLayerSurfaceV1, ()> for State {
    fn event(
        state: &mut Self,
        layer: &ZwlrLayerSurfaceV1,
        event: zwlr_layer_surface_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_layer_surface_v1::Event::Configure { serial, width, height } => {
                layer.ack_configure(serial);
                state.size = Some((width, height));
            }
            zwlr_layer_surface_v1::Event::Closed => state.quit = true,
            _ => {}
        }
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for State {
    fn event(
        state: &mut Self,
        seat: &wl_seat::WlSeat,
        event: wl_seat::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        let wl_seat::Event::Capabilities { capabilities: WEnum::Value(has) } = event else { return };
        if has.contains(wl_seat::Capability::Pointer) && state.pointer.is_none() {
            let pointer = seat.get_pointer(qh, ());
            state.cursor = state.shapes.as_ref().map(|shapes| shapes.get_pointer(&pointer, qh, ()));
            state.pointer = Some(pointer);
        }
        if has.contains(wl_seat::Capability::Keyboard) && state.keyboard.is_none() {
            state.keyboard = Some(seat.get_keyboard(qh, ()));
        }
    }
}

impl Dispatch<wl_pointer::WlPointer, ()> for State {
    fn event(
        state: &mut Self,
        _: &wl_pointer::WlPointer,
        event: wl_pointer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        const LEFT_BUTTON: u32 = 272;
        match event {
            wl_pointer::Event::Enter { serial, surface_x, surface_y, .. } => {
                if let Some(cursor) = &state.cursor {
                    cursor.set_shape(serial, Shape::Default);
                }
                state.input.push(Input::Move(surface_x as f32, surface_y as f32));
            }
            wl_pointer::Event::Motion { surface_x, surface_y, .. } => {
                state.input.push(Input::Move(surface_x as f32, surface_y as f32));
            }
            wl_pointer::Event::Button { button: LEFT_BUTTON, state: WEnum::Value(pressed), .. } => {
                let down = pressed == wl_pointer::ButtonState::Pressed;
                state.input.push(if down { Input::Press } else { Input::Release });
            }
            wl_pointer::Event::Axis { axis: WEnum::Value(wl_pointer::Axis::VerticalScroll), value, .. } => {
                state.input.push(Input::Scroll(value));
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_keyboard::WlKeyboard, ()> for State {
    fn event(
        state: &mut Self,
        _: &wl_keyboard::WlKeyboard,
        event: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        const ESC: u32 = 1;
        if let wl_keyboard::Event::Key { key: ESC, .. } = event {
            state.quit = true;
        }
    }
}

impl Dispatch<wl_buffer::WlBuffer, ()> for State {
    fn event(
        state: &mut Self,
        _: &wl_buffer::WlBuffer,
        _: wl_buffer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        state.busy = false;
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(State: ignore wl_compositor::WlCompositor);
delegate_noop!(State: ignore wl_surface::WlSurface);
delegate_noop!(State: ignore wl_shm::WlShm);
delegate_noop!(State: ignore wl_shm_pool::WlShmPool);
delegate_noop!(State: ignore ZwlrLayerShellV1);
delegate_noop!(State: ignore WpCursorShapeManagerV1);
delegate_noop!(State: ignore WpCursorShapeDeviceV1);
