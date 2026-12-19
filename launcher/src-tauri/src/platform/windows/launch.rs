use std::process::Command;
pub fn command(path: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut command = Command::new(path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    command
}

use crate::{
    config::{Config, GAME_EXE},
    process::Kind,
};
use anyhow::Result;
use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
};

fn is_ascii_path(path: &Path) -> bool {
    path.to_string_lossy().chars().all(|c| c.is_ascii())
}

fn ascii_mirror_base(root: &Path) -> Option<PathBuf> {
    for ancestor in root.ancestors().skip(1) {
        if !ancestor.is_dir() || !is_ascii_path(ancestor) {
            continue;
        }
        let candidate = ancestor.join(".vdl-fsr-ascii");
        if std::fs::create_dir_all(&candidate).is_ok() {
            return Some(candidate);
        }
    }
    for var in ["ProgramData", "PUBLIC", "LOCALAPPDATA"] {
        let Some(value) = std::env::var_os(var) else { continue };
        let candidate = PathBuf::from(value).join("VDL-FSR").join("ascii");
        if is_ascii_path(&candidate) && std::fs::create_dir_all(&candidate).is_ok() {
            return Some(candidate);
        }
    }
    None
}

/// Link/copy every file under `src` into the real ASCII directory `dst`.
/// Existing files are reused while their length and mtime still match, so this
/// is fast on subsequent launches and picks up updated runtime binaries.
fn sync_mirror(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let source = entry.path();
        let target = dst.join(entry.file_name());
        let kind = entry.file_type()?;
        if kind.is_dir() {
            sync_mirror(&source, &target)?;
        } else if kind.is_file() {
            let stale = match (source.metadata(), target.metadata()) {
                (Ok(a), Ok(b)) => {
                    a.len() != b.len() || a.modified().ok() != b.modified().ok()
                }
                (Ok(_), Err(_)) => true,
                _ => false,
            };
            if stale {
                if target.exists() {
                    let _ = std::fs::remove_file(&target);
                }
                if std::fs::hard_link(&source, &target).is_err() {
                    std::fs::copy(&source, &target)?;
                }
            }
        }
    }
    Ok(())
}

/// Mochizuki canonicalizes its root, so a junction resolves back to a Chinese
/// folder and its Vulkan bridge cannot open the ANSI-converted shader paths.
/// Mounted NR in a non-ASCII folder therefore runs from a real pure-ASCII
/// mirror directory (hardlinks on the same volume, copy as fallback).
fn ascii_nr_runtime(root: &Path) -> Option<PathBuf> {
    if is_ascii_path(root) || !root.join("winmm.dll").is_file() {
        return None;
    }
    let target = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in target.to_string_lossy().to_ascii_lowercase().bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    let base = ascii_mirror_base(root)?;
    let mirror = base.join(format!("runtime-{hash:016x}"));
    sync_mirror(root, &mirror).ok()?;
    Some(mirror)
}

pub(crate) struct LaunchContext;
impl LaunchContext {
    pub(crate) fn new(_: &mut Config, _: Kind) -> Result<Self> {
        Ok(Self)
    }
    pub(crate) fn child(&self, c: &Config, root: &Path, kind: Kind) -> Command {
        let workdir = if kind == Kind::Play {
            ascii_nr_runtime(root)
        } else {
            None
        };
        let mut cmd = if let Some(alias) = workdir.as_deref() {
            let exe = alias.join(
                c.paths
                    .larp_exe
                    .file_name()
                    .unwrap_or_else(|| OsStr::new("vdl-fsr.exe")),
            );
            let mut cmd = command(exe);
            cmd.current_dir(alias);
            cmd
        } else {
            let mut cmd = command(&c.paths.larp_exe);
            cmd.current_dir(root);
            cmd
        };
        for (key, _) in std::env::vars_os() {
            if crate::process::is_managed_larp_env(&key.to_string_lossy().to_ascii_uppercase()) {
                cmd.env_remove(key);
            }
        }
        cmd
    }
    pub(crate) fn inherited(&self, _: &str) -> Option<&OsStr> {
        None
    }
    pub(crate) fn play(&self, cmd: &mut Command, c: &Config) {
        cmd.arg("run")
            .arg(c.paths.game_dir.join(GAME_EXE))
            .arg("--execute");
    }
    pub(crate) fn preflight(&self, _: &Command, _: bool) -> Result<String> {
        Ok(String::new())
    }
}
pub(crate) fn prepare(cmd: &mut Command, c: &Config, translate: bool) {
    cmd.arg(if translate {
        "translate"
    } else {
        "prepare-shaders"
    })
    .arg(&c.paths.game_dir);
}
pub(crate) fn validate_runtime(_: &Path) -> Result<()> {
    Ok(())
}

pub(crate) struct RunningChild {
    pub(crate) child: std::process::Child,
}
impl RunningChild {
    pub(crate) fn spawn(
        cmd: Command,
        installation: &mut crate::instance::Installation,
    ) -> Result<Self> {
        use anyhow::Context;
        Ok(Self {
            child: installation.spawn(cmd).context("Starting vodka.exe")?,
        })
    }
    pub(crate) fn poll(&mut self, cancel: bool) -> Result<Option<std::process::ExitStatus>> {
        if cancel && self.child.try_wait()?.is_none() {
            self.child.kill()?;
        }
        Ok(self.child.try_wait()?)
    }
}

impl LaunchContext {
    pub(crate) fn settings_changes(
        &self,
        _: &Config,
        changes: crate::settings::Values,
    ) -> crate::settings::Values {
        changes
    }
    pub(crate) fn warp(&self) -> Option<std::ffi::OsString> {
        std::env::var_os("LARP_WARP")
    }
    pub(crate) fn mouse_override(&self) -> Option<std::ffi::OsString> {
        std::env::var_os("LARP_MOUSE_RAW_THREAD")
    }
}
