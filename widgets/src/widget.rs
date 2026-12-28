//! What each widget shows and how it is laid out.
//! Sizes are for a 1080px tall screen; `s` scales them to the real one.
use ab_glyph::FontVec;

use widgets::{
    canvas::{text_width, Canvas, Glass},
    info::{self, Cpu, Now},
};

const LIGHT: u8 = 0xe1;
const MUTED: u8 = 0xb4;
const DIM: u8 = 0x82;

const PAD: f32 = 30.0;
const TITLE: f32 = 15.0;
const BODY: f32 = 19.0;
const LINE: f32 = 33.0;
const BAR: u64 = 16; // characters

const MONTHS: [&str; 12] = [
    "january", "february", "march", "april", "may", "june",
    "july", "august", "september", "october", "november", "december",
];
const DAYS: [&str; 7] = ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"];

#[derive(Clone, Copy)]
pub enum Kind {
    Clock,
    Calendar,
    System,
}

pub struct Style {
    pub regular: FontVec,
    pub bold: FontVec,
    pub glass: Glass,
    pub scale: f32,
}

/// Everything on screen. A widget is only redrawn when its part changes.
#[derive(Clone, PartialEq)]
pub enum Content {
    Clock { time: String, date: String },
    Calendar { year: i32, month: usize, day: i32, first: usize },
    System { bars: [(&'static str, u64); 3], uptime: String },
}

impl Kind {
    pub const ALL: [(Kind, &'static str); 3] =
        [(Kind::Clock, "clock"), (Kind::Calendar, "calendar"), (Kind::System, "system")];

    /// Width and height on a 1080px tall screen.
    pub fn size(self) -> (f32, f32) {
        match self {
            Kind::Clock => (440.0, 230.0),
            Kind::Calendar => (440.0, 306.0),
            Kind::System => (440.0, 200.0),
        }
    }

    pub fn read(self, cpu: &mut Cpu) -> Content {
        let Now { year, month, day, weekday, hour, minute } = info::now();
        match self {
            Kind::Clock => Content::Clock {
                time: format!("{hour:02}:{minute:02}"),
                date: format!("[{year}-{:02}-{day:02}] {}", month + 1, DAYS[weekday]),
            },
            Kind::Calendar => Content::Calendar {
                year,
                month,
                day,
                // Weekday of the 1st: walk back from today
                first: (weekday as i32 - (day - 1)).rem_euclid(7) as usize,
            },
            Kind::System => Content::System {
                bars: [("cpu", cpu.percent()), ("ram", info::ram_percent()), ("disk", info::disk_percent())],
                uptime: info::uptime(),
            },
        }
    }
}

impl Content {
    fn title(&self) -> String {
        match self {
            Content::Clock { .. } => "clock".into(),
            Content::Calendar { year, month, .. } => format!("{} {year}", MONTHS[*month]),
            Content::System { .. } => "system".into(),
        }
    }

    pub fn draw(&self, canvas: &mut Canvas, style: &Style) {
        let s = style.scale;
        let (regular, bold) = (&style.regular, &style.bold);

        let title = format!("[ {} ]", self.title());
        let (title_x, title_size) = (PAD * s, TITLE * s);
        canvas.glass(&style.glass);
        canvas.text(regular, title_size, title_x, 32.0 * s, DIM, &title);

        let cell = text_width(regular, BODY * s, "0");
        match self {
            Content::Clock { time, date } => {
                canvas.text(bold, 124.0 * s, 24.0 * s, 150.0 * s, LIGHT, time);
                canvas.text(regular, BODY * s, PAD * s, 200.0 * s, MUTED, date);
            }
            Content::Calendar { year, month, day, first } => {
                let column = (canvas.width as f32 - 2.0 * PAD * s - 2.0 * cell) / 6.0;
                let top = 72.0 * s;
                for (i, name) in DAYS.iter().enumerate() {
                    canvas.text(regular, BODY * s, PAD * s + i as f32 * column, top, DIM, &name[..2]);
                }
                for d in 1..=info::days_in_month(*year, *month) {
                    let slot = first + d as usize - 1;
                    let x = PAD * s + (slot % 7) as f32 * column;
                    let y = top + (slot / 7 + 1) as f32 * LINE * s;
                    let text = format!("{d:>2}");
                    if d == *day {
                        // Today: inverted, like the active workspace in the bar
                        canvas.fill(x - 7.0 * s, y - 21.0 * s, 2.0 * cell + 14.0 * s, 29.0 * s, LIGHT);
                        canvas.text(bold, BODY * s, x, y, 8, &text);
                    } else {
                        let gray = if slot % 7 >= 5 { DIM } else { LIGHT };
                        canvas.text(regular, BODY * s, x, y, gray, &text);
                    }
                }
            }
            Content::System { bars, uptime } => {
                let mut y = 74.0 * s;
                for (name, percent) in bars {
                    let full = (percent * BAR).div_ceil(100).min(BAR) as usize;
                    let empty = BAR as usize - full;
                    let bar_x = PAD * s + 5.0 * cell;
                    canvas.text(regular, BODY * s, PAD * s, y, MUTED, name);
                    canvas.text(regular, BODY * s, bar_x, y, DIM, &format!("[{}{}]", " ".repeat(full), "-".repeat(empty)));
                    canvas.text(regular, BODY * s, bar_x + cell, y, LIGHT, &"#".repeat(full));
                    let value = format!("{percent}%");
                    let x = canvas.width as f32 - PAD * s - text_width(regular, BODY * s, &value);
                    canvas.text(regular, BODY * s, x, y, LIGHT, &value);
                    y += LINE * s;
                }
                canvas.text(regular, BODY * s, PAD * s, y, MUTED, "up");
                canvas.text(regular, BODY * s, PAD * s + 5.0 * cell, y, LIGHT, uptime);
            }
        }
    }
}
