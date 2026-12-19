//! Panels of text the layer draws over the frame it presents: the settings
//! menu (`larp_hle::settings`) in the middle, the performance panel
//! ([`perf`]) in the top left corner, and the pipelines' progress
//! (`crate::pipeline`) in the middle of the top, each shown and hidden on
//! its own.
//! Drawn on the host side, at the output size, after the title's frame is
//! copied into the swap chain's buffer.
//!
//! The menu and progress banner are opaque; the F9 performance panel keeps
//! its text and graph opaque while its background is alpha-blended over the
//! game. Each is drawn into pixels on the processor once per change of its
//! content, into an upload buffer of its own, and each present while it
//! shows copies or blends that buffer into the back buffer, on either path
//! a picture reaches the swap chain by (`Host::present`, and frame
//! generation's own presents). With none
//! shown, the present reads one flag and nothing else is done; nothing runs
//! on the recording threads. The performance panel is rasterized and
//! uploaded by its own worker, so a present only records the copy.

mod canvas;
mod cards;
mod font;
pub mod perf;

use std::sync::{Mutex, OnceLock};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

/// The colour of a span of text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Heading,
    Text,
    Dim,
    /// A value as it stands.
    Value,
    /// A value fixed elsewhere (by the environment).
    Fixed,
    /// "Takes effect at once".
    Now,
    /// "Takes effect at the next start".
    Later,
    /// A colour of its own (the performance panel's memory pools).
    Rgb([u8; 3]),
}

/// What a row is, which sets its height and its background.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Band {
    Plain,
    /// The panel's title row.
    Title,
    /// The row the cursor is on.
    Selected,
    /// A menu row with an inline track between two grid columns. The mark
    /// is in 65,535ths of the track.
    Slider { selected: bool, start: u16, end: u16, mark: u16 },
    /// A thin row with a line across.
    Rule,
    /// A bar graph across the row, oldest bar first, the newest against
    /// the right margin: each bar's height (255 the row's) and colour.
    /// Its spans are not drawn.
    Bars(Vec<(u8, Tone)>),
    /// A row of two lines' height whose first span is drawn at twice the
    /// size (each of its characters takes two columns); the other spans
    /// stand on its baseline.
    Head,
    /// A thin bar across the row, `thick` pixels high before scaling, a
    /// pixel below the row's top: a dim track, the parts laid on it from
    /// the left (each's length in 65,535ths of the track, and its colour),
    /// and a light mark across the row's height at `mark` (the same
    /// scale). The row is three pixels higher than the bar. Its spans are
    /// not drawn.
    Meter { parts: Vec<(u16, [u8; 3])>, mark: Option<u16>, thick: u8 },
    /// A section heading: an accent-marked strip behind the row's spans.
    Section,
    /// A segmented tab strip; `active` index among the row's spans gets the
    /// filled accent pill.
    Tabs { active: usize },
    /// A line of hints; spans in [`Tone::Value`] are drawn as keycaps and
    /// the rest as their labels.
    Keys,
    /// A column break in the cockpit layout; takes no height.
    Break,
}

/// Text at a column of the panel's grid.
#[derive(Debug, Clone, PartialEq)]
pub struct Span {
    pub column: u16,
    pub text: String,
    pub tone: Tone,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub band: Band,
    pub spans: Vec<Span>,
}

/// How a panel is composed on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    /// The original single list (pipeline banner).
    List,
    /// A settings console: vertical navigation rail on the left and a
    /// separate content card on the right.
    Console,
    /// A performance cockpit: columns of separate cards, split on
    /// [`Band::Break`].
    Cockpit,
}

/// A panel: rows of spans on a grid `columns` characters wide (what is
/// past the edge is cut).
#[derive(Debug, Clone, PartialEq)]
pub struct Panel {
    pub columns: u16,
    pub rows: Vec<Row>,
    pub layout: Layout,
}

/// The slider of a settings row in the frosted console: where its knob
/// sits, and the label of its reset button (dimmed while disabled).
#[derive(Debug, Clone, PartialEq)]
pub struct MenuSlider {
    pub mark: u16,
    pub reset: String,
    pub reset_enabled: bool,
}

/// One row of the frosted settings console.
#[derive(Debug, Clone, PartialEq)]
pub struct MenuRow {
    pub label: String,
    pub value: String,
    pub selected: bool,
    /// While a value is being chosen: drawn as a ‹ value › pill.
    pub editing: bool,
    /// Drawn dimmed and non-interactive (feature unavailable for this run).
    pub disabled: bool,
    /// The tinted badge at the right edge (text, tone).
    pub badge: Option<(String, Tone)>,
    pub slider: Option<MenuSlider>,
}

/// One page button of the console's navigation rail.
#[derive(Debug, Clone, PartialEq)]
pub struct MenuNav {
    pub title: String,
    pub number: String,
}

/// The frosted two-column settings console (F10), drawn in the middle of
/// the output with a blurred backdrop.
#[derive(Debug, Clone, PartialEq)]
pub struct MenuView {
    pub page_title: String,
    pub page_subtitle: String,
    /// The selected setting's number and the page's total ("01", "26").
    pub page_position: String,
    pub page_total: String,
    /// How far through the list the cursor is, 0..=1.
    pub progress: f32,
    pub nav: Vec<MenuNav>,
    pub active_page: usize,
    pub rows: Vec<MenuRow>,
    /// The selected setting's description, already wrapped into lines
    /// (`{...}` marks an inline keycap).
    pub about: Vec<String>,
    pub effect_title: String,
    pub effect_status: String,
    pub effect_tone: Tone,
    pub effect_detail: String,
    pub status: String,
    pub status_tone: Tone,
    pub status_right: String,
    /// `(key, label)` pairs of the bottom key bar.
    pub keys: Vec<(String, String)>,
    pub version: String,
    pub total_settings: String,
    /// `(first shown, total)` when the list scrolls past the visible rows.
    pub scroll: Option<(usize, usize)>,
}

/// A coloured dot and two lines of a low-frame statistic.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LowStat {
    pub label: String,
    pub value: String,
    pub dot: [u8; 3],
}

/// A device row with an optional inline bar.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct DeviceRow {
    pub label: String,
    pub value: String,
    /// Fill 0..=1 and colour.
    pub bar: Option<(f32, [u8; 3])>,
    pub amber: bool,
}

/// A memory pool row with its inline bar.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PoolRow {
    pub name: String,
    pub value: String,
    /// Share of the budget 0..=1.
    pub share: f32,
    pub colour: [u8; 3],
}

/// A row of the build section.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct BuildRow {
    pub label: String,
    pub value: String,
    pub dot: [u8; 3],
}

/// The card's memory in use against its target.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct VramInfo {
    pub usage: String,
    pub percent: f32,
    pub used_label: String,
    pub target_label: String,
    pub over: bool,
}

/// Everything the frosted performance card (F9) shows, already formatted.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PerfCard {
    pub full: bool,
    pub version: String,
    pub fps: Option<String>,
    pub generated: Option<String>,
    pub frame_ms: Option<String>,
    pub render: Option<(String, String)>,
    pub graph: Vec<(u8, [u8; 3])>,
    pub lows: Vec<LowStat>,
    pub device: Vec<DeviceRow>,
    pub process: Option<String>,
    pub vram: Option<VramInfo>,
    pub budget: Option<String>,
    pub pools: Vec<PoolRow>,
    pub shared: Option<String>,
    pub build: Vec<BuildRow>,
    /// Whether Neural Rendering is actually producing output this run.
    pub nr_running: bool,
}

/// The frosted pipeline-compilation banner shown at the top of the output.
#[derive(Debug, Clone, PartialEq)]
pub struct ProgressCard {
    pub title: String,
    pub count: String,
    /// Fraction compiled, 0..=1.
    pub progress: f32,
    /// The memory-pressure note shown under the bar, while one applies.
    pub pressure: Option<String>,
    pub version: String,
}

/// Accent of the layer's own top notice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteAccent {
    Brand,
    On,
    Off,
    Info,
}

/// A short frosted notice shown at the top centre (splash, NR running, NR
/// toggle). Matches the F9/F10 frosted-card style.
#[derive(Debug, Clone, PartialEq)]
pub struct NoteCard {
    pub title: String,
    pub detail: String,
    pub tag: String,
    pub accent: NoteAccent,
}

/// What a place holds: a grid panel (an older banner or console), a frosted
/// performance card, a frosted settings console, the frosted compilation
/// banner, or the layer's own top notice.
#[derive(Debug, Clone)]
enum Content {
    Panel(Panel),
    Perf(PerfCard),
    Menu(MenuView),
    Banner(ProgressCard),
    Note(NoteCard),
}

/// A place a panel is drawn at, each with a panel of its own: the middle
/// of the output (the menu's, [`show`]), its top left corner
/// ([`show_in_corner`]) and the middle of its top ([`show_at_top`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    Middle = 0,
    Corner = 1,
    Top = 2,
    BottomLeft = 3,
    TopRight = 4,
}

const PLACES: [Place; 5] = [
    Place::Middle,
    Place::Corner,
    Place::Top,
    Place::BottomLeft,
    Place::TopRight,
];

/// A place's panel: whether it shows, and the panel with its number (one
/// more at each show, over all places).
struct Slot {
    shown: AtomicBool,
    panel: Mutex<Option<(u64, Content)>>,
}

static SLOTS: [Slot; 5] = [const { Slot { shown: AtomicBool::new(false), panel: Mutex::new(None) } }; 5];
/// Whether any panel shows: the one thing the present reads while none does.
static SHOWN: AtomicBool = AtomicBool::new(false);
/// Held while a place's flag and [`SHOWN`] change together, so that one
/// place hiding does not clear [`SHOWN`] while the other is being shown.
static CHANGING: Mutex<()> = Mutex::new(());
static NUMBER: AtomicU64 = AtomicU64::new(0);

fn put(place: Place, content: Content) {
    let slot = &SLOTS[place as usize];
    let number = NUMBER.fetch_add(1, Ordering::Relaxed) + 1;
    *slot.panel.lock().unwrap_or_else(|e| e.into_inner()) = Some((number, content));
    mark_shown(place);
}

fn mark_shown(place: Place) {
    let slot = &SLOTS[place as usize];
    let _changing = CHANGING.lock().unwrap_or_else(|e| e.into_inner());
    slot.shown.store(true, Ordering::Release);
    SHOWN.store(true, Ordering::Release);
}

fn take_away(place: Place) {
    let _changing = CHANGING.lock().unwrap_or_else(|e| e.into_inner());
    SLOTS[place as usize].shown.store(false, Ordering::Release);
    SHOWN.store(SLOTS.iter().any(|s| s.shown.load(Ordering::Acquire)), Ordering::Release);
}

/// Shows `panel` in the middle from the next present on, in place of the
/// one shown there.
pub fn show(panel: Panel) {
    put(Place::Middle, Content::Panel(panel));
}

/// Shows the frosted settings console in the middle from the next present
/// on, in place of whatever shows there.
pub fn show_menu(view: MenuView) {
    put(Place::Middle, Content::Menu(view));
}

/// Shows no panel in the middle from the next present on.
pub fn hide() {
    take_away(Place::Middle);
}

/// Where one of the layer's own notices sits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotePlace {
    Top,
    BottomLeft,
    TopRight,
}

impl NotePlace {
    fn slot(self) -> Place {
        match self {
            NotePlace::Top => Place::Top,
            NotePlace::BottomLeft => Place::BottomLeft,
            NotePlace::TopRight => Place::TopRight,
        }
    }
}

/// Shows the layer's own frosted notice at `place`.
pub fn show_note_at(place: NotePlace, card: NoteCard) {
    put(place.slot(), Content::Note(card));
}

/// Hides the notice at `place` only if it is still a notice (not a progress
/// banner that replaced it).
pub fn hide_note_at(place: NotePlace) {
    let slot = place.slot();
    let is_note = SLOTS[slot as usize]
        .panel
        .lock()
        .map(|panel| matches!(panel.as_ref(), Some((_, Content::Note(_)))))
        .unwrap_or(false);
    if is_note {
        take_away(slot);
    }
}

/// Shows `card` in the top left corner from the next present on, in place
/// of the one shown there.
pub(crate) fn show_in_corner(card: PerfCard) {
    put(Place::Corner, Content::Perf(card));
}

/// Shows no panel in the corner from the next present on.
pub(crate) fn hide_corner() {
    take_away(Place::Corner);
}

/// F9 size relative to the monitor's text scale.
static PANEL_PERCENT: AtomicU32 = AtomicU32::new(85);

/// Resize the F9 panel on its next drawing, within 50% to 300%.
pub fn ask_panel_scale(percent: u32) {
    PANEL_PERCENT.store(percent.clamp(50, 300), Ordering::Relaxed);
}

/// The requested F9 size before fitting the panel to the output.
pub fn panel_scale() -> u32 {
    PANEL_PERCENT.load(Ordering::Relaxed)
}

/// F10 settings menu size in percent of its base layout.
static MENU_PERCENT: AtomicU32 = AtomicU32::new(100);

/// Resize the F10 settings menu, within 50% to 300%.
pub fn ask_menu_scale(percent: u32) {
    MENU_PERCENT.store(percent.clamp(50, 300), Ordering::Relaxed);
}

/// The requested F10 menu size before fitting the panel to the output.
pub fn menu_scale() -> u32 {
    MENU_PERCENT.load(Ordering::Relaxed)
}

/// Font size of the F9/F10 overlays in percent; 0 means automatic, adapted
/// to the output resolution (1.0 at 1080p, about 1.33 at 1440p, 2.0 at 4K).
static FONT_PERCENT: AtomicU32 = AtomicU32::new(0);

/// Sets the F9/F10 font size: 0 for automatic, otherwise 75% to 200%.
pub fn ask_font_size(percent: u32) {
    let value = if percent == 0 { 0 } else { percent.clamp(75, 200) };
    FONT_PERCENT.store(value, Ordering::Relaxed);
}

/// The requested F9/F10 font size; 0 means automatic.
pub fn font_size() -> u32 {
    FONT_PERCENT.load(Ordering::Relaxed)
}

/// Output resolution relative to 1080p: 1 at 1080p, about 1.33 at 1440p
/// and 2 at 4K.
fn resolution_scale(width: u32, height: u32) -> f32 {
    (width as f32 / 1920.0).min(height as f32 / 1080.0).clamp(0.5, 4.0)
}

/// F9's automatic size relative to the original 0.75 baseline: slightly
/// larger (10%) so its default text reads better.
const F9_AUTO_BOOST: f32 = 1.10;
/// F10's automatic layout scale: 10% smaller overall than the original, so
/// the menu takes less of the screen and its default text is a little
/// smaller, still keeping the same proportion at 1080p, 1440p and 4K.
const F10_AUTO_SCALE: f32 = 0.90;

/// The user's font size multiplier (automatic is 1).
fn font_multiplier() -> f32 {
    let percent = font_size();
    if percent == 0 { 1.0 } else { percent as f32 / 100.0 }
}

/// Shows the frosted compilation banner in the middle of the top from the
/// next present on, in place of whatever shows there.
pub(crate) fn show_banner(card: ProgressCard) {
    put(Place::Top, Content::Banner(card));
}

/// Shows a grid `panel` in the middle of the top from the next present on
/// (the baseline progress banner's entry point).
pub(crate) fn show_at_top(panel: Panel) {
    put(Place::Top, Content::Panel(panel));
}

/// The current palette's accent colour (baseline progress bars ask for it).
pub(crate) fn accent_rgb() -> [u8; 3] {
    palette().accent
}

/// Shows no panel at the top from the next present on.
pub(crate) fn hide_top() {
    take_away(Place::Top);
}

/// Whether a panel is to be drawn.
pub(crate) fn shown() -> bool {
    SHOWN.load(Ordering::Acquire)
}

/// A cell of the grid before scaling: the glyph box (12 x 18) in one grid
/// column.
const CELL_W: u32 = 12;
const GLYPH_H: u32 = 18;
/// Rows' heights before scaling, and the panel's margin.
const ROW_H: u32 = 26;
const TITLE_H: u32 = 36;
const RULE_H: u32 = 12;
const MARGIN: u32 = 14;

/// How a panel is drawn: the scale of its pixels, and its spacing before
/// scaling.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Look {
    /// Pixels of the picture for one before scaling; need not be whole.
    scale: f32,
    /// Around the rows, and between the panel's sides and its text.
    margin: u32,
    /// A plain row's height.
    row: u32,
    /// A line around the panel.
    border: bool,
}

impl Look {
    /// The settings menu's, at its chosen scale (fractional scales are
    /// fine: glyphs come from vector masks, not stretched bitmaps).
    fn menu(scale: f32) -> Look {
        Look { scale, margin: MARGIN, row: ROW_H, border: true }
    }

    /// The corner and top banner panels: compact, with a crisp launcher card border.
    fn corner(scale: f32) -> Look {
        Look { scale, margin: 12, row: 22, border: true }
    }

    /// A length before scaling, in the picture's pixels.
    fn px(&self, v: u32) -> u32 {
        (v as f32 * self.scale).round() as u32
    }
}

/// Theme palette for all in-game overlays (F9 performance HUD, F10 settings
/// menu, and pipeline compilation banner). Mirrors the VODKA launcher's CSS
/// design tokens (`launcher/src/theme.css`), defaulting to **Ember** (dark
/// volcanic charcoal & orange) and overridable via `LARP_OVERLAY_THEME`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct OverlayPalette {
    bg: [u8; 3],
    bg_elevated: [u8; 3],
    surface: [u8; 3],
    surface_hover: [u8; 3],
    border: [u8; 3],
    border_strong: [u8; 3],
    fg: [u8; 3],
    fg_muted: [u8; 3],
    fg_subtle: [u8; 3],
    accent: [u8; 3],
    /// Second accent for gradients (titles, bars, chips).
    accent_alt: [u8; 3],
    ok: [u8; 3],
    warn: [u8; 3],
    danger: [u8; 3],
}

fn blend(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    std::array::from_fn(|i| (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * t).round().clamp(0.0, 255.0) as u8)
}

fn parse_hex_rgb(value: &str) -> Option<[u8; 3]> {
    let hex = value.trim().strip_prefix('#').unwrap_or(value.trim());
    if hex.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some([r, g, b])
}

impl OverlayPalette {
    const EMBER: Self = Self {
        bg: [0x05, 0x06, 0x08],
        bg_elevated: [0x0c, 0x0e, 0x12],
        surface: [0x13, 0x16, 0x1c],
        surface_hover: [0x1c, 0x20, 0x29],
        border: [0x24, 0x2a, 0x34],
        border_strong: [0x3d, 0x45, 0x55],
        fg: [0xf5, 0xf6, 0xf8],
        fg_muted: [0x9a, 0xa3, 0xb2],
        fg_subtle: [0x62, 0x6b, 0x7a],
        accent: [0xe1, 0x1b, 0x2d],
        accent_alt: [0xff, 0x8a, 0x3d],
        ok: [0x31, 0xd0, 0x7a],
        warn: [0xff, 0xb0, 0x20],
        danger: [0xff, 0x5c, 0x5c],
    };

    const OBSIDIAN: Self = Self {
        bg: [0x0c, 0x0c, 0x0c],
        bg_elevated: [0x12, 0x12, 0x12],
        surface: [0x18, 0x18, 0x18],
        surface_hover: [0x22, 0x22, 0x22],
        border: [0x26, 0x26, 0x26],
        border_strong: [0x3e, 0x3e, 0x3e],
        fg: [0xf2, 0xf2, 0xf2],
        fg_muted: [0xa3, 0xa3, 0xa3],
        fg_subtle: [0x6e, 0x6e, 0x6e],
        accent: [0xf5, 0xf5, 0xf5],
        accent_alt: [0xf5, 0xf5, 0xf5],
        ok: [0x7f, 0xa6, 0x8a],
        warn: [0xbf, 0xa0, 0x6c],
        danger: [0xbf, 0x75, 0x75],
    };

    const PAPER: Self = Self {
        bg: [0xf7, 0xf6, 0xf3],
        bg_elevated: [0xfd, 0xfd, 0xfc],
        surface: [0xef, 0xed, 0xe8],
        surface_hover: [0xe5, 0xe2, 0xdb],
        border: [0xde, 0xdb, 0xd4],
        border_strong: [0xb5, 0xb0, 0xa6],
        fg: [0x14, 0x14, 0x13],
        fg_muted: [0x52, 0x50, 0x4c],
        fg_subtle: [0x82, 0x7f, 0x78],
        accent: [0x14, 0x14, 0x13],
        accent_alt: [0x14, 0x14, 0x13],
        ok: [0x3f, 0x6b, 0x4b],
        warn: [0x8f, 0x6c, 0x2e],
        danger: [0x94, 0x3d, 0x3d],
    };

    const ZINC: Self = Self {
        bg: [0x18, 0x18, 0x1b],
        bg_elevated: [0x1f, 0x1f, 0x23],
        surface: [0x27, 0x27, 0x2c],
        surface_hover: [0x31, 0x31, 0x38],
        border: [0x32, 0x32, 0x3a],
        border_strong: [0x4d, 0x4d, 0x59],
        fg: [0xf4, 0xf4, 0xf6],
        fg_muted: [0xa1, 0xa1, 0xaa],
        fg_subtle: [0x71, 0x71, 0x7a],
        accent: [0xf4, 0xf4, 0xf6],
        accent_alt: [0xf4, 0xf4, 0xf6],
        ok: [0x7e, 0xa6, 0x8d],
        warn: [0xc2, 0xa4, 0x6e],
        danger: [0xc2, 0x78, 0x7c],
    };

    const CHALK: Self = Self {
        bg: [0xe6, 0xe6, 0xe4],
        bg_elevated: [0xf0, 0xf0, 0xee],
        surface: [0xdc, 0xdc, 0xd9],
        surface_hover: [0xd0, 0xd0, 0xcc],
        border: [0xc4, 0xc4, 0xc0],
        border_strong: [0x92, 0x92, 0x8d],
        fg: [0x17, 0x17, 0x17],
        fg_muted: [0x4a, 0x4a, 0x48],
        fg_subtle: [0x72, 0x72, 0x6f],
        accent: [0x1a, 0x1a, 0x1a],
        accent_alt: [0x1a, 0x1a, 0x1a],
        ok: [0x38, 0x61, 0x44],
        warn: [0x87, 0x64, 0x28],
        danger: [0x8c, 0x38, 0x38],
    };

    const INK: Self = Self {
        bg: [0x00, 0x00, 0x00],
        bg_elevated: [0x08, 0x08, 0x08],
        surface: [0x11, 0x11, 0x11],
        surface_hover: [0x1d, 0x1d, 0x1d],
        border: [0x2c, 0x2c, 0x2c],
        border_strong: [0x68, 0x68, 0x68],
        fg: [0xff, 0xff, 0xff],
        fg_muted: [0xc2, 0xc2, 0xc2],
        fg_subtle: [0x80, 0x80, 0x80],
        accent: [0xff, 0xff, 0xff],
        accent_alt: [0xff, 0xff, 0xff],
        ok: [0xff, 0xff, 0xff],
        warn: [0xb8, 0xb8, 0xb8],
        danger: [0xff, 0xff, 0xff],
    };

    /// VDL-FSR's own look: deep space navy with cyan → violet aurora accents.
    /// Deliberately unlike the upstream VODKA overlay.
    const AURORA: Self = Self {
        bg: [0x06, 0x0a, 0x14],
        bg_elevated: [0x0b, 0x13, 0x25],
        surface: [0x12, 0x1d, 0x36],
        surface_hover: [0x1c, 0x2d, 0x52],
        border: [0x26, 0x3a, 0x62],
        border_strong: [0x44, 0x66, 0xa8],
        fg: [0xff, 0xff, 0xff],
        fg_muted: [0xb5, 0xc8, 0xe8],
        fg_subtle: [0x81, 0x99, 0xc2],
        accent: [0x36, 0xdd, 0xf6],
        accent_alt: [0x8a, 0x6c, 0xff],
        ok: [0x4a, 0xec, 0xb4],
        warn: [0xff, 0xcf, 0x66],
        danger: [0xff, 0x7b, 0x98],
    };

    fn from_preset(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "aurora" => Some(Self::AURORA),
            "ember" => Some(Self::EMBER),
            "obsidian" => Some(Self::OBSIDIAN),
            "paper" => Some(Self::PAPER),
            "zinc" => Some(Self::ZINC),
            "chalk" => Some(Self::CHALK),
            "ink" => Some(Self::INK),
            _ => None,
        }
    }

    fn parse(spec: &str) -> Self {
        let mut p = Self::AURORA;
        for part in spec.split(';').map(str::trim).filter(|s| !s.is_empty()) {
            if let Some((key, val)) = part.split_once('=') {
                if key.eq_ignore_ascii_case("preset") {
                    if let Some(preset) = Self::from_preset(val) {
                        p = preset;
                    }
                    continue;
                }
                let Some(rgb) = parse_hex_rgb(val) else { continue };
                match key.trim().to_ascii_lowercase().as_str() {
                    "bg" => p.bg = rgb,
                    "bg-elevated" => p.bg_elevated = rgb,
                    "surface" => p.surface = rgb,
                    "surface-hover" => p.surface_hover = rgb,
                    "border" => p.border = rgb,
                    "border-strong" => p.border_strong = rgb,
                    "fg" => p.fg = rgb,
                    "fg-muted" => p.fg_muted = rgb,
                    "fg-subtle" => p.fg_subtle = rgb,
                    "accent" => p.accent = rgb,
                    "accent-alt" => p.accent_alt = rgb,
                    "ok" => p.ok = rgb,
                    "warn" => p.warn = rgb,
                    "danger" => p.danger = rgb,
                    _ => {}
                }
            } else if let Some(preset) = Self::from_preset(part) {
                p = preset;
            }
        }
        p
    }

    fn text(&self) -> [u8; 3] {
        blend(self.fg, self.fg_muted, 0.08)
    }
}

fn palette() -> &'static OverlayPalette {
    static PALETTE: OnceLock<OverlayPalette> = OnceLock::new();
    PALETTE.get_or_init(|| {
        std::env::var("LARP_OVERLAY_THEME")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .map(|s| OverlayPalette::parse(&s))
            .unwrap_or(OverlayPalette::AURORA)
    })
}

pub(crate) fn ok_rgb() -> [u8; 3] {
    palette().ok
}

pub(crate) fn free_rgb() -> [u8; 3] {
    palette().border_strong
}

pub(crate) fn other_rgb() -> [u8; 3] {
    palette().fg_subtle
}

pub(crate) fn unnamed_rgb() -> [u8; 3] {
    palette().surface_hover
}

fn tone(t: Tone) -> [u8; 3] {
    let p = palette();
    match t {
        Tone::Heading => p.fg,
        Tone::Text => p.text(),
        Tone::Dim => p.fg_muted,
        Tone::Value => p.accent,
        Tone::Fixed => p.warn,
        Tone::Now => p.ok,
        Tone::Later => p.warn,
        Tone::Rgb(colour) => colour,
    }
}

/// Geometry of the composed layouts, before scaling.
pub(crate) const CONSOLE_SIDEBAR_W: u32 = 148;
const CONSOLE_GAP: u32 = 8;
const CONSOLE_PAD: u32 = 8;
const COCKPIT_PAD: u32 = 6;
const COCKPIT_GAP: u32 = 8;

fn row_height_for(layout: Layout, band: &Band, look: &Look) -> u32 {
    match layout {
        Layout::Console => match band {
            // The console takes these two rows out of the rail.
            Band::Title | Band::Tabs { .. } | Band::Break => 0,
            Band::Rule => 8,
            Band::Section => 22,
            Band::Keys => 26,
            Band::Selected | Band::Slider { selected: true, .. } => 30,
            Band::Bars(_) | Band::Head => 2 * look.row,
            Band::Meter { thick, .. } => u32::from(*thick) + 3,
            Band::Plain | Band::Slider { selected: false, .. } => 22,
        },
        Layout::List | Layout::Cockpit => match band {
            Band::Title => TITLE_H,
            Band::Rule => RULE_H,
            Band::Bars(_) | Band::Head => 2 * look.row,
            Band::Meter { thick, .. } => u32::from(*thick) + 3,
            Band::Tabs { .. } => look.row + 6,
            Band::Section | Band::Keys => look.row,
            Band::Break => 0,
            Band::Plain | Band::Selected | Band::Slider { .. } => look.row,
        },
    }
}

fn first_top(rows: &[Row], look: &Look) -> u32 {
    if rows.first().is_some_and(|r| r.band == Band::Title) { 1 } else { look.margin }
}

fn grid_size(columns: u16, rows: &[Row], layout: Layout, look: &Look) -> (u32, u32) {
    let width = 2 * look.margin + u32::from(columns) * CELL_W;
    let height = first_top(rows, look)
        + look.margin
        + rows.iter().map(|r| row_height_for(layout, &r.band, look)).sum::<u32>();
    (width, height)
}

fn console_content(panel: &Panel) -> Vec<Row> {
    panel
        .rows
        .iter()
        .filter(|r| !matches!(r.band, Band::Title | Band::Tabs { .. } | Band::Break))
        .cloned()
        .collect()
}

fn cockpit_columns(panel: &Panel) -> Vec<Vec<Row>> {
    let mut columns = vec![Vec::new()];
    for row in &panel.rows {
        if row.band == Band::Break {
            columns.push(Vec::new());
        } else {
            columns.last_mut().expect("one column").push(row.clone());
        }
    }
    columns.retain(|c| !c.is_empty());
    if columns.is_empty() {
        columns.push(Vec::new());
    }
    columns
}

/// The panel's size in pixels before scaling.
fn size(panel: &Panel, look: &Look) -> (u32, u32) {
    match panel.layout {
        Layout::List => grid_size(panel.columns, &panel.rows, Layout::List, look),
        Layout::Console => {
            let content = console_content(panel);
            let (cw, ch) = grid_size(panel.columns, &content, Layout::Console, look);
            (
                2 * CONSOLE_PAD + CONSOLE_SIDEBAR_W + CONSOLE_GAP + cw,
                2 * CONSOLE_PAD + ch,
            )
        }
        Layout::Cockpit => {
            let columns = cockpit_columns(panel);
            let mut width = 0;
            let mut height = 0;
            for column in &columns {
                let (cw, ch) = grid_size(panel.columns, column, Layout::List, look);
                width += cw;
                height = height.max(ch);
            }
            let gaps = columns.len().saturating_sub(1) as u32 * COCKPIT_GAP;
            (2 * COCKPIT_PAD + width + gaps, 2 * COCKPIT_PAD + height)
        }
    }
}

/// The menu's scale from its size setting, shrunk in sixteenths until the
/// panel fits the output; 0 if it does not fit even at 50%.
fn scale(panel: &Panel, width: u32, height: u32) -> f32 {
    let fits = |s: f32| {
        let look = Look::menu(s);
        let (w, h) = size(panel, &look);
        look.px(w) <= width && look.px(h) <= height
    };
    let mut s = (menu_scale() as f32 / 100.0).clamp(0.5, 3.0);
    while s > 0.5 && !fits(s) {
        s = (s - 1.0 / 16.0).max(0.5);
    }
    if fits(s) { s } else { 0.0 }
}

/// The frosted console's scale from its size setting, shrunk in sixteenths
/// until it fits the output; `None` if it does not fit even at 50%.
fn menu_scale_for(width: u32, height: u32) -> Option<f32> {
    let fits = |s: f32| {
        (cards::MENU_W * s).round() <= width as f32 && (cards::MENU_H * s).round() <= height as f32
    };
    let mut s = ((menu_scale() as f32 / 100.0).clamp(0.5, 3.0)
        * resolution_scale(width, height)
        * font_multiplier()
        * F10_AUTO_SCALE)
    .clamp(0.5, 4.0);
    while s > 0.5 && !fits(s) {
        s = (s - 1.0 / 16.0).max(0.5);
    }
    fits(s).then_some(s)
}

/// The pointer's fractional column on the settings slider row. During a
/// drag keep tracking horizontally even if the pointer leaves the row.
/// The cursor is normalized to the client area, which may stretch the output.
pub fn menu_slider_column(output: (u32, u32), cursor: [f32; 2], dragging: bool) -> Option<f32> {
    let slot = &SLOTS[Place::Middle as usize];
    if !slot.shown.load(Ordering::Acquire) {
        return None;
    }
    let guard = slot.panel.lock().unwrap_or_else(|e| e.into_inner());
    match &guard.as_ref()?.1 {
        Content::Menu(view) => {
            let s = menu_scale_for(output.0, output.1)?;
            let phys_w = (cards::MENU_W * s).round();
            let phys_h = (cards::MENU_H * s).round();
            let lx = (cursor[0] * output.0 as f32 - (output.0 as f32 - phys_w) / 2.0) / s;
            let ly = (cursor[1] * output.1 as f32 - (output.1 as f32 - phys_h) / 2.0) / s;
            cards::slider_column_at(view, lx, ly, dragging)
        }
        Content::Panel(panel) => slider_column(panel, output, cursor, dragging),
        Content::Perf(_) | Content::Banner(_) | Content::Note(_) => None,
    }
}

fn slider_column(panel: &Panel, (width, height): (u32, u32), [x, y]: [f32; 2], dragging: bool) -> Option<f32> {
    let s = scale(panel, width, height);
    if s == 0.0 {
        return None;
    }
    let look = Look::menu(s);
    let (w, h) = size(panel, &look);
    let local = |v: f32, output: u32, extent: u32| {
        (v * output as f32 - (output as f32 - extent as f32 * s) / 2.0) / s
    };
    if panel.layout == Layout::Console {
        let content = console_content(panel);
        let origin_x = CONSOLE_PAD + CONSOLE_SIDEBAR_W + CONSOLE_GAP;
        let origin_y = CONSOLE_PAD;
        let lx = local(x, width, w) - origin_x as f32;
        let ly = local(y, height, h) - origin_y as f32;
        let mut at = first_top(&content, &look);
        for row in &content {
            let bottom = at + row_height_for(Layout::Console, &row.band, &look);
            if matches!(row.band, Band::Slider { .. }) && (dragging || (at as f32..bottom as f32).contains(&ly)) {
                return Some((lx - look.margin as f32) / CELL_W as f32);
            }
            at = bottom;
        }
        return None;
    }
    let ly = local(y, height, h);
    let mut at = first_top(&panel.rows, &look);
    for row in &panel.rows {
        if row.band == Band::Break {
            continue;
        }
        let bottom = at + row_height_for(panel.layout, &row.band, &look);
        if matches!(row.band, Band::Slider { .. }) && (dragging || (at as f32..bottom as f32).contains(&ly)) {
            return Some((local(x, width, w) - look.margin as f32) / CELL_W as f32);
        }
        at = bottom;
    }
    None
}

/// A panel drawn: `width` x `height` pixels, RGB, rows top to bottom. The
/// optional alpha channel (straight alpha, one byte a pixel) is present on
/// the frosted panels; without it the picture is opaque.
pub(crate) struct Picture {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) pixels: Vec<[u8; 3]>,
    pub(crate) alpha: Option<Vec<u8>>,
}

/// Draws `panel` as `look` has it. An edge is its place before scaling
/// times the look's scale, rounded to a pixel. A glyph's pixels are laid
/// over the picture by how much of each of the picture's they cover, so
/// text keeps its shape at a scale that is not whole; at a whole scale
/// every pixel is covered wholly or not at all.
/// Fills an axis-aligned rectangle, clamped to the picture.
fn fill(
    pixels: &mut [[u8; 3]],
    width: u32,
    height: u32,
    x0: u32,
    y0: u32,
    x1: u32,
    y1: u32,
    colour: [u8; 3],
) {
    let (x0, x1) = (x0.min(width), x1.min(width));
    for y in y0..y1.min(height) {
        let row = (y * width) as usize;
        if x0 < x1 {
            pixels[row + x0 as usize..row + x1 as usize].fill(colour);
        }
    }
}

/// Fills a rectangle with a vertical gradient from `top` to `bottom`.
fn vgrad(
    pixels: &mut [[u8; 3]],
    width: u32,
    height: u32,
    x0: u32,
    y0: u32,
    x1: u32,
    y1: u32,
    top: [u8; 3],
    bottom: [u8; 3],
) {
    let (x0, x1) = (x0.min(width), x1.min(width));
    let y1 = y1.min(height);
    if y0 >= y1 || x0 >= x1 {
        return;
    }
    let span = (y1 - y0).max(1);
    for y in y0..y1 {
        let t = (y - y0) as f32 / span as f32;
        let row = (y * width) as usize;
        pixels[row + x0 as usize..row + x1 as usize].fill(blend(top, bottom, t));
    }
}

/// Fills a rectangle with a horizontal gradient from `left` to `right`.
fn hgrad(
    pixels: &mut [[u8; 3]],
    width: u32,
    height: u32,
    x0: u32,
    y0: u32,
    x1: u32,
    y1: u32,
    left: [u8; 3],
    right: [u8; 3],
) {
    let (x0, x1) = (x0.min(width), x1.min(width));
    let y1 = y1.min(height);
    if y0 >= y1 || x0 >= x1 {
        return;
    }
    let span = (x1 - x0).max(1);
    for y in y0..y1 {
        let row = (y * width) as usize;
        for x in x0..x1 {
            let t = (x - x0) as f32 / span as f32;
            pixels[row + x as usize] = blend(left, right, t);
        }
    }
}

/// Fills a rectangle with 45° cut corners of `cut` pixels.
fn chamfer(
    pixels: &mut [[u8; 3]],
    width: u32,
    height: u32,
    x0: u32,
    y0: u32,
    x1: u32,
    y1: u32,
    cut: u32,
    colour: [u8; 3],
) {
    let (x0, x1) = (x0.min(width), x1.min(width));
    let (y0, y1) = (y0.min(height), y1.min(height));
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    for y in y0..y1 {
        let dy = (y - y0).min(y1 - 1 - y);
        let inset = cut.saturating_sub(dy);
        let a = x0 + inset;
        let b = x1.saturating_sub(inset);
        if a < b {
            let row = (y * width) as usize;
            pixels[row + a as usize..row + b as usize].fill(colour);
        }
    }
}

fn raster(panel: &Panel, look: Look) -> Picture {
    match panel.layout {
        Layout::List => raster_grid(&panel.rows, panel.columns, Layout::List, look),
        Layout::Console => raster_console(panel, look),
        Layout::Cockpit => raster_cockpit(panel, look),
    }
}

/// The F9 performance panel without its text, graph bars or meter fills:
/// everything that stays translucent when it is blended over the game.
fn f9_backdrop(panel: &Panel) -> Panel {
    let rows = panel
        .rows
        .iter()
        .map(|row| {
            let band = match &row.band {
                Band::Bars(_) => Band::Bars(Vec::new()),
                Band::Meter { thick, .. } => Band::Meter {
                    parts: Vec::new(),
                    mark: None,
                    thick: *thick,
                },
                other => other.clone(),
            };
            Row {
                band,
                spans: Vec::new(),
            }
        })
        .collect();
    Panel {
        columns: panel.columns,
        rows,
        layout: panel.layout,
    }
}

/// The F9 panel's background opacity and the colour difference (0..255)
/// at which a pixel is treated as foreground (text, graph bars, meters).
const F9_BG_ALPHA: f32 = 0.76;
const F9_FULL_DIFF: f32 = 115.0;

fn f9_alpha(foreground: [u8; 3], backdrop: [u8; 3]) -> u8 {
    let diff = (0..3)
        .map(|i| u8::from(foreground[i].abs_diff(backdrop[i])))
        .max()
        .unwrap_or(0);
    let t = (f32::from(diff) / F9_FULL_DIFF).clamp(0.0, 1.0);
    ((F9_BG_ALPHA + (1.0 - F9_BG_ALPHA) * t) * 255.0).round().clamp(0.0, 255.0) as u8
}

fn raster_grid(rows: &[Row], columns: u16, layout: Layout, look: Look) -> Picture {
    raster_grid_with_height(rows, columns, layout, look, 0)
}

/// As [`raster_grid`], with the picture at least `min_height` tall (rows
/// still laid out from the top): lets cockpit cards share one height.
fn raster_grid_with_height(rows: &[Row], columns: u16, layout: Layout, look: Look, min_height: u32) -> Picture {
    let p = palette();
    let (w, h0) = grid_size(columns, rows, layout, &look);
    let h = h0.max(min_height);
    let px = |v: u32| look.px(v);
    let (width, height) = (px(w).max(1), px(h).max(1));
    let one = px(1).max(1);
    let mut pixels = vec![p.bg; (width * height) as usize];
    vgrad(&mut pixels, width, height, 0, 0, width, height, p.bg_elevated, p.bg);
    if look.border {
        fill(&mut pixels, width, height, 0, 0, width, one, p.border);
        fill(&mut pixels, width, height, 0, height - one, width, height, p.border);
        fill(&mut pixels, width, height, 0, 0, one, height, p.border);
        fill(&mut pixels, width, height, width - one, 0, width, height, p.border);
    }
    let mut y = first_top(rows, &look);
    // Text, drawn once the bands are down: column, top before scaling, the
    // glyphs' size (1, or 2 for a head row's first span), text, colour.
    let mut texts: Vec<(u32, u32, u32, &str, [u8; 3])> = Vec::new();
    for row in rows {
        let rh = row_height_for(layout, &row.band, &look);
        let (y0, y1) = (px(y), px(y + rh));
        match &row.band {
            Band::Title => {
                // Elevated glass app bar with an aurora underline.
                vgrad(&mut pixels, width, height, one, y0, width - one, y1, p.surface, p.bg_elevated);
                let line = px(2).max(one);
                hgrad(
                    &mut pixels,
                    width,
                    height,
                    one,
                    y1.saturating_sub(line),
                    width - one,
                    y1,
                    p.accent,
                    p.accent_alt,
                );
                let bar = px(look.margin / 2).max(one);
                let bar_w = px(4).max(one);
                vgrad(
                    &mut pixels,
                    width,
                    height,
                    bar,
                    y0 + px(7),
                    bar + bar_w,
                    y1.saturating_sub(px(9)),
                    p.accent,
                    p.accent_alt,
                );
            }
            Band::Selected | Band::Slider { selected: true, .. } => {
                let left = px(look.margin / 2);
                let right = width.saturating_sub(left);
                let top = y0 + px(3);
                let bottom = y1.saturating_sub(px(3));
                let cut = px(5).max(1);
                let border = px(1).max(1);
                chamfer(
                    &mut pixels,
                    width,
                    height,
                    left,
                    top,
                    right,
                    bottom,
                    cut,
                    blend(p.border, p.accent, 0.60),
                );
                chamfer(
                    &mut pixels,
                    width,
                    height,
                    left + border,
                    top + border,
                    right.saturating_sub(border),
                    bottom.saturating_sub(border),
                    cut.saturating_sub(border).max(1),
                    blend(p.surface, p.accent, 0.20),
                );
                let bar_x = left + border + px(2);
                let bar_w = px(4).max(1);
                vgrad(
                    &mut pixels,
                    width,
                    height,
                    bar_x,
                    top + px(3),
                    bar_x + bar_w,
                    bottom.saturating_sub(px(3)),
                    p.accent,
                    p.accent_alt,
                );
            }
            Band::Section => {
                let left = px(look.margin);
                let right = width.saturating_sub(left);
                let top = y0 + px(2);
                let bottom = y1.saturating_sub(px(2));
                let cut = px(3).max(1);
                chamfer(
                    &mut pixels,
                    width,
                    height,
                    left,
                    top,
                    right,
                    bottom,
                    cut,
                    blend(p.bg_elevated, p.accent, 0.10),
                );
                let bar_w = px(4).max(1);
                vgrad(&mut pixels, width, height, left, top, left + bar_w, bottom, p.accent, p.accent_alt);
            }
            Band::Tabs { active } => {
                let (top, bottom) = (y0 + px(4), y1.saturating_sub(px(4)));
                let cut = px(4).max(1);
                for (i, span) in row.spans.iter().enumerate() {
                    if span.text.is_empty() {
                        continue;
                    }
                    let len = span.text.chars().count() as u32;
                    let x0 = px(look.margin + u32::from(span.column) * CELL_W + 2);
                    let x1 = px(look.margin + (u32::from(span.column) + len) * CELL_W - 2);
                    let outer = if i == *active { blend(p.border, p.accent, 0.65) } else { p.border };
                    chamfer(&mut pixels, width, height, x0, top, x1, bottom, cut, outer);
                    let border = px(1).max(1);
                    let inner = if i == *active { blend(p.surface, p.accent, 0.26) } else { p.bg_elevated };
                    chamfer(
                        &mut pixels,
                        width,
                        height,
                        x0 + border,
                        top + border,
                        x1.saturating_sub(border),
                        bottom.saturating_sub(border),
                        cut.saturating_sub(border).max(1),
                        inner,
                    );
                    if i == *active {
                        let line = px(2).max(one);
                        hgrad(
                            &mut pixels,
                            width,
                            height,
                            x0 + border + px(3),
                            bottom.saturating_sub(line + border),
                            x1.saturating_sub(border + px(3)),
                            bottom.saturating_sub(border),
                            p.accent,
                            p.accent_alt,
                        );
                    }
                }
            }
            Band::Keys => {
                let (top, bottom) = (y0 + px(4), y1.saturating_sub(px(4)));
                let cut = px(3).max(1);
                let border = px(1).max(1);
                for span in &row.spans {
                    if !matches!(span.tone, Tone::Value) || span.text.is_empty() {
                        continue;
                    }
                    let len = span.text.chars().count() as u32;
                    let x0 = px(look.margin + u32::from(span.column) * CELL_W);
                    let x1 = px(look.margin + (u32::from(span.column) + len) * CELL_W);
                    chamfer(&mut pixels, width, height, x0, top, x1, bottom, cut, p.border_strong);
                    chamfer(
                        &mut pixels,
                        width,
                        height,
                        x0 + border,
                        top + border,
                        x1.saturating_sub(border),
                        bottom.saturating_sub(border),
                        cut.saturating_sub(border).max(1),
                        p.surface_hover,
                    );
                    hgrad(
                        &mut pixels,
                        width,
                        height,
                        x0 + border,
                        bottom.saturating_sub(border + one),
                        x1.saturating_sub(border),
                        bottom.saturating_sub(border),
                        blend(p.accent, p.surface_hover, 0.35),
                        blend(p.accent_alt, p.surface_hover, 0.35),
                    );
                }
            }
            Band::Rule => {
                let line = px(y + rh / 2);
                let left = px(look.margin);
                let right = width.saturating_sub(left);
                fill(
                    &mut pixels,
                    width,
                    height,
                    left,
                    line,
                    right,
                    line + one,
                    blend(p.border, p.surface, 0.35),
                );
                let dash = (right.saturating_sub(left)).min(px(36).max(one * 4));
                hgrad(&mut pixels, width, height, left, line, left + dash, line + one, p.accent, p.accent_alt);
            }
            Band::Head => {
                let left = px(look.margin / 2);
                let right = width.saturating_sub(left);
                let top = y0 + px(3);
                let bottom = y1.saturating_sub(px(3));
                let cut = px(6).max(1);
                let border = px(1).max(1);
                chamfer(
                    &mut pixels,
                    width,
                    height,
                    left,
                    top,
                    right,
                    bottom,
                    cut,
                    blend(p.border, p.accent, 0.50),
                );
                vgrad(
                    &mut pixels,
                    width,
                    height,
                    left + border,
                    top + border,
                    right.saturating_sub(border),
                    bottom.saturating_sub(border),
                    blend(p.bg_elevated, p.accent, 0.12),
                    blend(p.bg_elevated, p.accent_alt, 0.08),
                );
                let bar_x = left + border + px(3);
                let bar_w = px(4).max(1);
                vgrad(
                    &mut pixels,
                    width,
                    height,
                    bar_x,
                    top + px(4),
                    bar_x + bar_w,
                    bottom.saturating_sub(px(4)),
                    p.accent,
                    p.accent_alt,
                );
            }
            Band::Bars(bars) => {
                // A card with a baseline, and the bars standing on it in slots
                // of three (two of bar, one of gap) before scaling.
                let (left, right) = (look.margin, w - look.margin);
                let base = y + rh - 1;
                let (card_left, card_right) = (px(left), px(right));
                let top = y0 + px(2);
                let bottom = px(base);
                if bottom > top && card_right > card_left {
                    fill(&mut pixels, width, height, card_left, top, card_right, bottom, p.bg_elevated);
                }
                fill(
                    &mut pixels,
                    width,
                    height,
                    card_left,
                    bottom.saturating_sub(one),
                    card_right,
                    bottom,
                    blend(p.border, p.accent, 0.28),
                );
                let shown = bars.len().min(((right - left) / 3) as usize);
                let mut x = right - shown as u32 * 3;
                for &(tall, tone_of) in &bars[bars.len() - shown..] {
                    let bar = (u32::from(tall) * (rh - 2) / 255).max(u32::from(tall > 0));
                    let colour = tone(tone_of);
                    vgrad(
                        &mut pixels,
                        width,
                        height,
                        px(x),
                        px(base - bar).max(top),
                        px(x + 2),
                        px(base),
                        blend(colour, p.fg, 0.35),
                        colour,
                    );
                    x += 3;
                }
                y += rh;
                continue;
            }
            Band::Meter { parts, mark, thick } => {
                let (left, right) = (px(look.margin), px(w - look.margin));
                let (top, bottom) = (px(y + 1), px(y + 1 + u32::from(*thick)));
                let bottom = bottom.max(top + 1);
                fill(&mut pixels, width, height, left, top, right, bottom, p.surface);
                fill(
                    &mut pixels,
                    width,
                    height,
                    left,
                    top,
                    right,
                    top + one.min(bottom - top),
                    p.border,
                );
                let along = |at: u64| left + (at * u64::from(right - left) / u64::from(u16::MAX)) as u32;
                let mut at = 0u64;
                for &(len, colour) in parts {
                    let next = (at + u64::from(len)).min(u64::from(u16::MAX));
                    vgrad(
                        &mut pixels,
                        width,
                        height,
                        along(at),
                        top,
                        along(next),
                        bottom,
                        blend(colour, p.fg, 0.28),
                        colour,
                    );
                    at = next;
                }
                if let Some(mark) = mark {
                    let mark_w = px(2).max(one);
                    let x = along(u64::from(*mark)).min(right.saturating_sub(mark_w));
                    fill(&mut pixels, width, height, x, y0, x + mark_w, y1, p.fg);
                }
                y += rh;
                continue;
            }
            Band::Plain | Band::Slider { selected: false, .. } | Band::Break => {}
        }
        if layout == Layout::Console && matches!(row.band, Band::Plain | Band::Selected) {
            for span in &row.spans {
                if !matches!(span.tone, Tone::Value) || span.text.is_empty() {
                    continue;
                }
                let len = span.text.chars().count() as u32;
                let x0 = px(look.margin + u32::from(span.column) * CELL_W).saturating_sub(px(3));
                let x1 = px(look.margin + (u32::from(span.column) + len) * CELL_W).saturating_add(px(3));
                let top = y0 + px(6);
                let bottom = y1.saturating_sub(px(6));
                let cut = px(4).max(1);
                let border = px(1).max(1);
                chamfer(
                    &mut pixels,
                    width,
                    height,
                    x0,
                    top,
                    x1,
                    bottom,
                    cut,
                    blend(p.border, p.accent, 0.50),
                );
                chamfer(
                    &mut pixels,
                    width,
                    height,
                    x0 + border,
                    top + border,
                    x1.saturating_sub(border),
                    bottom.saturating_sub(border),
                    cut.saturating_sub(border).max(1),
                    blend(p.surface, p.accent, 0.24),
                );
            }
        }
        if let Band::Slider { start, end, mark, .. } = row.band {
            let edge = |col| px(look.margin + u32::from(col) * CELL_W);
            let (left, right) = (edge(start), edge(end));
            let mid = y + rh / 2;
            let (track_top, track_bottom) = (px(mid - 2), px(mid + 2));
            fill(&mut pixels, width, height, left, track_top, right, track_bottom, p.surface);
            let x = left + (u64::from(right.saturating_sub(left)) * u64::from(mark) / u64::from(u16::MAX)) as u32;
            hgrad(&mut pixels, width, height, left, track_top, x, track_bottom, p.accent, p.accent_alt);
            let knob = px(4).max(one);
            fill(
                &mut pixels,
                width,
                height,
                x.saturating_sub(knob),
                px(mid - 9),
                x + knob,
                px(mid + 9),
                p.fg,
            );
            let cap = one;
            fill(
                &mut pixels,
                width,
                height,
                x.saturating_sub(knob),
                px(mid - 9),
                x + knob,
                px(mid - 9) + cap,
                p.accent,
            );
        }
        // Glyphs sit in the middle of their row. In a head row the first
        // span's are twice the size and the others stand on its baseline (a
        // glyph's is 14 of its 18 rows down).
        let head = row.band == Band::Head;
        let first = y + rh.saturating_sub(GLYPH_H * if head { 2 } else { 1 }) / 2;
        for (n, span) in row.spans.iter().enumerate() {
            let (big, at) = match (head, n) {
                (true, 0) => (2, first),
                (true, _) => (1, first + 14),
                (false, _) => (1, first),
            };
            texts.push((u32::from(span.column), at, big, span.text.as_str(), tone(span.tone)));
        }
        y += rh;
    }
    if look.border {
        let stripe = px(3).max(1);
        hgrad(
            &mut pixels,
            width,
            height,
            one,
            one,
            width.saturating_sub(one),
            (one + stripe).min(height),
            p.accent,
            p.accent_alt,
        );
    }
    for (column, top, big, text, colour) in texts {
        for (i, c) in text.chars().enumerate() {
            let column = column + i as u32 * big;
            if column + big > u32::from(columns) {
                break;
            }
            if c == ' ' {
                continue;
            }
            let left = look.margin + column * CELL_W;
            let (x0, y0) = (px(left), px(top));
            let mask = font::glyph_mask(c, big);
            stamp_glyph(&mut pixels, width, height, x0, y0, &mask, look.scale, colour);
        }
    }
    Picture {
        width,
        height,
        pixels,
        alpha: None,
    }
}

/// Stamps a cached glyph mask at `(x0, y0)` scaled to `scale` picture
/// pixels per logical pixel. Each picture pixel averages the mask's
/// subpixels it covers, so text stays sharp at fractional and whole scales.
#[allow(clippy::too_many_arguments)]
fn stamp_glyph(
    pixels: &mut [[u8; 3]],
    width: u32,
    height: u32,
    x0: u32,
    y0: u32,
    mask: &font::GlyphMask,
    scale: f32,
    colour: [u8; 3],
) {
    let sup = font::SUPERSAMPLE as f32;
    let box_w = ((mask.width as f32 / sup) * scale).ceil() as u32;
    let box_h = ((mask.height as f32 / sup) * scale).ceil() as u32;
    let sub_per_dst = sup / scale;
    for dy in 0..box_h {
        let y = y0 + dy;
        if y >= height {
            break;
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
            if x >= width {
                break;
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
                let at = (y * width + x) as usize;
                let under = pixels[at];
                pixels[at] = std::array::from_fn(|n| {
                    (f32::from(under[n]) + (f32::from(colour[n]) - f32::from(under[n])) * cover).round() as u8
                });
            }
        }
    }
}

/// Stamps `text` at `(x0, y0)` in picture pixels: each character covers
/// `CELL_W * big * scale` pixels across, all centered in their cells.
#[allow(clippy::too_many_arguments)]
fn draw_text_px(
    pixels: &mut [[u8; 3]],
    width: u32,
    height: u32,
    x0: u32,
    y0: u32,
    text: &str,
    colour: [u8; 3],
    scale: f32,
    big: u32,
) {
    let advance = (CELL_W as f32 * big as f32 * scale).round() as u32;
    let mut x = x0;
    for c in text.chars() {
        if x >= width {
            break;
        }
        if c != ' ' {
            let mask = font::glyph_mask(c, big);
            stamp_glyph(pixels, width, height, x, y0, &mask, scale, colour);
        }
        x += advance;
    }
}

/// Draws a `thickness`-pixel outline around a chamfered rectangle.
#[allow(clippy::too_many_arguments)]
fn chamfer_ring(
    pixels: &mut [[u8; 3]],
    width: u32,
    height: u32,
    x0: u32,
    y0: u32,
    x1: u32,
    y1: u32,
    cut: u32,
    thickness: u32,
    colour: [u8; 3],
) {
    let (x0, x1) = (x0.min(width), x1.min(width));
    let (y0, y1) = (y0.min(height), y1.min(height));
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    for y in y0..y1 {
        let dy = (y - y0).min(y1 - 1 - y);
        let inset = cut.saturating_sub(dy);
        let a = x0 + inset;
        let b = x1.saturating_sub(inset);
        if a >= b {
            continue;
        }
        if y < y0 + thickness || y >= y1.saturating_sub(thickness) {
            fill(pixels, width, height, a, y, b, y + 1, colour);
        } else {
            fill(pixels, width, height, a, y, (a + thickness).min(b), y + 1, colour);
            fill(
                pixels,
                width,
                height,
                b.saturating_sub(thickness).max(a),
                y,
                b,
                y + 1,
                colour,
            );
        }
    }
}

/// Copies `source` into `pixels` at `(x, y)` with its corners cut by `cut`.
fn blit_chamfer(
    pixels: &mut [[u8; 3]],
    width: u32,
    height: u32,
    source: &Picture,
    x: u32,
    y: u32,
    cut: u32,
) {
    for sy in 0..source.height {
        let row_inset = {
            let d = sy.min(source.height - 1 - sy);
            cut.saturating_sub(d)
        };
        if row_inset * 2 >= source.width {
            continue;
        }
        let dst_y = y + sy;
        if dst_y >= height {
            break;
        }
        for sx in row_inset..source.width - row_inset {
            let dst_x = x + sx;
            if dst_x >= width {
                break;
            }
            pixels[(dst_y * width + dst_x) as usize] = source.pixels[(sy * source.width + sx) as usize];
        }
    }
}

fn console_tabs(panel: &Panel) -> (usize, Vec<String>) {
    for row in &panel.rows {
        if let Band::Tabs { active } = row.band {
            let names: Vec<String> = row
                .spans
                .iter()
                .filter(|s| !s.text.trim().is_empty())
                .map(|s| s.text.trim().to_string())
                .collect();
            return (active.min(names.len().saturating_sub(1)), names);
        }
    }
    (0, Vec::new())
}

/// The settings console: a navigation rail with the brand and pages on
/// the left, and the settings content on its own card on the right.
fn raster_console(panel: &Panel, look: Look) -> Picture {
    let p = palette();
    let (w, h) = size(panel, &look);
    let px = |v: u32| look.px(v);
    let (width, height) = (px(w).max(1), px(h).max(1));
    let one = px(1).max(1);
    let mut pixels = vec![p.bg; (width * height) as usize];
    vgrad(&mut pixels, width, height, 0, 0, width, height, p.bg_elevated, p.bg);
    if look.border {
        fill(&mut pixels, width, height, 0, 0, width, one, p.border);
        fill(&mut pixels, width, height, 0, height - one, width, height, p.border);
        fill(&mut pixels, width, height, 0, 0, one, height, p.border);
        fill(&mut pixels, width, height, width - one, 0, width, height, p.border);
        let stripe = px(3).max(1);
        hgrad(
            &mut pixels,
            width,
            height,
            one,
            one,
            width.saturating_sub(one),
            (one + stripe).min(height),
            p.accent,
            p.accent_alt,
        );
    }
    let content = console_content(panel);
    let (_, ch) = grid_size(panel.columns, &content, Layout::Console, &look);
    let inner_look = Look { border: false, ..look };
    let content_pic = raster_grid(&content, panel.columns, Layout::Console, inner_look);
    let cut = px(10).max(1);
    let border = px(1).max(1);
    // Content card.
    let cx = CONSOLE_PAD + CONSOLE_SIDEBAR_W + CONSOLE_GAP;
    let (cx_px, cy_px) = (px(cx), px(CONSOLE_PAD));
    blit_chamfer(&mut pixels, width, height, &content_pic, cx_px, cy_px, cut);
    chamfer_ring(
        &mut pixels,
        width,
        height,
        cx_px,
        cy_px,
        cx_px + content_pic.width,
        cy_px + content_pic.height,
        cut,
        border,
        blend(p.border, p.accent, 0.50),
    );
    hgrad(
        &mut pixels,
        width,
        height,
        cx_px + px(12),
        cy_px + one,
        cx_px + content_pic.width.saturating_sub(px(12)),
        cy_px + one + px(2).max(one),
        p.accent,
        p.accent_alt,
    );
    // Navigation rail card.
    let (sx, sy, sw, sh) = (CONSOLE_PAD, CONSOLE_PAD, CONSOLE_SIDEBAR_W, ch);
    let (sx_px, sy_px, sw_px, sh_px) = (px(sx), px(sy), px(sw), px(sh));
    chamfer(
        &mut pixels,
        width,
        height,
        sx_px,
        sy_px,
        sx_px + sw_px,
        sy_px + sh_px,
        cut,
        blend(p.border, p.accent, 0.35),
    );
    chamfer(
        &mut pixels,
        width,
        height,
        sx_px + border,
        sy_px + border,
        sx_px + sw_px - border,
        sy_px + sh_px - border,
        cut.saturating_sub(border).max(1),
        blend(p.bg_elevated, p.surface, 0.45),
    );
    hgrad(
        &mut pixels,
        width,
        height,
        sx_px + px(12),
        sy_px + one,
        sx_px + sw_px.saturating_sub(px(12)),
        sy_px + one + px(2).max(one),
        p.accent,
        p.accent_alt,
    );
    let scale = look.scale;
    let put = |pixels: &mut Vec<[u8; 3]>, x: u32, y: u32, text: &str, colour: [u8; 3], big: u32| {
        draw_text_px(pixels, width, height, px(x), px(y), text, colour, scale, big);
    };
    // Brand tile.
    let pad = 10u32;
    let tile = 36u32;
    let tile_x = sx + pad;
    let tile_y = sy + pad;
    chamfer(
        &mut pixels,
        width,
        height,
        px(tile_x),
        px(tile_y),
        px(tile_x + tile),
        px(tile_y + tile),
        px(8).max(1),
        p.accent,
    );
    put(&mut pixels, tile_x + 6, tile_y, "V", p.bg, 2);
    let brand_x = tile_x + tile + 8;
    put(&mut pixels, brand_x, tile_y + 9, "VDL-FSR", p.fg, 1);
    let version_y = tile_y + tile + 8;
    put(&mut pixels, sx + pad, version_y, "AURORA UI", p.fg_muted, 1);
    put(&mut pixels, sx + pad, version_y + 18, "0.5.0p2", p.fg_subtle, 1);
    let divider_y = version_y + 42;
    fill(
        &mut pixels,
        width,
        height,
        sx_px + px(pad),
        px(divider_y),
        sx_px + sw_px.saturating_sub(px(pad)),
        px(divider_y) + one,
        blend(p.border, p.surface, 0.30),
    );
    hgrad(
        &mut pixels,
        width,
        height,
        sx_px + px(pad),
        px(divider_y),
        sx_px + px(pad + 32),
        px(divider_y) + one,
        p.accent,
        p.accent_alt,
    );
    // Page buttons.
    let (active, names) = console_tabs(panel);
    let item_x = sx + pad;
    let item_w = sw - 2 * pad;
    let item_h = 38u32;
    let mut ny = divider_y + 12;
    for (i, name) in names.iter().enumerate() {
        let is_active = i == active;
        let outer = if is_active { blend(p.border, p.accent, 0.65) } else { p.border };
        let (iy, ib) = (ny, ny + item_h);
        chamfer(
            &mut pixels,
            width,
            height,
            px(item_x),
            px(iy),
            px(item_x + item_w),
            px(ib),
            px(6).max(1),
            outer,
        );
        chamfer(
            &mut pixels,
            width,
            height,
            px(item_x) + border,
            px(iy) + border,
            px(item_x + item_w) - border,
            px(ib) - border,
            px(5).max(1),
            if is_active { blend(p.surface, p.accent, 0.30) } else { p.bg_elevated },
        );
        if is_active {
            vgrad(
                &mut pixels,
                width,
                height,
                px(item_x) + border + px(4),
                px(iy) + px(7),
                px(item_x) + border + px(7),
                px(ib).saturating_sub(px(7)),
                p.accent,
                p.accent_alt,
            );
        }
        let text_y = iy + (item_h - GLYPH_H) / 2;
        let number = format!("{:02}", i + 1);
        put(
            &mut pixels,
            item_x + 12,
            text_y,
            &number,
            if is_active { p.accent } else { p.fg_subtle },
            1,
        );
        put(
            &mut pixels,
            item_x + 38,
            text_y,
            name,
            if is_active { p.fg } else { p.fg_muted },
            1,
        );
        if is_active {
            put(&mut pixels, item_x + item_w - 22, text_y, ">", p.accent, 1);
        }
        ny += item_h + 8;
    }
    // Footer hints, pinned to the bottom of the rail when there is room.
    let hint_y = sy + sh.saturating_sub(44);
    if hint_y > ny + 8 {
        fill(
            &mut pixels,
            width,
            height,
            sx_px + px(pad),
            px(hint_y - 8),
            sx_px + sw_px.saturating_sub(px(pad)),
            px(hint_y - 8) + one,
            blend(p.border, p.surface, 0.30),
        );
        put(&mut pixels, sx + pad, hint_y, "F10 隐藏", p.fg_muted, 1);
        put(&mut pixels, sx + pad, hint_y + 18, "Esc 关闭", p.fg_subtle, 1);
    }
    Picture {
        width,
        height,
        pixels,
        alpha: None,
    }
}

/// The performance cockpit: each column split by [`Band::Break`] is its
/// own rounded card on the backdrop, side by side, top-aligned.
fn raster_cockpit(panel: &Panel, look: Look) -> Picture {
    let p = palette();
    let (w, h) = size(panel, &look);
    let px = |v: u32| look.px(v);
    let (width, height) = (px(w).max(1), px(h).max(1));
    let one = px(1).max(1);
    let mut pixels = vec![p.bg; (width * height) as usize];
    vgrad(&mut pixels, width, height, 0, 0, width, height, p.bg_elevated, p.bg);
    if look.border {
        fill(&mut pixels, width, height, 0, 0, width, one, p.border);
        fill(&mut pixels, width, height, 0, height - one, width, height, p.border);
        fill(&mut pixels, width, height, 0, 0, one, height, p.border);
        fill(&mut pixels, width, height, width - one, 0, width, height, p.border);
        let stripe = px(3).max(1);
        hgrad(
            &mut pixels,
            width,
            height,
            one,
            one,
            width.saturating_sub(one),
            (one + stripe).min(height),
            p.accent,
            p.accent_alt,
        );
    }
    let columns = cockpit_columns(panel);
    let (cw, _) = grid_size(panel.columns, &columns[0], Layout::List, &look);
    let card_h = columns
        .iter()
        .map(|column| grid_size(panel.columns, column, Layout::List, &look).1)
        .max()
        .unwrap_or(0);
    let inner_look = Look { border: false, ..look };
    let cut = px(10).max(1);
    let border = px(1).max(1);
    let mut x = COCKPIT_PAD;
    for column in &columns {
        let card = raster_grid_with_height(column, panel.columns, Layout::List, inner_look, card_h);
        let (cx, cy) = (px(x), px(COCKPIT_PAD));
        blit_chamfer(&mut pixels, width, height, &card, cx, cy, cut);
        chamfer_ring(
            &mut pixels,
            width,
            height,
            cx,
            cy,
            cx + card.width,
            cy + card.height,
            cut,
            border,
            blend(p.border, p.accent, 0.45),
        );
        hgrad(
            &mut pixels,
            width,
            height,
            cx + px(12),
            cy + one,
            cx + card.width.saturating_sub(px(12)),
            cy + one + px(2).max(one),
            p.accent,
            p.accent_alt,
        );
        x += cw + COCKPIT_GAP;
    }
    Picture {
        width,
        height,
        pixels,
        alpha: None,
    }
}

/// How a back buffer's texel is laid out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Texel {
    Rgba8,
    Bgra8,
    Rgb10a2,
    /// Four half floats; the colours are made linear.
    Rgba16f,
}

impl Texel {
    pub(crate) fn bytes(self) -> usize {
        if self == Texel::Rgba16f { 8 } else { 4 }
    }
}

/// An f32 in [0, 1] as an IEEE half (normal values and zero only).
fn half(v: f32) -> u16 {
    if v <= 0.0 {
        return 0;
    }
    let bits = v.to_bits();
    let exp = ((bits >> 23) & 0xFF) as i32 - 127 + 15;
    if exp <= 0 {
        return 0;
    }
    ((exp as u16) << 10) | ((bits >> 13) & 0x3FF) as u16
}

/// Writes `picture` into `to`, rows `pitch` bytes apart, as `texel`s.
/// The colours are display values: stored as they are in the eight- and
/// ten-bit formats (which the title's frame fills with display values),
/// made linear for the float one.
///
/// # Safety
/// `to` must be writable for `pitch * picture.height` bytes, and `pitch`
/// at least `picture.width * texel.bytes()`.
pub(crate) unsafe fn encode(picture: &Picture, texel: Texel, to: *mut u8, pitch: usize) {
    let pq = (texel == Texel::Rgb10a2 && crate::hdr::hdr_active()).then(crate::hdr::paper_white);
    let mut pq_cache: std::collections::HashMap<[u8; 3], u32> = std::collections::HashMap::new();
    let linear = |v: u8| {
        let c = f32::from(v) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    for y in 0..picture.height as usize {
        let row = &picture.pixels[y * picture.width as usize..(y + 1) * picture.width as usize];
        // SAFETY: inside the caller's rows.
        let out = unsafe { to.add(y * pitch) };
        for (x, &[r, g, b]) in row.iter().enumerate() {
            // SAFETY: as above; `x` is below the width.
            unsafe {
                match texel {
                    Texel::Rgba8 => out
                        .add(4 * x)
                        .cast::<[u8; 4]>()
                        .write_unaligned([r, g, b, 255]),
                    Texel::Bgra8 => out
                        .add(4 * x)
                        .cast::<[u8; 4]>()
                        .write_unaligned([b, g, r, 255]),
                    Texel::Rgb10a2 => {
                        let ten = |v: u8| u32::from(v) * 1023 / 255;
                        let v = match pq {
                            Some(white) => *pq_cache
                                .entry([r, g, b])
                                .or_insert_with(|| crate::hdr::pq_word([r, g, b], white)),
                            None => ten(r) | ten(g) << 10 | ten(b) << 20 | 3 << 30,
                        };
                        out.add(4 * x).cast::<u32>().write_unaligned(v);
                    }
                    Texel::Rgba16f => {
                        let v = [half(linear(r)), half(linear(g)), half(linear(b)), half(1.0)];
                        out.add(8 * x).cast::<[u16; 4]>().write_unaligned(v);
                    }
                }
            }
        }
    }
}

/// Snapshot the new panel under the same lock as its generation. Fitting,
/// rasterizing and uploading all happen after releasing the lock.
fn changed_panel(place: Place, drawn: u64) -> Option<(u64, Content)> {
    let panel = SLOTS[place as usize].panel.lock().unwrap_or_else(|e| e.into_inner());
    let (number, content) = panel.as_ref()?;
    (*number != drawn).then(|| (*number, content.clone()))
}

pub(crate) use copy::{PreparedPanels, prepare, record};
use copy::{Output as CornerOutput, Prepared, prepare_corner};

/// The copy of the drawn panel into the back buffer (D3D12).
mod copy {
    use std::sync::Mutex;

    use windows::Win32::Graphics::Direct3D12::*;
    use windows::Win32::Graphics::Dxgi::Common::*;

    use super::{
        Content, Look, PLACES, Panel, PerfCard, Picture, Place, ProgressCard, NoteCard, SLOTS, Texel, cards, changed_panel,
        encode, f9_alpha, f9_backdrop, menu_scale_for, perf, raster, scale, size,
    };

    /// A place's drawn panel: an upload buffer laid out as a texture of the
    /// back buffer's format, for one output, and the number of the panel in
    /// it. A changed panel is drawn into a new buffer; the one before lives
    /// on with the lists that copy from it.
    struct Drawn {
        output: Output,
        panel: Option<Prepared>,
        number: u64,
    }

    /// Both drawing paths key their uploads by the same snapshot. A size
    /// change also prevents the worker from publishing an old F9 upload.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) struct Output {
        width: u32,
        height: u32,
        format: DXGI_FORMAT,
        panel_percent: Option<u32>,
        menu_percent: Option<u32>,
    }

    impl Output {
        fn new(place: Place, width: u32, height: u32, format: DXGI_FORMAT) -> Self {
            Self {
                width,
                height,
                format,
                panel_percent: (place == Place::Corner).then(super::panel_scale),
                menu_percent: (place == Place::Middle).then(super::menu_scale),
            }
        }
    }

    #[derive(Clone)]
    pub(super) struct Prepared {
        buffer: ID3D12Resource,
        format: DXGI_FORMAT,
        footprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT,
        inset: u32,
        /// Width and height of an alpha-blended (RGBA8 packed) upload; `None`
        /// for the opaque copies in the back buffer's own format.
        blend: Option<(u32, u32)>,
        /// Blur radius in output pixels when the panel's translucent pixels
        /// frost the game behind them; 0 for a plain alpha blend.
        frost_blur: f32,
    }

    /// Between the corner's panel and the output's edges, before scaling.
    const CORNER_INSET: u32 = 16;

    /// Account for monitor DPI and stretching the back buffer into the
    /// window. Keep the original eighths at 100%. Sixteenths give exact
    /// 50% and 125% steps at 96 DPI.
    fn scale_for(dpi: u32, client_height: u32, back_height: u32, percent: u32) -> f32 {
        const AT_96_DPI: f32 = 0.75;
        let stretch = if client_height > 0 { back_height as f32 / client_height as f32 } else { 1.0 };
        let asked = percent as f32 / 100.0;
        let steps = if percent == 100 { 8.0 } else { 16.0 };
        ((dpi as f32 / 96.0 * AT_96_DPI * stretch * asked * steps).round() / steps).clamp(0.3, 4.0)
    }

    static DRAWN: [Mutex<Option<Drawn>>; 5] = [const { Mutex::new(None) }; 5];

    fn texel(format: DXGI_FORMAT) -> Option<Texel> {
        Some(match format {
            DXGI_FORMAT_R8G8B8A8_UNORM => Texel::Rgba8,
            DXGI_FORMAT_B8G8R8A8_UNORM => Texel::Bgra8,
            DXGI_FORMAT_R10G10B10A2_UNORM => Texel::Rgb10a2,
            DXGI_FORMAT_R16G16B16A16_FLOAT => Texel::Rgba16f,
            _ => return None,
        })
    }

    fn corner_look(panel: &Panel, output: Output) -> Option<Look> {
        let (dpi, client_height) = crate::host::shown_dpi().unwrap_or((96, output.height));
        let look = Look::corner(scale_for(dpi, client_height, output.height, output.panel_percent.unwrap_or(100)));
        let (w, h) = size(panel, &look);
        fit_logical(w, h, output.panel_percent, output.width, output.height, dpi, client_height)
    }

    fn perf_corner_look(card: &PerfCard, output: Output) -> Option<Look> {
        let (dpi, client_height) = crate::host::shown_dpi().unwrap_or((96, output.height));
        let (w, h) = cards::perf_logical_size(card);
        // Fold the resolution-aware font size into the requested percent so
        // the panel keeps the same proportion of the screen at 1080p, 1440p
        // and 4K regardless of the render resolution or desktop scaling.
        let requested = output.panel_percent.map(|panel| {
            let stretch = if client_height > 0 { output.height as f32 / client_height as f32 } else { 1.0 };
            let dpi_stretch = (dpi.max(1) as f32 / 96.0 * stretch).max(0.1);
            let auto = super::F9_AUTO_BOOST
                * super::resolution_scale(output.width, output.height)
                * super::font_multiplier()
                / dpi_stretch;
            ((panel as f32 * auto).round() as u32).max(30)
        });
        fit_logical(w, h, requested, output.width, output.height, dpi, client_height)
    }

    /// Fits a panel `w` x `h` logical pixels inside the output: at the
    /// requested scale if it fits, else stepping down through smaller
    /// presets and then sixteenths to the 30% floor. Only F9 (with a
    /// requested percent) shrinks.
    fn fit_logical(
        w: u32,
        h: u32,
        requested: Option<u32>,
        width: u32,
        height: u32,
        dpi: u32,
        client_height: u32,
    ) -> Option<Look> {
        let at = |percent| scale_for(dpi, client_height, height, percent);
        let mut look = Look::corner(at(requested.unwrap_or(100)));
        let fits = |look: Look| {
            look.px(w + 2 * CORNER_INSET) <= width && look.px(h + 2 * CORNER_INSET) <= height
        };
        if fits(look) {
            return Some(look);
        }
        let requested = requested?;
        for percent in [250, 200, 150, 125, 100, 75, 50] {
            if percent < requested {
                look = Look::corner(at(percent));
                if fits(look) {
                    return Some(look);
                }
            }
        }
        while look.scale > 0.3 {
            look.scale -= 1.0 / 16.0;
            if fits(look) {
                return Some(look);
            }
        }
        None
    }

    fn prepare_upload(
        host: &crate::host::Host,
        picture: &Picture,
        format: DXGI_FORMAT,
        texel: Texel,
        inset: u32,
    ) -> Option<Prepared> {
        let pitch = (u64::from(picture.width) * texel.bytes() as u64)
            .next_multiple_of(u64::from(D3D12_TEXTURE_DATA_PITCH_ALIGNMENT));
        let (buffer, data) = host.upload_buffer(crate::hostmem::Pool::Upload, pitch * u64::from(picture.height))?;
        let footprint = D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
            Offset: 0,
            Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                Format: format,
                Width: picture.width,
                Height: picture.height,
                Depth: 1,
                RowPitch: pitch as u32,
            },
        };
        // SAFETY: the new mapped buffer holds pitch bytes for each row.
        unsafe { encode(picture, texel, data, pitch as usize) };
        Some(Prepared { buffer, format, footprint, inset, blend: None, frost_blur: 0.0 })
    }

    /// Uploads a frosted panel as packed straight-alpha RGBA8: translucent
    /// pixels show the blurred game through the panel, opaque pixels cover
    /// it. Panels without their own alpha channel fall back to the old F9
    /// mask against `backdrop`.
    fn prepare_blend_upload(
        host: &crate::host::Host,
        picture: &Picture,
        backdrop: Option<&Picture>,
        format: DXGI_FORMAT,
        inset: u32,
        frost_blur: f32,
    ) -> Option<Prepared> {
        if let Some(backdrop) = backdrop
            && (picture.width != backdrop.width || picture.height != backdrop.height)
        {
            return None;
        }
        let (width, height) = (picture.width, picture.height);
        let bytes = u64::from(width) * u64::from(height) * 4;
        let (buffer, data) = host.upload_buffer(crate::hostmem::Pool::Upload, bytes)?;
        // SAFETY: the new mapped buffer holds four bytes for each pixel.
        let out = unsafe { std::slice::from_raw_parts_mut(data, bytes as usize) };
        match &picture.alpha {
            Some(alpha) => {
                for (i, (&fg, &a)) in picture.pixels.iter().zip(alpha).enumerate() {
                    out[i * 4..i * 4 + 4].copy_from_slice(&[fg[0], fg[1], fg[2], a]);
                }
            }
            None => {
                let backdrop = backdrop?;
                for (i, (&fg, &bg)) in picture.pixels.iter().zip(&backdrop.pixels).enumerate() {
                    let alpha = f9_alpha(fg, bg);
                    out[i * 4..i * 4 + 4].copy_from_slice(&[fg[0], fg[1], fg[2], alpha]);
                }
            }
        }
        let footprint = D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
            Offset: 0,
            Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                Format: DXGI_FORMAT_UNKNOWN,
                Width: width,
                Height: height,
                Depth: 1,
                RowPitch: width * 4,
            },
        };
        Some(Prepared {
            buffer,
            format,
            footprint,
            inset,
            blend: Some((width, height)),
            frost_blur,
        })
    }

    /// The blur radius, in output pixels, for a panel at `scale`: heavy
    /// enough to read as frosted glass without hiding the game's shapes.
    fn frost_radius(scale: f32) -> f32 {
        (20.0 * scale).max(2.0)
    }

    pub(super) fn prepare_corner(card: &PerfCard, output: Output) -> Option<Prepared> {
        let host = crate::host::host()?;
        let format = output.format;
        let look = perf_corner_look(card, output)?;
        let picture = cards::raster_perf(card, look);
        prepare_blend_upload(host, &picture, None, format, look.px(CORNER_INSET), frost_radius(look.scale))
    }

    pub(super) fn prepare_banner(card: &ProgressCard, output: Output) -> Option<Prepared> {
        let host = crate::host::host()?;
        let (w, h) = cards::progress_logical_size(card);
        let inset = CORNER_INSET;
        let mut s = (((0.75f32 * super::resolution_scale(output.width, output.height) * super::font_multiplier()) * 16.0).round() / 16.0).clamp(0.3, 4.0);
        while s > 0.3 {
            let look = Look::corner(s);
            if look.px(w + 2 * inset) <= output.width && look.px(h + 2 * inset) <= output.height {
                let picture = cards::raster_progress(card, look);
                return prepare_blend_upload(
                    host,
                    &picture,
                    None,
                    output.format,
                    look.px(inset),
                    frost_radius(s),
                );
            }
            s -= 1.0 / 16.0;
        }
        None
    }

    pub(super) fn prepare_note(card: &NoteCard, output: Output) -> Option<Prepared> {
        let host = crate::host::host()?;
        let (w, h) = cards::note_logical_size(card);
        let inset = CORNER_INSET;
        let mut s = (((0.75f32 * super::resolution_scale(output.width, output.height) * super::font_multiplier()) * 16.0).round() / 16.0).clamp(0.3, 4.0);
        while s > 0.3 {
            let look = Look::corner(s);
            if look.px(w + 2 * inset) <= output.width && look.px(h + 2 * inset) <= output.height {
                let picture = cards::raster_note(card, look);
                return prepare_blend_upload(
                    host,
                    &picture,
                    None,
                    output.format,
                    look.px(inset),
                    frost_radius(s),
                );
            }
            s -= 1.0 / 16.0;
        }
        None
    }

    const BLEND_SOURCE: &str = r#"
StructuredBuffer<uint> panel : register(t0);
cbuffer Params : register(b0) {
    uint origin_x;
    uint origin_y;
    uint width;
    uint height;
    uint mode;
    float paper_white_nits;
    uint pad0;
    uint pad1;
};
struct Corner {
    float4 at : SV_Position;
};
Corner corner(uint i : SV_VertexID) {
    Corner c;
    float2 uv = float2(float(i & 1), float(i >> 1)) * 2.0;
    c.at = float4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
    return c;
}
float3 linear_to_pq(float3 nits) {
    float3 y = saturate(nits / 10000.0);
    float3 p = pow(y, 0.1593017578125);
    return pow((0.8359375 + 18.8515625 * p) / (1.0 + 18.6875 * p), 78.84375);
}
float4 texel(float4 at : SV_Position) : SV_Target {
    int x = int(at.x) - int(origin_x);
    int y = int(at.y) - int(origin_y);
    if (x < 0 || y < 0 || x >= int(width) || y >= int(height)) discard;
    uint p = panel[uint(y) * width + uint(x)];
    float3 col = float3(float(p & 255u), float((p >> 8) & 255u), float((p >> 16) & 255u)) / 255.0;
    float a = float((p >> 24) & 255u) / 255.0;
    if (mode == 1u) {
        return float4(pow(col, 2.2) * a, a);
    } else if (mode == 2u) {
        float3 lin709 = pow(col, 2.2);
        float3 lin2020 = float3(
            0.6274039 * lin709.r + 0.3292830 * lin709.g + 0.0433131 * lin709.b,
            0.0690973 * lin709.r + 0.9195404 * lin709.g + 0.0113623 * lin709.b,
            0.0163914 * lin709.r + 0.0880133 * lin709.g + 0.8955953 * lin709.b
        );
        return float4(linear_to_pq(lin2020 * paper_white_nits) * a, a);
    }
    return float4(col * a, a);
}
"#;

    /// The frosted-glass composite: for each pixel of a translucent panel
    /// (its packed RGBA8 in `panel`), samples the game copied from the back
    /// buffer into `backdrop`, blurs it with a 5x5 Gaussian at the panel's
    /// blur radius, lifts its saturation and brightness, and blends the
    /// panel's straight-alpha colour over it. Opaque panel pixels cover the
    /// background completely; transparent ones are not drawn at all.
    const FROST_SOURCE: &str = r#"
StructuredBuffer<uint> panel : register(t0);
Texture2D<float4> backdrop : register(t1);
SamplerState samp : register(s0);
cbuffer Params : register(b0) {
    uint origin_x;
    uint origin_y;
    uint width;
    uint height;
    uint mode;
    float paper_white_nits;
    float blur_px;
    float brightness;
    float saturation;
    uint pad0;
    uint pad1;
    uint pad2;
};
struct Corner {
    float4 at : SV_Position;
};
Corner corner(uint i : SV_VertexID) {
    Corner c;
    float2 uv = float2(float(i & 1), float(i >> 1)) * 2.0;
    c.at = float4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
    return c;
}
float3 linear_to_pq(float3 nits) {
    float3 y = saturate(nits / 10000.0);
    float3 p = pow(y, 0.1593017578125);
    return pow((0.8359375 + 18.8515625 * p) / (1.0 + 18.6875 * p), 78.84375);
}
float3 pq_to_linear(float3 p) {
    float3 p0 = pow(saturate(p), 1.0 / 78.84375);
    float3 num = max(p0 - 0.8359375, 0.0);
    float3 den = max(18.8515625 - 18.6875 * p0, 1e-5);
    return pow(num / den, 1.0 / 0.1593017578125) * 10000.0;
}
float3 tape_to_2020(float3 c) {
    return float3(
        0.6274039 * c.r + 0.3292830 * c.g + 0.0433131 * c.b,
        0.0690973 * c.r + 0.9195404 * c.g + 0.0113623 * c.b,
        0.0163914 * c.r + 0.0880133 * c.g + 0.8955953 * c.b
    );
}
float4 texel(float4 at : SV_Position) : SV_Target {
    int lx = int(at.x) - int(origin_x);
    int ly = int(at.y) - int(origin_y);
    if (lx < 0 || ly < 0 || lx >= int(width) || ly >= int(height)) discard;
    uint p = panel[uint(ly) * width + uint(lx)];
    float a = float((p >> 24) & 255u) / 255.0;
    if (a <= 0.0) discard;
    float3 pcol = float3(float(p & 255u), float((p >> 8) & 255u), float((p >> 16) & 255u)) / 255.0;
    float2 uv = (float2(float(lx), float(ly)) + 0.5) / float2(float(width), float(height));
    float2 texel_sz = 1.0 / float2(float(width), float(height));
    float3 acc = float3(0.0, 0.0, 0.0);
    float wsum = 0.0;
    [unroll] for (int j = -2; j <= 2; j++) {
        [unroll] for (int i = -2; i <= 2; i++) {
            float2 o = float2(float(i), float(j));
            float w = exp(-dot(o, o) / (2.0 * 1.35 * 1.35));
            float2 u2 = uv + o * (blur_px * 0.5) * texel_sz;
            float3 s = backdrop.SampleLevel(samp, u2, 0).rgb;
            if (mode == 2u) {
                s = pq_to_linear(s);
            }
            acc += s * w;
            wsum += w;
        }
    }
    float3 bg = acc / wsum;
    float luma = dot(bg, float3(0.2126, 0.7152, 0.0722));
    bg = max(lerp(float3(luma, luma, luma), bg, saturation), 0.0) * brightness;
    if (mode == 1u) {
        return float4(bg * (1.0 - a) + pow(pcol, 2.2) * a, 1.0);
    } else if (mode == 2u) {
        float3 lin2020 = tape_to_2020(pow(pcol, 2.2)) * paper_white_nits;
        return float4(linear_to_pq(bg * (1.0 - a) + lin2020 * a), 1.0);
    }
    return float4(bg * (1.0 - a) + pcol * a, 1.0);
}
"#;

    const BLEND_VIEWS: u32 = 64;

    /// What the alpha-blended F9 panel is drawn with: a descriptor ring for
    /// its pixel buffer, the root signature, and a pipeline for each back
    /// buffer format.
    struct BlendPass {
        views: ID3D12DescriptorHeap,
        cpu: usize,
        gpu: u64,
        step: u32,
        next: std::sync::atomic::AtomicU32,
        root: ID3D12RootSignature,
        made: Mutex<Vec<(i32, Option<ID3D12PipelineState>)>>,
    }

    // SAFETY: D3D12 objects are free-threaded.
    unsafe impl Send for BlendPass {}
    // SAFETY: as above.
    unsafe impl Sync for BlendPass {}

    fn blend_pass(device: &ID3D12Device) -> Option<&'static BlendPass> {
        static PASS: std::sync::OnceLock<Option<BlendPass>> = std::sync::OnceLock::new();
        PASS.get_or_init(|| match BlendPass::new(device) {
            Ok(pass) => Some(pass),
            Err(e) => {
                tracing::warn!(error = %e, "F9 overlay: no pipeline for the translucent panel");
                None
            }
        })
        .as_ref()
    }

    impl BlendPass {
        fn new(device: &ID3D12Device) -> windows::core::Result<BlendPass> {
            let kind = D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV;
            let range = D3D12_DESCRIPTOR_RANGE {
                RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV,
                NumDescriptors: 1,
                BaseShaderRegister: 0,
                RegisterSpace: 0,
                OffsetInDescriptorsFromTableStart: D3D12_DESCRIPTOR_RANGE_OFFSET_APPEND,
            };
            let params = [
                D3D12_ROOT_PARAMETER {
                    ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
                    Anonymous: D3D12_ROOT_PARAMETER_0 {
                        DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE {
                            NumDescriptorRanges: 1,
                            pDescriptorRanges: &range,
                        },
                    },
                    ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
                },
                D3D12_ROOT_PARAMETER {
                    ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
                    Anonymous: D3D12_ROOT_PARAMETER_0 {
                        Constants: D3D12_ROOT_CONSTANTS {
                            ShaderRegister: 0,
                            RegisterSpace: 0,
                            Num32BitValues: 8,
                        },
                    },
                    ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
                },
            ];
            let desc = D3D12_ROOT_SIGNATURE_DESC {
                NumParameters: params.len() as u32,
                pParameters: params.as_ptr(),
                NumStaticSamplers: 0,
                pStaticSamplers: std::ptr::null(),
                Flags: D3D12_ROOT_SIGNATURE_FLAG_NONE,
            };
            // SAFETY: the description points at live data; plain creation calls.
            unsafe {
                let mut blob: Option<windows::Win32::Graphics::Direct3D::ID3DBlob> = None;
                D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, &mut blob, None)?;
                let blob = blob.ok_or_else(windows::core::Error::empty)?;
                let bytes = std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize());
                let root: ID3D12RootSignature = device.CreateRootSignature(0, bytes)?;
                let views: ID3D12DescriptorHeap = device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                    Type: kind,
                    NumDescriptors: BLEND_VIEWS,
                    Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                    NodeMask: 0,
                })?;
                Ok(BlendPass {
                    cpu: views.GetCPUDescriptorHandleForHeapStart().ptr,
                    gpu: views.GetGPUDescriptorHandleForHeapStart().ptr,
                    step: device.GetDescriptorHandleIncrementSize(kind),
                    views,
                    next: std::sync::atomic::AtomicU32::new(0),
                    root,
                    made: Mutex::default(),
                })
            }
        }

        fn pipeline(&self, device: &ID3D12Device, format: DXGI_FORMAT) -> Option<ID3D12PipelineState> {
            let mut made = self.made.lock().unwrap_or_else(|e| e.into_inner());
            if let Some((_, pipeline)) = made.iter().find(|m| m.0 == format.0) {
                return pipeline.clone();
            }
            let pipeline = match self.make(device, format) {
                Ok(pipeline) => Some(pipeline),
                Err(e) => {
                    tracing::warn!(error = %e, format = format.0, "F9 overlay: no pipeline for this output format");
                    None
                }
            };
            made.push((format.0, pipeline.clone()));
            pipeline
        }

        fn make(&self, device: &ID3D12Device, format: DXGI_FORMAT) -> windows::core::Result<ID3D12PipelineState> {
            use windows::core::s;
            let vs = crate::host::compile(BLEND_SOURCE, s!("corner"), s!("vs_5_1"))?;
            let ps = crate::host::compile(BLEND_SOURCE, s!("texel"), s!("ps_5_1"))?;
            let code = |bytes: &[u8]| D3D12_SHADER_BYTECODE {
                pShaderBytecode: bytes.as_ptr().cast(),
                BytecodeLength: bytes.len(),
            };
            let mut blending = D3D12_BLEND_DESC::default();
            blending.RenderTarget[0] = D3D12_RENDER_TARGET_BLEND_DESC {
                BlendEnable: true.into(),
                SrcBlend: D3D12_BLEND_ONE,
                DestBlend: D3D12_BLEND_INV_SRC_ALPHA,
                BlendOp: D3D12_BLEND_OP_ADD,
                SrcBlendAlpha: D3D12_BLEND_ONE,
                DestBlendAlpha: D3D12_BLEND_INV_SRC_ALPHA,
                BlendOpAlpha: D3D12_BLEND_OP_ADD,
                LogicOp: D3D12_LOGIC_OP_NOOP,
                RenderTargetWriteMask: D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8,
                ..Default::default()
            };
            let mut targets = [DXGI_FORMAT_UNKNOWN; 8];
            targets[0] = format;
            // SAFETY: the description points at live data through the call.
            unsafe {
                let desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
                    pRootSignature: std::mem::transmute_copy(&self.root),
                    VS: code(&vs[..]),
                    PS: code(&ps[..]),
                    BlendState: blending,
                    SampleMask: u32::MAX,
                    RasterizerState: D3D12_RASTERIZER_DESC {
                        FillMode: D3D12_FILL_MODE_SOLID,
                        CullMode: D3D12_CULL_MODE_NONE,
                        DepthClipEnable: true.into(),
                        ..Default::default()
                    },
                    PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
                    NumRenderTargets: 1,
                    RTVFormats: targets,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    ..Default::default()
                };
                device.CreateGraphicsPipelineState(&desc)
            }
        }
    }

    /// The frosted panels' pass: a two-descriptor ring (the panel's pixel
    /// buffer and the copied backdrop texture), the root signature with a
    /// linear clamp sampler, and a pipeline for each back-buffer format.
    struct FrostPass {
        views: ID3D12DescriptorHeap,
        cpu: usize,
        gpu: u64,
        step: u32,
        next: std::sync::atomic::AtomicU32,
        root: ID3D12RootSignature,
        made: Mutex<Vec<(i32, Option<ID3D12PipelineState>)>>,
    }

    // SAFETY: D3D12 objects are free-threaded.
    unsafe impl Send for FrostPass {}
    // SAFETY: as above.
    unsafe impl Sync for FrostPass {}

    fn frost_pass(device: &ID3D12Device) -> Option<&'static FrostPass> {
        static PASS: std::sync::OnceLock<Option<FrostPass>> = std::sync::OnceLock::new();
        PASS.get_or_init(|| match FrostPass::new(device) {
            Ok(pass) => Some(pass),
            Err(e) => {
                tracing::warn!(error = %e, "frosted overlay: no blur-composite pipeline");
                None
            }
        })
        .as_ref()
    }

    impl FrostPass {
        fn new(device: &ID3D12Device) -> windows::core::Result<FrostPass> {
            let kind = D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV;
            let ranges = [
                D3D12_DESCRIPTOR_RANGE {
                    RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV,
                    NumDescriptors: 1,
                    BaseShaderRegister: 0,
                    RegisterSpace: 0,
                    OffsetInDescriptorsFromTableStart: 0,
                },
                D3D12_DESCRIPTOR_RANGE {
                    RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV,
                    NumDescriptors: 1,
                    BaseShaderRegister: 1,
                    RegisterSpace: 0,
                    OffsetInDescriptorsFromTableStart: 1,
                },
            ];
            let params = [
                D3D12_ROOT_PARAMETER {
                    ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
                    Anonymous: D3D12_ROOT_PARAMETER_0 {
                        DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE {
                            NumDescriptorRanges: ranges.len() as u32,
                            pDescriptorRanges: ranges.as_ptr(),
                        },
                    },
                    ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
                },
                D3D12_ROOT_PARAMETER {
                    ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
                    Anonymous: D3D12_ROOT_PARAMETER_0 {
                        Constants: D3D12_ROOT_CONSTANTS {
                            ShaderRegister: 0,
                            RegisterSpace: 0,
                            Num32BitValues: 12,
                        },
                    },
                    ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
                },
            ];
            let sampler = D3D12_STATIC_SAMPLER_DESC {
                Filter: D3D12_FILTER_MIN_MAG_MIP_LINEAR,
                AddressU: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
                AddressV: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
                AddressW: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
                ComparisonFunc: D3D12_COMPARISON_FUNC_NEVER,
                MaxLOD: f32::MAX,
                ShaderRegister: 0,
                RegisterSpace: 0,
                ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
                ..Default::default()
            };
            let desc = D3D12_ROOT_SIGNATURE_DESC {
                NumParameters: params.len() as u32,
                pParameters: params.as_ptr(),
                NumStaticSamplers: 1,
                pStaticSamplers: &sampler,
                Flags: D3D12_ROOT_SIGNATURE_FLAG_NONE,
            };
            // SAFETY: the description points at live data; plain creation calls.
            unsafe {
                let mut blob: Option<windows::Win32::Graphics::Direct3D::ID3DBlob> = None;
                D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, &mut blob, None)?;
                let blob = blob.ok_or_else(windows::core::Error::empty)?;
                let bytes = std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize());
                let root: ID3D12RootSignature = device.CreateRootSignature(0, bytes)?;
                let views: ID3D12DescriptorHeap = device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                    Type: kind,
                    NumDescriptors: BLEND_VIEWS * 2,
                    Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                    NodeMask: 0,
                })?;
                Ok(FrostPass {
                    cpu: views.GetCPUDescriptorHandleForHeapStart().ptr,
                    gpu: views.GetGPUDescriptorHandleForHeapStart().ptr,
                    step: device.GetDescriptorHandleIncrementSize(kind),
                    views,
                    next: std::sync::atomic::AtomicU32::new(0),
                    root,
                    made: Mutex::default(),
                })
            }
        }

        fn pipeline(&self, device: &ID3D12Device, format: DXGI_FORMAT) -> Option<ID3D12PipelineState> {
            let mut made = self.made.lock().unwrap_or_else(|e| e.into_inner());
            if let Some((_, pipeline)) = made.iter().find(|m| m.0 == format.0) {
                return pipeline.clone();
            }
            let pipeline = match self.make(device, format) {
                Ok(pipeline) => Some(pipeline),
                Err(e) => {
                    tracing::warn!(error = %e, format = format.0, "frosted overlay: no pipeline for this output format");
                    None
                }
            };
            made.push((format.0, pipeline.clone()));
            pipeline
        }

        fn make(&self, device: &ID3D12Device, format: DXGI_FORMAT) -> windows::core::Result<ID3D12PipelineState> {
            use windows::core::s;
            let vs = crate::host::compile(FROST_SOURCE, s!("corner"), s!("vs_5_1"))?;
            let ps = crate::host::compile(FROST_SOURCE, s!("texel"), s!("ps_5_1"))?;
            let code = |bytes: &[u8]| D3D12_SHADER_BYTECODE {
                pShaderBytecode: bytes.as_ptr().cast(),
                BytecodeLength: bytes.len(),
            };
            let mut blending = D3D12_BLEND_DESC::default();
            blending.RenderTarget[0] = D3D12_RENDER_TARGET_BLEND_DESC {
                BlendEnable: false.into(),
                SrcBlend: D3D12_BLEND_ONE,
                DestBlend: D3D12_BLEND_ZERO,
                BlendOp: D3D12_BLEND_OP_ADD,
                SrcBlendAlpha: D3D12_BLEND_ONE,
                DestBlendAlpha: D3D12_BLEND_ZERO,
                BlendOpAlpha: D3D12_BLEND_OP_ADD,
                LogicOp: D3D12_LOGIC_OP_NOOP,
                RenderTargetWriteMask: D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8,
                ..Default::default()
            };
            let mut targets = [DXGI_FORMAT_UNKNOWN; 8];
            targets[0] = format;
            // SAFETY: the description points at live data through the call.
            unsafe {
                let desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
                    pRootSignature: std::mem::transmute_copy(&self.root),
                    VS: code(&vs[..]),
                    PS: code(&ps[..]),
                    BlendState: blending,
                    SampleMask: u32::MAX,
                    RasterizerState: D3D12_RASTERIZER_DESC {
                        FillMode: D3D12_FILL_MODE_SOLID,
                        CullMode: D3D12_CULL_MODE_NONE,
                        DepthClipEnable: true.into(),
                        ..Default::default()
                    },
                    PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
                    NumRenderTargets: 1,
                    RTVFormats: targets,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    ..Default::default()
                };
                device.CreateGraphicsPipelineState(&desc)
            }
        }
    }

    /// A default-heap texture holding a copy of the frame under one frosted
    /// panel, reused across presents of the same format and size.
    struct FrostScratch {
        format: DXGI_FORMAT,
        width: u32,
        height: u32,
        texture: ID3D12Resource,
        state: D3D12_RESOURCE_STATES,
    }

    // SAFETY: D3D12 resources are free-threaded.
    unsafe impl Send for FrostScratch {}

    static FROST_SCRATCH: Mutex<Vec<FrostScratch>> = Mutex::new(Vec::new());

    /// Copies the panel's rectangle of the frame into a scratch texture,
    /// blurs it and composites the panel over it. Leaves `back` in the
    /// render-target state either way; returns false if the pass could not
    /// be made, in which case the caller uses the plain alpha blend.
    #[allow(clippy::too_many_arguments)]
    fn draw_frosted(
        host: &crate::host::Host,
        list: &ID3D12GraphicsCommandList,
        back: &ID3D12Resource,
        target: D3D12_CPU_DESCRIPTOR_HANDLE,
        format: DXGI_FORMAT,
        buffer: &ID3D12Resource,
        [x, y]: [u32; 2],
        width: u32,
        height: u32,
        blur_px: f32,
    ) -> bool {
        let Some(pass) = frost_pass(&host.device) else { return false };
        let Some(pipeline) = pass.pipeline(&host.device, format) else { return false };
        let device = &host.device;
        let mut cache = FROST_SCRATCH.lock().unwrap_or_else(|e| e.into_inner());
        let idx = match cache
            .iter()
            .position(|s| s.format == format && s.width == width && s.height == height)
        {
            Some(i) => i,
            None => {
                let desc = D3D12_RESOURCE_DESC {
                    Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                    Width: u64::from(width),
                    Height: height,
                    DepthOrArraySize: 1,
                    MipLevels: 1,
                    Format: format,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
                    Flags: D3D12_RESOURCE_FLAG_NONE,
                    ..Default::default()
                };
                let heap = D3D12_HEAP_PROPERTIES {
                    Type: D3D12_HEAP_TYPE_DEFAULT,
                    ..Default::default()
                };
                let mut texture: Option<ID3D12Resource> = None;
                // SAFETY: plain committed-resource creation.
                let made = unsafe {
                    device.CreateCommittedResource(
                        &heap,
                        D3D12_HEAP_FLAG_NONE,
                        &desc,
                        D3D12_RESOURCE_STATE_COMMON,
                        None,
                        &mut texture,
                    )
                };
                if made.is_err() {
                    return false;
                }
                let Some(texture) = texture else { return false };
                cache.push(FrostScratch {
                    format,
                    width,
                    height,
                    texture,
                    state: D3D12_RESOURCE_STATE_COMMON,
                });
                cache.len() - 1
            }
        };
        let scratch = &mut cache[idx];
        let rt_to_copy = crate::host::transition(
            back,
            D3D12_RESOURCE_STATE_RENDER_TARGET,
            D3D12_RESOURCE_STATE_COPY_SOURCE,
        );
        let copy_to_rt = crate::host::transition(
            back,
            D3D12_RESOURCE_STATE_COPY_SOURCE,
            D3D12_RESOURCE_STATE_RENDER_TARGET,
        );
        let scratch_to_copy = crate::host::transition(
            &scratch.texture,
            scratch.state,
            D3D12_RESOURCE_STATE_COPY_DEST,
        );
        scratch.state = D3D12_RESOURCE_STATE_COPY_DEST;
        let scratch_to_srv = crate::host::transition(
            &scratch.texture,
            D3D12_RESOURCE_STATE_COPY_DEST,
            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
        );
        // SAFETY: an open list; live resources; the copy stays inside both
        // textures' panel-sized regions.
        unsafe {
            list.ResourceBarrier(&[rt_to_copy, scratch_to_copy]);
            let to = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(&scratch.texture),
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
            };
            let from = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(back),
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
            };
            let src_box = windows::Win32::Graphics::Direct3D12::D3D12_BOX {
                left: x,
                top: y,
                front: 0,
                right: x + width,
                bottom: y + height,
                back: 1,
            };
            list.CopyTextureRegion(&to, 0, 0, 0, &from, Some(&src_box));
            list.ResourceBarrier(&[copy_to_rt, scratch_to_srv]);
        }
        scratch.state = D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE;
        let slot = pass.next.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % BLEND_VIEWS;
        let at = (slot * 2) as usize;
        let cpu0 = D3D12_CPU_DESCRIPTOR_HANDLE { ptr: pass.cpu + at * pass.step as usize };
        let cpu1 = D3D12_CPU_DESCRIPTOR_HANDLE { ptr: pass.cpu + (at + 1) * pass.step as usize };
        let gpu = D3D12_GPU_DESCRIPTOR_HANDLE { ptr: pass.gpu + u64::from(at as u32 * pass.step) };
        let view = D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: DXGI_FORMAT_UNKNOWN,
            ViewDimension: D3D12_SRV_DIMENSION_BUFFER,
            Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                Buffer: D3D12_BUFFER_SRV {
                    FirstElement: 0,
                    NumElements: width.saturating_mul(height),
                    StructureByteStride: 4,
                    Flags: D3D12_BUFFER_SRV_FLAG_NONE,
                },
            },
        };
        let tex_view = D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: DXGI_FORMAT_UNKNOWN,
            ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
            Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                Texture2D: D3D12_TEX2D_SRV {
                    MostDetailedMip: 0,
                    MipLevels: 1,
                    PlaneSlice: 0,
                    ResourceMinLODClamp: 0.0,
                },
            },
        };
        let mode: u32 = if format == DXGI_FORMAT_R16G16B16A16_FLOAT {
            1
        } else if format == DXGI_FORMAT_R10G10B10A2_UNORM && crate::hdr::hdr_active() {
            2
        } else {
            0
        };
        let constants = [
            x,
            y,
            width,
            height,
            mode,
            crate::hdr::paper_white().to_bits(),
            blur_px.to_bits(),
            (1.06f32).to_bits(),
            (1.35f32).to_bits(),
            0,
            0,
            0,
        ];
        // SAFETY: an open list; a slot of our heap; live resources and objects.
        unsafe {
            device.CreateShaderResourceView(buffer, Some(&view), cpu0);
            device.CreateShaderResourceView(&scratch.texture, Some(&tex_view), cpu1);
            list.SetDescriptorHeaps(&[Some(pass.views.clone())]);
            list.SetGraphicsRootSignature(&pass.root);
            list.SetPipelineState(&pipeline);
            list.SetGraphicsRootDescriptorTable(0, gpu);
            list.SetGraphicsRoot32BitConstants(1, constants.len() as u32, constants.as_ptr().cast(), 0);
            list.OMSetRenderTargets(1, Some(&target), false, None);
            list.RSSetViewports(&[D3D12_VIEWPORT {
                TopLeftX: x as f32,
                TopLeftY: y as f32,
                Width: width as f32,
                Height: height as f32,
                MinDepth: 0.0,
                MaxDepth: 1.0,
            }]);
            list.RSSetScissorRects(&[windows::Win32::Foundation::RECT {
                left: x as i32,
                top: y as i32,
                right: (x + width) as i32,
                bottom: (y + height) as i32,
            }]);
            list.IASetPrimitiveTopology(windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY(4));
            list.DrawInstanced(3, 1, 0, 0);
        }
        true
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_blended(
        host: &crate::host::Host,
        list: &ID3D12GraphicsCommandList,
        target: D3D12_CPU_DESCRIPTOR_HANDLE,
        format: DXGI_FORMAT,
        buffer: &ID3D12Resource,
        [x, y]: [u32; 2],
        width: u32,
        height: u32,
    ) -> bool {
        let Some(pass) = blend_pass(&host.device) else { return false };
        let Some(pipeline) = pass.pipeline(&host.device, format) else { return false };
        let slot = pass.next.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % BLEND_VIEWS;
        let view = D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: DXGI_FORMAT_UNKNOWN,
            ViewDimension: D3D12_SRV_DIMENSION_BUFFER,
            Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                Buffer: D3D12_BUFFER_SRV {
                    FirstElement: 0,
                    NumElements: width.saturating_mul(height),
                    StructureByteStride: 4,
                    Flags: D3D12_BUFFER_SRV_FLAG_NONE,
                },
            },
        };
        let cpu = D3D12_CPU_DESCRIPTOR_HANDLE { ptr: pass.cpu + (slot * pass.step) as usize };
        let gpu = D3D12_GPU_DESCRIPTOR_HANDLE { ptr: pass.gpu + u64::from(slot * pass.step) };
        let mode: u32 = if format == DXGI_FORMAT_R16G16B16A16_FLOAT {
            1
        } else if format == DXGI_FORMAT_R10G10B10A2_UNORM && crate::hdr::hdr_active() {
            2
        } else {
            0
        };
        let constants = [
            x,
            y,
            width,
            height,
            mode,
            crate::hdr::paper_white().to_bits(),
            0,
            0,
        ];
        // SAFETY: an open list; a slot of our heap; live resources and objects.
        unsafe {
            host.device.CreateShaderResourceView(buffer, Some(&view), cpu);
            list.SetDescriptorHeaps(&[Some(pass.views.clone())]);
            list.SetGraphicsRootSignature(&pass.root);
            list.SetPipelineState(&pipeline);
            list.SetGraphicsRootDescriptorTable(0, gpu);
            list.SetGraphicsRoot32BitConstants(1, constants.len() as u32, constants.as_ptr().cast(), 0);
            list.OMSetRenderTargets(1, Some(&target), false, None);
            list.RSSetViewports(&[D3D12_VIEWPORT {
                TopLeftX: x as f32,
                TopLeftY: y as f32,
                Width: width as f32,
                Height: height as f32,
                MinDepth: 0.0,
                MaxDepth: 1.0,
            }]);
            list.RSSetScissorRects(&[windows::Win32::Foundation::RECT {
                left: x as i32,
                top: y as i32,
                right: (x + width) as i32,
                bottom: (y + height) as i32,
            }]);
            list.IASetPrimitiveTopology(windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY(4));
            list.DrawInstanced(3, 1, 0, 0);
        }
        true
    }

    /// Records into `list` the copies of the panels shown into `back` (in
    /// the copy-destination state, `width` x `height` of `format`), drawing
    /// a panel first if it changed. Returns the buffers copied from, which
    /// the caller keeps until the list has run; `None` if nothing was
    /// recorded.
    pub(crate) fn record(
        host: &crate::host::Host,
        list: &ID3D12GraphicsCommandList,
        back: &ID3D12Resource,
        format: DXGI_FORMAT,
        width: u32,
        height: u32,
    ) -> Option<Vec<ID3D12Resource>> {
        let panels = prepare(host, format, width, height)?;
        panels.record(host, list, back);
        Some(panels.0.into_iter().map(|p| p.buffer).collect())
    }

    /// A panel prepared for one output, with its immutable upload buffer and
    /// where in the output it is drawn.
    #[derive(Clone)]
    struct PanelCopy {
        buffer: ID3D12Resource,
        format: DXGI_FORMAT,
        footprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT,
        offset: [u32; 2],
        blend: Option<(u32, u32)>,
        frost_blur: f32,
    }

    /// Panels for one output, with their immutable upload buffers kept alive.
    #[derive(Clone)]
    pub(crate) struct PreparedPanels(Vec<PanelCopy>);

    impl PartialEq for PreparedPanels {
        fn eq(&self, other: &Self) -> bool {
            self.0.len() == other.0.len()
                && self.0.iter().zip(&other.0).all(|(a, b)| a.buffer == b.buffer && a.offset == b.offset)
        }
    }

    impl PreparedPanels {
        /// Records the panels into the output in copy-destination state.
        /// Opaque panels are copied; the F9 panel is alpha-blended over it.
        /// Keep this snapshot until the list has run.
        pub(crate) fn record(&self, host: &crate::host::Host, list: &ID3D12GraphicsCommandList, back: &ID3D12Resource) {
            let to = D3D12_TEXTURE_COPY_LOCATION {
                // SAFETY: a borrowed pointer the location never releases.
                pResource: unsafe { std::mem::transmute_copy(back) },
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
            };
            let mut blend = false;
            for panel in &self.0 {
                if panel.blend.is_some() {
                    blend = true;
                    continue;
                }
                let from = D3D12_TEXTURE_COPY_LOCATION {
                    // SAFETY: as above.
                    pResource: unsafe { std::mem::transmute_copy(&panel.buffer) },
                    Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                    Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: panel.footprint },
                };
                let [x, y] = panel.offset;
                // SAFETY: an open list and a copy destination matching the prepared output.
                unsafe { list.CopyTextureRegion(&to, x, y, 0, &from, None) };
            }
            if !blend {
                return;
            }
            let to_target = crate::host::transition(
                back,
                D3D12_RESOURCE_STATE_COPY_DEST,
                D3D12_RESOURCE_STATE_RENDER_TARGET,
            );
            let to_copy = crate::host::transition(
                back,
                D3D12_RESOURCE_STATE_RENDER_TARGET,
                D3D12_RESOURCE_STATE_COPY_DEST,
            );
            // SAFETY: an open list holding the back buffer in copy-destination state.
            unsafe { list.ResourceBarrier(&[to_target]) };
            let target = host.rtv(0, Some(back), None);
            for panel in &self.0 {
                if let Some((width, height)) = panel.blend {
                    if panel.frost_blur > 0.0
                        && draw_frosted(
                            host,
                            list,
                            back,
                            target,
                            panel.format,
                            &panel.buffer,
                            panel.offset,
                            width,
                            height,
                            panel.frost_blur,
                        )
                    {
                        continue;
                    }
                    draw_blended(
                        host,
                        list,
                        target,
                        panel.format,
                        &panel.buffer,
                        panel.offset,
                        width,
                        height,
                    );
                }
            }
            // SAFETY: as above; leave the list's contract (copy-destination) intact.
            unsafe { list.ResourceBarrier(&[to_copy]) };
        }
    }

    /// Prepares the shown panels for an output without recording copies yet.
    /// Used by AMD's frame-generation swap chain so both real and interpolated
    /// frames composite the same overlay snapshot.
    pub(crate) fn prepare(
        host: &crate::host::Host,
        format: DXGI_FORMAT,
        width: u32,
        height: u32,
    ) -> Option<PreparedPanels> {
        let texel = texel(format)?;
        let panels: Vec<PanelCopy> = PLACES
            .iter()
            .filter(|&&place| SLOTS[place as usize].shown.load(std::sync::atomic::Ordering::Acquire))
            .filter_map(|&place| prepare_panel_copy(host, format, texel, width, height, place))
            .collect();
        (!panels.is_empty()).then_some(PreparedPanels(panels))
    }

    /// [`prepare`] for the panel at `place`.
    #[allow(clippy::too_many_arguments)]
    fn prepare_panel_copy(
        host: &crate::host::Host,
        format: DXGI_FORMAT,
        texel: Texel,
        width: u32,
        height: u32,
        place: Place,
    ) -> Option<PanelCopy> {
        let output = Output::new(place, width, height, format);
        if place == Place::Corner && perf::off_present() {
            let ready = perf::drawn(output)?;
            return panel_copy_from(width, height, place, &ready);
        }
        let mut drawn = DRAWN[place as usize].lock().unwrap_or_else(|e| e.into_inner());
        if drawn.as_ref().is_some_and(|d| d.output != output) {
            *drawn = None;
        }
        let d = drawn.get_or_insert_with(|| Drawn { output, panel: None, number: 0 });
        if let Some((number, content)) = changed_panel(place, d.number) {
            // An unrenderable replacement must not freeze the old panel.
            // Keep retrying transient upload failures on the next present.
            d.panel = None;
            d.panel = Some(match (&content, place) {
                (Content::Perf(card), _) => prepare_corner(card, output)?,
                (Content::Menu(view), Place::Middle) => {
                    let s = menu_scale_for(width, height)?;
                    let look = Look::menu(s);
                    let picture = cards::raster_menu(view, look);
                    prepare_blend_upload(host, &picture, None, format, 0, frost_radius(s))?
                }
                (Content::Panel(panel), Place::Middle) => {
                    let s = scale(panel, width, height);
                    if !(s > 0.0) {
                        return None;
                    }
                    let look = Look::menu(s);
                    let picture = raster(panel, look);
                    prepare_upload(host, &picture, format, texel, 0)?
                }
                (Content::Panel(panel), Place::Corner) => {
                    let look = corner_look(panel, output)?;
                    let picture = raster(panel, look);
                    let backdrop = raster(&f9_backdrop(panel), look);
                    prepare_blend_upload(
                        host,
                        &picture,
                        Some(&backdrop),
                        format,
                        look.px(CORNER_INSET),
                        0.0,
                    )?
                }
                (Content::Panel(panel), Place::Top) => {
                    let look = corner_look(panel, output)?;
                    let picture = raster(panel, look);
                    prepare_upload(host, &picture, format, texel, look.px(CORNER_INSET))?
                }
                (Content::Panel(_), Place::BottomLeft | Place::TopRight) => return None,
                (Content::Banner(card), Place::Top) => prepare_banner(card, output)?,
                (Content::Note(card), Place::Top | Place::BottomLeft | Place::TopRight) => {
                    prepare_note(card, output)?
                }
                (Content::Menu(_), Place::Corner | Place::Top | Place::BottomLeft | Place::TopRight) => {
                    return None;
                }
                (Content::Banner(_), Place::Corner | Place::Middle | Place::BottomLeft | Place::TopRight) => {
                    return None;
                }
                (Content::Note(_), Place::Corner | Place::Middle) => return None,
            });
            d.number = number;
        }
        panel_copy_from(width, height, place, d.panel.as_ref()?)
    }

    /// The copy of `panel` (a prepared upload) into an output of `width` by
    /// `height`, at `place`.
    fn panel_copy_from(width: u32, height: u32, place: Place, panel: &Prepared) -> Option<PanelCopy> {
        let Prepared { buffer, format, footprint, inset, blend, frost_blur } = panel;
        let inset = *inset;
        let f = footprint.Footprint;
        if f.Width + inset > width || f.Height + inset > height {
            return None;
        }
        let offset = match place {
            Place::Middle => [(width - f.Width) / 2, (height - f.Height) / 2],
            Place::Corner => [inset, inset],
            Place::Top => [(width - f.Width) / 2, inset],
            Place::BottomLeft => [inset, height.saturating_sub(f.Height + inset)],
            Place::TopRight => [width.saturating_sub(f.Width + inset), inset],
        };
        Some(PanelCopy {
            buffer: buffer.clone(),
            format: *format,
            footprint: *footprint,
            offset,
            blend: *blend,
            frost_blur: *frost_blur,
        })
    }

    #[cfg(test)]
    mod panel_scale_tests {
        use super::super::{Band, Layout, Row, Span, Tone, ask_panel_scale, panel_scale};
        use super::*;

        #[test]
        fn panel_scale_preserves_default_rounding_and_accounts_for_desktop_scale() {
            for (percent, expected) in [(75, 0.5625), (100, 0.75), (125, 0.9375), (150, 1.125), (200, 1.5)] {
                assert_eq!(scale_for(96, 1080, 1080, percent), expected);
            }
            assert_eq!(scale_for(120, 1080, 1080, 100), 1.0);
            assert_eq!(scale_for(144, 2160, 2160, 200), 2.25);
            assert_eq!(scale_for(144, 2160, 1080, 200), 1.125);
            assert_eq!(scale_for(96, 2160, 720, 75), 0.3);
            assert_eq!(scale_for(96, 0, 720, 100), 0.75);
        }

        #[test]
        fn only_f9_uploads_are_invalidated_by_a_panel_scale_change() {
            let output = |place| Output::new(place, 1920, 1080, DXGI_FORMAT_R8G8B8A8_UNORM);
            ask_panel_scale(85);
            let original = PLACES.map(output);
            assert_eq!(panel_scale(), 85);
            for (asked, kept) in [
                (10, 50),
                (50, 50),
                (75, 75),
                (85, 85),
                (125, 125),
                (200, 200),
                (250, 250),
                (300, 300),
                (900, 300),
                (100, 100),
            ] {
                ask_panel_scale(asked);
                let [menu, corner, banner, bottom_left, top_right] = PLACES.map(output);
                assert_eq!(corner.panel_percent, Some(kept));
                assert_eq!(corner == original[1], kept == 85);
                assert_eq!(menu, original[0]);
                assert_eq!(banner, original[2]);
                assert_eq!(bottom_left, original[3]);
                assert_eq!(top_right, original[4]);
            }
        }

        #[test]
        fn large_panels_fit_both_axes_down_to_the_glyph_floor() {
            let row = Row { spans: vec![Span { column: 0, text: "x".repeat(30), tone: Tone::Text }], band: Band::Plain };
            let panel = Panel { columns: 30, rows: vec![row; 40], layout: Layout::List };
            let fit = |width: u32, height: u32, dpi: u32, panel_percent: Option<u32>| {
                let look = Look::corner(scale_for(dpi, height, height, panel_percent.unwrap_or(100)));
                let (w, h) = size(&panel, &look);
                fit_logical(w, h, panel_percent, width, height, dpi, height)
            };
            for scale in [0.375, 0.5625, 0.75, 0.9375, 1.125, 1.5] {
                let look = Look::corner(scale);
                let (w, h) = size(&panel, &look);
                let width = look.px(w + 2 * CORNER_INSET);
                let height = look.px(h + 2 * CORNER_INSET);
                assert_eq!(fit(width, 2160, 96, Some(200)), Some(look));
                assert_eq!(fit(3840, height, 96, Some(200)), Some(look));
            }
            // Even 75% at 200% desktop DPI would exceed a 720p output.
            for percent in [75, 100, 200] {
                let look = fit(1280, 720, 192, Some(percent)).unwrap();
                let picture = raster(&panel, look);
                assert_eq!(look.scale, 0.75);
                assert!(picture.width + 2 * look.px(CORNER_INSET) <= 1280);
                assert!(picture.height + 2 * look.px(CORNER_INSET) <= 720);
            }
            assert!(fit(1280, 720, 192, None).is_none());
            assert!(fit(320, 180, 96, Some(200)).is_none());
        }

        #[test]
        fn f9_translucent_shader_compiles() {
            use windows::core::s;
            assert!(crate::host::compile(BLEND_SOURCE, s!("corner"), s!("vs_5_1")).is_ok());
            assert!(crate::host::compile(BLEND_SOURCE, s!("texel"), s!("ps_5_1")).is_ok());
            assert!(crate::host::compile(FROST_SOURCE, s!("corner"), s!("vs_5_1")).is_ok());
            assert!(crate::host::compile(FROST_SOURCE, s!("texel"), s!("ps_5_1")).is_ok());
        }

        #[test]
        fn f9_background_is_translucent_and_foreground_is_opaque() {
            assert_eq!(f9_alpha([32, 32, 32], [32, 32, 32]), 194);
            assert_eq!(f9_alpha([255, 255, 255], [0, 0, 0]), 255);
        }
    }

    #[cfg(test)]
    mod frost_device_tests {
        use super::*;

        #[test]
        fn frost_pipeline_and_scratch_initialize() {
            let mut device: Option<ID3D12Device> = None;
            let made = unsafe {
                windows::Win32::Graphics::Direct3D12::D3D12CreateDevice(
                    None,
                    windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0,
                    &mut device,
                )
            };
            if made.is_err() {
                return;
            }
            let device = device.expect("device");
            let pass = frost_pass(&device).expect("frost pass");
            assert!(pass.pipeline(&device, DXGI_FORMAT_R8G8B8A8_UNORM).is_some());
            assert!(pass.pipeline(&device, DXGI_FORMAT_R16G16B16A16_FLOAT).is_some());
            assert!(pass.pipeline(&device, DXGI_FORMAT_R10G10B10A2_UNORM).is_some());
            // The scratch texture the blur copies the backdrop into.
            for format in [
                DXGI_FORMAT_R8G8B8A8_UNORM,
                DXGI_FORMAT_R16G16B16A16_FLOAT,
                DXGI_FORMAT_R10G10B10A2_UNORM,
            ] {
                let desc = D3D12_RESOURCE_DESC {
                    Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                    Width: 480,
                    Height: 650,
                    DepthOrArraySize: 1,
                    MipLevels: 1,
                    Format: format,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
                    Flags: D3D12_RESOURCE_FLAG_NONE,
                    ..Default::default()
                };
                let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
                let mut texture: Option<ID3D12Resource> = None;
                let res = unsafe {
                    device.CreateCommittedResource(
                        &heap,
                        D3D12_HEAP_FLAG_NONE,
                        &desc,
                        D3D12_RESOURCE_STATE_COMMON,
                        None,
                        &mut texture,
                    )
                };
                assert!(res.is_ok(), "scratch texture for format {}", format.0);
            }
        }
    }
}

#[cfg(test)]
mod theme_tests {
    use super::*;

    #[test]
    fn small_f9_glyphs_keep_the_last_partial_column() {
        let look = Look::corner(0.5625); // 75% at 96 DPI.
        let mut panel = Panel { columns: 5, rows: vec![Row { band: Band::Plain, spans: vec![] }], layout: Layout::List };
        let blank = raster(&panel, look);
        panel.rows[0].spans.push(Span { column: 2, text: "H".into(), tone: Tone::Text });
        let image = raster(&panel, look);
        let x = look.px(look.margin + 2 * CELL_W) + 5;
        assert!((0..image.height).any(|y| {
            let i = (y * image.width + x) as usize;
            image.pixels[i] != blank.pixels[i]
        }));
    }

    #[test]
    fn slider_hit_testing_follows_the_rendered_grid() {
        let panel = Panel {
            columns: 76,
            layout: Layout::List,
            rows: vec![
                Row { band: Band::Title, spans: vec![] },
                Row { band: Band::Rule, spans: vec![] },
                Row {
                    band: Band::Slider { selected: true, start: 34, end: 57, mark: u16::MAX },
                    spans: vec![],
                },
            ],
        };
        for (width, height) in [(1280, 720), (1920, 1080), (3840, 2160), (3440, 1440)] {
            let output = (width, height);
            let s = scale(&panel, width, height);
            let image = raster(&panel, Look::menu(s));
            let x = ((MARGIN + 57 * CELL_W) as f32 * s) as u32;
            let y = ((1 + TITLE_H + RULE_H + ROW_H / 2) as f32 * s) as u32;
            assert_eq!(image.pixels[(y * image.width + x) as usize], palette().fg);
            let u = ((width - image.width) / 2 + x) as f32 / width as f32;
            let v = ((height - image.height) / 2 + y) as f32 / height as f32;
            let column = slider_column(&panel, output, [u, v], false).unwrap();
            assert!((column - 57.0).abs() < 0.001);
            assert_eq!(slider_column(&panel, output, [u, 0.0], false), None);
            assert_eq!(slider_column(&panel, output, [u, 0.0], true), Some(column));
        }
        assert_eq!(slider_column(&panel, (400, 300), [0.5; 2], true), None);
    }

    #[test]
    fn overlay_palette_parses_presets_and_token_overrides() {
        assert_eq!(OverlayPalette::parse("ember"), OverlayPalette::EMBER);
        assert_eq!(OverlayPalette::parse("paper"), OverlayPalette::PAPER);
        assert_eq!(OverlayPalette::parse("ink"), OverlayPalette::INK);
        assert_eq!(OverlayPalette::parse("aurora"), OverlayPalette::AURORA);
        assert_eq!(OverlayPalette::parse("unknown"), OverlayPalette::AURORA);

        let custom = OverlayPalette::parse("obsidian;accent=#ff5500;bg=#101010;ok=#00ff88");
        assert_eq!(custom.bg, [0x10, 0x10, 0x10]);
        assert_eq!(custom.accent, [0xff, 0x55, 0x00]);
        assert_eq!(custom.ok, [0x00, 0xff, 0x88]);
        assert_eq!(custom.fg, OverlayPalette::OBSIDIAN.fg);
    }
}

