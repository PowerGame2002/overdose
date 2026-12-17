//! Ctrl+F12 (the menu's "Save bug report"): a folder with what a bug report
//! needs, ready to zip and attach. It holds `summary.txt` (when, the
//! settings as they are now and what each says about itself, the
//! `LARP_*` variables) and copies of `settings.ini`, `bindings.ini`, the
//! launcher's log, this session's performance log and `stalls.log`, as far
//! as they exist. It goes to `bug-reports` in the data folder
//! (`LARP_DATA_DIR`), else next to `settings.ini`.

use std::fmt::Write as _;
use std::fs;
use std::io::{Read, Seek, SeekFrom, Write as _};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use larp_gpu::overlay::{advisor, lang};

use super::super::{State, ours_status};
use crate::modules::gameinput::mnk;

/// A log longer than this is cut to its end: the end is what a report needs.
const LOG_TAIL: u64 = 16 << 20;

/// Saves the report; the folder it went to.
pub(super) fn save(s: &State) -> Result<PathBuf, String> {
    let base = std::env::var_os("LARP_DATA_DIR")
        .map(PathBuf::from)
        .filter(|d| d.is_dir())
        .or_else(|| s.path.parent().map(Path::to_path_buf))
        .ok_or("no data folder")?;
    let (date, time) = utc_now();
    let mut folder = base.join("bug-reports").join(format!("overdose-{date}-{time}"));
    for n in 2.. {
        if !folder.exists() {
            break;
        }
        folder = base.join("bug-reports").join(format!("overdose-{date}-{time}-{n}"));
    }
    fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    fs::write(folder.join("summary.txt"), summary(s, &date, &time)).map_err(|e| e.to_string())?;

    let perf_log = std::env::var_os("LARP_PERF_LOG").map(PathBuf::from);
    // The launcher's log sits in `logs`, its performance logs in `logs/perf`.
    let launcher_log = perf_log.as_deref().and_then(Path::parent).and_then(Path::parent).map(|logs| logs.join("launcher.log"));
    let stalls = std::env::var_os("LARP_DATA_DIR").map(|d| PathBuf::from(d).join("stalls.log"));
    let sources = [Some(s.path.clone()), mnk::bindings_path(), launcher_log, perf_log, stalls];
    for source in sources.into_iter().flatten().filter(|p| p.is_file()) {
        let Some(name) = source.file_name() else { continue };
        if let Err(e) = copy_tail(&source, &folder.join(name)) {
            tracing::warn!(from = %source.display(), %e, "bug report: file not copied");
        }
    }
    Ok(folder)
}

/// The menu's line after saving: the folder from `bug-reports` on, which
/// fits the card (the log gets the whole path).
pub(super) fn saved_note(folder: &Path) -> String {
    let name = folder.file_name().map_or_else(|| folder.display().to_string(), |n| format!("bug-reports\\{}", n.to_string_lossy()));
    if lang::hungarian() { format!("Hibacsomag mentve: {name}") } else { format!("Bug report saved: {name}") }
}

/// The menu's line when saving failed.
pub(super) fn failed_note(error: &str) -> String {
    if lang::hungarian() {
        format!("A hibacsomag mentése nem sikerült ({error}).")
    } else {
        format!("Could not save the bug report ({error}).")
    }
}

fn summary(s: &State, date: &str, time: &str) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "OVERDOSE bug report, {date} {time} UTC");
    let _ = writeln!(out, "Layer {}", env!("CARGO_PKG_VERSION"));
    let _ = writeln!(out, "Limiter: {}", advisor::limiter().0);
    let _ = writeln!(out, "Settings file: {}", s.path.display());
    let _ = writeln!(out, "\n[settings] key = in the file / this run (status)");
    for opt in &s.opts {
        let def = opt.def;
        let wanted = opt.env.as_ref().map_or_else(|| opt.text(opt.wanted), |(text, _)| format!("{text} (environment)"));
        let _ = write!(out, "{} = {wanted} / {}", def.key, opt.text(opt.running));
        let status = ours_status(def);
        if !status.is_empty() {
            let _ = write!(out, "  ({status})");
        }
        out.push('\n');
    }
    let _ = writeln!(out, "\n[environment]");
    let mut vars: Vec<(String, String)> = std::env::vars()
        .filter(|(k, _)| k.to_ascii_uppercase().starts_with("LARP_"))
        .collect();
    vars.sort();
    for (k, v) in vars {
        let _ = writeln!(out, "{k}={v}");
    }
    out
}

/// Copies `from` to `to`, only its last [`LOG_TAIL`] bytes if longer. A file
/// still being written (the launcher's log) is read as far as it is.
fn copy_tail(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut source = fs::File::open(from)?;
    let len = source.metadata()?.len();
    if len > LOG_TAIL {
        source.seek(SeekFrom::Start(len - LOG_TAIL))?;
    }
    let mut data = Vec::new();
    source.take(LOG_TAIL).read_to_end(&mut data)?;
    fs::File::create(to)?.write_all(&data)
}

/// The date (`YYYYMMDD`) and time (`HHMMSS`) now, in UTC.
fn utc_now() -> (String, String) {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    utc(secs)
}

fn utc(secs: u64) -> (String, String) {
    let (days, rest) = (secs / 86_400, secs % 86_400);
    // Days to a civil date (Howard Hinnant's algorithm).
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (
        format!("{year:04}{month:02}{day:02}"),
        format!("{:02}{:02}{:02}", rest / 3600, rest % 3600 / 60, rest % 60),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_dates_are_civil_dates() {
        assert_eq!(utc(0), ("19700101".to_owned(), "000000".to_owned()));
        assert_eq!(utc(951_782_400), ("20000229".to_owned(), "000000".to_owned()));
        assert_eq!(utc(1_797_525_296), ("20261217".to_owned(), "163456".to_owned()));
    }

    #[test]
    fn a_long_file_keeps_its_end() {
        let dir = std::env::temp_dir().join(format!("larp-bugreport-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let (from, to) = (dir.join("in.log"), dir.join("out.log"));
        fs::write(&from, b"short").unwrap();
        copy_tail(&from, &to).unwrap();
        assert_eq!(fs::read(&to).unwrap(), b"short");
        let _ = fs::remove_dir_all(&dir);
    }
}
