//! Turns a cell into pixels.
use crate::{
    config::Config,
    figure::{Cell, EMPTY, EYE},
};

type Rgb = [u8; 3];

const GLYPHS: &[u8] = b"/\\-|x+*";

pub struct Painter {
    pub size: usize,
    masks: Vec<Vec<u8>>, // ink coverage of each pixel, 0-255
    hat: Rgb,
    grid: Rgb,
    glint: Rgb,
    eyes: Rgb,
    paper: [Rgb; 3],
    ink: [Rgb; 3],
}

/// Rasterizes a glyph, antialiased with 8x8 samples per pixel.
fn mask(glyph: u8, size: usize) -> Vec<u8> {
    const SAMPLES: usize = 8;
    let s = size as f32;
    let (a, b, mid) = (s * 0.19, s * 0.81, s * 0.5);
    let half_width = s * 0.045;

    let mut strokes = Vec::new();
    if b"\\x*".contains(&glyph) {
        strokes.push([a, a, b, b]);
    }
    if b"/x*".contains(&glyph) {
        strokes.push([b, a, a, b]);
    }
    if b"-+*".contains(&glyph) {
        strokes.push([a, mid, b, mid]);
    }
    if b"|+*".contains(&glyph) {
        strokes.push([mid, a, mid, b]);
    }
    let covered = |x: f32, y: f32| {
        strokes.iter().any(|&[x1, y1, x2, y2]| {
            let (dx, dy) = (x2 - x1, y2 - y1);
            let u = (((x - x1) * dx + (y - y1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
            (x - x1 - u * dx).hypot(y - y1 - u * dy) <= half_width
        })
    };
    let at = |pixel: usize, sample: usize| pixel as f32 + (sample as f32 + 0.5) / SAMPLES as f32;

    let mut pixels = Vec::with_capacity(size * size);
    for py in 0..size {
        for px in 0..size {
            let hits = (0..SAMPLES * SAMPLES)
                .filter(|i| covered(at(px, i % SAMPLES), at(py, i / SAMPLES)))
                .count();
            pixels.push((hits * 255 / (SAMPLES * SAMPLES)) as u8);
        }
    }
    pixels
}

impl Painter {
    /// `auto_size` is the cell size to use when the config says `cell = auto`.
    pub fn new(config: &Config, auto_size: usize) -> Self {
        let size = config.number("cell", auto_size).clamp(4, 64);
        Painter {
            size,
            masks: GLYPHS.iter().map(|&g| mask(g, size)).collect(),
            hat: config.color("hat", 0x080808),
            grid: config.color("grid", 0x222222),
            glint: config.color("glint", 0x3a3a3a),
            eyes: config.color("eyes", 0xebebeb),
            paper: [
                config.color("paper_light", 0xe1e1e1),
                config.color("paper_mid", 0xcdcdcd),
                config.color("paper_shadow", 0xaaaaaa),
            ],
            ink: [
                config.color("ink_stroke", 0x787878),
                config.color("ink_cross", 0x505050),
                config.color("ink_star", 0x282828),
            ],
        }
    }

    /// Paints cell (c, r) into an ARGB image that is `width` pixels wide.
    pub fn paint(&self, image: &mut [u8], width: usize, c: usize, r: usize, cell: Cell) {
        let is_hat = cell.base == b'#';
        let paper = match cell.base {
            b'#' => self.hat,
            EYE => self.eyes,
            b'x' => self.paper[1],
            b'*' => self.paper[2],
            _ => self.paper[0],
        };
        let ink = match cell.glyph {
            _ if is_hat => self.glint,
            b'x' | b'+' => self.ink[1],
            b'*' => self.ink[2],
            _ => self.ink[0],
        };
        let mask = GLYPHS.iter().position(|&g| g == cell.glyph).map(|i| &self.masks[i]);

        for y in 0..self.size {
            let start = ((r * self.size + y) * width + c * self.size) * 4;
            let row = &mut image[start..start + self.size * 4];
            for (x, pixel) in row.chunks_exact_mut(4).enumerate() {
                if cell.base == EMPTY {
                    pixel.fill(0); // transparent
                    continue;
                }
                let on_grid = is_hat && (x + 1 == self.size || y + 1 == self.size);
                let back = if on_grid { self.grid } else { paper };
                let alpha = mask.map_or(0, |m| m[y * self.size + x]) as u32;
                let blend = |i: usize| ((back[i] as u32 * (255 - alpha) + ink[i] as u32 * alpha) / 255) as u8;
                pixel.copy_from_slice(&[blend(2), blend(1), blend(0), 255]);
            }
        }
    }
}
