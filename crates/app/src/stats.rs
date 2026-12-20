//! The app's only telemetry: an anonymous "someone is using Freyr" ping.
//!
//! At most once per clock hour, a running copy downloads a 1-byte file from a
//! hidden `stats` pre-release on GitHub. Nothing is sent: no identifiers, no
//! settings, no mail data. GitHub's public download counter for that file is
//! the only record, and an hourly workflow turns it into the "people using
//! Freyr in the last hour" number on the website. It can be turned off in
//! Settings, and it never runs in debug, demo or test builds, so working on
//! Freyr doesn't inflate the count.
//!
//! The counter is public, so anyone can inflate it with plain HTTP requests and
//! nothing in this file could prevent that. The defence is in the aggregator
//! (.github/workflows/stats.yml), which caps each hour by installs and by
//! growth over the previous hour. This module sends nothing and only reads (and
//! discards) at most 1 KiB, so there is nothing here to exploit.

use std::{
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use crate::update;

/// Remembers the last hour that was counted, so restarts within the same
/// hour (updates, crashes, relaunches) count once.
const STATE_FILE: &str = "usage-hour";

/// Pinging is compiled into release builds only.
pub const ENABLED_IN_BUILD: bool = !cfg!(debug_assertions) && !cfg!(feature = "demo") && !cfg!(test);

pub fn heartbeat_url() -> String {
    format!("https://github.com/{}/releases/download/stats/heartbeat", update::REPO)
}

fn current_hour() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() / 3600).unwrap_or(0)
}

fn last_hour(path: &Path) -> Option<u64> {
    std::fs::read_to_string(path).ok()?.trim().parse().ok()
}

/// Whether this hour still needs counting.
pub fn due(dir: &Path) -> bool {
    last_hour(&dir.join(STATE_FILE)) != Some(current_hour())
}

/// Sends the ping if this hour hasn't been counted yet. Blocking; run it off
/// the UI thread. Failures are silent: a missed hour just isn't counted.
pub fn ping_if_due(dir: PathBuf) {
    let hour = current_hour();
    let state = dir.join(STATE_FILE);
    if last_hour(&state) == Some(hour) {
        return;
    }
    // Release asset downloads redirect to GitHub's object storage (HTTPS only).
    let ok = update::agent(5)
        .get(&heartbeat_url())
        .call()
        .and_then(|mut r| r.body_mut().with_config().limit(1024).read_to_vec())
        .is_ok();
    if ok {
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(&state, hour.to_string());
    } else {
        log::debug!("usage ping skipped this hour");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_once_per_hour_and_never_in_tests() {
        assert!(!ENABLED_IN_BUILD, "tests and debug builds never ping");
        let dir = std::env::temp_dir().join(format!("freyr-stats-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(due(&dir), "nothing counted yet");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(STATE_FILE), current_hour().to_string()).unwrap();
        assert!(!due(&dir), "already counted this hour");
        std::fs::write(dir.join(STATE_FILE), (current_hour() - 1).to_string()).unwrap();
        assert!(due(&dir), "a new hour is due");
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(heartbeat_url(), "https://github.com/R3DIANCE/freyr/releases/download/stats/heartbeat");
    }
}
