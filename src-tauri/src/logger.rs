//! Session log: line formatting, appending to `<vault>/Pomodoro/pomodoro-log.md`,
//! and the vault picker. This module is the only code that writes to the vault.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Local};
use tauri::AppHandle;
use tauri_plugin_dialog::DialogExt;

use crate::config;

const LOG_DIR: &str = "Pomodoro";
const LOG_FILE: &str = "pomodoro-log.md";
const LOG_HEADER: &str = "# Pomodoro log\n\n";
/// STOP writes a line only for sessions with at least this much active time.
pub const MIN_STOP_LOG_MS: u64 = 60_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Completed,
    Stopped,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionRecord {
    /// Local wall-clock start of the session.
    pub started_at: DateTime<Local>,
    pub planned_ms: u64,
    /// Active time, pauses excluded.
    pub elapsed_ms: u64,
    pub task: String,
    pub outcome: Outcome,
}

pub fn should_log_stop(elapsed_ms: u64) -> bool {
    elapsed_ms >= MIN_STOP_LOG_MS
}

/// Trim, flatten newlines, swap `"` for `'`, and name empty tasks `untitled`.
pub fn sanitize_task(task: &str) -> String {
    let clean = task
        .trim()
        .replace("\r\n", " ")
        .replace(['\n', '\r'], " ")
        .replace('"', "'");
    if clean.is_empty() {
        "untitled".to_string()
    } else {
        clean
    }
}

/// Whole seconds (floored) as `MM:SS`; minutes may exceed 99.
pub fn format_elapsed(ms: u64) -> String {
    let secs = ms / 1000;
    format!("{:02}:{:02}", secs / 60, secs % 60)
}

pub fn format_line(rec: &SessionRecord) -> String {
    let (check, word) = match rec.outcome {
        Outcome::Completed => ("x", "completed"),
        Outcome::Stopped => (" ", "stopped"),
    };
    format!(
        "- [{check}] {} — {} min planned, {} elapsed — \"{}\" — {word}",
        rec.started_at.format("%Y-%m-%d %H:%M"),
        rec.planned_ms / 60_000,
        format_elapsed(rec.elapsed_ms),
        sanitize_task(&rec.task),
    )
}

/// Appends one line, creating the folder and file (with header) if missing and
/// making sure the existing content ends in a newline first. Plain `std::fs`.
pub fn append_line(vault: &Path, line: &str) -> std::io::Result<PathBuf> {
    let dir = vault.join(LOG_DIR);
    fs::create_dir_all(&dir)?;
    let path = dir.join(LOG_FILE);

    let prefix = match fs::read(&path) {
        Ok(bytes) if bytes.is_empty() => LOG_HEADER,
        Ok(bytes) if bytes.last() != Some(&b'\n') => "\n",
        Ok(_) => "",
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => LOG_HEADER,
        Err(e) => return Err(e),
    };

    let mut file = OpenOptions::new().create(true).append(true).open(&path)?;
    file.write_all(format!("{prefix}{line}\n").as_bytes())?;
    Ok(path)
}

// ---------------------------------------------------------------------------
// Vault selection and writing (Tauri side)
// ---------------------------------------------------------------------------

/// Opens the native folder picker from Rust. Runs on a blocking thread because
/// `blocking_pick_folder` must not run on the main thread.
async fn pick_folder(app: &AppHandle, start: Option<PathBuf>) -> Result<Option<PathBuf>, String> {
    let app = app.clone();
    let picked = tauri::async_runtime::spawn_blocking(move || {
        let mut dialog = app.dialog().file().set_title("Choose Obsidian vault");
        if let Some(dir) = start {
            dialog = dialog.set_directory(dir);
        }
        dialog.blocking_pick_folder()
    })
    .await
    .map_err(|e| e.to_string())?;

    picked
        .map(|p| p.into_path().map_err(|e| e.to_string()))
        .transpose()
}

/// Always shows the picker; saves and returns the choice (`None` if cancelled).
pub async fn choose_vault_inner(app: &AppHandle) -> Result<Option<PathBuf>, String> {
    let current = config::get(app).vault_path;
    let picked = pick_folder(app, current).await?;
    if let Some(path) = &picked {
        let path = path.clone();
        config::update(app, |c| c.vault_path = Some(path));
    }
    Ok(picked)
}

/// The configured vault, or asks for one if none is set yet.
async fn ensure_vault(app: &AppHandle) -> Result<PathBuf, String> {
    if let Some(path) = config::get(app).vault_path {
        return Ok(path);
    }
    choose_vault_inner(app)
        .await?
        .ok_or_else(|| "no vault chosen".to_string())
}

/// The single write path to the vault.
pub async fn write_record(app: &AppHandle, rec: &SessionRecord) -> Result<(), String> {
    let vault = ensure_vault(app).await?;
    append_line(&vault, &format_line(rec))
        .map(|_| ())
        .map_err(|e| format!("writing log failed: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn rec(planned_min: u64, elapsed_ms: u64, task: &str, outcome: Outcome) -> SessionRecord {
        SessionRecord {
            started_at: Local.with_ymd_and_hms(2026, 11, 3, 14, 6, 0).unwrap(),
            planned_ms: planned_min * 60_000,
            elapsed_ms,
            task: task.to_string(),
            outcome,
        }
    }

    /// Fresh scratch dir inside the repo's `target/`, never outside the repo.
    fn scratch(name: &str) -> PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target/test-tmp")
            .join(format!("{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn completed_line() {
        assert_eq!(
            format_line(&rec(25, 25 * 60_000, "RAG eval", Outcome::Completed)),
            "- [x] 2026-11-03 14:06 — 25 min planned, 25:00 elapsed — \"RAG eval\" — completed"
        );
    }

    #[test]
    fn stopped_line() {
        let elapsed = (7 * 60 + 42) * 1000 + 999; // floors to 07:42
        assert_eq!(
            format_line(&rec(25, elapsed, "RAG eval", Outcome::Stopped)),
            "- [ ] 2026-11-03 14:06 — 25 min planned, 07:42 elapsed — \"RAG eval\" — stopped"
        );
    }

    #[test]
    fn quotes_and_newlines_are_escaped() {
        assert_eq!(sanitize_task("  say \"hi\"\nthen\r\nleave "), "say 'hi' then leave");
        let line = format_line(&rec(25, 60_000, "fix \"bug\"", Outcome::Completed));
        assert!(line.contains("— \"fix 'bug'\" —"), "{line}");
    }

    #[test]
    fn empty_task_is_untitled() {
        assert_eq!(sanitize_task(""), "untitled");
        assert_eq!(sanitize_task("  \n "), "untitled");
        let line = format_line(&rec(5, 5 * 60_000, "", Outcome::Completed));
        assert!(line.contains("— \"untitled\" —"), "{line}");
    }

    #[test]
    fn over_99_minutes() {
        assert_eq!(format_elapsed(125 * 60_000), "125:00");
        assert_eq!(
            format_line(&rec(120, 120 * 60_000 + 5_000, "long", Outcome::Stopped)),
            "- [ ] 2026-11-03 14:06 — 120 min planned, 120:05 elapsed — \"long\" — stopped"
        );
    }

    #[test]
    fn stop_logging_threshold() {
        assert!(!should_log_stop(0));
        assert!(!should_log_stop(59_999));
        assert!(should_log_stop(60_000));
        assert!(should_log_stop(120_000));
    }

    #[test]
    fn append_creates_folder_file_and_header() {
        let vault = scratch("create");
        let path = append_line(&vault, "- one").unwrap();
        assert_eq!(path, vault.join("Pomodoro/pomodoro-log.md"));
        append_line(&vault, "- two").unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "# Pomodoro log\n\n- one\n- two\n"
        );
        let _ = fs::remove_dir_all(&vault);
    }

    #[test]
    fn append_fixes_missing_trailing_newline() {
        let vault = scratch("newline");
        let path = vault.join("Pomodoro/pomodoro-log.md");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "# Pomodoro log\n\n- edited by hand").unwrap();
        append_line(&vault, "- next").unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "# Pomodoro log\n\n- edited by hand\n- next\n"
        );
        let _ = fs::remove_dir_all(&vault);
    }
}
