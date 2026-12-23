#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod bindings;
mod config;
mod cpu;
mod diagnostics;
mod first_run;
mod hardware;
mod instance;
mod lifecycle;
mod mods;
mod pcsetup;
mod platform;
mod process;
mod quick_play;
mod runtimes;
mod save_import;
mod settings;
mod shortcut;
mod update;
mod window_state;

#[cfg(test)]
mod tests_contract;

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard},
};

use anyhow::{Context, Result, ensure};
use config::{Config, LaunchOptions, validate_path};
use serde::Serialize;
use settings::Values;
use tauri::{AppHandle, Manager, State, WindowEvent, async_runtime};

#[derive(Clone)]
struct Launcher {
    base: PathBuf,
    operations: Arc<Mutex<()>>,
    settings_io: Arc<Mutex<()>>,
    session: Arc<Mutex<quick_play::Session>>,
    runner: process::Runner,
}

impl Launcher {
    fn new(base: PathBuf) -> Self {
        Self {
            base,
            operations: Arc::default(),
            settings_io: Arc::default(),
            session: Arc::default(),
            runner: process::Runner::default(),
        }
    }
}

type Reply<T> = std::result::Result<T, String>;

fn reply<T>(result: Result<T>) -> Reply<T> {
    result.map_err(|error| format!("{error:#}"))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Bootstrap {
    platform: platform::Capabilities,
    app_version: String,
    system_language: Option<String>,
    config: Config,
    config_path: PathBuf,
    default_launch: LaunchOptions,
    definitions: Vec<settings::Definition>,
    single_key_actions: Vec<String>,
    notice: Option<String>,
    startup_status: Option<serde_json::Value>,
}

#[tauri::command]
async fn bootstrap(state: State<'_, Launcher>) -> Reply<Bootstrap> {
    let state = state.inner().clone();
    async_runtime::spawn_blocking(move || load_bootstrap(&state))
        .await
        .map_err(|error| error.to_string())?
}

fn load_bootstrap(state: &Launcher) -> Reply<Bootstrap> {
    let _settings = settings_write(&state.settings_io)?;
    let config_path = state.base.join("launcher-config.json");
    let (config, notice) = match Config::load(&state.base) {
        Ok(config) => (config, None),
        Err(error) => (Config::initial(&state.base), Some(format!("{error:#}"))),
    };
    Ok(Bootstrap {
        platform: platform::capabilities(&state.base, &config),
        app_version: env!("CARGO_PKG_VERSION").to_owned(),
        system_language: config::system_language(),
        config,
        config_path,
        default_launch: LaunchOptions::default(),
        definitions: settings::definitions(),
        single_key_actions: bindings::SINGLE_KEY_ACTIONS.iter().map(|action| (*action).to_owned()).collect(),
        notice,
        startup_status: state.session.lock().unwrap().take_status(),
    })
}

#[tauri::command]
async fn hardware_info() -> Reply<hardware::Hardware> {
    async_runtime::spawn_blocking(hardware::detect).await.map_err(|e|e.to_string())
}

#[tauri::command]
fn check_path(key: String, path: PathBuf) -> Reply<()> {
    reply(platform::check_path(&key, &path))
}

// The mutex serializes settings, config and save transactions.
fn settings_write(io: &Mutex<()>) -> Reply<MutexGuard<'_, ()>> {
    Ok(io.lock().unwrap())
}

fn begin_operation<'a>(
    state: &'a Launcher,
    busy: &str,
) -> Reply<(MutexGuard<'a, ()>, MutexGuard<'a, ()>)> {
    let operation = state.operations.try_lock().map_err(|_| busy.to_owned())?;
    let settings = settings_write(&state.settings_io)?;
    Ok((operation, settings))
}

#[cfg(test)]
#[test]
fn runtime_install_keeps_operations_exclusive_and_settings_available() {
    let temp = tempfile::tempdir().unwrap();
    let state = Launcher::new(temp.path().to_owned());
    let exe = state.base.join("vodka.exe");
    fs::write(&exe, b"fixture").unwrap();
    runtime_operation(&state, &exe, |_| {
        // Settings stay writable during runtime installation; only operations exclude each other.
        assert!(state.settings_io.try_lock().is_ok());
        assert!(state.operations.try_lock().is_err());
        Ok(())
    })
    .unwrap();
    assert!(settings_write(&state.settings_io).is_ok());
    assert!(change_mod(&state, || Ok(())).is_ok());
}

#[cfg(test)]
#[test]
fn nr_defaults_force_follow_off_and_balance_scale_once() {
    let old = "[DlssNr]\nEnabled = true\nMochiResolutionScale = 0.85\nMochiFollowInputRes = true\n\n[Menu]\nLanguage = zh\n";
    let updated = nr_apply_defaults_in(old);
    assert_eq!(ini_get_in(&updated, "DlssNr", "MochiFollowInputRes").as_deref(), Some("false"));
    assert_eq!(ini_get_in(&updated, "DlssNr", "MochiResolutionScale").as_deref(), Some("0.75"));
    assert_eq!(ini_get_in(&updated, "DlssNr", "MochiModel").as_deref(), Some("0"));
    assert_eq!(ini_get_in(&updated, "DlssNr", "MochiStyle").as_deref(), Some("3"));
    assert_eq!(ini_get_in(&updated, "DlssNr", "VdlNrDefaults").as_deref(), Some("0602"));
    assert_eq!(ini_get_in(&updated, "Menu", "Language").as_deref(), Some("zh"));

    let chosen = ini_set_in(&updated, "DlssNr", "MochiResolutionScale", "0.85").unwrap();
    let chosen = ini_set_in(&chosen, "DlssNr", "MochiFollowInputRes", "true").unwrap();
    let again = nr_apply_defaults_in(&chosen);
    assert_eq!(ini_get_in(&again, "DlssNr", "MochiResolutionScale").as_deref(), Some("0.85"));
    assert_eq!(ini_get_in(&again, "DlssNr", "MochiFollowInputRes").as_deref(), Some("false"));
}

#[tauri::command]
fn save_config(
    state: State<'_, Launcher>,
    memory: State<'_, window_state::Memory>,
    config: Config,
) -> Reply<()> {
    let _lock = settings_write(&state.settings_io)?;
    reply(platform::ready(&state.base).and_then(|_| config.save(&state.base)))?;
    memory.set_enabled(config.remember_window_state);
    Ok(())
}

#[tauri::command]
fn load_settings(state: State<'_, Launcher>, data_dir: PathBuf) -> Reply<Values> {
    let _lock = state.settings_io.lock().unwrap();
    reply(config::data_dir(&data_dir).and_then(|dir| settings::load(&dir)))
}

#[tauri::command]
fn save_settings(state: State<'_, Launcher>, data_dir: PathBuf, changes: Values) -> Reply<Values> {
    let _lock = settings_write(&state.settings_io)?;
    reply(config::data_dir(&data_dir).and_then(|dir| settings::save(&dir, &changes)))
}

#[tauri::command]
fn load_bindings(
    state: State<'_, Launcher>,
    bindings_path: PathBuf,
    game_dir: PathBuf,
    data_dir: PathBuf,
) -> Reply<bindings::BindingsPayload> {
    let _lock = state.settings_io.lock().unwrap();
    let target = bindings::resolve_path(&bindings_path, &game_dir, &data_dir, &state.base);
    reply(bindings::load(&target))
}

#[tauri::command]
fn save_bindings(
    state: State<'_, Launcher>,
    bindings_path: PathBuf,
    game_dir: PathBuf,
    data_dir: PathBuf,
    expected: bindings::Source,
    bindings: bindings::Bindings,
) -> Reply<bindings::BindingsPayload> {
    let _lock = settings_write(&state.settings_io)?;
    reply(bindings::write_resolved(
        &bindings_path, &game_dir, &data_dir, &state.base, Some(&expected),
        |path| bindings::edit(path, &expected, Some(bindings.clone())),
    ))
}

#[tauri::command]
fn reset_bindings(
    state: State<'_, Launcher>,
    bindings_path: PathBuf,
    game_dir: PathBuf,
    data_dir: PathBuf,
    expected: bindings::Source,
) -> Reply<bindings::BindingsPayload> {
    let _lock = settings_write(&state.settings_io)?;
    reply(bindings::write_resolved(
        &bindings_path, &game_dir, &data_dir, &state.base, Some(&expected),
        |path| bindings::edit(path, &expected, None),
    ))
}

fn nr_ini_path() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let path = exe.parent()?.join("OptiScaler.ini");
    path.is_file().then_some(path)
}

fn ini_section_bounds(text: &str, section: &str) -> Option<(usize, usize)> {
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

fn nr_enabled_in(text: &str) -> Option<bool> {
    let (start, end) = ini_section_bounds(text, "DlssNr")?;
    for line in text[start..end].lines() {
        let Some((key, value)) = line.split_once('=') else { continue };
        if key.trim().eq_ignore_ascii_case("Enabled") {
            let value = value.trim();
            return Some(value.eq_ignore_ascii_case("true") || value == "1");
        }
    }
    None
}

fn nr_set_enabled_in(text: &str, want: bool) -> Option<String> {
    let (start, end) = ini_section_bounds(text, "DlssNr")?;
    let body = &text[start..end];
    let value = if want { "true" } else { "false" };
    let mut out = String::with_capacity(text.len() + 16);
    out.push_str(&text[..start]);
    let mut replaced = false;
    for line in body.split_inclusive('\n') {
        let lf = if line.ends_with('\n') { "\n" } else { "" };
        let without_lf = line.strip_suffix('\n').unwrap_or(line);
        let content = without_lf.strip_suffix('\r').unwrap_or(without_lf);
        let Some((key, _)) = content.split_once('=') else {
            out.push_str(line);
            continue;
        };
        if !replaced && key.trim().eq_ignore_ascii_case("Enabled") {
            out.push_str("Enabled = ");
            out.push_str(value);
            out.push_str(lf);
            replaced = true;
        } else {
            out.push_str(line);
        }
    }
    if !replaced {
        out.push_str("Enabled = ");
        out.push_str(value);
        out.push('\n');
    }
    out.push_str(&text[end..]);
    Some(out)
}

fn nr_sync_hotkey_in(text: &str, enabled: bool) -> Option<String> {
    let want = if enabled { "0x7A" } else { "0x87" };
    ini_set_in(text, "DlssNr", "ToggleKey", want)
}

/// Writes a key inside an existing INI section, adding the key if missing.
fn ini_set_in(text: &str, section: &str, key: &str, want: &str) -> Option<String> {
    let (start, end) = ini_section_bounds(text, section)?;
    let body = &text[start..end];
    let current = body.lines().find_map(|line| {
        let (name, value) = line.split_once('=')?;
        name.trim().eq_ignore_ascii_case(key).then(|| value.trim().to_string())
    });
    if current.as_deref() == Some(want) {
        return Some(text.to_string());
    }
    let mut out = String::with_capacity(text.len() + 24);
    out.push_str(&text[..start]);
    let mut replaced = false;
    for line in body.split_inclusive('\n') {
        let lf = if line.ends_with('\n') { "\n" } else { "" };
        let without_lf = line.strip_suffix('\n').unwrap_or(line);
        let content = without_lf.strip_suffix('\r').unwrap_or(without_lf);
        let Some((name, _)) = content.split_once('=') else {
            out.push_str(line);
            continue;
        };
        if !replaced && name.trim().eq_ignore_ascii_case(key) {
            out.push_str(key);
            out.push_str(" = ");
            out.push_str(want);
            out.push_str(lf);
            replaced = true;
        } else {
            out.push_str(line);
        }
    }
    if !replaced {
        out.push_str(key);
        out.push_str(" = ");
        out.push_str(want);
        out.push('\n');
    }
    out.push_str(&text[end..]);
    Some(out)
}

/// Keeps AMD-NR's native F12 menu and its own notices hidden so the player
/// only sees the runner's F10 status bars and prompts.
fn nr_hide_native_in(text: &str) -> String {
    let mut out = text.to_string();
    for (section, key, value) in [
        ("Menu", "ShortcutKey", "0"),
        ("Menu", "OverlayMenuNotice", "false"),
        ("Menu", "DisableSplash", "true"),
        ("DlssNr", "AmdNrRunningNotice", "false"),
    ] {
        if let Some(updated) = ini_set_in(&out, section, key, value) {
            out = updated;
        }
    }
    out
}

fn ini_get_in(text: &str, section: &str, key: &str) -> Option<String> {
    let (start, end) = ini_section_bounds(text, section)?;
    text[start..end].lines().find_map(|line| {
        let (name, value) = line.split_once('=')?;
        name.trim().eq_ignore_ascii_case(key).then(|| value.trim().to_string())
    })
}

/// `LARP_NR_FOLLOW_INPUT_RES`: explicit opt-in for NR following the input
/// resolution. Off since 0.6.0p1: following it together with a scaled NR
/// resolution keeps two working extents and rebuilds them in a loop when VRAM
/// headroom is low.
fn nr_follow_input_res_allowed() -> bool {
    std::env::var("LARP_NR_FOLLOW_INPUT_RES").is_ok_and(|v| {
        let v = v.trim();
        !(v.is_empty()
            || v == "0"
            || v.eq_ignore_ascii_case("off")
            || v.eq_ignore_ascii_case("false")
            || v.eq_ignore_ascii_case("no"))
    })
}

/// The 0.6.0p1 NR defaults: reference profile applied once (migrating old
/// defaults), resolution scale 0.75, and follow-input-resolution forced off
/// unless `LARP_NR_FOLLOW_INPUT_RES` explicitly enables it.
fn nr_apply_defaults_in(text: &str) -> String {
    const NR_DEFAULTS: [(&str, &str); 23] = [
        ("MochiModel", "0"),
        ("MochiSmallOptimizedLayers", "2"),
        ("MochiOptimizedLayers", "2"),
        ("MochiResolutionScale", "0.75"),
        ("MochiStyle", "3"),
        ("MochiIntensity", "auto"),
        ("MochiPasses", "1"),
        ("AmdResidualIntensity", "auto"),
        ("AmdResidualLimit", "auto"),
        ("AmdResidualTemporal", "auto"),
        ("AmdTemporalStability", "auto"),
        ("AmdLmxxfOutputSmooth", "auto"),
        ("AmdNrLook", "1"),
        ("MochiLookMode", "auto"),
        ("AmdSharpness", "0.10"),
        ("AmdFaceDetail", "true"),
        ("SkinProtection", "true"),
        ("MochiSkinIndependent", "auto"),
        ("MochiStyleGrade", "auto"),
        ("MochiStyleGradeAccel", "auto"),
        ("MochiPreprocess", "auto"),
        ("MochiD3D12Passthrough", "auto"),
        ("MochiPlacement", "auto"),
    ];
    let mut out = text.to_string();
    if !nr_follow_input_res_allowed() {
        if let Some(updated) = ini_set_in(&out, "DlssNr", "MochiFollowInputRes", "false") {
            out = updated;
        }
    }
    let marker = ini_get_in(&out, "DlssNr", "VdlNrDefaults");
    let scale = ini_get_in(&out, "DlssNr", "MochiResolutionScale").unwrap_or_default();
    let scale = scale.trim();
    if marker.as_deref() != Some("0602") {
        for (key, value) in NR_DEFAULTS {
            if let Some(updated) = ini_set_in(&out, "DlssNr", key, value) {
                out = updated;
            }
        }
        if let Some(updated) = ini_set_in(&out, "DlssNr", "VdlNrDefaults", "0602") {
            out = updated;
        }
    } else if scale.is_empty() {
        if let Some(updated) = ini_set_in(&out, "DlssNr", "MochiResolutionScale", "0.75") {
            out = updated;
        }
    }
    out
}

fn nr_sync_ini_text(text: &str, enabled: bool) -> String {
    let text = nr_apply_defaults_in(text);
    let text = nr_sync_hotkey_in(&text, enabled).unwrap_or(text);
    nr_hide_native_in(&text)
}

/// Applies or restores the NR anti-trail profile next to `OptiScaler.ini`.
/// Active while `VdlNrAntiTrail` is true, independent of `Enabled`.
fn nr_apply_anti_trail(dir: &Path) {
    const PROFILE: [(&str, &str); 14] = [
        ("AmdTemporalStability", "0.00"),
        ("AmdLmxxfOutputSmooth", "0.00"),
        ("AmdResidualTemporal", "false"),
        ("MochiLookMode", "false"),
        ("MochiChainedHistory", "false"),
        ("MochiPreHistory", "false"),
        ("MochiFrameReuse", "false"),
        ("MochiJitterHistory", "false"),
        ("RecurrentTemporalCnn", "false"),
        ("AmdInterleave", "1.0"),
        ("AmdInterleaveFreshHistory", "false"),
        ("AmdInterleaveModelHistory", "false"),
        ("AmdLmxxfHistory", "false"),
        ("AmdLmxxfClassicCarry", "false"),
    ];
    let ini = dir.join("OptiScaler.ini");
    let backup = dir.join("OptiScaler.vdl-antitrail");
    let Ok(text) = fs::read_to_string(&ini) else { return };
    let truthy = |key: &str| {
        ini_get_in(&text, "DlssNr", key).is_some_and(|v| {
            let v = v.trim();
            v.eq_ignore_ascii_case("true") || v == "1"
        })
    };
    let env_disabled = std::env::var("LARP_NR_ANTITRAIL").is_ok_and(|v| {
        let v = v.trim();
        v.is_empty()
            || v == "0"
            || v.eq_ignore_ascii_case("off")
            || v.eq_ignore_ascii_case("false")
            || v.eq_ignore_ascii_case("no")
    });
    let active = truthy("VdlNrAntiTrail") && !env_disabled;
    if active {
        if !backup.is_file() {
            let mut saved = String::new();
            for (key, _) in PROFILE {
                let value = ini_get_in(&text, "DlssNr", key).unwrap_or_default();
                saved.push_str(key);
                saved.push_str(" = ");
                saved.push_str(&value);
                saved.push('\n');
            }
            if fs::write(&backup, saved).is_err() {
                return;
            }
        }
        let mut out = text.clone();
        for (key, value) in PROFILE {
            if let Some(updated) = ini_set_in(&out, "DlssNr", key, value) {
                out = updated;
            }
        }
        if out != text {
            let _ = fs::write(&ini, out);
        }
    } else {
        let applied = PROFILE.iter().all(|(key, value)| {
            ini_get_in(&text, "DlssNr", key)
                .is_some_and(|v| v.trim().eq_ignore_ascii_case(value))
        });
        let saved = if backup.is_file() {
            fs::read_to_string(&backup).ok()
        } else if applied {
            let mut out = String::new();
            for (key, _) in PROFILE {
                out.push_str(key);
                out.push_str(" = ");
                out.push_str(if key == "AmdInterleave" { "2.0" } else { "auto" });
                out.push('\n');
            }
            Some(out)
        } else {
            None
        };
        if let Some(saved) = saved {
            let mut out = text.clone();
            for line in saved.lines() {
                let Some((key, value)) = line.split_once('=') else { continue };
                let key = key.trim();
                let value = value.trim();
                let value = if value.is_empty() {
                    if key == "AmdInterleave" { "2.0" } else { "auto" }
                } else {
                    value
                };
                if let Some(updated) = ini_set_in(&out, "DlssNr", key, value) {
                    out = updated;
                }
            }
            if out != text {
                let _ = fs::write(&ini, out);
            }
        }
        if backup.is_file() {
            let _ = fs::remove_file(&backup);
        }
    }
}

/// AMD-NR is mounted through its `winmm.dll` proxy next to the runner. When
/// Neural Rendering is off the launcher parks that file as `winmm.dll.nr`, so
/// the game starts with no AMD-NR hooks, hooks files or notices at all.
fn nr_sync_mount_in(dir: &Path, enabled: bool) -> Result<()> {
    let proxy = dir.join("winmm.dll");
    let parked = dir.join("winmm.dll.nr");
    if enabled {
        if !proxy.is_file() && parked.is_file() {
            fs::rename(&parked, &proxy)
                .with_context(|| format!("Restoring {}", proxy.display()))?;
        }
    } else if proxy.is_file() {
        if parked.is_file() {
            fs::remove_file(&parked).with_context(|| format!("Replacing {}", parked.display()))?;
        }
        fs::rename(&proxy, &parked)
            .with_context(|| format!("Moving {} aside", proxy.display()))?;
    }
    Ok(())
}

fn nr_sync_mount(dir: &Path, enabled: bool) {
    if let Err(error) = nr_sync_mount_in(dir, enabled) {
        eprintln!("nr: could not sync winmm.dll mount (enabled={enabled}): {error:#}");
    }
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct NrStatus {
    supported: bool,
    ready: bool,
    enabled: bool,
    missing: Vec<String>,
}

#[tauri::command]
fn nr_status() -> Reply<NrStatus> {
    reply((|| {
        if !cfg!(windows) {
            return Ok(NrStatus {
                supported: false,
                ready: false,
                enabled: false,
                missing: Vec::new(),
            });
        }
        let exe = std::env::current_exe().context("Could not locate the launcher")?;
        let dir = exe.parent().context("Could not locate the runtime folder")?;
        let (ready, missing) = runtimes::nr_dependency_status(dir);
        let enabled = nr_ini_path()
            .and_then(|path| {
                let text = fs::read_to_string(&path).ok()?;
                let enabled = nr_enabled_in(&text)?;
                let synced = nr_sync_ini_text(&text, enabled);
                if synced != text {
                    let _ = fs::write(&path, synced);
                }
                if let Some(dir) = path.parent() {
                    nr_sync_mount(dir, enabled);
                    nr_apply_anti_trail(dir);
                }
                Some(enabled)
            })
            .unwrap_or(false);
        Ok(NrStatus {
            supported: true,
            ready,
            enabled,
            missing,
        })
    })())
}

#[tauri::command]
fn nr_enabled() -> Reply<bool> {
    reply((|| {
        let path = nr_ini_path().context("OptiScaler.ini was not found next to the launcher")?;
        let text = fs::read_to_string(&path).with_context(|| format!("Reading {}", path.display()))?;
        let enabled = nr_enabled_in(&text).context("OptiScaler.ini has no [DlssNr] Enabled setting")?;
        let synced = nr_sync_ini_text(&text, enabled);
        if synced != text {
            let _ = fs::write(&path, synced);
        }
        if let Some(dir) = path.parent() {
            nr_sync_mount(dir, enabled);
            nr_apply_anti_trail(dir);
        }
        Ok(enabled)
    })())
}

#[tauri::command]
fn set_nr_enabled(enabled: bool) -> Reply<bool> {
    reply((|| {
        let path = nr_ini_path().context("OptiScaler.ini was not found next to the launcher")?;
        if let Some(dir) = path.parent() {
            let (ready, _) = runtimes::nr_dependency_status(dir);
            ensure!(
                ready,
                "Install the AMD Neural Rendering dependencies from the Runtimes page first."
            );
        }
        let text = fs::read_to_string(&path).with_context(|| format!("Reading {}", path.display()))?;
        let updated = nr_set_enabled_in(&text, enabled)
            .context("OptiScaler.ini has no [DlssNr] section")?;
        let updated = nr_sync_ini_text(&updated, enabled);
        fs::write(&path, updated).with_context(|| format!("Writing {}", path.display()))?;
        if let Some(dir) = path.parent() {
            nr_sync_mount(dir, enabled);
            nr_apply_anti_trail(dir);
        }
        Ok(enabled)
    })())
}

#[tauri::command]
async fn start_process(
    app: AppHandle,
    state: State<'_, Launcher>,
    config: Config,
    kind: process::Kind,
    changes: Values,
) -> Reply<()> {
    let state = state.inner().clone();
    async_runtime::spawn_blocking(move || launch_process(app, &state, Some(config), kind, changes))
        .await.map_err(|e| e.to_string())?
}

fn launch_process(
    app: AppHandle,
    state: &Launcher,
    config: Option<Config>,
    kind: process::Kind,
    changes: Values,
) -> Reply<()> {
    guarded_start(state, config, |config| {
        reply(state.runner.start(app, &state.base, config, kind, changes))
    })
}

fn guarded_start(
    state: &Launcher,
    config: Option<Config>,
    start: impl FnOnce(Config) -> Reply<()>,
) -> Reply<()> {
    let (_operation, _settings) =
        begin_operation(state, "Another installation or update is already in progress")?;
    if state.runner.busy() {
        return Err("An operation is already running".into());
    }
    // Only the owner may load (and potentially migrate) saved settings. Hold
    // the same guards for that read and the entire Play preflight.
    let config = match config {
        Some(config) => config,
        None => reply(Config::load(&state.base))?,
    };
    if let Some(path) = nr_ini_path() {
        if let Ok(text) = fs::read_to_string(&path) {
            let enabled = nr_enabled_in(&text);
            let synced = match enabled {
                Some(enabled) => nr_sync_ini_text(&text, enabled),
                None => nr_apply_defaults_in(&text),
            };
            if synced != text {
                let _ = fs::write(&path, synced);
            }
            if let (Some(enabled), Some(dir)) = (enabled, path.parent()) {
                nr_sync_mount(dir, enabled);
            }
            if let Some(dir) = path.parent() {
                nr_apply_anti_trail(dir);
            }
        }
    }
    start(config)
}

#[tauri::command]
fn stop_process(state: State<'_, Launcher>) -> Reply<()> {
    reply(state.runner.stop())
}

#[tauri::command]
async fn runtime_status(larp_exe: PathBuf) -> Reply<Vec<runtimes::Status>> {
    async_runtime::spawn_blocking(move || {
        let root = platform::validate_runtime(&larp_exe).and_then(|_| process::runtime_dir(&larp_exe)).ok();
        runtimes::list(root.as_deref())
    })
    .await
    .map_err(|error| error.to_string())
}

fn runtime_operation(
    state: &Launcher,
    exe: &Path,
    action: impl FnOnce(&Path) -> Result<()>,
) -> Result<Vec<runtimes::Status>> {
    let (_operation, settings) = begin_operation(state, "An installation is already in progress")
        .map_err(anyhow::Error::msg)?;
    drop(settings);
    ensure!(
        !state.runner.busy(),
        "Stop the current LARP operation before installing runtimes"
    );
    let root = process::runtime_dir(exe)?;
    let _installation = instance::lock_install(&root)?;
    action(&root)?;
    Ok(runtimes::list(Some(&root)))
}

#[tauri::command]
async fn install_runtimes(
    app: AppHandle,
    state: State<'_, Launcher>,
    larp_exe: PathBuf,
    id: Option<String>,
) -> Reply<Vec<runtimes::Status>> {
    let state = state.inner().clone();
    async_runtime::spawn_blocking(move || {
        reply(runtime_operation(&state, &larp_exe, |root| {
            platform::validate_runtime(&larp_exe)?;
            runtimes::install(&app, root, id.as_deref())
        }))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn import_runtime(
    app: AppHandle,
    state: State<'_, Launcher>,
    larp_exe: PathBuf,
    id: String,
    files: Vec<PathBuf>,
) -> Reply<Vec<runtimes::Status>> {
    let state = state.inner().clone();
    async_runtime::spawn_blocking(move || {
        reply(runtime_operation(&state, &larp_exe, |root| {
            platform::validate_runtime(&larp_exe)?;
            runtimes::import(&app, root, &id, &files)
        }))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
fn find_saves(data_dir: PathBuf, extra: Option<PathBuf>) -> Vec<pcsetup::SaveSource> {
    pcsetup::find_saves(&data_dir, extra.as_deref())
}

#[tauri::command]
fn list_mods(config: Config) -> mods::ModList {
    mods::list(&config)
}

// Serialize changes with Play, shader preparation, save imports and updates.
fn change_mod<T>(state: &Launcher, change: impl FnOnce() -> Result<T>) -> Reply<T> {
    let (_operation, _settings) =
        begin_operation(state, "Another launcher operation is in progress")?;
    if state.runner.busy() {
        return Err("Stop the current operation before changing mods.".into());
    }
    reply(change())
}

#[tauri::command]
fn check_mods_dir(config: Config, path: PathBuf) -> Reply<PathBuf> {
    reply(mods::validate_extra_dir(&config, &path))
}

#[tauri::command]
fn toggle_mod(state: State<'_, Launcher>, config: Config, path: PathBuf, enabled: bool) -> Reply<PathBuf> {
    change_mod(&state, || mods::set_enabled(&config, &path, enabled))
}

#[tauri::command]
fn toggle_vise(state: State<'_, Launcher>, config: Config, enabled: bool) -> Reply<()> {
    change_mod(&state, || mods::set_vise_enabled(&config, enabled))
}

#[tauri::command]
fn toggle_vise_item(state: State<'_, Launcher>, config: Config, kind: String, name: String, enabled: bool) -> Reply<()> {
    change_mod(&state, || mods::set_vise_item_enabled(&config, &kind, &name, enabled))
}

#[tauri::command]
fn open_mods_folder(state: State<'_, Launcher>, config: Config, kind: String) -> Reply<()> {
    let dir = {
        let _settings = settings_write(&state.settings_io)?;
        reply(mods::open_target(&config, &kind))? // May create the folder.
    };
    reply(open_directory(&dir))
}

fn open_directory(path: &Path) -> Result<()> {
    platform::open(path.as_os_str())
}

#[tauri::command]
fn open_folder(path: PathBuf) -> Reply<()> {
    reply((|| {
        ensure!(path.is_dir(), "The folder does not exist.");
        open_directory(&path)
    })())
}

#[tauri::command]
fn open_logs(state: State<'_, Launcher>) -> Reply<()> {    let logs = state.base.join("logs");
    if !logs.is_dir() {
        let _settings = settings_write(&state.settings_io)?;
        reply(fs::create_dir_all(&logs).context("Creating the logs folder"))?;
    }
    reply(open_directory(&logs))
}

/// Opens an upstream project page (the credit buttons) in the player's browser.
#[tauri::command]
fn open_url(url: String) -> Reply<()> {
    reply(open_web_page(&url))
}

#[cfg(windows)]
fn open_web_page(url: &str) -> Result<()> {
    ensure!(
        url.starts_with("https://") || url.starts_with("http://"),
        "Only http(s) links can be opened"
    );
    std::process::Command::new("rundll32.exe")
        .args(["url.dll,FileProtocolHandler", url])
        .spawn()
        .context("Opening the browser")?;
    Ok(())
}

#[cfg(not(windows))]
fn open_web_page(url: &str) -> Result<()> {
    ensure!(
        url.starts_with("https://") || url.starts_with("http://"),
        "Only http(s) links can be opened"
    );
    std::process::Command::new("xdg-open").arg(url).spawn().context("Opening the browser")?;
    Ok(())
}

#[tauri::command]
fn open_cache(path: PathBuf) -> Reply<()> {
    reply((|| {
        validate_path("cacheDir", &path)?;
        ensure!(path.is_dir(), "The cache folder does not exist yet. Prepare shaders first.");
        open_directory(&path)
    })())
}

#[test]
fn open_cache_rejects_missing_or_relative_paths_without_creating_them() {
    let temp = tempfile::tempdir().unwrap();
    let missing = temp.path().join("missing");
    assert!(open_cache(missing.clone()).is_err());
    assert!(!missing.exists());
    assert!(open_cache(PathBuf::from(".")).is_err());
}

/// The build's identity (`build.rs`), kept in the executable as
/// `VODKA-BUILD-ID:<id>;` for scripts/build-release.ps1 to check.
#[used]
static BUILD_ID: &str = concat!("VODKA-BUILD-ID:", env!("VODKA_BUILD_ID"), ";");

fn startup_failure(app: &AppHandle, error: anyhow::Error) {
    let message = format!("{error:#}");
    eprintln!("{message}");
    platform::startup_error(app, message);
}

fn setup_launcher(app: &AppHandle) -> Result<()> {
    let base = platform::base_dir(&shortcut::launcher_path(app)?, || Ok(app.path().app_config_dir()?))?;
    app.manage(Launcher::new(base));
    instance::enter(app)?;
    let play = std::env::args_os().nth(1).is_some_and(|arg| arg == quick_play::ARG);
    quick_play::start(app, play)
}

fn main() {
    #[cfg(all(target_os = "linux", not(test)))]
    if platform::lease::monitor_requested() {
        platform::lease::monitor().expect("Monitoring the runner lease");
        return;
    }
    #[cfg(all(target_os = "linux", not(test)))]
    if let Err(error) = platform::check_desktop() {
        eprintln!("{error}");
        std::process::exit(1);
    }
    // Keep the release identity in stripped ELF binaries under linker GC.
    #[cfg(target_os = "linux")]
    std::hint::black_box(concat!(
        "VODKA-SOURCE:", env!("VODKA_SOURCE_COMMIT"), ":", env!("CARGO_PKG_VERSION"), ";"
    ));
    std::hint::black_box(BUILD_ID);
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            if let Err(error) = setup_launcher(app.handle()) {
                startup_failure(app.handle(), error);
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event
                && (window.state::<Launcher>().runner.busy() || !lifecycle::begin_close())
            {
                api.prevent_close();
            }
            window_state::event(window, event);
        })
        .invoke_handler(tauri::generate_handler![
            bootstrap,
            hardware_info,
            check_path,
            first_run::inspect_game_dir,
            save_config,
            shortcut::create_desktop_shortcut,
            shortcut::remove_desktop_shortcut,
            load_settings,
            save_settings,
            load_bindings,
            save_bindings,
            reset_bindings,
            nr_status,
            nr_enabled,
            set_nr_enabled,
            start_process,
            stop_process,
            diagnostics::build_diagnostics,
            runtime_status,
            runtimes::open_runtime_folder,
            install_runtimes,
            import_runtime,
            open_logs,
            open_folder,
            update::check_update,
            open_cache,
            open_url,
            list_mods,
            check_mods_dir,
            toggle_mod,
            open_mods_folder,
            toggle_vise,
            toggle_vise_item,
            find_saves,
            save_import::commands::import_saves,
            save_import::commands::current_saves,
            save_import::commands::list_save_backups,
            save_import::commands::backup_saves,
            save_import::commands::restore_saves,
            save_import::commands::preview_save_import,
            save_import::commands::import_save_slots,
            save_import::commands::open_saves_folder,
        ])
        .run(tauri::generate_context!())
        .expect("LARP Launcher failed to start");
}

// Preserve existing installations without selecting a developer-specific drive
// on a new player's PC just because a folder happens to exist there.
#[cfg(any(windows, test))]
fn use_legacy_directory(dir: &Path, debug: bool) -> bool {
    dir.join("launcher-config.json").is_file() || (debug && dir.parent().is_some_and(Path::is_dir))
}

#[test]
fn release_only_reuses_an_existing_legacy_configuration() {
    let tmp = tempfile::tempdir().unwrap();
    let old = tmp.path().join("larp-launcher");
    assert!(use_legacy_directory(&old, true));
    assert!(!use_legacy_directory(&old, false));
    fs::create_dir(&old).unwrap();
    assert!(!use_legacy_directory(&old, false));
    fs::write(old.join("launcher-config.json"), b"{}").unwrap();
    assert!(use_legacy_directory(&old, false));
}

fn portable_directory(dir: &Path) -> bool {
    dir.join("launcher-config.json").is_file()
        || dir.join("vdl-fsr-portable.txt").is_file()
        || dir.join("vodka-portable.txt").is_file()
}

#[test]
fn portable_mode_accepts_a_marker_or_an_existing_configuration() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    assert!(!portable_directory(dir));
    let marker = dir.join("vdl-fsr-portable.txt");
    fs::write(&marker, b"").unwrap();
    assert!(portable_directory(dir));
    assert!(!dir.join("launcher-config.json").exists());
    fs::remove_file(&marker).unwrap();
    fs::write(dir.join("vodka-portable.txt"), b"").unwrap();
    assert!(portable_directory(dir));
    fs::remove_file(dir.join("vodka-portable.txt")).unwrap();
    fs::create_dir(&marker).unwrap();
    assert!(!portable_directory(dir));
    fs::write(dir.join("launcher-config.json"), b"{}").unwrap();
    assert!(portable_directory(dir));
}
