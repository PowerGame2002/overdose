//! Session logs for the Performance page: the game writes one CSV per play
//! session (`LARP_PERF_LOG`, larp-gpu's overlay::perf_log), here under
//! `<base>/logs/perf/session-<unix seconds>.csv`. The launcher names the
//! file at launch, lists the newest sessions and reads one back. Only the
//! newest [`KEEP`] sessions are kept.

use anyhow::{ensure, Context, Result};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

pub(crate) const KEEP: usize = 30;
/// A session file larger than this is not read back (about a day of play).
const MOST_BYTES: u64 = 16 << 20;

static DIR: OnceLock<PathBuf> = OnceLock::new();

pub(crate) fn dir(base: &Path) -> PathBuf {
    base.join("logs").join("perf")
}

/// Remembers where session logs go; the runner calls this before a launch.
pub(crate) fn set_base(base: &Path) {
    let _ = DIR.set(dir(base));
}

/// The file the next play session writes to, with older sessions pruned.
pub(crate) fn next_session() -> Option<PathBuf> {
    let dir = DIR.get()?;
    fs::create_dir_all(dir).ok()?;
    prune(dir, KEEP.saturating_sub(1));
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    Some(dir.join(format!("session-{now}.csv")))
}

#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Session {
    pub name: String,
    pub started: u64,
    pub bytes: u64,
}

fn started(name: &str) -> Option<u64> {
    name.strip_prefix("session-")?.strip_suffix(".csv")?.parse().ok()
}

/// The sessions in `dir`, newest first.
pub(crate) fn list(dir: &Path) -> Vec<Session> {
    let Ok(entries) = fs::read_dir(dir) else { return Vec::new() };
    let mut sessions: Vec<Session> = entries
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let started = started(&name)?;
            let meta = e.metadata().ok().filter(|m| m.is_file())?;
            Some(Session { name, started, bytes: meta.len() })
        })
        .collect();
    sessions.sort_by(|a, b| b.started.cmp(&a.started));
    sessions
}

fn prune(dir: &Path, keep: usize) {
    for old in list(dir).into_iter().skip(keep) {
        let _ = fs::remove_file(dir.join(old.name));
    }
}

/// One session's CSV, by the name [`list`] gave.
pub(crate) fn read(dir: &Path, name: &str) -> Result<String> {
    ensure!(started(name).is_some(), "Not a performance session: {name}");
    let path = dir.join(name);
    let bytes = fs::metadata(&path).with_context(|| format!("Reading {}", path.display()))?.len();
    ensure!(bytes <= MOST_BYTES, "The session log is too large to show ({bytes} bytes)");
    fs::read_to_string(&path).with_context(|| format!("Reading {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_newest_first_ignores_strangers_and_reads_only_session_files() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        fs::write(dir.join("session-100.csv"), "a").unwrap();
        fs::write(dir.join("session-300.csv"), "ccc").unwrap();
        fs::write(dir.join("session-200.csv"), "bb").unwrap();
        fs::write(dir.join("notes.txt"), "x").unwrap();
        fs::write(dir.join("session-abc.csv"), "x").unwrap();
        let names: Vec<_> = list(dir).into_iter().map(|s| (s.name, s.started, s.bytes)).collect();
        assert_eq!(
            names,
            [("session-300.csv".into(), 300, 3), ("session-200.csv".into(), 200, 2), ("session-100.csv".into(), 100, 1)]
        );
        assert_eq!(read(dir, "session-200.csv").unwrap(), "bb");
        assert!(read(dir, "notes.txt").is_err());
        assert!(read(dir, "../session-1.csv").is_err());
        prune(dir, 2);
        assert_eq!(list(dir).len(), 2);
        assert!(!dir.join("session-100.csv").exists());
        assert!(dir.join("notes.txt").exists());
    }
}
