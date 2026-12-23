//! The settings menu over the game: toggled with F10, driven by a pad's
//! d-pad or left stick, A and B and the shoulders, or by the keyboard's
//! arrows, Enter, Escape, Tab and the page keys (`crate::modules::gameinput`
//! gives the buttons held at each of its polls). The menu takes the input
//! while open and through release of the closing press. Other held inputs
//! can delay handoff only briefly. Drawn by `larp_gpu::overlay`.

mod fov;

use std::time::{Duration, Instant};

use larp_game::settings::{Page, Target, When};
use larp_gpu::overlay::{self, Band, MenuNav, MenuRow, MenuSlider, MenuView, Tone};
use larp_gpu::ui_lang;

use crate::modules::gameinput::mnk;
use crate::vehicle::AutoCenterMode;

use super::{Pick, QUEUED, State, save_choice, state, zh, zh_controls};

/// The menu's actions, as bits of what is held.
pub const UP: u32 = 1;
pub const DOWN: u32 = 2;
pub const LEFT: u32 = 4;
pub const RIGHT: u32 = 8;
pub const CONFIRM: u32 = 0x10;
pub const BACK: u32 = 0x20;
pub const PREV_PAGE: u32 = 0x40;
pub const NEXT_PAGE: u32 = 0x80;
pub const TOGGLE: u32 = 0x100;
/// F7 switches the `first_person` option even when the menu is closed.
pub const FIRST_PERSON: u32 = 0x200;
/// Keep each host slot and the selected HID input distinct from Escape
/// until we compute navigation edges. Only the closing sources get a hold.
pub(crate) const PAD_BACK: u32 = 0x400;
pub(crate) const BACK_PADS: usize = 5;
pub(crate) const SCRIPT_BACK: u32 = PAD_BACK << BACK_PADS;
const BACK_SOURCES: u32 = BACK | SCRIPT_BACK | (((1 << BACK_PADS) - 1) * PAD_BACK);

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct BackPads {
    pub held: u32,
    pub ids: [u64; BACK_PADS],
}

const DIRECTIONS: u32 = UP | DOWN | LEFT | RIGHT;
/// A direction held repeats after this, then this often.
const REPEAT_AFTER: Duration = Duration::from_millis(350);
const REPEAT_EVERY: Duration = Duration::from_millis(90);
/// Bound the wait for neutral input after closing (#1078, @oVolkra's #1118).
const SWALLOW_MAX: Duration = Duration::from_secs(2);

/// Options shown at once; the list scrolls past them.
const VISIBLE: usize = 10;
const LABEL_AT: u16 = 2;
const VALUE_AT: u16 = 28;
const WHEN_AT: u16 = 43;
/// Rows of the selected option's description in the panel (tests only).
#[cfg(test)]
const ABOUT_ROWS: usize = 3;
const PAGES: [Page; 2] = [Page::Picture, Page::Untested];
const CONTROLS_PAGE: usize = 2;
const NR_PAGE: usize = 3;
const PAGE_COUNT: usize = 4;

const AIM_SENS_STEPS: &[f32] = &[
    0.0004, 0.0006, 0.0008, 0.0010, 0.0012, 0.0015, 0.0018, 0.0022, 0.0026, 0.0030, 0.0040, 0.0050,
    0.0060,
];

const STICK_SENS_STEPS: &[f32] = &[0.045, 0.075, 0.100, 0.135, 0.175, 0.220, 0.280, 0.350];

#[derive(Clone, Copy, Debug)]
enum ControlRow {
    Group(&'static str),
    AimSensitivity,
    StickSensitivity,
    InvertY,
    SprintMode,
    KeyboardDriving,
    VehicleAutoCenter,
    NativeActions,
    WheelWeaponSwitch,
    AutoPadLayout,
    PromptStyle,
    Bind(usize),
    ResetDefaults,
}

fn control_bind(key: &str) -> Option<ControlRow> {
    mnk::CONTROLS.iter().position(|m| m.key == key).map(ControlRow::Bind)
}

fn control_rows() -> Vec<ControlRow> {
    let mut rows = vec![
        ControlRow::Group(ui_lang::t("鼠标", "Mouse")),
        ControlRow::AimSensitivity,
        ControlRow::StickSensitivity,
        ControlRow::InvertY,
        ControlRow::WheelWeaponSwitch,
        ControlRow::Group(ui_lang::t("键盘", "Keyboard")),
        ControlRow::SprintMode,
        ControlRow::KeyboardDriving,
        ControlRow::VehicleAutoCenter,
        ControlRow::NativeActions,
        ControlRow::AutoPadLayout,
        ControlRow::PromptStyle,
    ];
    let groups: [(&'static str, &[&str]); 6] = [
        (
            ui_lang::t("额外 PC 按键", "Extra PC keys"),
            &["Headlights", "QuickThrow", "SwitchShoulder", "Dive", "VehicleAim", "Focus"],
        ),
        (
            ui_lang::t("载具与飞机", "Vehicles and aircraft"),
            &[
                "Horn",
                "Handbrake",
                "AircraftYawLeft",
                "AircraftYawRight",
                "AircraftPitchForward",
                "AircraftPitchBack",
                "AircraftGear",
            ],
        ),
        (
            ui_lang::t("移动与冲刺", "Movement and sprint"),
            &["MoveUp", "MoveDown", "MoveLeft", "MoveRight", "Sprint"],
        ),
        (
            ui_lang::t("战斗与动作", "Combat and actions"),
            &["RT", "LT", "A", "B", "X", "Y", "LB", "RB", "LS", "RS"],
        ),
        (
            ui_lang::t("手机与菜单", "Phone and menus"),
            &["Menu", "View", "DpadUp", "DpadDown", "DpadLeft", "DpadRight"],
        ),
        (
            ui_lang::t("小游戏右摇杆操作", "Minigame right stick controls"),
            &["RightStickMouse", "LookUp", "LookDown", "LookLeft", "LookRight"],
        ),
    ];
    for (title, keys) in groups {
        rows.push(ControlRow::Group(title));
        for key in keys {
            if let Some(row) = control_bind(key) {
                rows.push(row);
            }
        }
    }
    rows.push(ControlRow::ResetDefaults);
    rows
}

fn is_control_group(row: ControlRow) -> bool {
    matches!(row, ControlRow::Group(_))
}

/// The cursor rests on a setting, never on a heading.
fn snap_control(list: &[ControlRow], at: usize) -> usize {
    let mut at = at.min(list.len().saturating_sub(1));
    while matches!(list.get(at), Some(ControlRow::Group(_))) {
        at += 1;
    }
    if at >= list.len() { 0 } else { at }
}

fn step_control(list: &[ControlRow], from: usize, step: isize) -> usize {
    let n = list.len() as isize;
    let mut at = from as isize;
    for _ in 0..n {
        at = (at + step).rem_euclid(n);
        if !is_control_group(list[at as usize]) {
            return at as usize;
        }
    }
    from
}

/// A heading is never left alone at the foot of a page: the page breaks
/// before it, so it opens the next page.
fn control_page_ranges(list: &[ControlRow]) -> Vec<std::ops::Range<usize>> {
    let mut ranges = Vec::new();
    let mut start = 0;
    while start < list.len() {
        let mut end = (start + VISIBLE).min(list.len());
        if end < list.len() && end - 1 > start && is_control_group(list[end - 1]) {
            end -= 1;
        }
        ranges.push(start..end);
        start = end;
    }
    if ranges.is_empty() {
        ranges.push(0..0);
    }
    ranges
}

fn first_control_in(list: &[ControlRow], range: &std::ops::Range<usize>) -> usize {
    range.clone().find(|&at| !is_control_group(list[at])).unwrap_or(range.start)
}

fn last_control_in(list: &[ControlRow], range: &std::ops::Range<usize>) -> usize {
    range.clone().rev().find(|&at| !is_control_group(list[at])).unwrap_or(range.start)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NrRow {
    AntiTrail,
    Enabled,
    Model,
    SmallLayers,
    Optimized,
    ResolutionScale,
    FollowInputRes,
    Style,
    Intensity,
    Passes,
    ResidualIntensity,
    ResidualLimit,
    ResidualTemporal,
    TemporalStability,
    OutputSmooth,
    Look,
    LookMode,
    Sharpness,
    FaceDetail,
    SkinProtection,
    SkinIndependent,
    StyleGrade,
    StyleGradeAccel,
    Preprocess,
    Passthrough,
    Placement,
    Backend,
}

const NR_ROWS: [NrRow; 27] = [
    NrRow::AntiTrail,
    NrRow::Enabled,
    NrRow::Model,
    NrRow::SmallLayers,
    NrRow::Optimized,
    NrRow::ResolutionScale,
    NrRow::FollowInputRes,
    NrRow::Style,
    NrRow::Intensity,
    NrRow::Passes,
    NrRow::ResidualIntensity,
    NrRow::ResidualLimit,
    NrRow::ResidualTemporal,
    NrRow::TemporalStability,
    NrRow::OutputSmooth,
    NrRow::Look,
    NrRow::LookMode,
    NrRow::Sharpness,
    NrRow::FaceDetail,
    NrRow::SkinProtection,
    NrRow::SkinIndependent,
    NrRow::StyleGrade,
    NrRow::StyleGradeAccel,
    NrRow::Preprocess,
    NrRow::Passthrough,
    NrRow::Placement,
    NrRow::Backend,
];

type NrChoice = (&'static str, &'static str, &'static str);

const NR_ENABLED: [NrChoice; 2] = [("false", "关闭", "Off"), ("true", "开启", "On")];
const NR_MODEL: [NrChoice; 4] = [
    ("0", "Small FP8（快速）", "Small FP8 (fast)"),
    ("1", "Small FP8 优化", "Small FP8 Optimized"),
    ("2", "Full（Silver Aardwold）", "Full (Silver Aardwold)"),
    ("3", "Full 优化 INT4", "Full Optimized INT4"),
];
const NR_SMALL_LAYERS: [NrChoice; 4] = [
    ("auto", "自动（质量）", "Auto (Quality)"),
    ("0", "质量", "Quality"),
    ("2", "均衡", "Balanced"),
    ("3", "超级性能", "Ultra Performance"),
];
const NR_RES_SCALE: [NrChoice; 5] = [
    ("1.00", "100% 超清", "100% Ultra"),
    ("0.85", "85% 质量", "85% Quality"),
    ("0.75", "75% 均衡", "75% Balanced"),
    ("0.67", "67% 性能", "67% Performance"),
    ("0.50", "50% 超级性能", "50% Ultra Perf"),
];
const NR_INTENSITY: [NrChoice; 4] = [
    ("auto", "自动", "Auto"),
    ("0.50", "0.50", "0.50"),
    ("0.75", "0.75", "0.75"),
    ("1.00", "1.00", "1.00"),
];
const NR_PASSES: [NrChoice; 4] = [
    ("1", "1 通道", "1 pass"),
    ("2", "2 通道", "2 passes"),
    ("3", "3 通道", "3 passes"),
    ("4", "4 通道", "4 passes"),
];
const NR_STYLE: [NrChoice; 5] = [
    ("0", "标准", "Standard"),
    ("1", "自然", "Natural"),
    ("2", "电影", "Cinematic"),
    ("3", "均衡电影", "Balanced Cinema"),
    ("4", "完整 N 观感", "Full N Look"),
];
const NR_LOOK: [NrChoice; 2] = [
    ("0", "标准（NVIDIA）", "Standard (NVIDIA)"),
    ("1", "AMDNR 柔和", "AMDNR soft"),
];
const NR_SHARPNESS: [NrChoice; 5] = [
    ("0.00", "关闭（0.00）", "Off (0.00)"),
    ("0.10", "0.10", "0.10"),
    ("0.25", "0.25", "0.25"),
    ("0.50", "0.50", "0.50"),
    ("0.75", "0.75", "0.75"),
];
const NR_RESIDUAL_INTENSITY: [NrChoice; 4] = [
    ("auto", "自动", "Auto"),
    ("0.50", "0.50", "0.50"),
    ("0.75", "0.75", "0.75"),
    ("1.00", "1.00", "1.00"),
];
const NR_RESIDUAL_LIMIT: [NrChoice; 4] = [
    ("auto", "自动", "Auto"),
    ("0.20", "0.20", "0.20"),
    ("0.32", "0.32", "0.32"),
    ("0.50", "0.50", "0.50"),
];
const NR_TEMPORAL_STABILITY: [NrChoice; 7] = [
    ("auto", "自动", "Auto"),
    ("0.00", "关闭（0.00）", "Off (0.00)"),
    ("0.25", "0.25", "0.25"),
    ("0.35", "0.35", "0.35"),
    ("0.50", "0.50", "0.50"),
    ("0.65", "0.65", "0.65"),
    ("0.80", "0.80", "0.80"),
];
const NR_OUTPUT_SMOOTH: [NrChoice; 6] = [
    ("auto", "自动", "Auto"),
    ("0.00", "关闭（0.00）", "Off (0.00)"),
    ("0.20", "0.20", "0.20"),
    ("0.40", "0.40", "0.40"),
    ("0.60", "0.60", "0.60"),
    ("0.80", "0.80", "0.80"),
];
const NR_ON_OFF: [NrChoice; 2] = [("false", "关", "Off"), ("true", "开", "On")];
const NR_AUTO_ON_OFF: [NrChoice; 3] = [
    ("auto", "自动", "Auto"),
    ("false", "关", "Off"),
    ("true", "开", "On"),
];
const NR_OPTIMIZED: [NrChoice; 4] = [
    ("auto", "自动（质量）", "Auto (Quality)"),
    ("0", "质量", "Quality"),
    ("2", "均衡", "Balanced"),
    ("3", "超级性能", "Ultra Performance"),
];
const NR_PASSTHROUGH: [NrChoice; 3] = [
    ("auto", "自动", "Auto"),
    ("false", "关（走 Vulkan）", "Off (Vulkan bridge)"),
    ("true", "开（原生 D3D12）", "On (native D3D12)"),
];
const NR_FIXED_PLACEMENT: [NrChoice; 1] = [("", "超分之前", "Before upscaling")];
const NR_FIXED_BACKEND: [NrChoice; 1] = [("", "Mochizuki", "Mochizuki")];
const NR_FORCED_OFF: [NrChoice; 1] = [("false", "关", "Off")];

fn nr_choices(row: NrRow) -> &'static [NrChoice] {
    match row {
        NrRow::AntiTrail => &NR_ON_OFF,
        NrRow::Enabled => &NR_ENABLED,
        NrRow::Model => &NR_MODEL,
        NrRow::SmallLayers => &NR_SMALL_LAYERS,
        NrRow::ResolutionScale => &NR_RES_SCALE,
        NrRow::FollowInputRes => {
            if super::nr::follow_input_res_allowed() {
                &NR_AUTO_ON_OFF
            } else {
                &NR_FORCED_OFF
            }
        }
        NrRow::Intensity => &NR_INTENSITY,
        NrRow::Passes => &NR_PASSES,
        NrRow::ResidualIntensity => &NR_RESIDUAL_INTENSITY,
        NrRow::ResidualLimit => &NR_RESIDUAL_LIMIT,
        NrRow::ResidualTemporal => &NR_AUTO_ON_OFF,
        NrRow::TemporalStability => &NR_TEMPORAL_STABILITY,
        NrRow::OutputSmooth => &NR_OUTPUT_SMOOTH,
        NrRow::Style => &NR_STYLE,
        NrRow::Look => &NR_LOOK,
        NrRow::LookMode => &NR_AUTO_ON_OFF,
        NrRow::Sharpness => &NR_SHARPNESS,
        NrRow::FaceDetail | NrRow::SkinProtection | NrRow::SkinIndependent => &NR_ON_OFF,
        NrRow::Optimized => &NR_OPTIMIZED,
        NrRow::StyleGrade | NrRow::StyleGradeAccel | NrRow::Preprocess => &NR_AUTO_ON_OFF,
        NrRow::Passthrough => &NR_PASSTHROUGH,
        NrRow::Placement => &NR_FIXED_PLACEMENT,
        NrRow::Backend => &NR_FIXED_BACKEND,
    }
}

fn nr_key(row: NrRow) -> Option<&'static str> {
    match row {
        NrRow::AntiTrail => Some("VdlNrAntiTrail"),
        NrRow::Enabled => Some("Enabled"),
        NrRow::Model => Some("MochiModel"),
        NrRow::SmallLayers => Some("MochiSmallOptimizedLayers"),
        NrRow::ResolutionScale => Some("MochiResolutionScale"),
        NrRow::FollowInputRes => Some("MochiFollowInputRes"),
        NrRow::Intensity => Some("MochiIntensity"),
        NrRow::Passes => Some("MochiPasses"),
        NrRow::ResidualIntensity => Some("AmdResidualIntensity"),
        NrRow::ResidualLimit => Some("AmdResidualLimit"),
        NrRow::ResidualTemporal => Some("AmdResidualTemporal"),
        NrRow::TemporalStability => Some("AmdTemporalStability"),
        NrRow::OutputSmooth => Some("AmdLmxxfOutputSmooth"),
        NrRow::Style => Some("MochiStyle"),
        NrRow::Look => Some("AmdNrLook"),
        NrRow::LookMode => Some("MochiLookMode"),
        NrRow::Sharpness => Some("AmdSharpness"),
        NrRow::FaceDetail => Some("AmdFaceDetail"),
        NrRow::SkinProtection => Some("SkinProtection"),
        NrRow::SkinIndependent => Some("MochiSkinIndependent"),
        NrRow::Optimized => Some("MochiOptimizedLayers"),
        NrRow::StyleGrade => Some("MochiStyleGrade"),
        NrRow::StyleGradeAccel => Some("MochiStyleGradeAccel"),
        NrRow::Preprocess => Some("MochiPreprocess"),
        NrRow::Passthrough => Some("MochiD3D12Passthrough"),
        NrRow::Placement | NrRow::Backend => None,
    }
}

fn nr_raw(row: NrRow) -> String {
    if row == NrRow::Enabled {
        return if super::nr::enabled() { "true" } else { "false" }.to_string();
    }
    if row == NrRow::FollowInputRes && !super::nr::follow_input_res_allowed() {
        return "false".to_string();
    }
    let raw = nr_key(row)
        .and_then(super::nr::value)
        .unwrap_or_default();
    if row == NrRow::ResolutionScale && raw.trim().is_empty() {
        return super::nr::DEFAULT_RES_SCALE.to_string();
    }
    raw
}

fn nr_index_of(row: NrRow, raw: &str) -> Option<usize> {
    if let Some(idx) = nr_choices(row).iter().position(|c| c.0.eq_ignore_ascii_case(raw)) {
        return Some(idx);
    }
    let current: f32 = raw.trim().parse().ok()?;
    nr_choices(row).iter().position(|c| {
        c.0.parse::<f32>()
            .map(|value| (value - current).abs() < 1e-4)
            .unwrap_or(false)
    })
}

fn nr_current_idx(row: NrRow) -> usize {
    let raw = nr_raw(row);
    nr_index_of(row, &raw).unwrap_or(0)
}

fn nr_choice_count(row: NrRow) -> usize {
    nr_choices(row).len().max(1)
}

fn nr_choice_text(row: NrRow, idx: usize) -> String {
    let Some(choice) = nr_choices(row).get(idx) else {
        return String::new();
    };
    if ui_lang::in_english() { choice.2 } else { choice.1 }.to_string()
}

fn nr_value_text(row: NrRow) -> String {
    let raw = nr_raw(row);
    if let Some(idx) = nr_index_of(row, &raw) {
        nr_choice_text(row, idx)
    } else if raw.is_empty() {
        nr_choice_text(row, 0)
    } else {
        raw
    }
}

fn nr_locked_by_anti_trail(row: NrRow) -> bool {
    matches!(
        row,
        NrRow::ResidualTemporal | NrRow::TemporalStability | NrRow::OutputSmooth | NrRow::LookMode
    ) && super::nr::anti_trail_enabled()
}

fn nr_row_view(row: NrRow) -> (&'static str, String, &'static str, &'static str) {
    let value = nr_value_text(row);
    if nr_locked_by_anti_trail(row) {
        let label = match row {
            NrRow::ResidualTemporal => ui_lang::t("残差时域", "Residual temporal"),
            NrRow::TemporalStability => ui_lang::t("时域稳定", "Temporal stability"),
            NrRow::OutputSmooth => ui_lang::t("输出平滑", "Output smoothing"),
            NrRow::LookMode => ui_lang::t("NR 观感调整", "Adjust NR look"),
            _ => "",
        };
        return (
            label,
            value,
            ui_lang::t("受抗拖影控制", "Anti-trail locked"),
            ui_lang::t(
                "开启抗拖影时 该参数受抗拖影控制 无法更改",
                "While anti-trail is on, this setting is controlled by anti-trail and cannot be changed.",
            ),
        );
    }
    match row {
        NrRow::AntiTrail => (
            ui_lang::t("抗拖影（重启生效）", "Anti-trail (restart)"),
            value,
            ui_lang::t("重启生效", "Next start"),
            ui_lang::t(
                "仅在开启神经渲染时生效，默认关闭；开启后关闭 NR内部时域/历史混合链/残差时域/时域稳定等参数，并一定程度上带来噪点/闪烁/观感变化或略微小幅度性能下降",
                "Only applies while Neural Rendering is on; off by default. When enabled, turns off NR internal temporal/history mixing chains, residual temporal, temporal stability and similar parameters, which may cause some noise/flicker/look changes or a slight performance drop.",
            ),
        ),
        NrRow::Enabled => (
            ui_lang::t("神经渲染", "Neural Rendering"),
            value,
            ui_lang::t("立即生效", "At once"),
            ui_lang::t(
                "望月神经渲染总开关；确认后通过 F11 热键立即切换，无需重启；关闭时画面直通。",
                "Master Mochizuki NR switch; applies live via the F11 toggle without restarting. Off passes the frame through.",
            ),
        ),
        NrRow::Model => (
            ui_lang::t("望月模型", "Mochizuki model"),
            value,
            ui_lang::t("重启生效", "Next start"),
            ui_lang::t(
                "望月 0.1.1 的 4 套网络：Small FP8 最快；Small 优化用 INT4；Full 更重；Full 优化 INT4 省显存。",
                "Four Mochizuki 0.1.1 networks: Small FP8 is fastest; Small Optimized uses INT4; Full is heavier; Full INT4 saves VRAM.",
            ),
        ),
        NrRow::SmallLayers => (
            ui_lang::t("Small 量化层", "Small INT4 layers"),
            value,
            ui_lang::t("重启生效", "Next start"),
            ui_lang::t(
                "仅 Small FP8 优化模型生效：质量最精细，均衡/超级性能逐级更快、更省显存。",
                "Only for Small FP8 Optimized: Quality is finest; Performance and Ultra are progressively faster and lighter.",
            ),
        ),
        NrRow::ResolutionScale => (
            ui_lang::t("NR 分辨率", "NR resolution"),
            value,
            ui_lang::t("重启生效", "Next start"),
            ui_lang::t(
                "望月内部工作分辨率，按 33%–100% 缩放；越低越快越省显存，细节越少。",
                "Mochizuki's internal working resolution (33%-100%); lower is faster and lighter with fewer details.",
            ),
        ),
        NrRow::FollowInputRes => {
            if super::nr::follow_input_res_allowed() {
                (
                    ui_lang::t("跟随输入分辨率", "Follow input res"),
                    value,
                    ui_lang::t("重启生效", "Next start"),
                    ui_lang::t(
                        "开启后直接跟随游戏动态分辨率（DRS）输入变化，避免额外缩放；一般保持自动。",
                        "Follows the game's dynamic resolution (DRS) input directly; normally leave on Auto.",
                    ),
                )
            } else {
                (
                    ui_lang::t("跟随输入分辨率", "Follow input res"),
                    value,
                    ui_lang::t("重启生效", "Next start"),
                    ui_lang::t(
                        "0.6.1 起强制关闭，避免显存不足时双分辨率反复重建；设置环境变量 LARP_NR_FOLLOW_INPUT_RES=1 可开启。",
                        "Forced off since 0.6.1 to avoid dual-resolution rebuild loops under low VRAM; set LARP_NR_FOLLOW_INPUT_RES=1 to enable.",
                    ),
                )
            }
        }
        NrRow::Intensity => (
            ui_lang::t("渲染强度", "Intensity"),
            value,
            ui_lang::t("重启生效", "Next start"),
            ui_lang::t(
                "望月网络改写画面的强度：1.0 完整、0.5 更保守、0 基本不动；自动由 AMD-NR 决定。",
                "How strongly Mochizuki edits the frame: 1.0 full, 0.5 gentler, 0 barely changes; Auto lets AMD-NR decide.",
            ),
        ),
        NrRow::Passes => (
            ui_lang::t("神经通道", "Neural passes"),
            value,
            ui_lang::t("重启生效", "Next start"),
            ui_lang::t(
                "每帧运行神经网络的次数：1 次最省；2–4 次画质可能更细，耗时约 2–4 倍。",
                "Network runs per frame: 1 is cheapest; 2-4 may add detail at about 2x-4x cost.",
            ),
        ),
        NrRow::ResidualIntensity => (
            ui_lang::t("残差强度", "Residual strength"),
            value,
            ui_lang::t("重启生效", "Next start"),
            ui_lang::t(
                "控制 NR 残差混回原画面的比例，越高神经改动越明显；默认自动。",
                "How much NR residual is blended back; higher means stronger neural changes. Default Auto.",
            ),
        ),
        NrRow::ResidualLimit => (
            ui_lang::t("残差上限", "Residual limit"),
            value,
            ui_lang::t("重启生效", "Next start"),
            ui_lang::t(
                "限制残差最大幅度，越高细节越多，但更易过锐或出现噪点；默认自动。",
                "Caps residual magnitude; higher adds detail but risks over-sharpening and noise. Default Auto.",
            ),
        ),
        NrRow::ResidualTemporal => (
            ui_lang::t("残差时域", "Residual temporal"),
            value,
            ui_lang::t("重启生效", "Next start"),
            ui_lang::t(
                "NR 残差是否跨帧保留/时域累积；关闭可减少运动拖影，补帧倍率高时建议关闭。",
                "Whether NR residual is kept across frames (temporal accumulation); off reduces motion trails and is recommended with high frame generation.",
            ),
        ),
        NrRow::TemporalStability => (
            ui_lang::t("时域稳定", "Temporal stability"),
            value,
            ui_lang::t("重启生效", "Next start"),
            ui_lang::t(
                "跨帧稳定性，越高越少闪烁但运动残影更明显；默认自动（约 0.65–0.70），补帧拖影可降 0.35/0.25/关闭。",
                "Cross-frame stability: higher reduces shimmer but can add motion trails. Default Auto (~0.65-0.70); lower to 0.35/0.25/Off to reduce trails with frame generation.",
            ),
        ),
        NrRow::OutputSmooth => (
            ui_lang::t("输出平滑", "Output smoothing"),
            value,
            ui_lang::t("重启生效", "Next start"),
            ui_lang::t(
                "NR 输出与上一帧的平滑混合，越高越稳但拖尾越明显；补帧开启时建议降低或关闭。",
                "How much NR output is blended with the previous frame; higher is steadier but adds trails, especially with frame generation. Lower or turn off with frame generation.",
            ),
        ),
        NrRow::Style => (
            ui_lang::t("NR 风格", "NR style"),
            value,
            ui_lang::t("重启生效", "Next start"),
            ui_lang::t(
                "望月风格：标准中性；自然/电影为 NVIDIA 观感；均衡电影/完整 N 观感为 AMDNR 高光安全调色。",
                "Standard neutral; Natural/Cinematic NVIDIA look; Balanced Cinema/Full N Look AMDNR highlight-safe grading.",
            ),
        ),
        NrRow::Look => (
            ui_lang::t("NR 观感", "NR look"),
            value,
            ui_lang::t("重启生效", "Next start"),
            ui_lang::t(
                "NR 色彩观感：标准对齐 NVIDIA（默认）；AMDNR 柔和更接近早期版本，画面更克制。",
                "NR color look: Standard matches NVIDIA (default); AMDNR soft is the earlier, gentler picture.",
            ),
        ),
        NrRow::LookMode => (
            ui_lang::t("NR 观感调整", "Adjust NR look"),
            value,
            ui_lang::t("重启生效", "Next start"),
            ui_lang::t(
                "开启 RenoDX 后期亮度、色调、细节、光晕和稳定塑形；关闭只保留神经输出。默认自动。",
                "Enables RenoDX post-NR tone, detail, halo and stabilization shaping; off keeps neural output. Default Auto.",
            ),
        ),
        NrRow::Sharpness => (
            ui_lang::t("锐化（CAS）", "Sharpening (CAS)"),
            value,
            ui_lang::t("重启生效", "Next start"),
            ui_lang::t(
                "望月神经通道后追加 AMDNR CAS 锐化，0.00 关闭；推荐从 0.10 左右开始。",
                "AMDNR CAS sharpening after Mochizuki's neural pass; 0.00 is off; around 0.10 is a good start.",
            ),
        ),
        NrRow::FaceDetail => (
            ui_lang::t("脸部细节", "Face detail"),
            value,
            ui_lang::t("重启生效", "Next start"),
            ui_lang::t(
                "用额外神经处理增强人物面部结构细节；脸部过锐或出现纹理异常时可关闭。",
                "Adds extra neural structure detail to faces; turn off if faces look over-sharpened or artifacted.",
            ),
        ),
        NrRow::SkinProtection => (
            ui_lang::t("皮肤保护", "Skin protection"),
            value,
            ui_lang::t("重启生效", "Next start"),
            ui_lang::t(
                "保护皮肤区域不被 NR 过度改写；通常保持开启，可减少皮肤纹理异常。",
                "Protects skin regions from over-editing by NR; normally on, reduces skin artifacts.",
            ),
        ),
        NrRow::SkinIndependent => (
            ui_lang::t("皮肤独立细节", "Skin detail independent"),
            value,
            ui_lang::t("重启生效", "Next start"),
            ui_lang::t(
                "皮肤区域使用独立细节稳定处理；关闭后与周围画面共用同一套稳定参数。",
                "Skin regions get their own detail stability; off shares one stability setting with the rest.",
            ),
        ),
        NrRow::StyleGrade => (
            ui_lang::t("风格调色", "Style grading"),
            value,
            ui_lang::t("重启生效", "Next start"),
            ui_lang::t(
                "启用望月内置风格调色通道（对齐 NVIDIA）；自动由 AMD-NR 按显卡决定。",
                "Applies Mochizuki's built-in style grading (matches NVIDIA); Auto lets AMD-NR decide per GPU.",
            ),
        ),
        NrRow::StyleGradeAccel => (
            ui_lang::t("调色加速", "Style grade accel"),
            value,
            ui_lang::t("重启生效", "Next start"),
            ui_lang::t(
                "硬件加速风格调色通道，RDNA 4 自动开启；仅在出现异常时才建议关闭。",
                "Hardware-accelerated style grading; Auto turns it on for RDNA 4; turn off only if it causes issues.",
            ),
        ),
        NrRow::Preprocess => (
            ui_lang::t("输入预处理", "Preprocess"),
            value,
            ui_lang::t("重启生效", "Next start"),
            ui_lang::t(
                "网络输入前的曝光、对比度、饱和度预处理总开关；一般保持自动。",
                "Master switch for input exposure, contrast and saturation preprocessing; normally Auto.",
            ),
        ),
        NrRow::Optimized => (
            ui_lang::t("Full 量化层", "Full INT4 layers"),
            value,
            ui_lang::t("重启生效", "Next start"),
            ui_lang::t(
                "仅 Full 优化 INT4 模型使用：自动/质量/均衡/超级性能，控制量化层精度与速度。",
                "Only for the Full Optimized INT4 model: Auto/Quality/Performance/Ultra sets quantized-layer precision and speed.",
            ),
        ),
        NrRow::Passthrough => (
            ui_lang::t("D3D12 直通", "D3D12 passthrough"),
            value,
            ui_lang::t("重启生效", "Next start"),
            ui_lang::t(
                "自动在 RDNA 4 走原生 D3D12 计算以省去 Vulkan 桥接；失败会回退。一般保持自动。",
                "Auto uses native D3D12 compute on RDNA 4 to skip the Vulkan bridge, falling back if needed; normally Auto.",
            ),
        ),
        NrRow::Placement => (
            ui_lang::t("渲染位置", "Placement"),
            value,
            ui_lang::t("固定", "Fixed"),
            ui_lang::t(
                "神经渲染固定在 FSR 超分之前，使用渲染分辨率与游戏运动矢量；不可修改。",
                "NR always runs before FSR upscaling with render-resolution input and game motion vectors; fixed.",
            ),
        ),
        NrRow::Backend => (
            ui_lang::t("运行后端", "Runtime"),
            value,
            ui_lang::t("固定", "Fixed"),
            ui_lang::t(
                "仅运行望月（Mochizuki）0.1.x 进程内后端，其他运行时已移除以保持精简。",
                "Runs the in-process Mochizuki 0.1.x backend only; other runtimes were removed to keep it lean.",
            ),
        ),
    }
}

fn apply_nr_choice(s: &mut State, row: NrRow, idx: usize) {
    if nr_locked_by_anti_trail(row) {
        s.menu.note = Some(
            ui_lang::t(
                "开启抗拖影时 该参数受抗拖影控制 无法更改",
                "While anti-trail is on, this setting is controlled by anti-trail and cannot be changed.",
            )
            .to_string(),
        );
        return;
    }
    if row == NrRow::Enabled {
        let want = idx == 1;
        let state = ui_lang::t(
            if want { "已开启" } else { "已关闭" },
            if want { "on" } else { "off" },
        );
        let result = super::nr::set_enabled(want);
        if result != super::nr::ToggleResult::Unavailable {
            super::notices::set_nr_enabled(want);
        }
        s.menu.note = Some(match result {
            super::nr::ToggleResult::ChangedNow => {
                if ui_lang::in_english() {
                    format!("Neural rendering {state} (live).")
                } else {
                    format!("神经渲染{state}（立即生效）。")
                }
            }
            super::nr::ToggleResult::SavedNextStart => ui_lang::t(
                "已保存开关并同步到启动器，下次启动生效。",
                "Saved and synced to the launcher; applies at the next start.",
            )
            .to_string(),
            super::nr::ToggleResult::Unchanged => {
                if ui_lang::in_english() {
                    format!("Neural rendering is already {state}.")
                } else {
                    format!("神经渲染已经是{state}状态。")
                }
            }
            super::nr::ToggleResult::Unavailable => ui_lang::t(
                "找不到或无法写入 OptiScaler.ini。",
                "OptiScaler.ini could not be found or written.",
            )
            .to_string(),
        });
        return;
    }

    if row == NrRow::FollowInputRes && !super::nr::follow_input_res_allowed() {
        s.menu.note = Some(
            ui_lang::t(
                "0.6.1 起强制关闭；设置环境变量 LARP_NR_FOLLOW_INPUT_RES=1 可开启。",
                "Forced off since 0.6.1; set LARP_NR_FOLLOW_INPUT_RES=1 to enable.",
            )
            .to_string(),
        );
        return;
    }
    let Some(key) = nr_key(row) else {
        s.menu.note = Some(
            ui_lang::t("此项固定，不需要修改。", "This is fixed and does not need changing.")
                .to_string(),
        );
        return;
    };
    let Some(choice) = nr_choices(row).get(idx) else { return };
    let name = nr_choice_text(row, idx);
    let (saved, live) = super::nr::save(key, choice.0);
    s.menu.note = Some(if saved && live {
        if ui_lang::in_english() {
            format!("Saved {name}; applied live.")
        } else {
            format!("已保存为 {name}，已立即生效。")
        }
    } else if saved {
        if ui_lang::in_english() {
            format!("Saved {name} to OptiScaler.ini; applies at the next start.")
        } else {
            format!("已保存为 {name}，下次启动生效。")
        }
    } else {
        ui_lang::t("无法写入 OptiScaler.ini。", "Could not write OptiScaler.ini.").to_string()
    });
}

fn act_on_nr(s: &mut State, act: u32) {
    let at = s.menu.cursor[NR_PAGE].min(NR_ROWS.len().saturating_sub(1));
    let row = NR_ROWS[at];
    s.menu.note = None;
    if !super::nr::installed() && act & CONFIRM != 0 {
        s.menu.note = Some(
            ui_lang::t(
                "当前未安装神经渲染运行库，请先在启动器“运行库”页安装 AMD 神经渲染依赖。",
                "Neural Rendering runtime is not installed. Install the AMD Neural Rendering dependencies from the launcher's Runtimes page first.",
            )
            .to_string(),
        );
        return;
    }

    if let Some(e) = s.menu.edit {
        let n = nr_choice_count(row).max(1);
        if act & (UP | LEFT) != 0 {
            s.menu.edit = Some((e + n - 1) % n);
        } else if act & (DOWN | RIGHT) != 0 {
            s.menu.edit = Some((e + 1) % n);
        } else if act & CONFIRM != 0 {
            s.menu.edit = None;
            apply_nr_choice(s, row, e);
        } else if act & BACK != 0 {
            s.menu.edit = None;
        }
        return;
    }

    if act & UP != 0 {
        s.menu.cursor[NR_PAGE] = (at + NR_ROWS.len() - 1) % NR_ROWS.len();
    } else if act & DOWN != 0 {
        s.menu.cursor[NR_PAGE] = (at + 1) % NR_ROWS.len();
    } else if act & LEFT != 0 {
        s.menu.page = (s.menu.page + PAGE_COUNT - 1) % PAGE_COUNT;
    } else if act & RIGHT != 0 {
        s.menu.page = (s.menu.page + 1) % PAGE_COUNT;
    } else if act & PREV_PAGE != 0 {
        let pages = pages_of(NR_ROWS.len());
        let page = (at / VISIBLE + pages - 1) % pages;
        s.menu.cursor[NR_PAGE] = (page * VISIBLE + VISIBLE - 1).min(NR_ROWS.len() - 1);
    } else if act & NEXT_PAGE != 0 {
        let pages = pages_of(NR_ROWS.len());
        let page = (at / VISIBLE + 1) % pages;
        s.menu.cursor[NR_PAGE] = page * VISIBLE;
    } else if act & CONFIRM != 0 {
        if nr_locked_by_anti_trail(row) {
            s.menu.note = Some(
                ui_lang::t(
                    "开启抗拖影时 该参数受抗拖影控制 无法更改",
                    "While anti-trail is on, this setting is controlled by anti-trail and cannot be changed.",
                )
                .to_string(),
            );
        } else if nr_choice_count(row) > 1 {
            s.menu.edit = Some(nr_current_idx(row));
        } else {
            apply_nr_choice(s, row, 0);
        }
    } else if act & BACK != 0 {
        close(s);
        return;
    }
}

fn nearest_idx(steps: &[f32], cur: f32) -> usize {
    steps
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| (*a - cur).abs().total_cmp(&(*b - cur).abs()))
        .map_or(0, |(i, _)| i)
}

#[derive(Debug)]
struct Rebind {
    control_idx: usize,
    /// Wait for the Enter/A press that started rebinding to be released first.
    wait_release: bool,
    /// A key already down when capture starts is not the player's next press.
    ignored: Vec<u8>,
}

impl Rebind {
    fn next_key(&mut self, raw_vks: &[u8]) -> Option<u8> {
        self.ignored.retain(|key| raw_vks.contains(key));
        let mut fresh = raw_vks.iter().copied().filter(|vk| *vk != 0 && !self.ignored.contains(vk));
        fresh.clone().find(|&vk| !matches!(vk, 0x10..=0x12 | 0xA0..=0xA5)).or_else(|| fresh.next())
    }
}

struct CloseHold {
    /// Only closing buttons held continuously since close can outlast the deadline.
    sources: u32,
    deadline: Instant,
}

#[derive(Default)]
pub(super) struct Menu {
    open: bool,
    page: usize,
    /// Per section: the row the cursor is on, group headings included. The
    /// window shown starts at the cursor's page.
    cursor: [usize; PAGE_COUNT],
    /// While a value is being chosen: its index in the option's picks
    /// (0 the default on settings pages).
    edit: Option<usize>,
    /// Present only while the FOV row is visible in the Picture panel.
    slider: Option<fov::Slider>,
    /// While listening for a key or Mouse1..Mouse5 click to rebind.
    rebind: Option<Rebind>,
    /// What was held at the last poll.
    held: u32,
    back_ids: [u64; BACK_PADS],
    /// The direction repeating and when it repeats next.
    repeat: Option<(u32, Instant)>,
    swallow: Option<CloseHold>,
    /// A line for the next panel (status / feedback note).
    note: Option<String>,
}

/// The options of settings page `page`, by index into the state's: not one given
/// at the launch alone.
fn on_page(s: &State, page: usize) -> Vec<usize> {
    (0..s.opts.len())
        .filter(|&i| {
            let def = s.opts[i].def;
            def.page == PAGES[page] && !def.at_launch() && !def.ini_only() && def.choices.len() > 1
        })
        .collect()
}

fn index(pick: Pick) -> usize {
    pick.map_or(0, |i| i + 1)
}

/// A row of a section: a group heading or one of its settings.
#[derive(Clone, Copy)]
enum Slot {
    Group(&'static str),
    Opt(usize),
}

/// The Picture page's groups; its settings stay in the table's order, so a
/// heading opens each run of settings of one group.
const PICTURE_GROUPS: usize = 4;

fn picture_group(key: &str) -> usize {
    match key {
        "display_mode" | "hdr" | "frame_rate" => 0,
        "upscaler" | "upscaler_mode" | "upscaler_sharpening" | "frame_generation" | "frame_generator" => 1,
        "panel_scale" | "menu_scale" | "ui_font_size" => 3,
        _ => 2,
    }
}

fn picture_group_title(group: usize) -> &'static str {
    match group {
        0 => ui_lang::t("窗口与显示", "Window & display"),
        1 => ui_lang::t("超分与帧生成", "Upscaling & frame gen"),
        2 => ui_lang::t("画面细节", "Picture detail"),
        _ => ui_lang::t("面板与界面", "Panel & interface"),
    }
}

/// The rows of settings page `page` in the order shown; the picture page
/// opens each group of settings with its heading.
fn slots_of(s: &State, page: usize) -> Vec<Slot> {
    let list = on_page(s, page);
    if page != 0 {
        return list.into_iter().map(Slot::Opt).collect();
    }
    let mut slots = Vec::with_capacity(list.len() + PICTURE_GROUPS);
    for group in 0..PICTURE_GROUPS {
        let mut opened = false;
        for &o in &list {
            if picture_group(s.opts[o].def.key) != group {
                continue;
            }
            if !opened {
                slots.push(Slot::Group(picture_group_title(group)));
                opened = true;
            }
            slots.push(Slot::Opt(o));
        }
    }
    slots
}

fn pages_of(rows: usize) -> usize {
    rows.div_ceil(VISIBLE).max(1)
}

/// The pages of a section as ranges of slot indexes, at most [`VISIBLE`]
/// rows each. A heading is never left alone at the foot: the page breaks
/// before it, so it opens the next page.
fn page_ranges(slots: &[Slot]) -> Vec<std::ops::Range<usize>> {
    let mut ranges = Vec::new();
    let mut start = 0;
    while start < slots.len() {
        let mut end = (start + VISIBLE).min(slots.len());
        if end < slots.len() && end - 1 > start && matches!(slots[end - 1], Slot::Group(_)) {
            end -= 1;
        }
        ranges.push(start..end);
        start = end;
    }
    if ranges.is_empty() {
        ranges.push(0..0);
    }
    ranges
}

/// The page `at` is shown on.
fn page_of(ranges: &[std::ops::Range<usize>], at: usize) -> usize {
    ranges.iter().position(|range| range.contains(&at)).unwrap_or(0)
}

/// `at` moved past a heading, so the cursor always rests on a setting.
fn snap_cursor(slots: &[Slot], at: usize) -> usize {
    let mut at = at.min(slots.len().saturating_sub(1));
    while matches!(slots.get(at), Some(Slot::Group(_))) {
        at += 1;
    }
    if at >= slots.len() { 0 } else { at }
}

/// `from` moved by `step` rows, wrapping, past every heading.
fn step_opt(slots: &[Slot], from: usize, step: isize) -> usize {
    let n = slots.len() as isize;
    let mut at = from as isize;
    for _ in 0..n {
        at = (at + step).rem_euclid(n);
        if matches!(slots[at as usize], Slot::Opt(_)) {
            return at as usize;
        }
    }
    from
}

/// The first and last settings of `range`.
fn first_opt_in(slots: &[Slot], range: &std::ops::Range<usize>) -> usize {
    range
        .clone()
        .find(|&at| matches!(slots[at], Slot::Opt(_)))
        .unwrap_or(range.start)
}

fn last_opt_in(slots: &[Slot], range: &std::ops::Range<usize>) -> usize {
    range
        .clone()
        .rev()
        .find(|&at| matches!(slots[at], Slot::Opt(_)))
        .unwrap_or(range.start)
}


fn pick(index: usize) -> Pick {
    index.checked_sub(1)
}

/// Hide Native when the active profile, output or backend cannot use it.
/// Recheck on confirmation too, in case the backend changed while editing.
fn hidden(def: &larp_game::settings::Setting, index: usize) -> bool {
    matches!(def.target, Target::UpscalerScale)
        && pick(index).is_some_and(|i| def.choices[i].value == 1.0)
        && !larp_gpu::dlss::native_available()
}

/// The next choice from `from` by `step` (1 or `n - 1`) of `n`, past those
/// the menu leaves out.
fn step_choice(def: &larp_game::settings::Setting, from: usize, step: usize, n: usize) -> usize {
    let mut at = from;
    for _ in 0..n {
        at = (at + step) % n;
        if !hidden(def, at) {
            break;
        }
    }
    at
}

/// The menu's share of a poll of the input (without raw keyboard keys).
pub fn input(held: u32, anything: bool) -> bool {
    input_with_keys(held, anything, &[])
}

/// The menu's share of a poll of the input: `held` actions, `anything` pressed,
/// and `raw_vks` (currently held keyboard virtual keys for live key rebinding).
/// Returns true if the title is to get no input from this poll.
pub fn input_with_keys(held: u32, anything: bool, raw_vks: &[u8]) -> bool {
    input_with_pad_ids(held, anything, raw_vks, [0; BACK_PADS]).0
}

/// Return full capture and the individual closing presses still hidden
/// from gameplay together, using the same poll and connection identities.
pub(crate) fn input_with_pad_ids(held: u32, anything: bool, raw_vks: &[u8], ids: [u64; BACK_PADS]) -> (bool, u32) {
    let mut guard = state();
    let Some(s) = guard.as_mut() else {
        return (false, 0);
    };
    let taken = poll_with_pad_ids(s, held, anything, raw_vks, ids);
    (taken, s.menu.swallow.as_ref().map_or(0, |hold| hold.sources))
}

fn poll_with_pad_ids(s: &mut State, held: u32, anything: bool, raw_vks: &[u8], ids: [u64; BACK_PADS]) -> bool {
    // Retire a replaced connection permanently, even if it returns during grace.
    // Leave the navigation mask alone so uninterrupted B is still one Back edge.
    if let Some(hold) = &mut s.menu.swallow {
        for (slot, (&old, &new)) in s.menu.back_ids.iter().zip(&ids).enumerate() {
            if old != new {
                hold.sources &= !(PAD_BACK << slot);
            }
        }
    }
    s.menu.back_ids = ids;
    poll(s, held, anything, raw_vks)
}

fn poll(s: &mut State, held: u32, anything: bool, raw_vks: &[u8]) -> bool {
    super::notices::tick(s.menu.open);
    // Switching between Escape and B without releasing both is still one
    // Back action, but a different button must not prolong the closing press.
    let escape_pressed = held & BACK != 0 && s.menu.held & BACK == 0;
    let mut pressed = held & !s.menu.held & !BACK_SOURCES;
    if held & BACK_SOURCES != 0 && s.menu.held & BACK_SOURCES == 0 {
        pressed |= BACK;
    }
    s.menu.held = held;

    // F10 is reserved even while waiting for Enter/A to go up or capturing
    // a new binding. Neither a stuck key nor a simultaneous click can trap it.
    if pressed & TOGGLE != 0 {
        if s.menu.open {
            close_with(s, TOGGLE);
        } else {
            s.menu.open = true;
            s.menu.swallow = None;
            super::nr::ensure_toggle_key();
            super::nr::ensure_defaults();
            show(s);
        }
        return true;
    }

    // While listening for a rebind, capture the next keyboard key or Mouse1..Mouse5 click.
    if s.menu.open
        && let Some(rb) = &mut s.menu.rebind
    {
        // A fresh Escape cancels even on the exact poll that releases
        // Enter/A. Otherwise it becomes an ignored key and a later click
        // or keystroke can silently save a binding.
        if rb.wait_release && !escape_pressed {
            mnk::set_capturing_rebind(false);
            let _ = mnk::take_rebind_mouse_vk();
            if held & CONFIRM == 0 {
                rb.wait_release = false;
                rb.ignored.extend_from_slice(raw_vks);
                mnk::set_capturing_rebind(true);
            }
            return true;
        }
        let mouse = mnk::take_rebind_mouse_vk();
        let key_vk = if escape_pressed { Some(0x1b) } else { mouse.or_else(|| rb.next_key(raw_vks)) };
        if let Some(vk) = key_vk {
            mnk::set_capturing_rebind(false);
            let meta = mnk::CONTROLS[rb.control_idx];
            // The next poll uses rising edges against this poll's held mask.
            // The captured key cannot navigate or repeat until pressed again.
            s.menu.rebind = None;
            s.menu.repeat = None;
            if vk == 0x1B /* Esc */ {
                s.menu.note = Some(ui_lang::t("已取消改键。", "Rebind cancelled.").to_owned());
            } else if vk == 0x2E /* Delete */ {
                s.menu.note = Some(match mnk::set_binding(meta.key, None) {
                    Ok(path) => {
                        let label = control_label(meta.key, meta.label);
                        let file = path.file_name().and_then(|n| n.to_str()).unwrap_or("bindings.ini");
                        if ui_lang::in_english() {
                            format!("Cleared {label} (saved to {file}).")
                        } else {
                            format!("已清除 {label}（已保存 {file}）。")
                        }
                    }
                    Err(e) => {
                        let label = control_label(meta.key, meta.label);
                        if ui_lang::in_english() {
                            format!("Cleared {label} but could not save ({e}).")
                        } else {
                            format!("已清除 {label}，但保存失败（{e}）。")
                        }
                    }
                });
            } else {
                let name = mnk::vk_name(vk);
                s.menu.note = Some(match mnk::set_binding(meta.key, Some(vk)) {
                    Ok(path) => {
                        let label = control_label(meta.key, meta.label);
                        let file = path.file_name().and_then(|n| n.to_str()).unwrap_or("bindings.ini");
                        if ui_lang::in_english() {
                            format!("Bound {label} -> {name} ({file}).")
                        } else {
                            format!("已绑定 {label} -> {name}（{file}）。")
                        }
                    }
                    Err(e) => {
                        let label = control_label(meta.key, meta.label);
                        if ui_lang::in_english() {
                            format!("Could not bind {label} -> {name} ({e}).")
                        } else {
                            format!("绑定 {label} -> {name} 失败（{e}）。")
                        }
                    }
                });
            }
            show(s);
        }
        return true;
    }

    if pressed & FIRST_PERSON != 0
        && let Some(o) = s.opts.iter().position(|o| o.def.target == Target::FirstPerson)
    {
        change(s, o, Some(usize::from(!crate::firstperson::on())));
        if s.menu.open {
            show(s);
        }
    }
    if !s.menu.open {
        if let Some(hold) = &mut s.menu.swallow {
            hold.sources &= held;
            if anything && Instant::now() < hold.deadline {
                return true;
            }
            // The grace period is bounded even if Escape, F10 or a single
            // pad's B never comes up. GameInput filters just those sources.
            if hold.sources == 0 {
                s.menu.swallow = None;
            }
        }
        return false;
    }
    let now = Instant::now();
    let mut act = pressed;
    match s.menu.repeat {
        _ if pressed & DIRECTIONS != 0 => {
            let d = pressed & DIRECTIONS;
            s.menu.repeat = Some((d & d.wrapping_neg(), now + REPEAT_AFTER));
        }
        Some((d, _)) if held & d == 0 => s.menu.repeat = None,
        Some((d, at)) if now >= at => {
            act |= d;
            s.menu.repeat = Some((d, now + REPEAT_EVERY));
        }
        _ => {}
    }
    if act != 0 {
        act_on(s, act);
        if s.menu.open {
            show(s);
        }
    } else if fov::mouse(s) {
        show(s);
    }
    true
}

fn close(s: &mut State) {
    close_with(s, BACK_SOURCES);
}

fn close_with(s: &mut State, sources: u32) {
    fov::cancel(s);
    s.menu.slider = None;
    mnk::set_capturing_rebind(false);
    s.menu.open = false;
    s.menu.edit = None;
    s.menu.rebind = None;
    s.menu.repeat = None;
    s.menu.note = None;
    s.menu.swallow = Some(CloseHold {
        sources: s.menu.held & sources,
        deadline: Instant::now() + SWALLOW_MAX,
    });
    overlay::hide();
}

fn control_choice_count(row: ControlRow) -> usize {
    match row {
        ControlRow::AimSensitivity => AIM_SENS_STEPS.len(),
        ControlRow::StickSensitivity => STICK_SENS_STEPS.len(),
        ControlRow::InvertY
        | ControlRow::KeyboardDriving
        | ControlRow::NativeActions
        | ControlRow::AutoPadLayout
        | ControlRow::WheelWeaponSwitch => 2,
        ControlRow::SprintMode => mnk::SprintMode::ALL.len(),
        ControlRow::VehicleAutoCenter => 3,
        ControlRow::PromptStyle => mnk::PromptMode::ALL.len(),
        ControlRow::Group(_) | ControlRow::Bind(_) | ControlRow::ResetDefaults => 0,
    }
}

fn control_current_idx(row: ControlRow) -> usize {
    match row {
        ControlRow::AimSensitivity => nearest_idx(AIM_SENS_STEPS, mnk::aim_sensitivity()),
        ControlRow::StickSensitivity => nearest_idx(STICK_SENS_STEPS, mnk::stick_sensitivity()),
        ControlRow::InvertY => usize::from(mnk::invert_y()),
        ControlRow::SprintMode => mnk::SprintMode::ALL
            .iter()
            .position(|&m| m == mnk::sprint_mode())
            .unwrap_or(0),
        ControlRow::KeyboardDriving => usize::from(mnk::keyboard_driving_setting()),
        ControlRow::VehicleAutoCenter => match mnk::vehicle_auto_center_mode() {
            AutoCenterMode::Off => 0,
            AutoCenterMode::Auto => 1,
            AutoCenterMode::On => 2,
        },
        ControlRow::NativeActions => usize::from(mnk::native_actions_enabled()),
        ControlRow::WheelWeaponSwitch => usize::from(mnk::wheel_weapon_switch_enabled()),
        ControlRow::AutoPadLayout => usize::from(mnk::auto_pad_layout_enabled()),
        ControlRow::PromptStyle => mnk::PromptMode::ALL
            .iter()
            .position(|&m| m == mnk::prompt_mode())
            .unwrap_or(0),
        ControlRow::Group(_) | ControlRow::Bind(_) | ControlRow::ResetDefaults => 0,
    }
}

fn control_choice_text(row: ControlRow, idx: usize) -> String {
    match row {
        ControlRow::AimSensitivity => {
            format!("{:.4}", AIM_SENS_STEPS[idx.min(AIM_SENS_STEPS.len() - 1)])
        }
        ControlRow::StickSensitivity => {
            format!("{:.3}", STICK_SENS_STEPS[idx.min(STICK_SENS_STEPS.len() - 1)])
        }
        ControlRow::InvertY
        | ControlRow::KeyboardDriving
        | ControlRow::NativeActions
        | ControlRow::AutoPadLayout
        | ControlRow::WheelWeaponSwitch => {
            if idx != 0 { ui_lang::t("开启", "on") } else { ui_lang::t("关闭", "off") }.to_owned()
        }
        ControlRow::SprintMode => mnk::SprintMode::ALL
            .get(idx)
            .copied()
            .unwrap_or_default()
            .as_str()
            .to_owned(),
        ControlRow::VehicleAutoCenter => match idx {
            0 => ui_lang::t("关闭", "off"),
            1 => ui_lang::t("自动（1.5秒）", "auto (1.5 s)"),
            _ => ui_lang::t("开启", "on"),
        }
        .to_owned(),
        ControlRow::PromptStyle => mnk::PromptMode::ALL
            .get(idx)
            .copied()
            .unwrap_or_default()
            .as_str()
            .to_owned(),
        ControlRow::Group(_) | ControlRow::Bind(_) | ControlRow::ResetDefaults => String::new(),
    }
}

fn apply_control_choice(s: &mut State, row: ControlRow, idx: usize) {
    let file_label = |p: &std::path::Path| {
        p.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("bindings.ini")
            .to_owned()
    };
    let res = match row {
        ControlRow::AimSensitivity => {
            let v = AIM_SENS_STEPS[idx.min(AIM_SENS_STEPS.len() - 1)];
            mnk::set_aim_sensitivity(v).map(|p| {
                if ui_lang::in_english() {
                    format!("Aim sensitivity -> {v:.4} ({})", file_label(&p))
                } else {
                    format!("瞄准灵敏度 -> {v:.4}（{}）", file_label(&p))
                }
            })
        }
        ControlRow::StickSensitivity => {
            let v = STICK_SENS_STEPS[idx.min(STICK_SENS_STEPS.len() - 1)];
            mnk::set_stick_sensitivity(v).map(|p| {
                if ui_lang::in_english() {
                    format!("Stick sensitivity -> {v:.3} ({})", file_label(&p))
                } else {
                    format!("摇杆灵敏度 -> {v:.3}（{}）", file_label(&p))
                }
            })
        }
        ControlRow::InvertY => {
            let on = idx != 0;
            mnk::set_invert_y(on).map(|p| {
                if ui_lang::in_english() {
                    format!("Invert Y -> {} ({})", on_off(on), file_label(&p))
                } else {
                    format!("反转 Y -> {}（{}）", on_off(on), file_label(&p))
                }
            })
        }
        ControlRow::SprintMode => {
            let mode = mnk::SprintMode::ALL.get(idx).copied().unwrap_or_default();
            mnk::set_sprint_mode(mode).map(|p| {
                if ui_lang::in_english() {
                    format!("Sprint mode -> {} ({})", mode.as_str(), file_label(&p))
                } else {
                    format!("冲刺模式 -> {}（{}）", mode.as_str(), file_label(&p))
                }
            })
        }
        ControlRow::KeyboardDriving => {
            let on = idx != 0;
            mnk::set_keyboard_driving(on).map(|p| {
                if ui_lang::in_english() {
                    format!("Keyboard driving -> {} ({})", on_off(on), file_label(&p))
                } else {
                    format!("键盘驾驶 -> {}（{}）", on_off(on), file_label(&p))
                }
            })
        }
        ControlRow::VehicleAutoCenter => {
            let mode = match idx {
                0 => AutoCenterMode::Off,
                1 => AutoCenterMode::Auto,
                _ => AutoCenterMode::On,
            };
            mnk::set_vehicle_auto_center_mode(mode).map(|p| {
                if ui_lang::in_english() {
                    format!("Vehicle auto-center -> {} ({})", mode.as_str(), file_label(&p))
                } else {
                    format!("载具自动回正 -> {}（{}）", mode.as_str(), file_label(&p))
                }
            })
        }
        ControlRow::NativeActions => {
            let on = idx != 0;
            mnk::set_native_actions_enabled(on).map(|p| {
                if ui_lang::in_english() {
                    format!("Native PC actions -> {} ({})", on_off(on), file_label(&p))
                } else {
                    format!("原生 PC 操作 -> {}（{}）", on_off(on), file_label(&p))
                }
            })
        }
        ControlRow::WheelWeaponSwitch => {
            let on = idx != 0;
            mnk::set_wheel_weapon_switch_enabled(on).map(|p| {
                if ui_lang::in_english() {
                    format!("Wheel weapon switch -> {} ({})", on_off(on), file_label(&p))
                } else {
                    format!("滚轮切枪 -> {}（{}）", on_off(on), file_label(&p))
                }
            })
        }
        ControlRow::AutoPadLayout => {
            let on = idx != 0;
            mnk::set_auto_pad_layout(on).map(|p| {
                if ui_lang::in_english() {
                    format!("Auto pad layout -> {} ({})", on_off(on), file_label(&p))
                } else {
                    format!("自动手柄布局 -> {}（{}）", on_off(on), file_label(&p))
                }
            })
        }
        ControlRow::PromptStyle => {
            let mode = mnk::PromptMode::ALL.get(idx).copied().unwrap_or_default();
            mnk::set_prompt_mode(mode).map(|p| {
                if ui_lang::in_english() {
                    format!("Button prompts -> {} (at the next start, {})", mode.as_str(), file_label(&p))
                } else {
                    format!("按键提示 -> {}（下次启动生效，{}）", mode.as_str(), file_label(&p))
                }
            })
        }
        ControlRow::Group(_) | ControlRow::Bind(_) | ControlRow::ResetDefaults => return,
    };
    s.menu.note = Some(match res {
        Ok(msg) => msg,
        Err(e) => {
            if ui_lang::in_english() {
                format!("Could not save bindings.ini ({e}).")
            } else {
                format!("无法保存 bindings.ini（{e}）。")
            }
        }
    });
}

fn act_on_controls(s: &mut State, act: u32) {
    let list = control_rows();
    let at = snap_control(&list, s.menu.cursor[CONTROLS_PAGE]);
    s.menu.cursor[CONTROLS_PAGE] = at;
    let Some(&row) = list.get(at) else { return };
    s.menu.note = None;

    if let Some(e) = s.menu.edit {
        let n = control_choice_count(row).max(1);
        if act & (UP | LEFT) != 0 {
            s.menu.edit = Some((e + n - 1) % n);
        } else if act & (DOWN | RIGHT) != 0 {
            s.menu.edit = Some((e + 1) % n);
        } else if act & CONFIRM != 0 {
            s.menu.edit = None;
            apply_control_choice(s, row, e);
        } else if act & BACK != 0 {
            s.menu.edit = None;
        }
        return;
    }

    if act & UP != 0 {
        s.menu.cursor[CONTROLS_PAGE] = step_control(&list, at, -1);
    } else if act & DOWN != 0 {
        s.menu.cursor[CONTROLS_PAGE] = step_control(&list, at, 1);
    } else if act & LEFT != 0 {
        s.menu.page = (s.menu.page + PAGE_COUNT - 1) % PAGE_COUNT;
    } else if act & RIGHT != 0 {
        s.menu.page = (s.menu.page + 1) % PAGE_COUNT;
    } else if act & PREV_PAGE != 0 {
        let ranges = control_page_ranges(&list);
        let page = (page_of(&ranges, at) + ranges.len() - 1) % ranges.len();
        s.menu.cursor[CONTROLS_PAGE] = last_control_in(&list, &ranges[page]);
    } else if act & NEXT_PAGE != 0 {
        let ranges = control_page_ranges(&list);
        let page = (page_of(&ranges, at) + 1) % ranges.len();
        s.menu.cursor[CONTROLS_PAGE] = first_control_in(&list, &ranges[page]);
    } else if act & CONFIRM != 0 {
        if !mnk::enabled() {
            s.menu.note = Some(
                ui_lang::t(
                    "键鼠未启用（请检查 Enabled=1 或 bindings.ini 语法）。",
                    "Keyboard and mouse are off (check Enabled=1 or bindings.ini).",
                )
                .to_owned(),
            );
            return;
        }
        match row {
            ControlRow::Bind(i) => {
                s.menu.rebind = Some(Rebind { control_idx: i, wait_release: true, ignored: Vec::new() });
                return;
            }
            ControlRow::ResetDefaults => {
                s.menu.note = Some(match mnk::reset_defaults() {
                    Ok(p) => {
                        let file = p.file_name().and_then(|n| n.to_str()).unwrap_or("bindings.ini");
                        if ui_lang::in_english() {
                            format!("The default bindings are back ({file}).")
                        } else {
                            format!("已恢复默认键鼠设置（{file}）。")
                        }
                    }
                    Err(e) => {
                        if ui_lang::in_english() {
                            format!("Could not reset bindings.ini ({e}).")
                        } else {
                            format!("重置 bindings.ini 失败（{e}）。")
                        }
                    }
                });
            }
            _ => s.menu.edit = Some(control_current_idx(row)),
        }
    } else if act & BACK != 0 {
        close(s);
        return;
    }
}

fn act_on(s: &mut State, act: u32) {
    let page = s.menu.page;
    if page == CONTROLS_PAGE {
        act_on_controls(s, act);
        return;
    }
    if page == NR_PAGE {
        act_on_nr(s, act);
        return;
    }
    let slots = slots_of(s, page);
    let at = snap_cursor(&slots, s.menu.cursor[page]);
    let Some(Slot::Opt(o)) = slots.get(at).copied() else { return };
    s.menu.note = None;
    if let Some(e) = s.menu.edit {
        let def = s.opts[o].def;
        if def.target == Target::FirstPersonFov {
            fov::adjust(s, o, e, act);
            return;
        }
        let n = def.choices.len() + 1;
        if act & (UP | LEFT) != 0 {
            s.menu.edit = Some(step_choice(def, e, n - 1, n));
        } else if act & (DOWN | RIGHT) != 0 {
            s.menu.edit = Some(step_choice(def, e, 1, n));
        } else if act & CONFIRM != 0 {
            s.menu.edit = None;
            if !hidden(def, e) {
                change(s, o, pick(e));
            }
        } else if act & BACK != 0 {
            s.menu.edit = None;
        }
        return;
    }
    if act & UP != 0 {
        s.menu.cursor[page] = step_opt(&slots, at, -1);
    } else if act & DOWN != 0 {
        s.menu.cursor[page] = step_opt(&slots, at, 1);
    } else if act & LEFT != 0 {
        s.menu.page = (page + PAGE_COUNT - 1) % PAGE_COUNT;
    } else if act & RIGHT != 0 {
        s.menu.page = (page + 1) % PAGE_COUNT;
    } else if act & PREV_PAGE != 0 {
        let ranges = page_ranges(&slots);
        let page = (page_of(&ranges, at) + ranges.len() - 1) % ranges.len();
        s.menu.cursor[page] = last_opt_in(&slots, &ranges[page]);
    } else if act & NEXT_PAGE != 0 {
        let ranges = page_ranges(&slots);
        let page = (page_of(&ranges, at) + 1) % ranges.len();
        s.menu.cursor[page] = first_opt_in(&slots, &ranges[page]);
    } else if act & CONFIRM != 0 {
        match s.opts[o].def.env.filter(|_| s.opts[o].env.is_some()) {
            Some(var) => {
                s.menu.note = Some(if ui_lang::in_english() {
                    format!("Fixed by the environment variable {var}: it cannot be changed here.")
                } else {
                    format!("由环境变量 {var} 固定：无法在此修改。")
                })
            }
            None => {
                let opt = &s.opts[o];
                let current = index(opt.wanted);
                // A saved Native may have come from a different profile.
                // Open on the effective choice without overwriting the file.
                s.menu.edit = Some(if hidden(opt.def, current) {
                    index(opt.def.choices.iter().position(|c| c.text == "quality"))
                } else {
                    current
                });
            }
        }
    } else if act & BACK != 0 {
        close(s);
        return;
    }
}

/// The file's value of option `o` becomes `to`: written to the file at
/// once, and given to the title at once or at the next start.
fn change(s: &mut State, o: usize, to: Pick) {
    let opt = &mut s.opts[o];
    if opt.wanted == to {
        return;
    }
    let (was, def) = (opt.text(opt.wanted), opt.def);
    let text = to.map_or("default", |i| def.choices[i].text);
    if let Err(e) = save_choice(&s.path, &mut s.file, def, text) {
        // The FOV slider previews before confirmation. All other choices
        // remain unapplied until the save succeeds, so retry stays possible.
        if def.target == Target::FirstPersonFov {
            super::ours(def.target, opt.written());
        }
        s.menu.note = Some(
            ui_lang::t(
                "无法保存 settings.ini，请检查文件权限后重试。",
                "Could not save settings.ini; check the file's permissions and retry.",
            )
            .into(),
        );
        tracing::warn!(path = %s.path.display(), %e, "settings: menu choice not saved");
        return;
    }
    opt.wanted = to;
    let saved = format!("written to {}", s.path.display());
    let when = match opt.when(s.live) {
        w @ (When::Now | When::Reset) if !def.target.in_block() => {
            opt.running = to;
            super::ours(def.target, to.map(|i| def.choices[i].value));
            if w == When::Now { "at once, by the layer" } else { "at the title's frame reset, which the layer asks for" }
                .to_owned()
        }
        w @ (When::Now | When::Reset) => {
            opt.queued = Some(to);
            QUEUED.store(true, std::sync::atomic::Ordering::Release);
            if w == When::Now { "at once" } else { "at once, by the title's frame reset" }.to_owned()
        }
        When::Start(why) => format!("at the next start ({why})"),
    };
    println!(
        "settings       menu: {} {} -> {}, {when}; {saved}",
        def.key,
        was,
        opt.text(to)
    );
}

/// Wraps text to `width` grid columns; CJK characters break between any two
/// characters while ASCII words stay together when they fit.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let width = width.max(8);
    let mut lines = vec![String::new()];
    let mut col = 0usize;
    let mut word = String::new();
    let mut word_len = 0usize;
    fn flush(lines: &mut Vec<String>, col: &mut usize, word: &mut String, word_len: &mut usize, width: usize) {
        if word.is_empty() {
            return;
        }
        if *col > 0 && *col + *word_len > width {
            lines.push(String::new());
            *col = 0;
        }
        lines.last_mut().expect("one line at least").push_str(word);
        *col += *word_len;
        word.clear();
        *word_len = 0;
    }
    for c in text.chars() {
        if c == '\n' {
            flush(&mut lines, &mut col, &mut word, &mut word_len, width);
            lines.push(String::new());
            col = 0;
        } else if c == ' ' {
            flush(&mut lines, &mut col, &mut word, &mut word_len, width);
            if col > 0 && col < width {
                lines.last_mut().expect("one line at least").push(' ');
                col += 1;
            }
        } else if c.is_ascii_alphanumeric() || matches!(c, '.' | '%' | '_' | '-' | '/' | ':' | '+') {
            word.push(c);
            word_len += 1;
        } else {
            flush(&mut lines, &mut col, &mut word, &mut word_len, width);
            if col > 0 && col + 1 > width {
                lines.push(String::new());
                col = 0;
            }
            lines.last_mut().expect("one line at least").push(c);
            col += 1;
        }
    }
    flush(&mut lines, &mut col, &mut word, &mut word_len, width);
    lines
}

fn span(column: u16, text: impl Into<String>, tone: Tone) -> larp_gpu::overlay::Span {
    larp_gpu::overlay::Span { column, text: text.into(), tone }
}

/// An option's name: the title's own English, or the Chinese table's.
fn setting_label(def: &larp_game::settings::Setting) -> &'static str {
    if ui_lang::in_english() {
        def.label
    } else {
        zh::label(def.key).unwrap_or(def.label)
    }
}

fn setting_about(def: &larp_game::settings::Setting) -> &'static str {
    if ui_lang::in_english() {
        def.about
    } else {
        zh::about(def.key).unwrap_or(def.about)
    }
}

/// A control's name: the English in `larp_game`'s own table, or the Chinese
/// table's.
fn control_label(key: &str, fallback: &'static str) -> &'static str {
    if ui_lang::in_english() {
        fallback
    } else {
        zh_controls::label(key).unwrap_or(fallback)
    }
}

fn control_about(key: &str, fallback: &'static str) -> &'static str {
    if ui_lang::in_english() {
        fallback
    } else {
        zh_controls::about(key).unwrap_or(fallback)
    }
}

fn when_text(when: When) -> (&'static str, Tone) {
    match when {
        When::Now => (ui_lang::t("即时", "at once"), Tone::Now),
        When::Reset => (ui_lang::t("即时/重置", "at once / reset"), Tone::Now),
        When::Start(_) => (ui_lang::t("重启生效", "next start"), Tone::Later),
    }
}

/// The navigation rail: each section with the page it is on and its count.
fn nav_items(s: &State) -> Vec<MenuNav> {
    let names = [
        ui_lang::t("画面", "Picture"),
        ui_lang::t("高级", "Advanced"),
        ui_lang::t("操控", "Controls"),
        ui_lang::t("神经", "Neural"),
    ];
    names
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let (page, pages) = match i {
                CONTROLS_PAGE => {
                    let list = control_rows();
                    let ranges = control_page_ranges(&list);
                    let at = snap_control(&list, s.menu.cursor[i]);
                    (page_of(&ranges, at) + 1, ranges.len())
                }
                NR_PAGE => {
                    let rows = NR_ROWS.len();
                    let at = s.menu.cursor[i].min(rows.saturating_sub(1));
                    (at / VISIBLE + 1, pages_of(rows))
                }
                _ => {
                    let slots = slots_of(s, i);
                    let ranges = page_ranges(&slots);
                    let at = snap_cursor(&slots, s.menu.cursor[i]);
                    (page_of(&ranges, at) + 1, ranges.len())
                }
            };
            MenuNav {
                title: (*name).to_string(),
                number: format!("{page}/{pages}"),
            }
        })
        .collect()
}

/// "第 1 页" or "Page 1": the page shown within the section.
fn page_label(page: usize) -> String {
    if ui_lang::in_english() {
        format!("Page {}", page + 1)
    } else {
        format!("第 {} 页", page + 1)
    }
}

fn about_lines(text: &str) -> Vec<String> {
    // The console wraps each line to the hint box's pixel width and grows the
    // box to a second line when one is not enough; keep every line here so a
    // long description is never cut short.
    text.lines().map(str::to_string).collect()
}

fn key_items(items: &[(&str, &str)]) -> Vec<(String, String)> {
    items.iter().map(|&(key, label)| (key.to_string(), label.to_string())).collect()
}

fn scroll_of(top: usize, total: usize) -> Option<(usize, usize)> {
    (total > VISIBLE).then_some((top, total))
}

fn blank_row() -> MenuRow {
    MenuRow {
        label: String::new(),
        value: String::new(),
        selected: false,
        editing: false,
        disabled: false,
        group: false,
        badge: None,
        slider: None,
    }
}

fn on_off(on: bool) -> &'static str {
    if on { ui_lang::t("开启", "on") } else { ui_lang::t("关闭", "off") }
}

fn sprint_text(mode: mnk::SprintMode) -> &'static str {
    match mode.as_str() {
        "tap" => ui_lang::t("轻点 A", "tap A"),
        "holda" => ui_lang::t("长按 A", "hold A"),
        "click" => ui_lang::t("按下 LS", "press LS"),
        "hold" => ui_lang::t("按住 LS", "hold LS"),
        _ => ui_lang::t("轻点 A", "tap A"),
    }
}

fn prompt_text(mode: mnk::PromptMode) -> &'static str {
    match mode.as_str() {
        "auto" => ui_lang::t("自动", "auto"),
        "keys" => ui_lang::t("键鼠图标", "keyboard/mouse"),
        "xbox" => "Xbox",
        "playstation" => "PlayStation",
        _ => ui_lang::t("自动", "auto"),
    }
}

fn control_row_view(r: ControlRow) -> (&'static str, String, &'static str, &'static str) {
    match r {
        ControlRow::Group(_) => ("", String::new(), "", ""),
        ControlRow::AimSensitivity => (
            ui_lang::t("瞄准灵敏度", "Aim sensitivity"),
            format!("{:.4}", mnk::aim_sensitivity()),
            ui_lang::t("即时", "at once"),
            ui_lang::t(
                "原生 1:1 鼠标灵敏度（弧度/计数）。热键 [ / ] 可实时调整。",
                "Native 1:1 mouse sensitivity (radians a count). The [ and ] hotkeys adjust it live.",
            ),
        ),
        ControlRow::StickSensitivity => (
            ui_lang::t("右摇杆灵敏度", "Right stick sensitivity"),
            format!("{:.3}", mnk::stick_sensitivity()),
            ui_lang::t("即时", "at once"),
            ui_lang::t(
                "鼠标映射右摇杆的速度（武器轮盘与 Alt 鼠标右摇杆使用）。",
                "Speed of the mouse on the right stick (the weapon wheel and Alt's right stick use it).",
            ),
        ),
        ControlRow::InvertY => (
            ui_lang::t("反转 Y 轴", "Invert Y axis"),
            on_off(mnk::invert_y()).to_owned(),
            ui_lang::t("即时", "at once"),
            ui_lang::t("反转垂直鼠标瞄准方向。", "Inverts vertical mouse aim."),
        ),
        ControlRow::SprintMode => (
            ui_lang::t("冲刺模式", "Sprint mode"),
            sprint_text(mnk::sprint_mode()).to_owned(),
            ui_lang::t("即时", "at once"),
            ui_lang::t(
                "可选自动冲刺：轻点（自动轻点 A）、长按 A、按下 LS、按住 LS。",
                "Automatic sprint: tap (taps A), hold A, press LS, hold LS.",
            ),
        ),
        ControlRow::KeyboardDriving => (
            ui_lang::t("键盘驾驶", "Keyboard driving"),
            on_off(mnk::keyboard_driving_setting()).to_owned(),
            ui_lang::t("即时", "at once"),
            ui_lang::t(
                "W/S 油门刹车，Shift/Ctrl 倾斜或俯仰，Space 手刹/跳船，Q/E 偏航，G 起落架。F5 切换。",
                "W/S throttle and brake, Shift/Ctrl tilt or pitch, Space handbrake or jump out, Q/E yaw, G gear. F5 switches.",
            ),
        ),
        ControlRow::VehicleAutoCenter => (
            ui_lang::t("载具自动回正", "Vehicle auto-center"),
            match mnk::vehicle_auto_center_mode() {
                AutoCenterMode::Off => ui_lang::t("关闭", "off"),
                AutoCenterMode::Auto => ui_lang::t("自动 (1.5秒)", "auto (1.5 s)"),
                AutoCenterMode::On => ui_lang::t("游戏默认", "stock"),
            }
            .to_owned(),
            if crate::vehicle::auto_center_hook_active() {
                ui_lang::t("即时", "at once")
            } else {
                ui_lang::t("重启生效", "next start")
            },
            ui_lang::t(
                "载具跟随镜头：自动（鼠标停顿 1.5 秒）、关闭（从不）、游戏默认（原版）。F8 实时切换。",
                "The camera follows the vehicle: auto (mouse idle 1.5 s), off (never), stock (game default). F8 switches.",
            ),
        ),
        ControlRow::NativeActions => (
            ui_lang::t("原生 PC 操作", "Native PC actions"),
            on_off(mnk::native_actions_enabled()).to_owned(),
            ui_lang::t("即时", "at once"),
            ui_lang::t(
                "直接 PC 原生操作：滚轮切枪、H 车灯、G 快速投掷、X 换肩、Ctrl 下潜、RMB 车内瞄准。",
                "Native PC actions: wheel switches weapon, H lights, G quick throw, X shoulder, Ctrl dive, RMB aim in a vehicle.",
            ),
        ),
        ControlRow::WheelWeaponSwitch => (
            ui_lang::t("滚轮切换武器", "Wheel weapon switch"),
            on_off(mnk::wheel_weapon_switch_enabled()).to_owned(),
            ui_lang::t("即时", "at once"),
            ui_lang::t(
                "步行时滚轮切换武器，武器轮盘内切换物品（不影响地图缩放与菜单）。",
                "The wheel switches weapons on foot and items in the weapon wheel (the map's zoom and the menus are unaffected).",
            ),
        ),
        ControlRow::AutoPadLayout => (
            ui_lang::t("自动手柄布局", "Auto pad layout"),
            on_off(mnk::auto_pad_layout_enabled()).to_owned(),
            ui_lang::t("即时", "at once"),
            ui_lang::t(
                "让步行按键适配手柄布局。关闭后按你映射的按键发送。",
                "Fits the on-foot buttons to the pad's layout; off sends the buttons you mapped.",
            ),
        ),
        ControlRow::PromptStyle => (
            ui_lang::t("按键提示", "Button prompts"),
            prompt_text(mnk::prompt_mode()).to_owned(),
            ui_lang::t("重启生效", "next start"),
            ui_lang::t(
                "屏幕图标风格：自动（PC 键帽）、键鼠图标、Xbox 或 PlayStation。",
                "On-screen icon style: auto (PC keys), keyboard/mouse, Xbox or PlayStation.",
            ),
        ),
        ControlRow::Bind(i) => {
            let m = mnk::CONTROLS[i];
            (
                control_label(m.key, m.label),
                mnk::format_binding(m.key),
                ui_lang::t("改键", "rebind"),
                control_about(m.key, m.about),
            )
        }
        ControlRow::ResetDefaults => (
            ui_lang::t("恢复默认操控", "Reset default controls"),
            ui_lang::t("按 Enter", "Press Enter").to_owned(),
            ui_lang::t("即时", "at once"),
            ui_lang::t(
                "恢复全部默认键鼠设置与 bindings.ini 绑定。",
                "Restores every default keyboard and mouse setting and the bindings.ini bindings.",
            ),
        ),
    }
}

fn show_nr(s: &State) {
    let at = s.menu.cursor[NR_PAGE].min(NR_ROWS.len().saturating_sub(1));
    let top = at / VISIBLE * VISIBLE;
    let installed = super::nr::installed();
    let stopped = super::nr::stopped();
    let live = super::nr::mounted() && !stopped;
    let mut view_rows = Vec::with_capacity(VISIBLE);
    for slot in 0..VISIBLE {
        let Some(&row) = NR_ROWS.get(top + slot) else {
            view_rows.push(blank_row());
            continue;
        };
        let selected = top + slot == at;
        let (label, value, _, _) = nr_row_view(row);
        let fixed = matches!(row, NrRow::Placement | NrRow::Backend);
        let tone = if !installed {
            Tone::Dim
        } else if fixed {
            Tone::Fixed
        } else if live {
            Tone::Now
        } else {
            Tone::Later
        };
        let (value, editing) = if let Some(e) = s.menu.edit.filter(|_| selected) {
            (nr_choice_text(row, e), true)
        } else {
            (value, false)
        };
        view_rows.push(MenuRow {
            label: label.to_string(),
            value,
            editing,
            selected,
            disabled: !installed,
            group: false,
            badge: Some((String::new(), tone)),
            slider: None,
        });
    }

    let row = NR_ROWS[at];
    let about = about_lines(nr_row_view(row).3);
    let (status, status_tone) = if !installed {
        (
            ui_lang::t(
                "未安装运行库，请先在启动器“运行库”页安装 AMD 神经渲染依赖。",
                "Runtime missing · install the AMD Neural Rendering dependencies in the launcher's Runtimes page.",
            )
            .to_string(),
            Tone::Dim,
        )
    } else if stopped {
        (
            ui_lang::t(
                "NR非正常，已停止，请重启游戏。",
                "NR stopped unexpectedly; restart the game.",
            )
            .to_string(),
            Tone::Fixed,
        )
    } else if let Some(note) = &s.menu.note {
        (note.clone(), Tone::Fixed)
    } else {
        (String::new(), Tone::Text)
    };
    let keys = if !installed {
        key_items(&[
            ("↑↓", ui_lang::t("移动", "move")),
            ("←→", ui_lang::t("栏目", "section")),
            ("Esc", ui_lang::t("关闭", "close")),
            ("F10", ui_lang::t("隐藏", "hide")),
        ])
    } else if s.menu.edit.is_some() {
        key_items(&[
            ("←→", ui_lang::t("选择", "choose")),
            ("Enter", ui_lang::t("确认", "confirm")),
            ("Esc", ui_lang::t("取消", "cancel")),
        ])
    } else {
        key_items(&[
            ("↑↓", ui_lang::t("移动", "move")),
            ("←→", ui_lang::t("栏目", "section")),
            ("Pg", ui_lang::t("翻页", "page")),
            ("Enter", ui_lang::t("修改", "change")),
            ("Esc", ui_lang::t("关闭", "close")),
            ("F10", ui_lang::t("隐藏", "hide")),
        ])
    };
    let pages = pages_of(NR_ROWS.len());
    let page = at / VISIBLE;

    overlay::show_menu(MenuView {
        page_title: ui_lang::t("神经渲染", "Neural Rendering").to_string(),
        page_subtitle: ui_lang::t(
            "望月（Mochizuki）· 只保留 NR 相关设置",
            "Mochizuki · NR-only controls",
        )
        .to_string(),
        page_position: page_label(page),
        page_total: pages.to_string(),
        progress: (page + 1) as f32 / pages as f32,
        nav: nav_items(s),
        active_page: NR_PAGE,
        rows: view_rows,
        about_lead: nr_row_view(row).0.to_string(),
        about,
        status,
        status_tone,
        keys,
        version: "0.6.1".to_string(),
        scroll: scroll_of(top, NR_ROWS.len()),
    });
}

fn show_controls(s: &State) {
    let list = control_rows();
    let at = snap_control(&list, s.menu.cursor[CONTROLS_PAGE]);
    let ranges = control_page_ranges(&list);
    let shown = page_of(&ranges, at);
    let range = ranges[shown].clone();
    let top = range.start;
    let mut view_rows = Vec::with_capacity(VISIBLE);
    for (slot, &item) in list[range.clone()].iter().enumerate() {
        if let ControlRow::Group(title) = item {
            view_rows.push(MenuRow { label: title.to_string(), group: true, ..blank_row() });
            continue;
        }
        let selected = range.start + slot == at;
        let (label, value, when, _) = control_row_view(item);
        let tone = if when == ui_lang::t("重启生效", "next start") {
            Tone::Later
        } else if when == ui_lang::t("改键", "rebind") {
            Tone::Dim
        } else {
            Tone::Now
        };
        let (value, editing) = if selected && s.menu.rebind.is_some() {
            (ui_lang::t("[ 请按键... ]", "[ press a key... ]").to_string(), false)
        } else if let Some(e) = s.menu.edit.filter(|_| selected) {
            (control_choice_text(item, e), true)
        } else {
            (value, false)
        };
        view_rows.push(MenuRow {
            label: label.to_string(),
            value,
            selected,
            editing,
            disabled: false,
            group: false,
            badge: Some((String::new(), tone)),
            slider: None,
        });
    }
    let about_text = list.get(at).map_or("", |&item| control_row_view(item).3);
    let about = about_lines(about_text);
    let (status, status_tone) = if s.menu.rebind.is_some() {
        (
            ui_lang::t(
                "按下任意键盘按键或 Mouse1..Mouse5 完成绑定；Esc 取消，Delete 清除。",
                "Press any key or Mouse1..Mouse5 to bind; Esc cancels, Delete clears.",
            )
            .to_string(),
            Tone::Later,
        )
    } else if let Some(note) = &s.menu.note {
        (note.clone(), Tone::Fixed)
    } else if !mnk::enabled() {
        (
            ui_lang::t(
                "未启用：键鼠已禁用（LARP_MNK=0、Enabled=0 或 bindings.ini 无效）。",
                "Off: keyboard and mouse disabled (LARP_MNK=0, Enabled=0 or bad bindings.ini).",
            )
            .to_string(),
            Tone::Fixed,
        )
    } else {
        (String::new(), Tone::Text)
    };
    let keys = if s.menu.rebind.is_some() {
        key_items(&[
            (ui_lang::t("按键", "Key"), ui_lang::t("绑定", "bind")),
            ("Esc", ui_lang::t("取消", "cancel")),
            ("Delete", ui_lang::t("清除", "clear")),
        ])
    } else if s.menu.edit.is_some() {
        key_items(&[
            ("←→", ui_lang::t("选择", "choose")),
            ("Enter", ui_lang::t("确认", "confirm")),
            ("Esc", ui_lang::t("取消", "cancel")),
        ])
    } else {
        key_items(&[
            ("↑↓", ui_lang::t("移动", "move")),
            ("←→", ui_lang::t("栏目", "section")),
            ("Pg", ui_lang::t("翻页", "page")),
            ("Enter", ui_lang::t("编辑/改键", "edit")),
            ("Esc", ui_lang::t("关闭", "close")),
            ("F10", ui_lang::t("隐藏", "hide")),
        ])
    };
    let pages = ranges.len();
    let page = shown;
    overlay::show_menu(MenuView {
        page_title: ui_lang::t("操控", "Controls").to_string(),
        page_subtitle: ui_lang::t(
            "实时键鼠映射（游戏内控制预设请选择 Classic）",
            "Live keyboard and mouse bindings (Classic preset in game)",
        )
        .to_string(),
        page_position: page_label(page),
        page_total: pages.to_string(),
        progress: (page + 1) as f32 / pages as f32,
        nav: nav_items(s),
        active_page: CONTROLS_PAGE,
        rows: view_rows,
        about_lead: list.get(at).map_or_else(String::new, |&item| control_row_view(item).0.to_string()),
        about,
        status,
        status_tone,
        keys,
        version: "0.6.1".to_string(),
        scroll: scroll_of(top, list.len()),
    });
}

/// The panel for the menu as it stands, shown from the next present.
fn show(s: &mut State) {
    let page = s.menu.page;
    let mut previous = s.menu.slider.take();
    if page == CONTROLS_PAGE {
        show_controls(s);
        return;
    }
    if page == NR_PAGE {
        show_nr(s);
        return;
    }
    let slots = slots_of(s, page);
    let ranges = page_ranges(&slots);
    let at = snap_cursor(&slots, s.menu.cursor[page]);
    let shown = page_of(&ranges, at);
    let range = ranges[shown].clone();
    let mut view_rows = Vec::with_capacity(VISIBLE);
    for (row, entry) in slots[range.clone()].iter().enumerate() {
        let index = range.start + row;
        let o = match *entry {
            Slot::Opt(o) => o,
            Slot::Group(title) => {
                view_rows.push(MenuRow { label: title.to_string(), group: true, ..blank_row() });
                continue;
            }
        };
        let opt = &s.opts[o];
        let selected = index == at;
        if opt.def.target == Target::FirstPersonFov {
            let edit = s.menu.edit.filter(|_| selected);
            let r = fov::row(opt, selected, edit);
            if selected || s.menu.edit.is_none() {
                s.menu.slider = Some(previous.take().unwrap_or_else(|| fov::Slider::new(index, o)));
            }
            let text_at = |column: u16| {
                r.spans
                    .iter()
                    .find(|sp| sp.column == column)
                    .map(|sp| sp.text.clone())
            };
            let reset_span = r.spans.iter().find(|sp| sp.column == WHEN_AT);
            let mark = match r.band {
                Band::Slider { mark, .. } => mark,
                _ => 0,
            };
            view_rows.push(MenuRow {
                label: text_at(LABEL_AT).unwrap_or_default(),
                value: text_at(21).unwrap_or_default(),
                selected,
                editing: false,
                disabled: false,
                group: false,
                badge: Some((String::new(), Tone::Now)),
                slider: Some(MenuSlider {
                    mark,
                    reset: reset_span.map(|sp| sp.text.clone()).unwrap_or_default(),
                    reset_enabled: reset_span.is_some_and(|sp| sp.tone == Tone::Text),
                }),
            });
            continue;
        }
        let label = setting_label(opt.def).to_string();
        let mut editing = false;
        let value;
        let badge;
        match (&opt.env, s.menu.edit.filter(|_| selected)) {
            (Some((text, _)), _) => {
                value = text.clone();
                badge = Some((ui_lang::t("环境变量", "environment").to_string(), Tone::Fixed));
            }
            (None, Some(e)) => {
                value = opt.text(pick(e));
                editing = true;
                let (_, tone) = when_text(opt.when(s.live));
                badge = Some((String::new(), tone));
            }
            (None, None) => {
                value = opt.text(opt.wanted);
                let (_, tone) = when_text(opt.when(s.live));
                badge = Some((String::new(), tone));
            }
        }
        view_rows.push(MenuRow {
            label,
            value,
            selected,
            editing,
            disabled: false,
            group: false,
            badge,
            slider: None,
        });
    }
    while view_rows.len() < VISIBLE {
        view_rows.push(blank_row());
    }
    let selected = slots.get(at).and_then(|slot| match slot {
        Slot::Opt(o) => Some(&s.opts[*o]),
        Slot::Group(_) => None,
    });
    let about_text = selected.map_or("", |o| setting_about(o.def));
    let about = about_lines(about_text);
    let about_lead = selected.map_or_else(String::new, |o| setting_label(o.def).to_string());
    let mut status = s.menu.note.clone().unwrap_or_default();
    let mut status_tone = Tone::Later;
    if s.menu.note.is_none() {
        if let Some(o) = selected {
            if let (Some((text, _)), Some(var)) = (&o.env, o.def.env) {
                status = if ui_lang::in_english() {
                    format!("Fixed by {var}={text}; the file's value has no effect.")
                } else {
                    format!("由环境变量 {var}={text} 固定；文件中的值不会生效。")
                };
                status_tone = Tone::Fixed;
            } else if o.wanted != o.running && matches!(o.when(s.live), When::Start(_)) {
                status = if ui_lang::in_english() {
                    format!("This run: {}.", o.text(o.running))
                } else {
                    format!("本次运行：{}。", o.text(o.running))
                };
            } else if s.manager.is_none() && o.def.target.in_block() {
                status = ui_lang::t(
                    "当前版本未挂钩：不会修改游戏内设置。",
                    "Not hooked: in-game settings unchanged.",
                )
                .to_string();
                status_tone = Tone::Fixed;
            }
        }
    }
    let about_page = match PAGES[page] {
        Page::Picture => ui_lang::t(
            "已确认生效的画质与功能设置。",
            "Graphics and feature settings confirmed in the title.",
        ),
        Page::Untested => ui_lang::t(
            "游戏读取的高级/实验设置，效果未完全验证，请谨慎调整。",
            "Advanced settings the title reads; not fully checked.",
        ),
    };
    let keys = if s.menu.edit.is_some() && selected.is_some_and(|o| o.def.target == Target::FirstPersonFov) {
        key_items(&[
            ("←→", ui_lang::t("调整", "adjust")),
            ("Enter", ui_lang::t("保存", "save")),
            ("Esc", ui_lang::t("取消", "cancel")),
        ])
    } else if s.menu.edit.is_some() {
        key_items(&[
            ("←→", ui_lang::t("选择", "choose")),
            ("Enter", ui_lang::t("确认", "confirm")),
            ("Esc", ui_lang::t("取消", "cancel")),
        ])
    } else {
        key_items(&[
            ("↑↓", ui_lang::t("移动", "move")),
            ("←→", ui_lang::t("栏目", "section")),
            ("Pg", ui_lang::t("翻页", "page")),
            ("Enter", ui_lang::t("修改", "change")),
            ("Esc", ui_lang::t("关闭", "close")),
            ("F10", ui_lang::t("隐藏", "hide")),
        ])
    };
    let total_pages = ranges.len();
    overlay::show_menu(MenuView {
        page_title: match s.menu.page {
            0 => ui_lang::t("画面", "Picture"),
            _ => ui_lang::t("高级", "Advanced"),
        }
        .to_string(),
        page_subtitle: about_page.to_string(),
        page_position: page_label(shown),
        page_total: total_pages.to_string(),
        progress: (shown + 1) as f32 / total_pages as f32,
        nav: nav_items(s),
        active_page: s.menu.page,
        rows: view_rows,
        about_lead,
        about,
        status,
        status_tone,
        keys,
        version: "0.6.1".to_string(),
        scroll: scroll_of(range.start, slots.len()),
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::file;

    /// Inner width of the settings panel the help text wraps to.
    const COLUMNS: u16 = 44;

    fn open_menu() -> State {
        State {
            path: Default::default(),
            file: file::File::parse(""),
            opts: Vec::new(),
            menu: Menu { open: true, ..Menu::default() },
            manager: None,
            live: false,
            applied: false,
        }
    }

    #[test]
    fn automatic_pad_layout_is_one_switch_outside_the_action_list() {
        let rows = control_rows();
        assert_eq!(rows.iter().filter(|r| matches!(r, ControlRow::AutoPadLayout)).count(), 1);
        assert_eq!(control_choice_count(ControlRow::AutoPadLayout), 2);
        assert_eq!(control_choice_text(ControlRow::AutoPadLayout, 0), "off");
        assert_eq!(control_choice_text(ControlRow::AutoPadLayout, 1), "on");
        assert!(!mnk::CONTROLS.iter().any(|m| m.key == "AutoPadLayout"));
    }

    #[test]
    fn close_returns_gameplay_at_the_deadline_and_tracks_only_the_original_press() {
        for (action, keys) in [(TOGGLE, &[0x79][..]), (BACK, &[0x1b][..]), (PAD_BACK, &[][..])] {
            let mut s = open_menu();
            // Controls accepts Back without a settings file or picture rows.
            s.menu.page = CONTROLS_PAGE;
            assert!(poll(&mut s, action, true, keys));
            assert!(!s.menu.open);
            assert!(poll(&mut s, action, true, keys));
            s.menu.swallow.as_mut().unwrap().deadline = Instant::now();
            let mut moving = keys.to_vec();
            moving.push(b'W');
            assert!(!poll(&mut s, action | UP, true, &moving));
            assert_eq!(s.menu.swallow.as_ref().unwrap().sources, action);
            assert!(!poll(&mut s, UP, true, b"W"));
            assert!(s.menu.swallow.is_none());
            assert!(!poll(&mut s, 0, false, &[]));
            assert!(!poll(&mut s, BACK, true, &[0x1b]));
        }
    }

    #[test]
    fn closing_back_follows_only_continuous_visible_connections() {
        use crate::modules::gameinput::back_sample;
        let sample = |reports: &[(u64, bool)]| back_sample(true, Some((1, true)), true, reports);
        let hid = sample(&[(8, true)]);
        let replaced = sample(&[(7, true), (8, false)]);
        let disconnected = sample(&[(7, true)]);
        let overlap = back_sample(false, Some((1, true)), false, &[(8, true)]);
        let host = back_sample(false, Some((1, true)), false, &[]);
        let script = back_sample(false, None, true, &[]);
        let script_on_idle_pad = back_sample(false, Some((1, false)), true, &[]);
        assert_eq!(script_on_idle_pad.held, SCRIPT_BACK);
        let both = back_sample(false, Some((1, true)), true, &[]);
        assert_eq!(hid.held, PAD_BACK << 4);
        assert_eq!(sample(&[(7, false), (8, true)]).held, 0);
        assert_eq!(both.held, PAD_BACK | SCRIPT_BACK);
        assert_eq!(overlap.held, PAD_BACK | (PAD_BACK << 4));
        let read = |s: &mut State, b: BackPads| poll_with_pad_ids(s, b.held, b.held != 0, &[], b.ids);
        for (first, next, last, taken) in [
            (hid, hid, hid, true),
            (hid, replaced, replaced, false),
            (hid, replaced, hid, false),
            (hid, disconnected, disconnected, false),
            (overlap, host, host, true),
            (overlap, hid, hid, true),
            (host, both, script, false),
            (script, both, host, false),
            (script_on_idle_pad, both, host, false),
            (both, script, script, true),
            (host, host, back_sample(false, Some((2, true)), false, &[]), false),
            (both, hid, hid, false),
        ] {
            let mut s = open_menu();
            s.menu.page = CONTROLS_PAGE;
            assert!(read(&mut s, first));
            assert!(!s.menu.open);
            s.menu.swallow.as_mut().unwrap().deadline = Instant::now() + Duration::from_secs(3600);
            assert!(read(&mut s, next));
            s.menu.swallow.as_mut().unwrap().deadline = Instant::now();
            assert!(!read(&mut s, last));
            assert_eq!(s.menu.swallow.is_some(), taken, "{first:?} -> {next:?} -> {last:?}");
        }
    }

    fn poll_back(s: &mut State, sources: u32) -> bool {
        let keys: &[u8] = if sources & BACK != 0 { &[0x1b] } else { &[] };
        poll(s, sources, sources != 0, keys)
    }

    #[test]
    fn back_handoff_without_a_neutral_poll_keeps_only_the_grace_period() {
        for (first, second) in [(BACK, PAD_BACK), (PAD_BACK, BACK), (PAD_BACK, PAD_BACK << 1)] {
            let mut s = open_menu();
            s.menu.page = CONTROLS_PAGE;
            assert!(poll_back(&mut s, first));
            assert!(!s.menu.open);
            assert!(poll_back(&mut s, second));
            s.menu.swallow.as_mut().unwrap().deadline = Instant::now();
            assert!(!poll_back(&mut s, second));
            assert!(s.menu.swallow.is_none());
        }
    }

    #[test]
    fn back_handoff_during_overlap_waits_only_for_continuous_closing_presses() {
        for (first, second) in [(BACK, PAD_BACK), (PAD_BACK, BACK), (PAD_BACK << 4, PAD_BACK << 1)] {
            let mut s = open_menu();
            s.menu.page = CONTROLS_PAGE;
            assert!(poll_back(&mut s, first));
            s.menu.swallow.as_mut().unwrap().deadline = Instant::now();
            assert!(!poll_back(&mut s, first | second));
            assert_eq!(s.menu.swallow.as_ref().unwrap().sources, first);
            assert!(!poll_back(&mut s, second));
            assert!(s.menu.swallow.is_none());

            // Both closed together. Once released, the first button cannot
            // take over again when the second is finally released.
            let mut s = open_menu();
            s.menu.page = CONTROLS_PAGE;
            assert!(poll_back(&mut s, first | second));
            s.menu.swallow.as_mut().unwrap().deadline = Instant::now();
            assert!(!poll_back(&mut s, second));
            assert!(!poll_back(&mut s, first | second));
            assert_eq!(s.menu.swallow.as_ref().unwrap().sources, second);
            assert!(!poll_back(&mut s, first));
            assert!(s.menu.swallow.is_none());
        }
    }

    #[test]
    fn back_handoff_does_not_turn_edit_cancel_into_a_second_navigation_press() {
        let mut s = open_menu();
        // Redraw an in-memory settings row without loading live bindings.
        s.opts = crate::settings::options(&s.path, &s.file);
        s.opts.retain(|o| o.def.key == "reflection_quality");
        s.menu.page = 1;
        s.menu.edit = Some(0);
        assert!(poll_back(&mut s, PAD_BACK));
        assert!(s.menu.open && s.menu.edit.is_none());
        let mut ids = [0; BACK_PADS];
        ids[0] = 7;
        assert!(poll_with_pad_ids(&mut s, PAD_BACK, true, &[], ids));
        assert!(s.menu.open);
        assert!(poll_back(&mut s, PAD_BACK | BACK));
        assert!(poll_back(&mut s, BACK));
        assert!(s.menu.open);
        assert!(poll_back(&mut s, 0));
        assert!(poll_back(&mut s, BACK));
        assert!(!s.menu.open);
    }

    #[test]
    fn a_neutral_poll_releases_immediately_but_drift_and_unrelated_holds_are_bounded() {
        let mut s = open_menu();
        assert!(poll(&mut s, TOGGLE, true, &[0x79]));
        assert!(!poll(&mut s, 0, false, &[]));
        assert!(!poll(&mut s, 0, true, b"W"));

        // A trigger or mild drift contributes only to "anything". Larger
        // left-stick drift also contributes a menu direction.
        for (held, keys) in [(0, &[][..]), (UP, &[][..]), (0, &b"W"[..]), (BACK, &[0x1b][..])] {
            let mut s = open_menu();
            assert!(poll(&mut s, TOGGLE | held, true, &[0x79]));
            assert!(poll(&mut s, held, true, keys));
            s.menu.swallow.as_mut().unwrap().deadline = Instant::now();
            assert!(!poll(&mut s, held, true, keys));
            assert!(s.menu.swallow.is_none());
            assert!(!poll(&mut s, held, true, keys));
        }
    }

    #[test]
    fn reopening_cancels_the_previous_hold_and_a_new_back_press_is_not_the_old_one() {
        let mut s = open_menu();
        assert!(poll(&mut s, TOGGLE, true, &[0x79]));
        assert!(poll(&mut s, 0, true, &[]));
        assert!(poll(&mut s, TOGGLE, true, &[0x79]));
        assert!(s.menu.open && s.menu.swallow.is_none());
        assert!(poll(&mut s, 0, false, &[]));
        s.menu.page = CONTROLS_PAGE;
        assert!(poll(&mut s, PAD_BACK, true, &[]));
        assert!(poll(&mut s, 0, true, &[]));
        s.menu.swallow.as_mut().unwrap().deadline = Instant::now();
        assert!(!poll(&mut s, PAD_BACK, true, &[]));
    }

    #[test]
    fn escape_cancels_even_when_confirm_releases_in_the_same_poll() {
        for confirm in [0, CONFIRM] {
            let mut s = open_menu();
            s.menu.rebind = Some(Rebind { control_idx: 0, wait_release: true, ignored: Vec::new() });
            assert!(poll(&mut s, CONFIRM, true, &[0x0d]));
            assert!(poll(&mut s, confirm | BACK, true, &[0x1b]));
            assert!(s.menu.open && s.menu.rebind.is_none());
            assert_eq!(s.menu.note.as_deref(), Some("Rebind cancelled."));
            assert!(poll(&mut s, BACK, true, &[0x1b, b'K']));
            assert!(s.menu.open && s.menu.rebind.is_none());
        }
    }

    #[test]
    fn escape_beats_a_fresh_key_and_click_on_release_or_during_rebind() {
        use windows_sys::Win32::UI::WindowsAndMessaging::WM_LBUTTONDOWN;

        // The bindings store and mouse queue are process-wide. An empty file
        // loads built-in defaults. Block the atomic writer even on regression.
        const CHILD: &str = "LARP_TEST_REBIND_ESCAPE";
        let Some(root) = std::env::var_os(CHILD) else {
            let root = std::env::temp_dir().join(format!("larp-rebind-{}", std::process::id()));
            std::fs::create_dir(&root).unwrap();
            let path = root.join("bindings.ini");
            std::fs::File::create_new(&path).unwrap();
            let blocker = path.with_extension("ini.new");
            std::fs::create_dir(&blocker).unwrap();
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", std::thread::current().name().unwrap(), "--nocapture"])
                .env(CHILD, &root)
                .env("LARP_MNK", "1")
                .env("LARP_MNK_BINDINGS", &path)
                .env("LARP_DATA_DIR", &path)
                .output();
            std::fs::remove_dir(blocker).unwrap();
            std::fs::remove_file(path).unwrap();
            std::fs::remove_dir(root).unwrap();
            let output = output.unwrap();
            let stdout = String::from_utf8_lossy(&output.stdout);
            assert!(
                output.status.success() && stdout.contains("1 passed;"),
                "{stdout}{}",
                String::from_utf8_lossy(&output.stderr)
            );
            return;
        };
        let root = std::path::PathBuf::from(root);
        let path = root.join("bindings.ini");
        assert_eq!(root.parent(), Some(std::env::temp_dir().as_path()));
        assert_eq!(std::env::var_os("LARP_MNK_BINDINGS").as_deref(), Some(path.as_os_str()));
        assert!(path.is_file() && path.with_extension("ini.new").is_dir());
        assert_eq!(mnk::bindings_path(), Some(path));

        for (capturing, click) in [(false, false), (true, false), (true, true)] {
            let mut s = open_menu();
            s.menu.page = CONTROLS_PAGE;
            s.menu.cursor[CONTROLS_PAGE] = control_rows()
                .iter()
                .position(|r| matches!(r, ControlRow::Bind(0)))
                .unwrap();
            assert!(poll(&mut s, CONFIRM, true, &[0x0d, b'W']));
            assert!(s.menu.rebind.as_ref().unwrap().wait_release);
            if capturing {
                assert!(poll(&mut s, 0, true, b"W"));
                assert!(!s.menu.rebind.as_ref().unwrap().wait_release);
            }
            if click {
                assert_eq!(mnk::window_message(std::ptr::null_mut(), WM_LBUTTONDOWN, 0, 0), Some(0));
            }
            // K precedes Escape so ordinary first-key selection would try to save.
            assert!(poll(&mut s, BACK, true, &[b'W', b'K', 0x1b]));
            assert!(s.menu.open && s.menu.rebind.is_none());
            // A save attempt, including a failed one, reports a different note.
            assert_eq!(s.menu.note.as_deref(), Some("Rebind cancelled."));
            assert_eq!(mnk::take_rebind_mouse_vk(), None);
            assert!(poll(&mut s, BACK, true, &[b'W', b'K', 0x1b]));
            assert!(s.menu.open);

            // Start another edit without releasing W or K. Neither key nor
            // the cancelled click may complete it, even after both keys lift.
            assert!(poll(&mut s, CONFIRM, true, &[0x0d, b'W', b'K']));
            assert!(poll(&mut s, 0, true, b"WK"));
            assert!(poll(&mut s, 0, true, b"WK"));
            assert!(poll(&mut s, 0, false, &[]));
            let rb = s.menu.rebind.as_mut().unwrap();
            assert!(!rb.wait_release);
            assert_eq!(rb.next_key(b"K"), Some(b'K'));
            assert!(poll(&mut s, BACK, true, &[0x1b]));
            assert_eq!(s.menu.note.as_deref(), Some("Rebind cancelled."));
        }
    }

    #[test]
    fn rebind_ignores_preexisting_keys_and_f10_can_always_close() {
        let mut s = open_menu();
        s.menu.rebind = Some(Rebind { control_idx: 0, wait_release: true, ignored: Vec::new() });
        assert!(poll(&mut s, CONFIRM, true, &[0x0d, b'W']));
        assert!(poll(&mut s, 0, true, b"W"));
        let rb = s.menu.rebind.as_mut().unwrap();
        assert!(!rb.wait_release);
        assert_eq!(rb.next_key(b"W"), None);
        assert_eq!(rb.next_key(&[b'W', 0x10, b'K']), Some(b'K'));
        assert_eq!(rb.next_key(&[]), None);
        assert_eq!(rb.next_key(b"W"), Some(b'W'));
        // Escape cancels the rebind. A held Escape must not close the menu too.
        assert!(poll(&mut s, BACK, true, &[0x1b]));
        assert!(s.menu.open && s.menu.rebind.is_none());
        assert!(poll(&mut s, BACK, true, &[0x1b]));
        assert!(s.menu.open);
        assert!(poll(&mut s, BACK | TOGGLE, true, &[0x1b, 0x79]));
        assert!(!s.menu.open);
        for wait_release in [false, true] {
            let mut s = open_menu();
            s.menu.rebind = Some(Rebind { control_idx: 0, wait_release, ignored: Vec::new() });
            assert!(poll(&mut s, CONFIRM | TOGGLE, true, &[0x0d, 0x79]));
            assert!(!s.menu.open && s.menu.rebind.is_none());
            s.menu.swallow.as_mut().unwrap().deadline = Instant::now();
            assert!(!poll(&mut s, TOGGLE, true, &[0x79]));
            assert_eq!(s.menu.swallow.as_ref().unwrap().sources, TOGGLE);
            assert!(!poll(&mut s, CONFIRM, true, &[0x0d]));
        }
    }

    #[test]
    fn reflection_quality_waits_for_restart_in_both_directions() {
        use crate::settings::{BLOCK_SIZE, applying, load};
        use std::sync::atomic::Ordering;

        // load and applying touch process-wide settings shared with other tests.
        const CHILD: &str = "LARP_TEST_REFLECTION_RESTART";
        if std::env::var_os(CHILD).is_none() {
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", std::thread::current().name().unwrap(), "--nocapture"])
                .env(CHILD, "1")
                .output()
                .unwrap();
            let stdout = String::from_utf8_lossy(&output.stdout);
            assert!(
                output.status.success() && stdout.contains("1 passed;"),
                "{stdout}{}",
                String::from_utf8_lossy(&output.stderr)
            );
            return;
        }

        let root = std::env::temp_dir().join(format!("larp-reflections-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let path = root.join("settings.ini");
        std::fs::write(&path, "[untested]\nreflection_quality = default\n").unwrap();
        let apply = |title: i32| {
            let mut block = [0u8; BLOCK_SIZE];
            block[0x4c4..0x4c8].copy_from_slice(&title.to_le_bytes());
            // SAFETY: this test owns a complete, writable settings block.
            unsafe { applying(block.as_mut_ptr()) };
            i32::from_le_bytes(block[0x4c4..0x4c8].try_into().unwrap())
        };
        load(path.clone());
        assert_eq!(apply(0), 0);
        for (actions, saved, title, current, next) in [
            (&[LEFT][..], "ultra", 0, 0, 3),
            (&[RIGHT, RIGHT][..], "low", 1, 3, 0),
            (&[LEFT][..], "default", 1, 0, 1),
        ] {
            {
                let mut guard = state();
                let s = guard.as_mut().unwrap();
                s.live = true;
                s.menu.page = 1;
                let rows = on_page(s, 1);
                let row = rows.iter()
                    .position(|&i| s.opts[i].def.key == "reflection_quality")
                    .unwrap();
                s.menu.cursor[1] = row;
                act_on(s, CONFIRM);
                for &action in actions {
                    act_on(s, action);
                }
                act_on(s, CONFIRM);
                let opt = &s.opts[rows[row]];
                assert_eq!(when_text(opt.when(s.live)).0, "next start");
                assert_ne!(opt.wanted, opt.running);
                assert_eq!(opt.queued, None);
                assert!(!QUEUED.load(Ordering::Acquire));
            }
            assert_eq!(apply(title), current);
            assert_eq!(
                std::fs::read_to_string(&path).unwrap(),
                format!("[untested]\nreflection_quality = {saved}\n")
            );
            load(path.clone());
            assert_eq!(apply(1), next);
        }

        let mut guard = state();
        let s = guard.as_mut().unwrap();
        s.live = true;
        for (key, when) in [("mirror_quality", When::Reset), ("particle_quality", When::Now)] {
            let i = s.opts.iter().position(|o| o.def.key == key).unwrap();
            assert_eq!(s.opts[i].when(s.live), when);
            change(s, i, Some(1));
            assert_eq!(s.opts[i].queued, Some(Some(1)));
            assert!(QUEUED.swap(false, Ordering::AcqRel));
        }
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(root).unwrap();
    }

    /// The screen effects' help texts carry their warnings: each is shown whole in the
    /// panel's rows for it, and each label fits before the value's column.
    #[test]
    fn the_screen_effects_help_fits_the_panel() {
        for key in ["depth_of_field", "vignette", "aim_vignette", "dark_edges", "heat_haze"] {
            let def = larp_game::settings::SETTINGS.iter().find(|s| s.key == key).expect(key);
            let about = wrap(def.about, (COLUMNS - 2) as usize);
            assert!(about.len() <= ABOUT_ROWS, "{key}: {about:?}");
            assert!(def.about.starts_with("Experimental"), "{key}");
            assert!(def.label.chars().count() < usize::from(VALUE_AT - LABEL_AT), "{key}");
        }
    }
}
