//! The frosted-glass panels: the F9 performance card (simple and full) and
//! the F10 settings console. Drawn on a [`Canvas`] with straight alpha; the
//! present blurs the game behind their translucent pixels and composites
//! their opaque text and bars over it.

use super::canvas::{op, rgba, Canvas, Rgba};
use super::{Look, MenuRow, MenuView, NoteAccent, NoteCard, PerfCard, Picture, ProgressCard, Tone};

const TEXT: [u8; 3] = [0xf3, 0xf4, 0xf6];
const BODY: [u8; 3] = [0xc9, 0xcd, 0xd3];
const MUTED: [u8; 3] = [0xa7, 0xac, 0xb5];
const DIM: [u8; 3] = [0x74, 0x7a, 0x84];
const RED: [u8; 3] = [0xe1, 0x1b, 0x2d];
const RED_HI: [u8; 3] = [0xff, 0x33, 0x41];
const GREEN: [u8; 3] = [0x3d, 0xd2, 0x7a];
const AMBER: [u8; 3] = [0xe2, 0xa5, 0x2d];
const BG: [u8; 3] = [0x0e, 0x0f, 0x11];
const WHITE: [u8; 3] = [0xff, 0xff, 0xff];

/// Nominal width used only to pick the condensed bar's scale.
const PERF_BAR_W: f32 = 372.0;
/// Height of the condensed, full-width F9 bar.
const PERF_BAR_H: f32 = 28.0;
/// Corner radius of the condensed F9 bar's frosted glass and border.
const PERF_BAR_R: f32 = 6.0;
const PERF_FULL_W: f32 = 448.0;

/// The frosted card background: a dark translucent gradient, a thin light
/// border, a soft top highlight and (for the performance card) the red bar
/// down its left edge.
fn glass_card(c: &mut Canvas, w: f32, h: f32, radius: f32, red_bar: bool) {
    c.round_rect_vgrad(0.0, 0.0, w, h, radius, rgba(BG, 0.58), rgba(BG, 0.52));
    c.round_rect(radius + 1.0, 1.0, w - radius - 1.0, 1.8, 0.4, rgba(WHITE, 0.07));
    c.stroke_round_rect(0.5, 0.5, w - 0.5, h - 0.5, radius, 1.0, rgba(WHITE, 0.17));
    if red_bar {
        c.round_rect(0.0, 0.0, 3.0, h, 1.5, op(RED));
    }
}

/// The performance card's logical size before scaling.
pub(crate) fn perf_logical_size(card: &PerfCard) -> (u32, u32) {
    if card.full {
        (PERF_FULL_W as u32, full_layout(card).height.ceil() as u32)
    } else {
        (PERF_BAR_W as u32, PERF_BAR_H as u32)
    }
}

/// Draws the F9 card at `look`'s scale.
pub(crate) fn raster_perf(card: &PerfCard, look: Look) -> Picture {
    if card.full {
        perf_full(card, look)
    } else {
        perf_bar(card, look)
    }
}

/// The condensed F9 bar: a slim frosted strip along the top edge, sized to
/// its content so it sits compact and centred instead of spanning the
/// screen. Neutral clear glass with rounded corners and one row of stats.
fn perf_bar(card: &PerfCard, look: Look) -> Picture {
    let h = PERF_BAR_H;
    let tw = |s: &str, tier: usize| Canvas::text_width(s, tier);
    let brand_mode = crate::ui_lang::t("· 性能监控", "· Performance");
    let fps_text = card.fps.as_deref().unwrap_or("-");
    let gen_text = card.generated.as_deref();
    let ms_label = crate::ui_lang::t("帧时间", "frame time");
    let ms_text = card.frame_ms.as_deref().unwrap_or("-");
    let low = card.lows.first();
    let low_label = low.map_or_else(
        || crate::ui_lang::t("1% 低帧", "1% low").to_string(),
        |l| l.label.clone(),
    );
    let low_value = low.map_or("-", |l| l.value.as_str()).to_string();
    let low_dot = low.map_or(DIM, |l| l.dot);
    let low_colour = if low_value == "-" { DIM } else { TEXT };
    let nr_dot = if card.nr_running { GREEN } else { DIM };
    let nr_colour = if card.nr_running { GREEN } else { [0xa5, 0xab, 0xb4] };
    // Measure each cluster so the strip hugs its content.
    let hitch = card.lows.get(1);
    let hitch_label = hitch.map_or(String::new(), |l| l.label.clone());
    let hitch_value = hitch.map_or(String::new(), |l| l.value.clone());
    let fps_colour = fps_text.parse::<f32>().map_or(TEXT, |v| {
        if v >= 55.0 {
            [0x8f, 0xe0, 0xad]
        } else if v >= 45.0 {
            [0xf0, 0xc4, 0x77]
        } else {
            [0xff, 0x6b, 0x6b]
        }
    });
    let w_brand = tw("VDL-FSR", 0) + 2.0 + tw(brand_mode, 0);
    let mut w_fps = tw("FPS", 2) + 6.0 + tw(fps_text, 3);
    if let Some(g) = gen_text {
        w_fps += 4.0 + tw(g, 2);
    }
    let w_ms = tw(ms_label, 0) + 8.0 + tw(ms_text, 0);
    let w_spark = 66.0;
    let w_low = 10.0 + tw(&low_label, 0) + 8.0 + tw(&low_value, 0);
    let w_hitch = if hitch.is_some() {
        10.0 + tw(&hitch_label, 0) + 8.0 + tw(&hitch_value, 0)
    } else {
        0.0
    };
    let w_nr = 10.0 + tw("NR", 0);
    const PAD: f32 = 14.0;
    const GAP: f32 = 20.0;
    let clusters = [w_fps, w_ms, w_spark, w_low, w_hitch, w_nr];
    let w = PAD + w_brand + clusters.iter().map(|cw| GAP + cw).sum::<f32>() + PAD;
    let mut c = Canvas::new(w, h, look.scale);
    // Clear frosted glass: no colour tint, just a faint neutral veil over
    // the blurred backdrop so the game still shows through. Rounded corners
    // with a thin glass rim that follows the curve.
    c.round_rect_vgrad(0.0, 0.0, w, h, PERF_BAR_R, rgba([250, 251, 253], 0.085), rgba([235, 238, 244], 0.055));
    c.stroke_round_rect(0.5, 0.5, w - 0.5, h - 0.5, PERF_BAR_R, 1.0, rgba(WHITE, 0.16));
    // Vertical centres of the tiers used on the row.
    let y0 = ((h - 18.0) / 2.0).floor();
    let y2 = ((h - 15.0) / 2.0).floor();
    let y3 = ((h - 21.0) / 2.0).floor();
    let sep = |c: &mut Canvas, x: f32| {
        c.rect(x - 0.5, 8.0, x + 0.5, h - 8.0, rgba(WHITE, 0.20));
    };
    // Text carries a dark halo and drop shadow so it stays legible even when
    // the blurred game behind the clear glass is bright (sky, snow, UI).
    let label = |c: &mut Canvas, x: f32, y: f32, s: &str, colour: Rgba, tier: usize| -> f32 {
        for (dx, dy, a) in [(-0.7, 0.0, 0.5), (0.7, 0.0, 0.5), (0.0, 0.7, 0.5), (0.0, 1.2, 0.6)] {
            c.text(x + dx, y + dy, s, rgba([0, 0, 0], a), tier);
        }
        c.text(x, y, s, colour, tier)
    };
    const BAR_MUTED: [u8; 3] = [0xd2, 0xd6, 0xdc];
    const BAR_DIM: [u8; 3] = [0xa5, 0xab, 0xb4];
    // Brand at the left.
    let x = PAD;
    let bx = label(&mut c, x, y0, "VDL-FSR", op(TEXT), 0) + 2.0;
    label(&mut c, bx, y0, brand_mode, op(BAR_MUTED), 0);
    let mut x = x + w_brand;
    // The headline rate: green while smooth, amber near 50, red below.
    x += GAP;
    sep(&mut c, x - GAP / 2.0);
    let mut fx = label(&mut c, x, y2, "FPS", op(BAR_MUTED), 2) + 6.0;
    fx = label(&mut c, fx, y3, fps_text, op(fps_colour), 3) + 4.0;
    if let Some(g) = gen_text {
        label(&mut c, fx, y2, g, op(GREEN), 2);
    }
    x += w_fps;
    // Frame time.
    x += GAP;
    sep(&mut c, x - GAP / 2.0);
    let mx = label(&mut c, x, y0, ms_label, op(BAR_MUTED), 0) + 8.0;
    label(&mut c, mx, y0, ms_text, op(TEXT), 0);
    x += w_ms;
    // Recent frames as a sparkline: a spike is a hitch.
    x += GAP;
    sep(&mut c, x - GAP / 2.0);
    {
        let bars = &card.graph;
        let sbase = h - 8.0;
        if !bars.is_empty() {
            let n = bars.len() as f32;
            let slot = w_spark / n;
            let bw = (slot * 0.6).max(1.0);
            for (i, &(tall, colour)) in bars.iter().enumerate() {
                let bx = x + i as f32 * slot;
                let bh = (f32::from(tall) / 255.0 * (sbase - 8.0)).max(1.0);
                c.rect(bx, sbase - bh, (bx + bw).min(x + w_spark), sbase, op(colour));
            }
        }
    }
    x += w_spark;
    // 1% low with its dot.
    x += GAP;
    sep(&mut c, x - GAP / 2.0);
    c.circle(x + 2.0, h / 2.0, 2.8, rgba([0, 0, 0], 0.5));
    c.circle(x + 2.0, h / 2.0, 2.1, op(low_dot));
    let low_text_colour = if low_value == "-" { BAR_DIM } else { low_colour };
    let lx = label(&mut c, x + 10.0, y0, &low_label, op(BAR_MUTED), 0) + 8.0;
    label(&mut c, lx, y0, &low_value, op(low_text_colour), 0);
    x += w_low;
    // Hitch count.
    if hitch.is_some() {
        x += GAP;
        sep(&mut c, x - GAP / 2.0);
        c.circle(x + 2.0, h / 2.0, 2.1, op([0xff, 0x33, 0x41]));
        let hx = label(&mut c, x + 10.0, y0, &hitch_label, op(BAR_MUTED), 0) + 8.0;
        label(&mut c, hx, y0, &hitch_value, op(TEXT), 0);
        x += w_hitch;
    }
    // Neural Rendering: dot lit while it runs, with its short label.
    x += GAP;
    sep(&mut c, x - GAP / 2.0);
    c.circle(x + 2.0, h / 2.0, 2.8, rgba([0, 0, 0], 0.5));
    c.circle(x + 2.0, h / 2.0, 2.1, op(nr_dot));
    label(&mut c, x + 10.0, y0, "NR", op(nr_colour), 0);
    c.into_picture()
}

const PROGRESS_W: f32 = 520.0;

/// The compilation banner's logical size before scaling.
pub(crate) fn progress_logical_size(card: &ProgressCard) -> (u32, u32) {
    (PROGRESS_W as u32, if card.pressure.is_some() { 82 } else { 56 })
}

/// Draws the frosted pipeline-compilation banner at `look`'s scale.
pub(crate) fn raster_progress(card: &ProgressCard, look: Look) -> Picture {
    let (w, h) = progress_logical_size(card);
    let mut c = Canvas::new(w as f32, h as f32, look.scale);
    glass_card(&mut c, w as f32, h as f32, 4.0, true);
    // Header: logo, title, version and the count at the right.
    c.round_rect_vgrad(20.0, 11.0, 38.0, 29.0, 4.0, op(RED), op(RED_HI));
    c.text(22.0, 10.0, ">", op(WHITE), 0);
    c.rect(28.0, 23.0, 34.0, 25.0, op(WHITE));
    let x = c.text(44.0, 12.0, &card.title, op(TEXT), 0) + 4.0;
    c.text(x, 13.0, &format!("· {}", card.version), op(DIM), 0);
    c.text_right(w as f32 - 16.0, 10.0, &card.count, op(TEXT), 3, 300.0);
    // Progress bar, red gradient on a dim track.
    let (bx0, bx1) = (20.0, w as f32 - 20.0);
    let (by0, by1) = (38.0, 43.0);
    c.round_rect(bx0, by0, bx1, by1, 2.5, rgba(WHITE, 0.10));
    let frac = card.progress.clamp(0.0, 1.0);
    if frac > 0.0 {
        let end = (bx0 + frac * (bx1 - bx0)).clamp(bx0 + 4.0, bx1);
        c.round_rect_hgrad(bx0, by0, end, by1, 2.5, op(RED), op(RED_HI));
    }
    // Memory-pressure note.
    if let Some(note) = &card.pressure {
        c.circle(24.0, 59.0, 2.1, op(AMBER));
        c.text_clipped(32.0, 50.0, note, op(AMBER), 0, w as f32 - 16.0);
    }
    c.into_picture()
}

const NOTE_W: f32 = 560.0;
const NOTE_H: f32 = 72.0;

/// The layer's top notice size before scaling.
pub(crate) fn note_logical_size(_card: &NoteCard) -> (u32, u32) {
    (NOTE_W as u32, NOTE_H as u32)
}

/// Draws a compact frosted notice in the F9/F10 style: brand tile, header,
/// state tag, title and one detail line.
pub(crate) fn raster_note(card: &NoteCard, look: Look) -> Picture {
    let mut c = Canvas::new(NOTE_W, NOTE_H, look.scale);
    glass_card(&mut c, NOTE_W, NOTE_H, 4.0, true);
    let accent = match card.accent {
        NoteAccent::Brand | NoteAccent::Info => RED_HI,
        NoteAccent::On => GREEN,
        NoteAccent::Off => MUTED,
    };
    c.round_rect_vgrad(18.0, 16.0, 54.0, 44.0, 4.0, op(RED), op(RED_HI));
    c.text(21.0, 21.0, "NR", op(WHITE), 3);
    let x = c.text(64.0, 10.0, "VDL-FSR", op(TEXT), 0) + 2.0;
    c.text(x, 10.0, crate::ui_lang::t("· 神经渲染", "· Neural Rendering"), rgba(MUTED, 0.95), 0);
    c.text_right(NOTE_W - 16.0, 10.0, &card.tag, op(accent), 0, 360.0);
    c.text_clipped(64.0, 26.0, &card.title, op(TEXT), 3, NOTE_W - 16.0);
    c.text_clipped(64.0, 48.0, &card.detail, op(MUTED), 0, NOTE_W - 16.0);
    c.into_picture()
}

/// Where the full card's sections sit, shared by its size and its drawing.
struct FullLayout {
    render_y: f32,
    graph_y: f32,
    lows_y: f32,
    device_head: f32,
    device_y0: f32,
    memory_head: f32,
    process_y: f32,
    vram_y: f32,
    budget_y: f32,
    pools_y0: f32,
    shared_y: f32,
    build_head: f32,
    build_y0: f32,
    nr_head: f32,
    nr_y: f32,
    height: f32,
}

const FULL_HEADLINE_Y: f32 = 40.0;
const FULL_GRAPH_H: f32 = 82.0;
const FULL_LOWS_H: f32 = 52.0;
const FULL_ROW_H: f32 = 20.0;
const FULL_POOL_H: f32 = 19.0;

fn full_layout(card: &PerfCard) -> FullLayout {
    let graph_y = 132.0;
    let lows_y = graph_y + FULL_GRAPH_H + 6.0;
    let device_head = lows_y + FULL_LOWS_H + 14.0;
    let device_y0 = device_head + 22.0;
    let device_bottom = device_y0 + card.device.len() as f32 * FULL_ROW_H;
    let memory_head = device_bottom + 6.0;
    let mut y = memory_head + 22.0;
    let process_y = y;
    y += FULL_ROW_H;
    let vram_y = y;
    if card.vram.is_some() {
        y += 44.0;
    }
    let budget_y = y;
    if card.budget.is_some() {
        y += FULL_ROW_H;
    }
    let pools_y0 = y;
    y += card.pools.len().div_ceil(2) as f32 * FULL_POOL_H;
    let shared_y = y;
    if card.shared.is_some() {
        y += FULL_ROW_H;
    }
    let build_head = y + 6.0;
    let build_y0 = build_head + 22.0;
    let nr_head = build_y0 + card.build.len() as f32 * FULL_ROW_H + 6.0;
    let nr_y = nr_head + 22.0;
    let height = nr_y + FULL_ROW_H + 12.0;
    FullLayout {
        render_y: 110.0,
        graph_y,
        lows_y,
        device_head,
        device_y0,
        memory_head,
        process_y,
        vram_y,
        budget_y,
        pools_y0,
        shared_y,
        build_head,
        build_y0,
        nr_head,
        nr_y,
        height,
    }
}

fn perf_full(card: &PerfCard, look: Look) -> Picture {
    let layout = full_layout(card);
    let mut c = Canvas::new(PERF_FULL_W, layout.height, look.scale);
    let w = PERF_FULL_W;
    glass_card(&mut c, w, layout.height, 4.0, true);
    // Header: logo, brand, the full-mode badge and the version.
    c.round_rect_vgrad(20.0, 12.0, 38.0, 30.0, 4.0, op(RED), op(RED_HI));
    c.text(22.0, 11.0, ">", op(WHITE), 0);
    c.rect(28.0, 24.0, 34.0, 26.0, op(WHITE));
    let x = c.text(44.0, 13.0, "VDL-FSR", op(TEXT), 0) + 2.0;
    c.text(x, 13.0, crate::ui_lang::t("· 性能监控", "· Performance"), op(MUTED), 0);
    let version_w = Canvas::text_width(&card.version, 0);
    c.text_right(w - 16.0, 13.0, &card.version, op(DIM), 0, 300.0);
    let badge = crate::ui_lang::t("完整模式", "Full mode");
    let bw = Canvas::text_width(badge, 0) + 14.0;
    let bx = w - 16.0 - version_w - 8.0 - bw;
    c.round_rect(bx, 11.0, bx + bw, 31.0, 3.0, rgba(RED, 0.16));
    c.stroke_round_rect(bx, 11.0, bx + bw, 31.0, 3.0, 1.0, rgba(RED, 0.55));
    c.text(bx + 7.0, 12.0, badge, op(RED_HI), 0);
    // Headline card.
    let hy = FULL_HEADLINE_Y;
    let hx1 = w - 12.0;
    c.round_rect(12.0, hy, hx1, hy + 64.0, 5.0, rgba([0, 0, 0], 0.28));
    c.stroke_round_rect(12.0, hy, hx1, hy + 64.0, 5.0, 1.0, rgba(WHITE, 0.07));
    let fps = card.fps.as_deref().unwrap_or("-");
    let fps_end = c.text(24.0, hy + 6.0, fps, op(TEXT), 5);
    let mut x = fps_end + 4.0;
    if let Some(generated) = &card.generated {
        let end = c.text(x, hy + 22.0, generated, op(GREEN), 3);
        x = end + 6.0;
    }
    c.text(x, hy + 24.0, "FPS", op(MUTED), 0);
    let ms = card.frame_ms.as_deref().unwrap_or("-");
    c.text_right(hx1 - 8.0, hy + 12.0, ms, op(TEXT), 3, 260.0);
    c.text_right(
        hx1 - 8.0,
        hy + 38.0,
        crate::ui_lang::t("帧时间", "frame time"),
        op(DIM),
        2,
        340.0,
    );
    // Render resolution.
    if let Some((label, value)) = &card.render {
        c.text(20.0, layout.render_y, label, op(MUTED), 0);
        c.text_right(w - 18.0, layout.render_y, value, op(TEXT), 0, 200.0);
    }
    // Frame-time graph.
    let gy = layout.graph_y;
    c.round_rect(12.0, gy, hx1, gy + FULL_GRAPH_H, 5.0, rgba([0, 0, 0], 0.30));
    c.stroke_round_rect(12.0, gy, hx1, gy + FULL_GRAPH_H, 5.0, 1.0, rgba(WHITE, 0.07));
    let (px0, px1) = (18.0, w - 18.0);
    let (py0, py1) = (gy + 6.0, gy + FULL_GRAPH_H - 6.0);
    let ph = py1 - py0;
    let pw = px1 - px0;
    for f in [0.25f32, 0.5, 0.75] {
        let y = (py0 + ph * f).round();
        c.rect(px0, y, px1, y + 1.0, rgba(WHITE, 0.045));
    }
    for i in 1..8 {
        let x = (px0 + pw * i as f32 / 8.0).round();
        c.rect(x, py0, x + 1.0, py1, rgba(WHITE, 0.03));
    }
    let bars = &card.graph;
    if !bars.is_empty() {
        let n = bars.len() as f32;
        let slot = pw / n;
        let bar_w = (slot * 0.62).max(1.0);
        let inset = ((slot - bar_w) * 0.5).max(0.0);
        for (i, &(tall, colour)) in bars.iter().enumerate() {
            let x = px0 + i as f32 * slot + inset;
            let bh = (f32::from(tall) / 255.0 * (ph - 2.0)).max(1.0);
            let y0 = py1 - bh;
            let top = super::blend(colour, WHITE, 0.28);
            let bottom = colour;
            c.rect_vgrad(x, y0, x + bar_w, py1, op(top), op(bottom));
        }
        // Mean frame time, so a steady run reads as a line instead of a wall.
        let mean = bars.iter().map(|&(tall, _)| f32::from(tall)).sum::<f32>() / n;
        let ay = (py1 - mean / 255.0 * (ph - 2.0)).round();
        let mut dx = px0;
        while dx < px1 {
            c.rect(dx, ay, (dx + 5.0).min(px1), ay + 1.0, rgba(WHITE, 0.32));
            dx += 9.0;
        }
    }
    // Low-frame statistics: three columns in one card.
    let ly = layout.lows_y;
    c.round_rect(12.0, ly, hx1, ly + FULL_LOWS_H, 5.0, rgba([0, 0, 0], 0.28));
    c.stroke_round_rect(12.0, ly, hx1, ly + FULL_LOWS_H, 5.0, 1.0, rgba(WHITE, 0.07));
    let (lx0, lx1) = (22.0, w - 22.0);
    let col_w = (lx1 - lx0) / 3.0;
    for i in 1..3 {
        let x = lx0 + col_w * i as f32;
        c.rect(x, ly + 12.0, x + 1.0, ly + FULL_LOWS_H - 12.0, rgba(WHITE, 0.055));
    }
    for (i, low) in card.lows.iter().take(3).enumerate() {
        let cx = lx0 + col_w * i as f32 + 4.0;
        c.circle(cx + 2.0, ly + 17.0, 2.1, op(low.dot));
        c.text(cx + 9.0, ly + 8.0, &low.label, op(MUTED), 0);
        let colour = if low.value == "-" { DIM } else { TEXT };
        c.text_clipped(cx, ly + 28.0, &low.value, op(colour), 2, cx + col_w - 4.0);
    }
    // Divider.
    let dy = layout.device_head - 8.0;
    c.rect(20.0, dy, w - 16.0, dy + 1.0, rgba(WHITE, 0.10));
    // Device section.
    section_head(&mut c, 20.0, layout.device_head, crate::ui_lang::t("设备", "Device"));
    // Bars start after the widest label (English "Busiest thread" is wider
    // than the old fixed 74 px column) and end before the widest value.
    let bar_label_w = card
        .device
        .iter()
        .filter(|r| r.bar.is_some())
        .map(|r| Canvas::text_width(&r.label, 0))
        .fold(0.0f32, f32::max);
    let bar_value_w = card
        .device
        .iter()
        .filter(|r| r.bar.is_some())
        .map(|r| Canvas::text_width(&r.value, 0))
        .fold(0.0f32, f32::max);
    let bar_tx0 = (20.0 + bar_label_w + 10.0).max(74.0);
    let bar_tx1 = (w - 16.0 - bar_value_w - 10.0).max(bar_tx0 + 60.0).min(w - 16.0);
    for (i, row) in card.device.iter().enumerate() {
        let y = layout.device_y0 + i as f32 * FULL_ROW_H;
        c.text(20.0, y + 2.0, &row.label, op(MUTED), 0);
        if let Some((frac, colour)) = row.bar {
            let (tx0, tx1) = (bar_tx0, bar_tx1);
            let (ty0, ty1) = (y + 8.5, y + 13.5);
            c.round_rect(tx0, ty0, tx1, ty1, 2.5, rgba(WHITE, 0.10));
            let fill = (frac.clamp(0.0, 1.0) * (tx1 - tx0)).max(0.0);
            if fill > 0.0 {
                let end = if fill < 4.0 { tx0 + 4.0 } else { tx0 + fill };
                c.round_rect_hgrad(tx0, ty0, end, ty1, 2.5, op(colour), op(super::blend(colour, WHITE, 0.20)));
            }
        }
        let colour = if row.amber { AMBER } else { TEXT };
        c.text_right(w - 16.0, y + 2.0, &row.value, op(colour), 0, 190.0);
    }
    // Memory section.
    section_head(&mut c, 20.0, layout.memory_head, crate::ui_lang::t("内存与显存", "Memory"));
    if let Some(process) = &card.process {
        let y = layout.process_y;
        c.text(20.0, y + 2.0, crate::ui_lang::t("进程占用", "Process"), op(MUTED), 0);
        c.text_right(w - 16.0, y + 2.0, process, op(TEXT), 0, 220.0);
    }
    if let Some(vram) = &card.vram {
        let y = layout.vram_y;
        c.text(20.0, y + 1.0, crate::ui_lang::t("显存", "VRAM"), op(MUTED), 0);
        c.text_right(w - 16.0, y + 1.0, &vram.usage, op(TEXT), 0, 200.0);
        let (tx0, tx1) = (20.0, w - 20.0);
        let (ty0, ty1) = (y + 20.0, y + 25.0);
        c.round_rect(tx0, ty0, tx1, ty1, 2.5, rgba(WHITE, 0.10));
        // One stacked bar: each pool keeps its own colour, so the split is
        // readable without reading six rows of numbers.
        let mut cursor = tx0;
        for pool in &card.pools {
            let seg = pool.share.clamp(0.0, 1.0) * (tx1 - tx0);
            if seg < 0.5 {
                continue;
            }
            let end = (cursor + seg).min(tx1);
            c.rect(cursor, ty0, end, ty1, op(pool.colour));
            cursor = end;
        }
        if cursor <= tx0 {
            let frac = vram.percent.clamp(0.0, 1.0);
            let colour = if vram.over { AMBER } else { RED };
            if frac > 0.0 {
                let end = (tx0 + frac * (tx1 - tx0)).max(tx0 + 4.0);
                c.round_rect_hgrad(tx0, ty0, end, ty1, 2.5, op(colour), op(super::blend(colour, WHITE, 0.22)));
            }
        }
        c.text(20.0, y + 29.0, &vram.used_label, op(DIM), 2);
        c.text_right(w - 16.0, y + 29.0, &vram.target_label, op(DIM), 2, 200.0);
    }
    if let Some(budget) = &card.budget {
        let y = layout.budget_y;
        c.text(20.0, y + 2.0, crate::ui_lang::t("DXGI 预算", "DXGI budget"), op(MUTED), 0);
        c.text_right(w - 16.0, y + 2.0, budget, op(TEXT), 0, 240.0);
    }
    // Pools in two columns: six rows become three and the card gets shorter.
    let col_gap = 14.0;
    let col_w = (w - 40.0 - col_gap) / 2.0;
    for (i, pool) in card.pools.iter().enumerate() {
        let (col, row) = (i % 2, i / 2);
        let x0 = 20.0 + col as f32 * (col_w + col_gap);
        let y = layout.pools_y0 + row as f32 * FULL_POOL_H;
        c.circle(x0 + 4.0, y + 9.0, 3.0, op(pool.colour));
        c.text(x0 + 12.0, y, &pool.name, op(MUTED), 0);
        let (tx0, tx1) = (x0 + 104.0, x0 + col_w - 58.0);
        let (ty0, ty1) = (y + 8.0, y + 11.0);
        c.round_rect(tx0, ty0, tx1, ty1, 1.5, rgba(WHITE, 0.10));
        let frac = pool.share.clamp(0.0, 1.0);
        if frac > 0.0 && tx1 > tx0 {
            let end = (tx0 + frac * (tx1 - tx0)).max(tx0 + 3.0);
            c.round_rect(tx0, ty0, end, ty1, 1.5, op(pool.colour));
        }
        c.text_right(x0 + col_w, y + 1.0, &pool.value, op(TEXT), 0, 120.0);
    }
    if let Some(shared) = &card.shared {
        let y = layout.shared_y;
        c.text(20.0, y + 2.0, crate::ui_lang::t("共享显存", "Shared memory"), op(MUTED), 0);
        c.text_right(w - 16.0, y + 2.0, shared, op(TEXT), 0, 200.0);
    }
    // Build section.
    section_head(&mut c, 20.0, layout.build_head, crate::ui_lang::t("编译进度", "Build"));
    for (i, row) in card.build.iter().enumerate() {
        let y = layout.build_y0 + i as f32 * FULL_ROW_H;
        c.circle(24.0, y + 10.0, 2.6, op(row.dot));
        c.text(34.0, y + 2.0, &row.label, op(MUTED), 0);
        c.text_right(w - 16.0, y + 2.0, &row.value, op(TEXT), 0, 200.0);
    }
    // Neural Rendering status section.
    section_head(&mut c, 20.0, layout.nr_head, crate::ui_lang::t("运行状态", "Status"));
    let nr_y = layout.nr_y;
    let (nr_dot, nr_colour, nr_value) = if card.nr_running {
        (GREEN, GREEN, crate::ui_lang::t("已启动", "Started"))
    } else {
        ([0x74, 0x7a, 0x84], MUTED, crate::ui_lang::t("未启动", "Not started"))
    };
    c.circle(24.0, nr_y + 10.0, 2.6, op(nr_dot));
    c.text(34.0, nr_y + 2.0, crate::ui_lang::t("神经渲染", "Neural Rendering"), op(MUTED), 0);
    c.text_right(w - 16.0, nr_y + 2.0, nr_value, op(nr_colour), 0, 200.0);
    c.into_picture()
}

/// A section heading with its red accent bar.
fn section_head(c: &mut Canvas, x: f32, y: f32, title: &str) {
    c.round_rect(x, y + 1.0, x + 3.0, y + 15.0, 1.5, op(RED));
    c.text(x + 10.0, y, title, op(TEXT), 0);
}

// ---------------------------------------------------------------------------
// The frosted settings console (F10).

pub(crate) const MENU_W: f32 = 1000.0;
pub(crate) const MENU_H: f32 = 560.0;
const RAIL_W: f32 = 232.0;
const CONTENT_X: f32 = 266.0;
const CONTENT_R: f32 = 966.0;
const ROWS_Y: f32 = 92.0;
const ROW_H: f32 = 32.0;
const VISIBLE_ROWS: usize = 10;
const VALUE_X: f32 = 626.0;
const SLIDER_X0: f32 = 690.0;
const SLIDER_X1: f32 = 850.0;
const SLIDER_RESET_X: f32 = 858.0;
const HINT_Y: f32 = 424.0;
const HINT_H: f32 = 28.0;
/// One more line of the selected row's hint (its cell height at tier 0).
const HINT_LINE_H: f32 = 18.0;
/// The most lines the hint box grows to; longer descriptions are clipped.
const MAX_HINT_LINES: usize = 3;
const KEYBAR_Y: f32 = 518.0;

/// The slider's synthetic grid columns, matching `larp-hle`'s FOV slider
/// (`START`, `END` and the reset label's start `WHEN_AT`).
const SLIDER_START_COL: f32 = 28.0;
const SLIDER_END_COL: f32 = 40.0;
const SLIDER_RESET_COL: f32 = 43.0;

/// Where a row's slider sits in the console (logical pixels): the track and
/// the reset button, for hit testing the mouse drag.
pub(crate) struct SliderGeometry {
    pub(crate) row_y: f32,
    pub(crate) row_h: f32,
    pub(crate) start_x: f32,
    pub(crate) end_x: f32,
    pub(crate) reset_x0: f32,
    pub(crate) reset_x1: f32,
}

/// The geometry of the first slider row in `view`, unscaled.
pub(crate) fn slider_geometry(view: &MenuView) -> Option<SliderGeometry> {
    for (i, row) in view.rows.iter().take(VISIBLE_ROWS).enumerate() {
        if let Some(slider) = &row.slider {
            let y = ROWS_Y + i as f32 * ROW_H;
            let reset_w = (Canvas::text_width(&slider.reset, 0) + 12.0).max(46.0);
            return Some(SliderGeometry {
                row_y: y,
                row_h: ROW_H,
                start_x: SLIDER_X0,
                end_x: SLIDER_X1,
                reset_x0: SLIDER_RESET_X,
                reset_x1: SLIDER_RESET_X + reset_w,
            });
        }
    }
    None
}

/// Maps a pointer position (logical, relative to the console) to the
/// synthetic slider column `larp-hle` expects, or `None`.
pub(crate) fn slider_column_at(view: &MenuView, lx: f32, ly: f32, dragging: bool) -> Option<f32> {
    let g = slider_geometry(view)?;
    if !dragging && !(g.row_y..g.row_y + g.row_h).contains(&ly) {
        return None;
    }
    if !dragging && (g.reset_x0..g.reset_x1).contains(&lx) {
        return Some(SLIDER_RESET_COL + 1.0);
    }
    let frac = ((lx - g.start_x) / (g.end_x - g.start_x)).clamp(0.0, 1.0);
    Some(SLIDER_START_COL + frac * (SLIDER_END_COL - SLIDER_START_COL))
}

/// Wraps `text` to `first` logical pixels on its first line and `rest` on the
/// lines after it, keeping `{...}` inline keycaps whole and ASCII words
/// together where they fit. An empty text has no lines.
fn wrap_hint(text: &str, first: f32, rest: f32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut cur_w = 0.0f32;
    let mut max_w = first;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\n' {
            lines.push(std::mem::take(&mut cur));
            cur_w = 0.0;
            max_w = rest;
            continue;
        }
        let is_word = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '%' | '_' | '-' | '/' | ':' | '+');
        let token: String = if c == '{' {
            let mut t = String::from(c);
            for d in chars.by_ref() {
                t.push(d);
                if d == '}' {
                    break;
                }
            }
            t
        } else if is_word(c) {
            let mut t = String::from(c);
            while let Some(&d) = chars.peek() {
                if is_word(d) {
                    t.push(d);
                    chars.next();
                } else {
                    break;
                }
            }
            t
        } else {
            c.to_string()
        };
        let w = if token.len() >= 2 && token.starts_with('{') && token.ends_with('}') {
            Canvas::text_width(&token[1..token.len() - 1], 0) + 12.0
        } else {
            Canvas::text_width(&token, 0)
        };
        if token == " " {
            if cur.is_empty() {
                continue;
            }
            if cur_w + w > max_w {
                lines.push(std::mem::take(&mut cur));
                cur_w = 0.0;
                max_w = rest;
                continue;
            }
            cur.push(' ');
            cur_w += w;
            continue;
        }
        if !cur.is_empty() && cur_w + w > max_w + 0.001 {
            lines.push(std::mem::take(&mut cur));
            cur_w = 0.0;
            max_w = rest;
        }
        cur.push_str(&token);
        cur_w += w;
    }
    if !cur.is_empty() || lines.is_empty() {
        lines.push(cur);
    }
    lines
}

/// Draws the F10 console at `look`'s scale.
pub(crate) fn raster_menu(view: &MenuView, look: Look) -> Picture {
    let mut c = Canvas::new(MENU_W, MENU_H, look.scale);
    // The glass card and its red top rule.
    c.round_rect_vgrad(0.0, 0.0, MENU_W, MENU_H, 10.0, rgba(BG, 0.62), rgba(BG, 0.55));
    c.round_rect4(0.0, 0.0, MENU_W, 2.0, 9.0, 9.0, 0.0, 0.0, op(RED));
    c.stroke_round_rect(0.5, 0.5, MENU_W - 0.5, MENU_H - 0.5, 10.0, 1.0, rgba(WHITE, 0.17));
    // Left rail (its darker pane ends where the bottom key bar begins, so
    // the key bar stays one uniform strip across the card).
    c.round_rect4(0.0, 0.0, RAIL_W, KEYBAR_Y, 10.0, 0.0, 0.0, 0.0, rgba([0, 0, 0], 0.20));
    // The rail's divider ends where the bottom key bar begins, so it never
    // runs through the keycaps.
    c.rect(RAIL_W, 2.0, RAIL_W + 1.0, KEYBAR_Y, rgba(WHITE, 0.07));
    // Logo tile.
    c.round_rect_vgrad(24.0, 24.0, 58.0, 58.0, 7.0, op(RED), op(RED_HI));
    c.text(30.0, 29.0, ">", op(WHITE), 3);
    c.rect(38.0, 46.0, 50.0, 48.5, op(WHITE));
    c.text(66.0, 20.0, "VDL-FSR", op(TEXT), 3);
    c.text(66.0, 44.0, "AMD UI · 0.6.1", op(DIM), 2);
    // GAME badge and caption.
    let game = "GAME";
    let gw = Canvas::text_width(game, 2) + 12.0;
    c.round_rect(24.0, 80.0, 24.0 + gw, 98.0, 3.0, rgba(RED, 0.22));
    c.stroke_round_rect(24.0, 80.0, 24.0 + gw, 98.0, 3.0, 1.0, rgba(RED, 0.5));
    c.text(30.0, 81.0, game, op(RED_HI), 2);
    c.text(24.0 + gw + 8.0, 80.0, crate::ui_lang::t("图形与功能设置", "Graphics & features"), op(MUTED), 0);
    c.rect(20.0, 112.0, RAIL_W - 20.0, 113.0, rgba(WHITE, 0.08));
    // Navigation items.
    let nav_y0 = 128.0;
    let item_h = 46.0;
    for (i, item) in view.nav.iter().enumerate() {
        let y = nav_y0 + i as f32 * (item_h + 6.0);
        let active = i == view.active_page;
        if active {
            c.round_rect_hgrad(14.0, y, RAIL_W - 14.0, y + item_h, 5.0, rgba(RED, 0.26), rgba(RED, 0.04));
            c.round_rect(14.0, y + 6.0, 17.0, y + item_h - 6.0, 1.5, op(RED));
        }
        let icon_colour = if active { RED_HI } else { DIM };
        nav_icon(&mut c, 34.0, y + item_h * 0.5, i, op(icon_colour));
        c.text(58.0, y + 14.0, &item.title, op(if active { TEXT } else { MUTED }), 0);
        c.text_right(
            RAIL_W - 16.0,
            y + 17.0,
            &item.number,
            op(if active { AMBER } else { DIM }),
            2,
            100.0,
        );
    }
    // Header.
    c.round_rect(CONTENT_X, 22.0, CONTENT_X + 4.0, 48.0, 1.5, op(RED));
    c.text(CONTENT_X + 18.0, 20.0, &view.page_title, op(TEXT), 4);
    c.text_clipped(
        CONTENT_X + 18.0,
        50.0,
        &view.page_subtitle,
        op(MUTED),
        0,
        CONTENT_R - 110.0,
    );
    let tail = format!(" / {}", view.page_total);
    let tail_w = Canvas::text_width(&tail, 3);
    c.text_right(CONTENT_R - tail_w, 28.0, &view.page_position, op(RED_HI), 3, 700.0);
    c.text_right(CONTENT_R, 28.0, &tail, op(MUTED), 3, 700.0);
    let (px0, px1) = (CONTENT_R - 80.0, CONTENT_R);
    c.round_rect(px0, 56.0, px1, 58.0, 1.0, rgba(WHITE, 0.12));
    let fill = view.progress.clamp(0.0, 1.0) * (px1 - px0);
    if fill > 0.0 {
        c.round_rect(px0, 56.0, px0 + fill.max(2.0), 58.0, 1.0, op(RED_HI));
    }
    c.rect(CONTENT_X, 80.0, CONTENT_R, 81.0, rgba(WHITE, 0.08));
    // Setting rows.
    for (i, row) in view.rows.iter().take(VISIBLE_ROWS).enumerate() {
        draw_row(&mut c, row, ROWS_Y + i as f32 * ROW_H);
    }
    // The selected row's hint, with its name ahead of the description. A
    // description that does not fit on one line continues on the next line
    // inside the hint box, which grows to hold it.
    let (hx0, hx1) = (CONTENT_X - 8.0, CONTENT_R + 6.0);
    let text_y = HINT_Y + 7.0;
    let text_x0 = hx0 + 14.0;
    let text_x1 = hx1 - 10.0;
    let lead_w = Canvas::text_width(&view.about_lead, 0);
    let dot_w = Canvas::text_width("·", 0);
    let first_w = (text_x1 - (text_x0 + lead_w + 6.0 + dot_w + 8.0)).max(48.0);
    let rest_w = (text_x1 - text_x0).max(48.0);
    let full = view.about.join(" ");
    let wrapped = wrap_hint(&full, first_w, rest_w);
    let lines = wrapped.len().clamp(1, MAX_HINT_LINES);
    let hint_h = HINT_H + (lines - 1) as f32 * HINT_LINE_H;
    c.round_rect(hx0, HINT_Y, hx1, HINT_Y + hint_h, 5.0, rgba([0, 0, 0], 0.22));
    c.stroke_round_rect(hx0, HINT_Y, hx1, HINT_Y + hint_h, 5.0, 1.0, rgba(WHITE, 0.10));
    c.round_rect(hx0, HINT_Y + 1.0, hx0 + 3.0, HINT_Y + hint_h - 1.0, 1.5, op(RED));
    let mut x = c.text(text_x0, text_y, &view.about_lead, op(TEXT), 0) + 6.0;
    if !wrapped.is_empty() {
        x = c.text(x, text_y, "·", op(DIM), 0) + 8.0;
        c.rich_text(
            x,
            text_y,
            &wrapped[0],
            op(BODY),
            0,
            text_x1,
            rgba(WHITE, 0.10),
            rgba(WHITE, 0.28),
            op(TEXT),
        );
        for (i, line) in wrapped.iter().enumerate().skip(1).take(lines - 1) {
            c.rich_text(
                text_x0,
                text_y + i as f32 * HINT_LINE_H,
                line,
                op(BODY),
                0,
                text_x1,
                rgba(WHITE, 0.10),
                rgba(WHITE, 0.28),
                op(TEXT),
            );
        }
    }
    // What the dots at the right edge of each row mean, in the rail's foot.
    c.rect(20.0, 440.0, RAIL_W - 20.0, 441.0, rgba(WHITE, 0.08));
    c.circle(27.0, 455.0, 3.0, op(GREEN));
    c.text(36.0, 450.0, crate::ui_lang::t("绿色=即时", "green = at once"), op(MUTED), 0);
    c.circle(27.0, 477.0, 3.0, op(AMBER));
    c.text(36.0, 472.0, crate::ui_lang::t("黄色=需重启", "amber = next start"), op(MUTED), 0);
    // A note under the hint (a failed save, a key being waited for).
    if !view.status.is_empty() {
        let sy = HINT_Y + hint_h + 8.0;
        let status_rgb = tone_colour(view.status_tone);
        c.circle(CONTENT_X + 3.0, sy + 5.0, 2.1, op(status_rgb));
        c.text_clipped(CONTENT_X + 11.0, sy, &view.status, op(status_rgb), 0, CONTENT_R);
    }
    // Bottom key bar.
    c.round_rect4(0.0, KEYBAR_Y, MENU_W, MENU_H, 0.0, 0.0, 10.0, 10.0, rgba([0, 0, 0], 0.18));
    c.rect(1.0, KEYBAR_Y, MENU_W - 1.0, KEYBAR_Y + 1.0, rgba(WHITE, 0.10));
    let mut x = 16.0;
    for (i, (key, label)) in view.keys.iter().enumerate() {
        // The first three groups sit compactly inside the rail column; the
        // rest start beyond its divider.
        let left = i < 3;
        if i == 3 {
            x = RAIL_W + 20.0;
        }
        let pad = if left { 9.0 } else { 12.0 };
        let cap_gap = if left { 3.0 } else { 4.0 };
        let group_gap = if left { 6.0 } else { 16.0 };
        let kw = Canvas::text_width(key, 0) + pad;
        if x + kw + cap_gap + Canvas::text_width(label, 0) > CONTENT_R - 120.0 {
            break;
        }
        c.round_rect(x, KEYBAR_Y + 11.0, x + kw, KEYBAR_Y + 31.0, 4.0, rgba(WHITE, 0.07));
        c.stroke_round_rect(x, KEYBAR_Y + 11.0, x + kw, KEYBAR_Y + 31.0, 4.0, 1.0, rgba(WHITE, 0.20));
        c.text(x + pad * 0.5, KEYBAR_Y + 12.0, key, op(TEXT), 0);
        x += kw + cap_gap;
        c.text(x, KEYBAR_Y + 12.0, label, op(MUTED), 0);
        x += Canvas::text_width(label, 0) + group_gap;
    }
    c.text_right(
        MENU_W - 28.0,
        KEYBAR_Y + 12.0,
        &format!("VDL-FSR · {}", view.version),
        op(DIM),
        0,
        600.0,
    );
    // Scroll indicator.
    if let Some((top, total)) = view.scroll {
        if total > VISIBLE_ROWS {
            let track_y0 = ROWS_Y;
            let track_y1 = ROWS_Y + VISIBLE_ROWS as f32 * ROW_H;
            let track_h = track_y1 - track_y0;
            let thumb_h = (track_h * VISIBLE_ROWS as f32 / total as f32).max(18.0);
            let frac = top as f32 / total as f32;
            let ty = track_y0 + frac * (track_h - thumb_h);
            c.round_rect(MENU_W - 18.0, ty, MENU_W - 15.0, ty + thumb_h, 1.5, rgba(WHITE, 0.28));
        }
    }
    c.into_picture()
}

/// Draws one setting row at logical y.
fn draw_row(c: &mut Canvas, row: &MenuRow, y: f32) {
    if row.group {
        c.text(CONTENT_X + 16.0, y + 12.0, &row.label, op(DIM), 0);
        return;
    }
    if row.label.is_empty() && row.value.is_empty() {
        return;
    }
    if row.selected {
        c.round_rect_hgrad(
            CONTENT_X - 8.0,
            y + 1.0,
            CONTENT_R + 6.0,
            y + ROW_H - 1.0,
            4.0,
            rgba(RED, 0.20),
            rgba(RED, 0.02),
        );
        c.round_rect(CONTENT_X - 8.0, y + 1.0, CONTENT_X - 5.0, y + ROW_H - 1.0, 1.5, op(RED));
    }
    let row_text = if row.disabled { MUTED } else { TEXT };
    c.text(CONTENT_X + 16.0, y + 7.0, &row.label, op(row_text), 0);
    if let Some(slider) = &row.slider {
        c.text(VALUE_X, y + 7.0, &row.value, op(row_text), 0);
        let (x0, x1) = (SLIDER_X0, SLIDER_X1);
        let mid = y + 16.5;
        c.round_rect(x0, mid - 1.5, x1, mid + 1.5, 1.5, rgba(WHITE, 0.14));
        let frac = f32::from(slider.mark) / f32::from(u16::MAX);
        let kx = x0 + frac * (x1 - x0);
        if kx > x0 {
            c.round_rect_hgrad(x0, mid - 1.5, kx, mid + 1.5, 1.5, op(RED), op(RED_HI));
        }
        c.circle(kx, mid, 4.5, op(RED_HI));
        let rw = (Canvas::text_width(&slider.reset, 0) + 12.0).max(46.0);
        let rx = SLIDER_RESET_X;
        c.round_rect(rx, y + 6.0, rx + rw, y + 26.0, 4.0, rgba(WHITE, 0.06));
        c.stroke_round_rect(rx, y + 6.0, rx + rw, y + 26.0, 4.0, 1.0, rgba(WHITE, 0.14));
        let text_colour = if slider.reset_enabled { MUTED } else { DIM };
        let tw = Canvas::text_width(&slider.reset, 0);
        c.text(rx + (rw - tw) * 0.5, y + 7.0, &slider.reset, op(text_colour), 0);
    } else if row.editing {
        let tw = Canvas::text_width(&row.value, 0);
        let pill_x0 = VALUE_X - 16.0;
        let pill_x1 = VALUE_X + tw + 24.0;
        c.round_rect(pill_x0, y + 4.0, pill_x1, y + 28.0, 4.0, rgba(RED, 0.12));
        c.stroke_round_rect(pill_x0, y + 4.0, pill_x1, y + 28.0, 4.0, 1.0, rgba(RED, 0.55));
        c.text(pill_x0 + 4.0, y + 7.0, "<", op(RED_HI), 0);
        c.text(VALUE_X, y + 7.0, &row.value, op(TEXT), 0);
        c.text(VALUE_X + tw + 4.0, y + 7.0, ">", op(RED_HI), 0);
    } else if !row.value.is_empty() {
        c.text_clipped(VALUE_X, y + 7.0, &row.value, op(row_text), 0, CONTENT_R - 78.0);
    }
    if let Some((text, tone)) = &row.badge {
        if text.is_empty() {
            // At once or at the next start: one dot, as the legend says.
            let dot = match tone {
                Tone::Now | Tone::Value => GREEN,
                Tone::Later | Tone::Fixed => AMBER,
                Tone::Dim | Tone::Text | Tone::Heading => DIM,
                Tone::Rgb(c) => *c,
            };
            c.circle(CONTENT_R - 6.0, y + 16.0, 3.0, op(dot));
        } else {
            let (fg, bg, border) = badge_colours(*tone);
            let bw = Canvas::text_width(text, 0) + 20.0;
            let bx = CONTENT_R - bw;
            c.round_rect(bx, y + 6.0, bx + bw, y + 26.0, 3.0, bg);
            c.stroke_round_rect(bx, y + 6.0, bx + bw, y + 26.0, 3.0, 1.0, border);
            c.text(bx + 10.0, y + 7.0, text, op(fg), 0);
        }
    }
}

fn badge_colours(tone: Tone) -> ([u8; 3], Rgba, Rgba) {
    match tone {
        Tone::Later | Tone::Fixed => (AMBER, rgba(AMBER, 0.14), rgba(AMBER, 0.5)),
        Tone::Dim | Tone::Text | Tone::Heading => (MUTED, rgba(WHITE, 0.06), rgba(WHITE, 0.2)),
        _ => (GREEN, rgba(GREEN, 0.14), rgba(GREEN, 0.5)),
    }
}

fn tone_colour(tone: Tone) -> [u8; 3] {
    match tone {
        Tone::Now | Tone::Value => GREEN,
        Tone::Later | Tone::Fixed => AMBER,
        Tone::Dim | Tone::Text | Tone::Heading => MUTED,
        Tone::Rgb(c) => c,
    }
}

/// A small line icon for a navigation item: a monitor, sliders or a pad.
fn nav_icon(c: &mut Canvas, cx: f32, cy: f32, kind: usize, colour: Rgba) {
    match kind % 3 {
        0 => {
            c.stroke_round_rect(cx - 10.0, cy - 9.0, cx + 10.0, cy + 5.0, 2.0, 1.6, colour);
            c.rect(cx - 2.0, cy + 5.0, cx + 2.0, cy + 9.0, colour);
            c.rect(cx - 6.0, cy + 8.0, cx + 6.0, cy + 10.0, colour);
        }
        1 => {
            for (k, knob) in [4.0f32, -3.0, 1.0].into_iter().enumerate() {
                let y = cy - 6.0 + k as f32 * 6.0;
                c.rect(cx - 10.0, y, cx + 10.0, y + 1.6, colour);
                c.circle(cx + knob, y + 0.8, 2.2, colour);
            }
        }
        _ => {
            c.stroke_round_rect(cx - 11.0, cy - 6.0, cx + 11.0, cy + 6.0, 5.0, 1.6, colour);
            c.circle(cx - 4.0, cy, 1.6, colour);
            c.circle(cx + 5.0, cy - 2.0, 1.4, colour);
            c.circle(cx + 7.5, cy + 1.5, 1.4, colour);
        }
    }
}

