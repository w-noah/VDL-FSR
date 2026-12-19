//! The lightweight Neural Rendering page for the F10 menu.
//!
//! AMD-NR owns the actual runtime (`Mochizuki` / Mochi). This module edits
//! the `[DlssNr]` keys in `OptiScaler.ini` and mirrors the ones OptiScaler
//! holds in its live `Config` object (winmm.dll +0x27a7f20, this AMD-NR
//! build) so its per-frame control sync pushes them into Mochizuki at once.
//! NR itself is toggled live through AMD-NR's `ToggleKey` (F11).

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// True when NR was mounted and enabled at launch, so AMD-NR's live F11
/// toggle is safe to drive for this run.
static LIVE_READY: AtomicBool = AtomicBool::new(false);

/// True after Mochizuki reported a fatal error and stopped for this session.
/// It refuses every later call until the game restarts.
static STOPPED: AtomicBool = AtomicBool::new(false);

pub(crate) fn mark_live_ready(ready: bool) {
    LIVE_READY.store(ready, Ordering::Relaxed);
}

pub(crate) fn mark_stopped() {
    STOPPED.store(true, Ordering::Relaxed);
}

pub(crate) fn stopped() -> bool {
    STOPPED.load(Ordering::Relaxed)
}

/// Must match `[DlssNr] ToggleKey = 0x7A` in `OptiScaler.ini`.
const TOGGLE_VK: u16 = 0x7A; // F11

const SECTION: &str = "DlssNr";
const KEY_ENABLED: &str = "Enabled";
const KEY_TOGGLE: &str = "ToggleKey";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ToggleResult {
    /// AMD-NR accepted the synthetic hotkey and changed its live state.
    ChangedNow,
    /// The hotkey did not reach AMD-NR; the value is saved for next start.
    SavedNextStart,
    /// The requested value was already active.
    Unchanged,
    /// `OptiScaler.ini` could not be found or written.
    Unavailable,
}

fn ini_path() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let path = exe.parent()?.join("OptiScaler.ini");
    path.is_file().then_some(path)
}

/// True when the AMD-NR proxy (`winmm.dll`) is mounted next to the runner.
/// The launcher moves it aside when Neural Rendering is off so the game runs
/// with no AMD-NR hooks, files or notifications at all.
pub(crate) fn mounted() -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    exe.parent().map(|dir| dir.join("winmm.dll").is_file()).unwrap_or(false)
}

/// True when the NR dependency bundle is present next to the runner:
/// OptiScaler config, the parked or mounted AMD-NR proxy, the Mochizuki
/// runtime, image-flow DLL and model files. Missing dependencies keep the F10
/// Neural Rendering page read-only and point the player to the launcher's
/// Runtimes page.
pub(crate) fn installed() -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    let Some(dir) = exe.parent() else { return false };
    let proxy = dir.join("winmm.dll").is_file() || dir.join("winmm.dll.nr").is_file();
    proxy
        && dir.join("OptiScaler.ini").is_file()
        && dir.join("MochizukiNrRuntime.dll").is_file()
        && dir.join("AMDNRFinalImageFlow.dll").is_file()
        && dir.join("dlssnr-amd").join("dlssnr.bin").is_file()
        && dir.join("dlssnr-amd").join("dlssnr-small.bin").is_file()
}

fn read_ini() -> Option<String> {
    fs::read_to_string(ini_path()?).ok()
}

fn write_ini(text: &str) -> bool {
    let Some(path) = ini_path() else { return false };
    match fs::write(&path, text) {
        Ok(()) => true,
        Err(e) => {
            tracing::warn!(path = %path.display(), %e, "nr: could not write OptiScaler.ini");
            false
        }
    }
}

fn section_bounds(text: &str, section: &str) -> Option<(usize, usize)> {
    let mut start = None;
    let mut offset = 0;
    let mut in_section = false;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            if in_section {
                return start.map(|s| (s, offset));
            }
            if trimmed[1..trimmed.len() - 1].eq_ignore_ascii_case(section) {
                start = Some(offset + line.len());
                in_section = true;
            }
        }
        offset += line.len();
    }
    if in_section {
        return start.map(|s| (s, text.len()));
    }
    None
}

pub(crate) fn ini_display() -> String {
    ini_path()
        .map(|p| p.file_name().map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "OptiScaler.ini".to_string())
}

fn get(text: &str, section: &str, key: &str) -> Option<String> {
    let (start, end) = section_bounds(text, section)?;
    for line in text[start..end].lines() {
        let Some((k, v)) = line.split_once('=') else { continue };
        if k.trim().eq_ignore_ascii_case(key) {
            return Some(v.trim().to_string());
        }
    }
    None
}

fn set(text: &str, section: &str, key: &str, value: &str) -> Option<String> {
    let (start, end) = section_bounds(text, section)?;
    let body = &text[start..end];
    let mut out = String::with_capacity(text.len() + key.len() + value.len() + 8);
    out.push_str(&text[..start]);

    let mut replaced = false;
    for line in body.split_inclusive('\n') {
        let line_end = if line.ends_with('\n') { "\n" } else { "" };
        let without_lf = line.strip_suffix('\n').unwrap_or(line);
        let content = without_lf.strip_suffix('\r').unwrap_or(without_lf);
        let Some((k, _)) = content.split_once('=') else {
            out.push_str(line);
            continue;
        };
        if !replaced && k.trim().eq_ignore_ascii_case(key) {
            out.push_str(key);
            out.push_str(" = ");
            out.push_str(value);
            out.push_str(line_end);
            replaced = true;
        } else {
            out.push_str(line);
        }
    }
    if !replaced {
        out.push_str(key);
        out.push_str(" = ");
        out.push_str(value);
        out.push_str("\n");
    }
    out.push_str(&text[end..]);
    Some(out)
}

fn parse_bool(value: Option<String>) -> bool {
    value.is_some_and(|v| v.eq_ignore_ascii_case("true") || v == "1")
}

pub(crate) fn enabled() -> bool {
    read_ini()
        .and_then(|text| get(&text, SECTION, KEY_ENABLED))
        .is_some_and(|v| parse_bool(Some(v)))
}

pub(crate) fn value(key: &str) -> Option<String> {
    read_ini().and_then(|text| get(&text, SECTION, key))
}

#[derive(Clone, Copy)]
enum LiveKind {
    Bool,
    Int,
    Float,
}

/// Where OptiScaler keeps its global `Config` pointer, and the offsets of
/// the `[DlssNr]` `Setting<T>` values inside it. Layout of a value setting:
/// value at +0, "is set" flag at +4 (int/float) or +1 (bool), default after
/// it. `auto` clears the flag so OptiScaler falls back to its default.
const CONFIG_SINGLETON_RVA: usize = 0x27a7f20;

fn live_setting(key: &str) -> Option<(usize, LiveKind)> {
    Some(match key {
        "MochiModel" => (0xb50, LiveKind::Int),
        "MochiSmallOptimizedLayers" => (0x1374, LiveKind::Int),
        "MochiOptimizedLayers" => (0xb68, LiveKind::Int),
        "MochiResolutionScale" => (0xca8, LiveKind::Float),
        "MochiFollowInputRes" => (0xcc0, LiveKind::Bool),
        "MochiStyle" => (0xdb4, LiveKind::Int),
        "MochiIntensity" => (0xd9c, LiveKind::Float),
        "MochiPasses" => (0xd78, LiveKind::Int),
        "AmdResidualIntensity" => (0x904, LiveKind::Float),
        "AmdResidualLimit" => (0x91c, LiveKind::Float),
        "AmdTemporalStability" => (0x394, LiveKind::Float),
        "AmdNrLook" => (0x774, LiveKind::Int),
        "MochiLookMode" => (0x1178, LiveKind::Bool),
        "AmdSharpness" => (0x4f0, LiveKind::Float),
        "AmdFaceDetail" => (0x1d1c, LiveKind::Bool),
        "SkinProtection" => (0x1d28, LiveKind::Bool),
        "MochiSkinIndependent" => (0xe1a, LiveKind::Bool),
        "MochiStyleGrade" => (0xc18, LiveKind::Bool),
        "MochiStyleGradeAccel" => (0x138c, LiveKind::Int),
        "MochiPreprocess" => (0x12ee, LiveKind::Bool),
        "MochiD3D12Passthrough" => (0xb80, LiveKind::Bool),
        _ => return None,
    })
}

fn proxy_config() -> Option<*mut u8> {
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    let name: Vec<u16> = "winmm.dll\0".encode_utf16().collect();
    let base = unsafe { GetModuleHandleW(name.as_ptr()) } as *mut u8;
    if base.is_null() {
        return None;
    }
    // When the NR proxy is not mounted the game loads the small system
    // winmm.dll instead; refuse to read this AMD-NR build's offsets from it.
    let image = unsafe {
        let pe_off = *(base.add(0x3c) as *const u32) as usize;
        if pe_off == 0 || pe_off > 0x1000 {
            return None;
        }
        let opt = base.add(pe_off + 0x18);
        if *(opt as *const u16) != 0x20b {
            return None;
        }
        *(opt.add(0x38) as *const u32) as usize
    };
    if image < 0x100_0000 {
        return None;
    }
    let config = unsafe { *((base as usize + CONFIG_SINGLETON_RVA) as *const *mut u8) };
    (!config.is_null()).then_some(config)
}

/// Mirrors one F10 choice into OptiScaler's live config. OptiScaler rebuilds
/// its Mochizuki controls every frame and calls the runtime setter when they
/// differ, so the change applies without restarting.
pub(crate) fn apply_live(key: &str, raw: &str) -> bool {
    let Some((off, kind)) = live_setting(key) else { return false };
    let Some(config) = proxy_config() else { return false };
    let field = unsafe { config.add(off) };
    let auto = raw.trim().eq_ignore_ascii_case("auto");
    match kind {
        LiveKind::Bool => {
            if auto {
                unsafe { *field.add(1) = 0 };
                return true;
            }
            let value = match raw.trim().to_ascii_lowercase().as_str() {
                "true" | "1" | "on" => true,
                "false" | "0" | "off" => false,
                _ => return false,
            };
            unsafe {
                *field = u8::from(value);
                *field.add(1) = 1;
            }
            true
        }
        LiveKind::Int => {
            if auto {
                unsafe { *field.add(4) = 0 };
                return true;
            }
            let Ok(value) = raw.trim().parse::<i32>() else { return false };
            unsafe {
                *(field as *mut i32) = value;
                *field.add(4) = 1;
            }
            true
        }
        LiveKind::Float => {
            if auto {
                unsafe { *field.add(4) = 0 };
                return true;
            }
            let Ok(value) = raw.trim().parse::<f32>() else { return false };
            unsafe {
                *(field as *mut f32) = value;
                *field.add(4) = 1;
            }
            true
        }
    }
}

/// Saves to `OptiScaler.ini` and tries to apply the value live. Returns
/// `(saved, applied_live)`.
pub(crate) fn save(key: &str, value: &str) -> (bool, bool) {
    let Some(text) = read_ini() else { return (false, false) };
    let Some(updated) = set(&text, SECTION, key, value) else { return (false, false) };
    let saved = write_ini(&updated);
    if !saved {
        return (false, false);
    }
    let live = !stopped() && apply_live(key, value);
    tracing::info!(key, value, live, "nr: saved DlssNr key");
    (saved, live)
}

/// Make sure the live toggle key is the one this page sends. AMD-NR reads it
/// at start, so this only helps when the file is still at its default.
pub(crate) fn ensure_toggle_key() {
    let Some(text) = read_ini() else { return };
    let current = get(&text, SECTION, KEY_TOGGLE);
    let wanted = format!("0x{:02X}", TOGGLE_VK);
    if current.as_deref().is_some_and(|v| v.eq_ignore_ascii_case(&wanted)) {
        return;
    }
    if let Some(updated) = set(&text, SECTION, KEY_TOGGLE, &wanted) {
        let _ = write_ini(&updated);
    }
}

fn send_toggle_key() {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        INPUT, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput,
    };
    unsafe {
        let mut down: INPUT = std::mem::zeroed();
        down.r#type = INPUT_KEYBOARD;
        down.Anonymous.ki = KEYBDINPUT {
            wVk: TOGGLE_VK,
            wScan: 0,
            dwFlags: 0,
            time: 0,
            dwExtraInfo: 0,
        };
        let mut up: INPUT = std::mem::zeroed();
        up.r#type = INPUT_KEYBOARD;
        up.Anonymous.ki = KEYBDINPUT {
            wVk: TOGGLE_VK,
            wScan: 0,
            dwFlags: KEYEVENTF_KEYUP,
            time: 0,
            dwExtraInfo: 0,
        };
        let size = std::mem::size_of::<INPUT>() as i32;
        SendInput(1, &down, size);
        std::thread::sleep(Duration::from_millis(70));
        SendInput(1, &up, size);
    }
}

/// Persists the master switch. The launcher reads the same `Enabled` key,
/// so writing it keeps the launcher's switch and F10's switch in sync.
pub(crate) fn write_enabled(want: bool) -> bool {
    let Some(text) = read_ini() else { return false };
    if parse_bool(get(&text, SECTION, KEY_ENABLED)) == want {
        return true;
    }
    let value = if want { "true" } else { "false" };
    set(&text, SECTION, KEY_ENABLED, value).is_some_and(|updated| write_ini(&updated))
}

pub(crate) fn set_enabled(want: bool) -> ToggleResult {
    let Some(text) = read_ini() else { return ToggleResult::Unavailable };
    let current = parse_bool(get(&text, SECTION, KEY_ENABLED));
    if current == want {
        return ToggleResult::Unchanged;
    }

    let live = LIVE_READY.load(Ordering::Relaxed) && !stopped();
    if live {
        send_toggle_key();
        std::thread::sleep(Duration::from_millis(140));
    }

    // Always persist: the launcher switch and the next start follow this key.
    if !write_enabled(want) {
        return ToggleResult::Unavailable;
    }
    if live {
        tracing::info!(want, "nr: toggled live and saved for launcher sync");
        ToggleResult::ChangedNow
    } else {
        tracing::info!(want, "nr: saved for launcher sync; live runtime not mounted");
        ToggleResult::SavedNextStart
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "[DlssNr]\nNrBackend = mochizuki\nEnabled = true\nMochiModel = 1\n\n[Menu]\nLanguage = zh\n";

    #[test]
    fn reads_and_replaces_keys() {
        assert_eq!(get(SAMPLE, SECTION, "NrBackend").as_deref(), Some("mochizuki"));
        assert!(parse_bool(get(SAMPLE, SECTION, "Enabled")));
        assert_eq!(get(SAMPLE, SECTION, "MochiModel").as_deref(), Some("1"));
        assert_eq!(get(SAMPLE, "Menu", "Language").as_deref(), Some("zh"));

        let updated = set(SAMPLE, SECTION, "MochiModel", "0").unwrap();
        assert_eq!(get(&updated, SECTION, "MochiModel").as_deref(), Some("0"));
        assert_eq!(get(&updated, SECTION, "NrBackend").as_deref(), Some("mochizuki"));
        assert_eq!(get(&updated, "Menu", "Language").as_deref(), Some("zh"));

        let updated = set(&updated, SECTION, "Enabled", "false").unwrap();
        assert!(!parse_bool(get(&updated, SECTION, "Enabled")));
        assert_eq!(get(&updated, SECTION, "MochiModel").as_deref(), Some("0"));
    }

    #[test]
    fn adds_missing_key_inside_section() {
        let updated = set(SAMPLE, SECTION, "ToggleKey", "0x7A").unwrap();
        assert_eq!(get(&updated, SECTION, "ToggleKey").as_deref(), Some("0x7A"));
        assert_eq!(get(&updated, "Menu", "Language").as_deref(), Some("zh"));
    }
}
