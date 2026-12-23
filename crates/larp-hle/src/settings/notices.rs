//! The layer's own notices: startup splash (bottom-left), NR running notice
//! (top-right, once NR actually returns a rendered frame) and the F11 NR
//! toggle feedback (top-centre). Replaces AMD-NR's splash/running/toggle
//! notifications while keeping AMD-NR's hotkey behaviour untouched.

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use larp_gpu::overlay::{NoteAccent, NoteCard, NotePlace, hide_note_at, show_note_at};
use larp_gpu::ui_lang;

const HIDE_TOP: usize = 0;
const HIDE_BOTTOM_LEFT: usize = 1;
const HIDE_TOP_RIGHT: usize = 2;

const HIDE_PLACES: [(usize, NotePlace); 3] = [
    (HIDE_TOP, NotePlace::Top),
    (HIDE_BOTTOM_LEFT, NotePlace::BottomLeft),
    (HIDE_TOP_RIGHT, NotePlace::TopRight),
];

struct NoticeState {
    f11_down: bool,
    last_toggle: Option<Instant>,
    pending_toggle: Option<Instant>,
    hide: [Option<Instant>; 3],
    initial_enabled: bool,
    nr_on: bool,
    log_path: Option<PathBuf>,
    log_pos: u64,
    fault_log_path: Option<PathBuf>,
    fault_log_pos: u64,
    output_seen: bool,
    running_pending: bool,
    running_shown: bool,
    fault_seen: bool,
    fault_pending: bool,
    fault_shown: bool,
}

static STATE: Mutex<Option<NoticeState>> = Mutex::new(None);

fn f11_down() -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    unsafe { (GetAsyncKeyState(0x7A) as u16 & 0x8000) != 0 }
}

fn splash_notice() {
    show_note_at(
        NotePlace::BottomLeft,
        NoteCard {
            title: ui_lang::t("VDL-FSR 已启动", "VDL-FSR is ready").to_string(),
            detail: ui_lang::t(
                "F10 菜单 · F11 神经渲染 · F9 性能面板",
                "F10 Menu · F11 Neural Rendering · F9 Performance",
            )
            .to_string(),
            tag: "0.6.1".to_string(),
            accent: NoteAccent::Brand,
        },
    );
}

fn running_notice() {
    show_note_at(
        NotePlace::TopRight,
        NoteCard {
            title: ui_lang::t("神经渲染运行中", "Neural Rendering is running").to_string(),
            detail: ui_lang::t(
                "望月（Mochizuki）· 超分之前 · 可在 F10 神经页调整",
                "Mochizuki · before FSR · tune it in F10 > Neural",
            )
            .to_string(),
            tag: ui_lang::t("运行中", "LIVE").to_string(),
            accent: NoteAccent::On,
        },
    );
}

fn fault_notice() {
    show_note_at(
        NotePlace::TopRight,
        NoteCard {
            title: ui_lang::t("NR非正常，已停止", "Neural Rendering stopped unexpectedly").to_string(),
            detail: ui_lang::t(
                "望月（Mochizuki）运行异常 · 请重启游戏",
                "Mochizuki stopped after an error · restart the game",
            )
            .to_string(),
            tag: ui_lang::t("已停止", "STOPPED").to_string(),
            accent: NoteAccent::Off,
        },
    );
}

fn toggle_notice(on: bool) {
    if on {
        show_note_at(
            NotePlace::Top,
            NoteCard {
                title: ui_lang::t("神经渲染已开启", "Neural Rendering on").to_string(),
                detail: ui_lang::t(
                    "望月（Mochizuki）· F11 可随时切换",
                    "Mochizuki · press F11 to switch anytime",
                )
                .to_string(),
                tag: "ON".to_string(),
                accent: NoteAccent::On,
            },
        );
    } else {
        show_note_at(
            NotePlace::Top,
            NoteCard {
                title: ui_lang::t("神经渲染已关闭", "Neural Rendering off").to_string(),
                detail: ui_lang::t("按 F11 可重新开启", "Press F11 to turn it back on").to_string(),
                tag: "OFF".to_string(),
                accent: NoteAccent::Off,
            },
        );
    }
}

/// Reads newly appended log bytes and reports whether AMD-NR confirmed its
/// first rendered neural output this session (the picture is really on
/// screen, not just the game process starting).
fn poll_nr_output(s: &mut NoticeState) -> bool {
    let Some(path) = &s.log_path else { return false };
    let Ok(len) = fs::metadata(path).map(|m| m.len()) else { return false };
    if len < s.log_pos {
        s.log_pos = 0;
    }
    if len == s.log_pos {
        return false;
    }
    let Ok(mut file) = File::open(path) else { return false };
    if file.seek(SeekFrom::Start(s.log_pos)).is_err() {
        return false;
    }
    let want = (len - s.log_pos).min(256 * 1024) as usize;
    let mut buf = vec![0u8; want];
    let Ok(read) = file.read(&mut buf) else { return false };
    if read == 0 {
        return false;
    }
    s.log_pos += read as u64;
    let text = String::from_utf8_lossy(&buf[..read]);
    text.contains("[NR-FIRST-OUTPUT]")
        || text.contains("state=on reason=nr-output")
}

/// Reads newly appended bytes from the AMD-NR backend log and reports whether
/// Mochizuki hit a fatal error and stopped for the rest of this session.
fn poll_nr_fault(s: &mut NoticeState) -> bool {
    let Some(path) = &s.fault_log_path else { return false };
    let Ok(len) = fs::metadata(path).map(|m| m.len()) else { return false };
    if len < s.fault_log_pos {
        s.fault_log_pos = 0;
    }
    if len == s.fault_log_pos {
        return false;
    }
    let Ok(mut file) = File::open(path) else { return false };
    if file.seek(SeekFrom::Start(s.fault_log_pos)).is_err() {
        return false;
    }
    let want = (len - s.fault_log_pos).min(256 * 1024) as usize;
    let mut buf = vec![0u8; want];
    let Ok(read) = file.read(&mut buf) else { return false };
    if read == 0 {
        return false;
    }
    s.fault_log_pos += read as u64;
    let text = String::from_utf8_lossy(&buf[..read]);
    text.contains("mochizuki stopped after an error")
        || text.contains("mochizuki stays off for this session")
}

/// Keeps the F9 status in step with the F10 Neural Rendering switch, which
/// toggles AMD-NR through the hotkey rather than this module's F11 detector.
pub(crate) fn set_nr_enabled(on: bool) {
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(s) = guard.as_mut() {
        s.nr_on = on;
    }
}

/// Called from every game-input poll (F10 menu open flag included).
pub(crate) fn tick(menu_open: bool) {
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();

    if guard.is_none() {
        super::nr::ensure_defaults();
        let mut hide = [None; 3];
        hide[HIDE_BOTTOM_LEFT] = Some(now + Duration::from_millis(4800));
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()));
        let log_path = exe_dir.as_ref().map(|d| d.join("OptiScaler.log"));
        let log_pos = log_path
            .as_ref()
            .and_then(|p| fs::metadata(p).ok())
            .map(|m| m.len())
            .unwrap_or(0);
        let fault_log_path = exe_dir.as_ref().map(|d| d.join("lmxxf_backend.log"));
        let fault_log_pos = fault_log_path
            .as_ref()
            .and_then(|p| fs::metadata(p).ok())
            .map(|m| m.len())
            .unwrap_or(0);
        let initial_enabled = super::nr::mounted() && super::nr::enabled();
        super::nr::mark_live_ready(initial_enabled);
        if !initial_enabled {
            hide[HIDE_BOTTOM_LEFT] = None;
        }
        *guard = Some(NoticeState {
            f11_down: false,
            last_toggle: None,
            pending_toggle: None,
            hide,
            initial_enabled,
            nr_on: initial_enabled,
            log_path,
            log_pos,
            fault_log_path,
            fault_log_pos,
            output_seen: false,
            running_pending: false,
            running_shown: false,
            fault_seen: false,
            fault_pending: false,
            fault_shown: false,
        });
        if initial_enabled {
            splash_notice();
        }
    }
    let Some(s) = guard.as_mut() else { return };

    if s.initial_enabled {
        let down = f11_down();
        if down && !s.f11_down {
            let allowed = s
                .last_toggle
                .map_or(true, |t| now.duration_since(t) > Duration::from_millis(140));
            if allowed {
                s.last_toggle = Some(now);
                s.nr_on = !s.nr_on;
                // Keep F10's switch and the launcher's switch on the same key.
                super::nr::write_enabled(s.nr_on);
                s.pending_toggle = Some(now + Duration::from_millis(180));
            }
        }
        s.f11_down = down;

        if let Some(due) = s.pending_toggle {
            if now >= due {
                s.pending_toggle = None;
                if !menu_open {
                    toggle_notice(s.nr_on);
                    s.hide[HIDE_TOP] = Some(now + Duration::from_millis(2600));
                }
            }
        }

        if !s.fault_seen && poll_nr_fault(s) {
            s.fault_seen = true;
            s.fault_pending = true;
            super::nr::mark_stopped();
        }
        if !s.fault_seen && !s.output_seen && poll_nr_output(s) {
            s.output_seen = true;
            s.running_pending = true;
        }
        if s.fault_pending && !menu_open && !s.fault_shown {
            s.fault_pending = false;
            s.fault_shown = true;
            s.running_pending = false;
            fault_notice();
            s.hide[HIDE_TOP_RIGHT] = Some(now + Duration::from_millis(7000));
        } else if s.running_pending && !menu_open && !s.running_shown {
            s.running_pending = false;
            s.running_shown = true;
            running_notice();
            s.hide[HIDE_TOP_RIGHT] = Some(now + Duration::from_millis(4200));
        }
    }
    larp_gpu::overlay::perf::set_nr_running(
        s.initial_enabled && s.nr_on && s.output_seen && !super::nr::stopped(),
    );

    for (index, place) in HIDE_PLACES {
        if let Some(due) = s.hide[index] {
            if now >= due {
                hide_note_at(place);
                s.hide[index] = None;
            }
        }
    }
}
