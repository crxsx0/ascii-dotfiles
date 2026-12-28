//! Draws glass panels and text into an ARGB image.
use ab_glyph::{Font, FontVec, PxScale, ScaleFont};

pub struct Canvas<'a> {
    pub pixels: &'a mut [u8],
    pub width: usize,
    pub height: usize,
}

pub struct Glass {
    pub tint: f32,
    pub sheen: f32,
}

/// Font scale for a text size given in px per em.
fn scale(font: &FontVec, size: f32) -> PxScale {
    PxScale::from(size * font.height_unscaled() / font.units_per_em().unwrap_or(1000.0))
}

pub fn text_width(font: &FontVec, size: f32, text: &str) -> f32 {
    let scaled = font.as_scaled(scale(font, size));
    text.chars().map(|c| scaled.h_advance(scaled.glyph_id(c))).sum()
}

impl Canvas<'_> {
    /// Paints `gray` over what is already there. Wayland wants premultiplied alpha.
    fn blend(&mut self, x: i32, y: i32, gray: u8, alpha: f32) {
        if x < 0 || y < 0 || x as usize >= self.width || y as usize >= self.height {
            return;
        }
        let i = (y as usize * self.width + x as usize) * 4;
        let alpha = alpha.clamp(0.0, 1.0);
        for (channel, value) in self.pixels[i..i + 4].iter_mut().zip([gray, gray, gray, 255]) {
            *channel = (value as f32 * alpha + *channel as f32 * (1.0 - alpha)).round() as u8;
        }
    }

    /// Dark translucent sheet with light coming from the top left.
    /// The blur behind it comes from Hyprland.
    pub fn glass(&mut self, glass: &Glass) {
        self.pixels.fill(0);
        let (w, h) = (self.width as i32, self.height as i32);
        for y in 0..h {
            for x in 0..w {
                // 0 at the top left corner, 1 at the bottom right one
                let d = (x as f32 / w as f32 + y as f32 / h as f32) / 2.0;
                self.blend(x, y, 8, glass.tint);
                self.blend(x, y, 255, glass.sheen * (1.0 - d * 1.6).max(0.0));
                let on_edge = x == 0 || y == 0 || x == w - 1 || y == h - 1;
                if on_edge {
                    // Bright, almost gone in the middle, then a second softer glint
                    let light = if d < 0.5 { 0.65 - d * 1.1 } else { 0.10 + (d - 0.5) * 0.5 };
                    self.blend(x, y, 255, light);
                }
            }
        }
    }

    pub fn fill(&mut self, x: f32, y: f32, w: f32, h: f32, gray: u8) {
        for py in y.round() as i32..(y + h).round() as i32 {
            for px in x.round() as i32..(x + w).round() as i32 {
                self.blend(px, py, gray, 1.0);
            }
        }
    }

    /// One pixel wide rectangle outline.
    pub fn frame(&mut self, x: f32, y: f32, w: f32, h: f32, gray: u8) {
        self.fill(x, y, w, 1.0, gray);
        self.fill(x, y + h - 1.0, w, 1.0, gray);
        self.fill(x, y, 1.0, h, gray);
        self.fill(x + w - 1.0, y, 1.0, h, gray);
    }

    /// `y` is the baseline.
    pub fn text(&mut self, font: &FontVec, size: f32, x: f32, y: f32, gray: u8, text: &str) {
        let scale = scale(font, size);
        let mut pen = x;
        for c in text.chars() {
            let id = font.glyph_id(c);
            let glyph = id.with_scale_and_position(scale, ab_glyph::point(pen, y));
            if let Some(outline) = font.outline_glyph(glyph) {
                let corner = outline.px_bounds().min;
                outline.draw(|gx, gy, alpha| {
                    self.blend(corner.x as i32 + gx as i32, corner.y as i32 + gy as i32, gray, alpha)
                });
            }
            pen += font.as_scaled(scale).h_advance(id);
        }
    }
}
