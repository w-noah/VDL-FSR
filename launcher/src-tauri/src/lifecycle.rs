//! Claim either shutdown or a file transaction under one lock. A separate
//! "busy" flag checked only by CloseRequested would race a save swap.
//! The UI thread never waits while a transaction is modifying/restoring files.

use anyhow::{Result, anyhow, ensure};

#[derive(Default)]
struct CloseGate(std::sync::Mutex<bool>);

impl CloseGate {
    fn begin_close(&self) -> bool {
        match self.0.try_lock() {
            Ok(mut closing) => {
                *closing = true;
                true
            }
            Err(std::sync::TryLockError::WouldBlock) => false,
            Err(std::sync::TryLockError::Poisoned(_)) => true,
        }
    }

    fn begin_install(&self) -> Result<std::sync::MutexGuard<'_, bool>> {
        let closing = self.0.try_lock().map_err(|_| anyhow!("Another operation is in progress"))?;
        ensure!(!*closing, "VDL-FSR is closing");
        Ok(closing)
    }
}

static CLOSE_GATE: CloseGate = CloseGate(std::sync::Mutex::new(false));

pub(crate) fn begin_file_transaction() -> Result<std::sync::MutexGuard<'static, bool>> {
    CLOSE_GATE.begin_install()
}

pub fn begin_close() -> bool {
    CLOSE_GATE.begin_close()
}
