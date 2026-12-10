//! Process-wide network switch.
//!
//! `rmdv --offline` (or `RMDV_OFFLINE=1`) turns it on. While it is on, rmdv
//! opens no network connection: remote images are not fetched and the update
//! check is skipped. The switch only goes one way, so a document opened
//! offline can never make the process go back online.

use std::sync::atomic::{AtomicBool, Ordering};

static OFFLINE: AtomicBool = AtomicBool::new(false);

/// The error text a blocked fetch reports.
pub const OFFLINE_BLOCKED: &str = "offline: remote content not loaded";

/// Turn offline mode on for the rest of this process.
pub fn set_offline() {
    OFFLINE.store(true, Ordering::SeqCst);
}

/// Whether offline mode is on.
pub fn is_offline() -> bool {
    OFFLINE.load(Ordering::SeqCst)
}

/// Whether the environment asks for offline mode (`RMDV_OFFLINE` set to
/// anything but empty, `0` or `false`).
pub fn env_requests_offline() -> bool {
    match std::env::var("RMDV_OFFLINE") {
        Ok(v) => {
            let v = v.trim();
            !(v.is_empty() || v == "0" || v.eq_ignore_ascii_case("false"))
        }
        Err(_) => false,
    }
}
