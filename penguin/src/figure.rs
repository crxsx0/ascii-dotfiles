//! Decides which glyph goes in each cell at a given moment. Knows nothing about Wayland.
use crate::config::{file, Config};

/// `base` is the original glyph (it sets the paper, i.e. the shading);
/// `glyph` is the one currently drawn on top.
#[derive(Clone, Copy, PartialEq)]
pub struct Cell {
    pub base: u8,
    pub glyph: u8,
}

pub const EMPTY: u8 = b' '; // outside the figure
pub const EYE: u8 = b'o'; // gap inside the figure

// Anatomy of penguin.txt, in cells. Other figures turn these motions off in their .conf
const NECK: usize = 33; // the head is every row up to here
const POMPOM: usize = 8;
const EYE_COLS: [usize; 2] = [14, 27]; // first column of each 3x3 eye
const EYE_ROW: usize = 24;

const SPIN: [u8; 4] = *b"/-\\|";

pub struct Figure {
    pub cols: usize,
    pub rows: usize,
    base: Vec<u8>,
    strength: f32,
    speed: f32,
    blink: f32,
    breath: f32,
    pompom: f32,
    next_blink: f32,
    rng: u32,
}

/// Where the head is in this frame.
struct Pose {
    head_down: bool,
    pompom_shift: isize,
    eyes_closed: bool,
}

impl Figure {
    pub fn new(config: &Config) -> Self {
        let text = std::fs::read_to_string(file("txt"))
            .unwrap_or_else(|_| include_str!("../penguin.txt").into());
        let lines: Vec<&[u8]> = text.lines().map(str::as_bytes).collect();
        let rows = lines.len().max(1);
        let cols = lines.iter().map(|l| l.len()).max().unwrap_or(0).max(1);

        let mut base = vec![EYE; cols * rows];
        for (r, line) in lines.iter().enumerate() {
            for (c, &ch) in line.iter().enumerate() {
                base[r * cols + c] = if ch == b' ' { EYE } else { ch };
            }
        }
        // Gaps connected to the border are background; the rest are eye highlights
        let mut queue: Vec<(usize, usize)> = (0..rows).flat_map(|r| [(0, r), (cols - 1, r)]).collect();
        queue.extend((0..cols).map(|c| (c, 0)));
        while let Some((c, r)) = queue.pop() {
            if c >= cols || r >= rows || base[r * cols + c] != EYE {
                continue;
            }
            base[r * cols + c] = EMPTY;
            queue.extend([(c + 1, r), (c.wrapping_sub(1), r), (c, r + 1), (c, r.wrapping_sub(1))]);
        }

        let blink = config.number("blink", 5.0);
        Figure {
            cols,
            rows,
            base,
            blink,
            strength: config.number("strength", 1.3),
            speed: config.number("speed", 1.0),
            breath: config.number("breath", 4.0),
            pompom: config.number("pompom", 3.0),
            next_blink: blink,
            rng: std::process::id() | 1,
        }
    }

    /// Original glyph at (c, r) once the head, pompom and eyelids have moved.
    fn posed(&self, c: usize, r: usize, pose: &Pose) -> u8 {
        let mut row = r;
        if pose.head_down && r <= NECK {
            if r == 0 {
                return EMPTY;
            }
            row = r - 1; // the whole head drops one cell, hiding one neck row
        }
        let shift = if row < POMPOM { pose.pompom_shift } else { 0 };
        let Some(col) = c.checked_add_signed(-shift).filter(|&c| c < self.cols) else {
            return EMPTY;
        };
        let in_eye = (EYE_ROW..EYE_ROW + 3).contains(&row) && EYE_COLS.iter().any(|&e| (e..e + 3).contains(&col));
        if pose.eyes_closed && in_eye {
            return if row == EYE_ROW + 1 { b'#' } else { b'x' };
        }
        self.base[row * self.cols + col]
    }

    fn pose(&mut self, t: f32) -> Pose {
        const BLINK_TIME: f32 = 0.2;
        if self.blink > 0.0 && t > self.next_blink + BLINK_TIME {
            // xorshift: enough randomness for a blink
            self.rng ^= self.rng << 13;
            self.rng ^= self.rng >> 17;
            self.rng ^= self.rng << 5;
            let random = (self.rng % 1000) as f32 / 1000.0;
            self.next_blink = t + self.blink * (0.3 + 1.4 * random);
        }
        let cycle = |period: f32| {
            if period > 0.0 { (t * std::f32::consts::TAU / period).sin() } else { 0.0 }
        };
        Pose {
            head_down: cycle(self.breath) > 0.0,
            pompom_shift: (cycle(self.pompom) * 1.4).round() as isize,
            eyes_closed: self.blink > 0.0 && t > self.next_blink,
        }
    }

    /// Fills `out` with every cell of the frame at `t` seconds.
    pub fn frame(&mut self, t: f32, out: &mut Vec<Cell>) {
        let pose = self.pose(t);
        let wind = t * self.speed;
        out.clear();
        for r in 0..self.rows {
            for c in 0..self.cols {
                let base = self.posed(c, r, &pose);
                // The wind: two waves crossing each other
                let (x, y) = (c as f32, r as f32);
                let wave = (0.30 * x + 0.22 * y - 1.6 * wind).sin() + 0.8 * (0.17 * x - 0.35 * y + 1.1 * wind).sin();
                let k = (wave * self.strength).round() as i32;
                let pick = |glyphs: [u8; 3]| glyphs[(k.unsigned_abs() % 3) as usize];
                let glyph = match base {
                    b'/' => SPIN[k.rem_euclid(4) as usize],
                    b'\\' => SPIN[(k + 2).rem_euclid(4) as usize],
                    b'x' => pick(*b"x+*"),
                    b'*' => pick(*b"*x+"),
                    b'#' if r < EYE_ROW - 3 && k >= 2 => b'+', // glint on the hat
                    other => other,
                };
                out.push(Cell { base, glyph });
            }
        }
    }
}
