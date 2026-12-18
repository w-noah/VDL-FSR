//! A small software canvas for the frosted panels: RGBA pixels with straight
//! alpha, anti-aliased rounded rectangles, gradients and tiered text. The
//! panels are rasterized on the processor once per change, like the grid
//! panels; the alpha channel tells the present's blur-and-composite shader
//! which pixels belong to the glass, and how much of the frosted backdrop
//! shows through each of them.

use super::font;
use super::Picture;

/// Straight-alpha RGBA colour.
pub(crate) type Rgba = [u8; 4];

/// An opaque colour from an RGB triple.
pub(crate) const fn op(rgb: [u8; 3]) -> Rgba {
    [rgb[0], rgb[1], rgb[2], 255]
}

/// An RGB triple with alpha `a` in 0..=1.
pub(crate) fn rgba(rgb: [u8; 3], a: f32) -> Rgba {
    [rgb[0], rgb[1], rgb[2], (a.clamp(0.0, 1.0) * 255.0).round() as u8]
}

/// Blends one source pixel over a destination, straight alpha.
#[inline]
fn over(dst: &mut [u8; 4], r: u8, g: u8, b: u8, sa: f32) {
    if sa <= 0.0 {
        return;
    }
    if sa >= 1.0 {
        *dst = [r, g, b, 255];
        return;
    }
    let da = dst[3] as f32 / 255.0;
    let out_a = sa + da * (1.0 - sa);
    if out_a <= 0.0 {
        return;
    }
    let ws = sa / out_a;
    let wd = da * (1.0 - sa) / out_a;
    dst[0] = (r as f32 * ws + dst[0] as f32 * wd).round() as u8;
    dst[1] = (g as f32 * ws + dst[1] as f32 * wd).round() as u8;
    dst[2] = (b as f32 * ws + dst[2] as f32 * wd).round() as u8;
    dst[3] = (out_a * 255.0).round() as u8;
}

/// Signed distance from `(px, py)` to a rounded rectangle with a radius per
/// corner (negative inside). Coordinates are in logical pixels, y down.
#[allow(clippy::too_many_arguments)]
fn sd_round_rect(
    px: f32,
    py: f32,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    rtl: f32,
    rtr: f32,
    rbr: f32,
    rbl: f32,
) -> f32 {
    let cx = (x0 + x1) * 0.5;
    let cy = (y0 + y1) * 0.5;
    let bx = ((x1 - x0) * 0.5).max(0.0);
    let by = ((y1 - y0) * 0.5).max(0.0);
    let cap = bx.min(by);
    let (rtl, rtr, rbr, rbl) = (
        rtl.clamp(0.0, cap),
        rtr.clamp(0.0, cap),
        rbr.clamp(0.0, cap),
        rbl.clamp(0.0, cap),
    );
    let dx = px - cx;
    let dy = py - cy;
    let r = if dx > 0.0 {
        if dy > 0.0 { rbr } else { rtr }
    } else if dy > 0.0 {
        rbl
    } else {
        rtl
    };
    let qx = dx.abs() - bx + r;
    let qy = dy.abs() - by + r;
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
}

pub(crate) struct Canvas {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) scale: f32,
    pixels: Vec<[u8; 4]>,
}

impl Canvas {
    /// A transparent canvas `logical_w` x `logical_h`, scaled to output
    /// pixels by `scale`.
    pub(crate) fn new(logical_w: f32, logical_h: f32, scale: f32) -> Canvas {
        let width = ((logical_w * scale).round() as u32).max(1);
        let height = ((logical_h * scale).round() as u32).max(1);
        Canvas {
            width,
            height,
            scale,
            pixels: vec![[0; 4]; (width * height) as usize],
        }
    }

    pub(crate) fn into_picture(self) -> Picture {
        let mut pixels = Vec::with_capacity(self.pixels.len());
        let mut alpha = Vec::with_capacity(self.pixels.len());
        for p in self.pixels {
            pixels.push([p[0], p[1], p[2]]);
            alpha.push(p[3]);
        }
        Picture {
            width: self.width,
            height: self.height,
            pixels,
            alpha: Some(alpha),
        }
    }

    /// Paints a rounded rectangle, taking each pixel's colour from `colour`.
    #[allow(clippy::too_many_arguments)]
    fn paint(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        rtl: f32,
        rtr: f32,
        rbr: f32,
        rbl: f32,
        colour: impl Fn(f32, f32) -> Rgba,
    ) {
        let s = self.scale;
        let px0 = (x0 * s).floor().max(0.0) as i64;
        let py0 = (y0 * s).floor().max(0.0) as i64;
        let px1 = ((x1 * s).ceil() as i64).min(self.width as i64);
        let py1 = ((y1 * s).ceil() as i64).min(self.height as i64);
        if px0 >= px1 || py0 >= py1 {
            return;
        }
        for py in py0..py1 {
            let ly = (py as f32 + 0.5) / s;
            for px in px0..px1 {
                let lx = (px as f32 + 0.5) / s;
                let d = sd_round_rect(lx, ly, x0, y0, x1, y1, rtl, rtr, rbr, rbl);
                let cover = (0.5 - d * s).clamp(0.0, 1.0);
                if cover <= 0.0 {
                    continue;
                }
                let c = colour(lx, ly);
                let sa = c[3] as f32 / 255.0 * cover;
                let idx = (py as u32 * self.width + px as u32) as usize;
                over(&mut self.pixels[idx], c[0], c[1], c[2], sa);
            }
        }
    }

    /// An axis-aligned filled rectangle.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn rect(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, colour: Rgba) {
        self.paint(x0, y0, x1, y1, 0.0, 0.0, 0.0, 0.0, |_, _| colour);
    }

    /// A filled rectangle with a vertical gradient.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn rect_vgrad(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, top: Rgba, bottom: Rgba) {
        let span = (y1 - y0).max(1e-3);
        self.paint(x0, y0, x1, y1, 0.0, 0.0, 0.0, 0.0, |_, y| mix(top, bottom, (y - y0) / span));
    }

    /// A rounded rectangle with one radius for all corners.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn round_rect(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, r: f32, colour: Rgba) {
        self.paint(x0, y0, x1, y1, r, r, r, r, |_, _| colour);
    }

    /// A rounded rectangle with a radius per corner (top-left, top-right,
    /// bottom-right, bottom-left).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn round_rect4(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        rtl: f32,
        rtr: f32,
        rbr: f32,
        rbl: f32,
        colour: Rgba,
    ) {
        self.paint(x0, y0, x1, y1, rtl, rtr, rbr, rbl, |_, _| colour);
    }

    /// A rounded rectangle with a vertical gradient.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn round_rect_vgrad(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        r: f32,
        top: Rgba,
        bottom: Rgba,
    ) {
        let span = (y1 - y0).max(1e-3);
        self.paint(x0, y0, x1, y1, r, r, r, r, |_, y| mix(top, bottom, (y - y0) / span));
    }

    /// A rounded rectangle with a horizontal gradient.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn round_rect_hgrad(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        r: f32,
        left: Rgba,
        right: Rgba,
    ) {
        let span = (x1 - x0).max(1e-3);
        self.paint(x0, y0, x1, y1, r, r, r, r, |x, _| mix(left, right, (x - x0) / span));
    }

    /// An outline of `thickness` inside the rectangle.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn stroke_round_rect(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        r: f32,
        thickness: f32,
        colour: Rgba,
    ) {
        let s = self.scale;
        let px0 = (x0 * s).floor().max(0.0) as i64;
        let py0 = (y0 * s).floor().max(0.0) as i64;
        let px1 = ((x1 * s).ceil() as i64).min(self.width as i64);
        let py1 = ((y1 * s).ceil() as i64).min(self.height as i64);
        if px0 >= px1 || py0 >= py1 {
            return;
        }
        let inner = r - thickness;
        let base_a = colour[3] as f32 / 255.0;
        for py in py0..py1 {
            let ly = (py as f32 + 0.5) / s;
            for px in px0..px1 {
                let lx = (px as f32 + 0.5) / s;
                let d = sd_round_rect(lx, ly, x0, y0, x1, y1, r, r, r, r);
                let outer = (0.5 - d * s).clamp(0.0, 1.0);
                if outer <= 0.0 {
                    continue;
                }
                let di = sd_round_rect(
                    lx,
                    ly,
                    x0 + thickness,
                    y0 + thickness,
                    x1 - thickness,
                    y1 - thickness,
                    inner,
                    inner,
                    inner,
                    inner,
                );
                let inside = (0.5 - di * s).clamp(0.0, 1.0);
                let cover = (outer - inside).max(0.0);
                if cover > 0.0 {
                    let idx = (py as u32 * self.width + px as u32) as usize;
                    over(&mut self.pixels[idx], colour[0], colour[1], colour[2], base_a * cover);
                }
            }
        }
    }

    /// A filled circle.
    pub(crate) fn circle(&mut self, cx: f32, cy: f32, r: f32, colour: Rgba) {
        let s = self.scale;
        let px0 = ((cx - r) * s).floor().max(0.0) as i64;
        let py0 = ((cy - r) * s).floor().max(0.0) as i64;
        let px1 = (((cx + r) * s).ceil() as i64).min(self.width as i64);
        let py1 = (((cy + r) * s).ceil() as i64).min(self.height as i64);
        let base_a = colour[3] as f32 / 255.0;
        for py in py0..py1 {
            let ly = (py as f32 + 0.5) / s;
            for px in px0..px1 {
                let lx = (px as f32 + 0.5) / s;
                let d = (lx - cx).hypot(ly - cy) - r;
                let cover = (0.5 - d * s).clamp(0.0, 1.0);
                if cover > 0.0 {
                    let idx = (py as u32 * self.width + px as u32) as usize;
                    over(&mut self.pixels[idx], colour[0], colour[1], colour[2], base_a * cover);
                }
            }
        }
    }

    /// The width of `text` at `tier`, in logical pixels. Latin characters
    /// advance by their face's share of the em; CJK fills its cell.
    pub(crate) fn text_width(text: &str, tier: usize) -> f32 {
        text.chars().map(|c| advance(c, tier)).sum()
    }

    /// Draws `text` with its cell box's top-left at `(x, y)` (logical
    /// pixels), clipped to `max_x`. Returns the logical x after the text.
    pub(crate) fn text_clipped(
        &mut self,
        x: f32,
        y: f32,
        text: &str,
        colour: Rgba,
        tier: usize,
        max_x: f32,
    ) -> f32 {
        let y_phys = (y * self.scale).round() as i32;
        let mut at = x;
        for c in text.chars() {
            let step = advance(c, tier);
            if at + step > max_x + 0.001 {
                break;
            }
            if c != ' ' {
                let x_phys = (at * self.scale).round() as i32;
                let mask = font::glyph_mask_tier(c, tier);
                self.stamp(x_phys, y_phys, &mask, colour);
            }
            at += step;
        }
        at
    }

    /// Draws `text` at `(x, y)` with no clip beyond the canvas edge.
    pub(crate) fn text(&mut self, x: f32, y: f32, text: &str, colour: Rgba, tier: usize) -> f32 {
        let max_x = self.width as f32 / self.scale;
        self.text_clipped(x, y, text, colour, tier, max_x)
    }

    /// Draws `text` ending at `right` (logical pixels), clipped to it.
    pub(crate) fn text_right(
        &mut self,
        right: f32,
        y: f32,
        text: &str,
        colour: Rgba,
        tier: usize,
        min_x: f32,
    ) -> f32 {
        let x = (right - Self::text_width(text, tier)).max(min_x);
        self.text_clipped(x, y, text, colour, tier, right);
        x
    }

    /// Draws a line of text in which `{...}` marks an inline keycap.
    /// Returns the logical x after the line.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn rich_text(
        &mut self,
        mut x: f32,
        y: f32,
        text: &str,
        colour: Rgba,
        tier: usize,
        max_x: f32,
        cap_bg: Rgba,
        cap_border: Rgba,
        cap_text: Rgba,
    ) -> f32 {
        let ch = font::cell_height(tier) as f32;
        let mut normal = String::new();
        let mut chars = text.chars().peekable();
        let flush = |canvas: &mut Canvas, x: &mut f32, normal: &mut String| {
            if normal.is_empty() {
                return;
            }
            *x = canvas.text_clipped(*x, y, normal, colour, tier, max_x);
            normal.clear();
        };
        while let Some(c) = chars.next() {
            if c == '{' {
                let mut cap = String::new();
                let mut closed = false;
                for d in chars.by_ref() {
                    if d == '}' {
                        closed = true;
                        break;
                    }
                    cap.push(d);
                }
                if closed {
                    flush(self, &mut x, &mut normal);
                    let w = Self::text_width(&cap, tier) + 8.0;
                    if x + w > max_x {
                        break;
                    }
                    self.round_rect(x, y + 0.5, x + w, y + ch - 1.5, 3.0, cap_bg);
                    self.stroke_round_rect(x, y + 0.5, x + w, y + ch - 1.5, 3.0, 1.0, cap_border);
                    self.text_clipped(x + 4.0, y, &cap, cap_text, tier, x + w);
                    x += w + 4.0;
                    continue;
                }
                normal.push('{');
                normal.push_str(&cap);
                continue;
            }
            normal.push(c);
        }
        flush(self, &mut x, &mut normal);
        x
    }

    fn stamp(&mut self, x0: i32, y0: i32, mask: &font::GlyphMask, colour: Rgba) {
        let sup = font::SUPERSAMPLE as f32;
        let scale = self.scale;
        let box_w = ((mask.width as f32 / sup) * scale).ceil() as i32;
        let box_h = ((mask.height as f32 / sup) * scale).ceil() as i32;
        let sub_per_dst = sup / scale;
        let base_a = colour[3] as f32 / 255.0;
        for dy in 0..box_h {
            let y = y0 + dy;
            if y >= self.height as i32 {
                break;
            }
            if y < 0 {
                continue;
            }
            let v0 = dy as f32 * sub_per_dst;
            let v1 = (dy + 1) as f32 * sub_per_dst;
            let gy0 = (v0.floor() as usize).min(mask.height);
            let gy1 = (v1.ceil() as usize).min(mask.height);
            if gy0 >= gy1 {
                continue;
            }
            for dx in 0..box_w {
                let x = x0 + dx;
                if x >= self.width as i32 {
                    break;
                }
                if x < 0 {
                    continue;
                }
                let u0 = dx as f32 * sub_per_dst;
                let u1 = (dx + 1) as f32 * sub_per_dst;
                let gx0 = (u0.floor() as usize).min(mask.width);
                let gx1 = (u1.ceil() as usize).min(mask.width);
                if gx0 >= gx1 {
                    continue;
                }
                let mut cover = 0.0f32;
                for gy in gy0..gy1 {
                    let tall = v1.min(gy as f32 + 1.0) - v0.max(gy as f32);
                    if tall <= 0.0 {
                        continue;
                    }
                    let row = gy * mask.width;
                    for gx in gx0..gx1 {
                        let a = mask.alpha[row + gx];
                        if a != 0 {
                            let wide = u1.min(gx as f32 + 1.0) - u0.max(gx as f32);
                            cover += f32::from(a) / 255.0 * tall * wide;
                        }
                    }
                }
                let cover = (cover / ((u1 - u0) * (v1 - v0))).clamp(0.0, 1.0);
                if cover > 0.0 {
                    let idx = (y as u32 * self.width + x as u32) as usize;
                    over(&mut self.pixels[idx], colour[0], colour[1], colour[2], base_a * cover);
                }
            }
        }
    }
}

/// Mixes two straight-alpha colours by `t` in 0..=1.
fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let t = t.clamp(0.0, 1.0);
    std::array::from_fn(|i| (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * t).round() as u8)
}

/// How far the pen moves after drawing `c` at `tier`, in logical pixels:
/// a Latin glyph takes about 0.55 em (Consolas' monospaced advance), CJK
/// takes its full cell so its wider face has room.
fn advance(c: char, tier: usize) -> f32 {
    let tier = tier.min(font::TIERS.len() - 1);
    if c.is_ascii() {
        font::TIERS[tier].2 as f32 * 0.55
    } else {
        font::TIERS[tier].0 as f32
    }
}
