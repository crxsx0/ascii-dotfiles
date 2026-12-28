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
    /// Corner radius in px; 0 = square
    pub radius: f32,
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

    /// Distance from the center of a pixel to the rounded outline; negative = outside.
    fn depth(&self, x: i32, y: i32, radius: f32) -> f32 {
        let (half_w, half_h) = (self.width as f32 / 2.0, self.height as f32 / 2.0);
        let dx = (x as f32 + 0.5 - half_w).abs() - (half_w - radius);
        let dy = (y as f32 + 0.5 - half_h).abs() - (half_h - radius);
        radius - dx.max(0.0).hypot(dy.max(0.0)) - dx.max(dy).min(0.0)
    }

    /// Dark translucent sheet with light coming from the top left.
    /// The blur behind it comes from Hyprland.
    pub fn glass(&mut self, glass: &Glass) {
        self.pixels.fill(0);
        let (w, h) = (self.width as i32, self.height as i32);
        for y in 0..h {
            for x in 0..w {
                // How much of this pixel is inside, and how much is on the 1 px edge
                let depth = self.depth(x, y, glass.radius);
                let inside = (depth + 0.5).clamp(0.0, 1.0);
                if inside == 0.0 {
                    continue;
                }
                let edge = (1.5 - depth).clamp(0.0, 1.0) * inside;
                // 0 at the top left corner, 1 at the bottom right one
                let d = (x as f32 / w as f32 + y as f32 / h as f32) / 2.0;
                self.blend(x, y, 8, glass.tint * inside);
                self.blend(x, y, 255, glass.sheen * (1.0 - d * 1.6).max(0.0) * inside);
                if edge > 0.0 {
                    // Bright, almost gone in the middle, then a second softer glint
                    let light = if d < 0.5 { 0.65 - d * 1.1 } else { 0.10 + (d - 0.5) * 0.5 };
                    self.blend(x, y, 255, light * edge);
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
