//! Timer engine. Rust owns the clock; the webview only renders snapshots.
//!
//! Remaining time is always derived from `Instant`s, never decremented. On macOS
//! `Instant` does not advance during system sleep, so closing the lid pauses a
//! session. That is intended.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use chrono::{DateTime, Local};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::time::MissedTickBehavior;

use crate::config;
use crate::logger::{self, Outcome, SessionRecord};

pub const EVENT_TICK: &str = "timer://tick";
pub const EVENT_COMPLETE: &str = "timer://complete";
/// Emitted after every command-driven transition.
pub const EVENT_STATE: &str = "timer://state";

const TRAY_ID: &str = "main";
const TICK_INTERVAL: Duration = Duration::from_millis(250);

pub const MIN_MINUTES: u32 = 1;
pub const MAX_MINUTES: u32 = 120;
pub const DEFAULT_MINUTES: u32 = 25;
pub const MAX_TASK_CHARS: usize = 40;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    Setup,
    Running,
    Paused,
    Completed,
}

/// Payload for `get_state` and every timer event.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub phase: Phase,
    pub planned_ms: u64,
    pub remaining_ms: u64,
    pub task: String,
}

#[derive(Debug)]
pub struct TimerState {
    pub phase: Phase,
    /// Kept after a session ends so Setup shows the last used duration.
    pub planned_ms: u64,
    pub task: String,
    /// Wall-clock start of the session, used by the log.
    pub started_at: Option<DateTime<Local>>,
    /// Start of the current running stretch; `None` unless Running.
    pub run_started: Option<Instant>,
    /// Active time from finished running stretches (pauses excluded).
    pub accumulated_ms: u64,
}

impl Default for TimerState {
    fn default() -> Self {
        Self::with_minutes(DEFAULT_MINUTES)
    }
}

impl TimerState {
    /// A Setup state showing `minutes` (e.g. the last used duration).
    pub fn with_minutes(minutes: u32) -> Self {
        Self {
            phase: Phase::Setup,
            planned_ms: minutes_to_ms(minutes.clamp(MIN_MINUTES, MAX_MINUTES)),
            task: String::new(),
            started_at: None,
            run_started: None,
            accumulated_ms: 0,
        }
    }

    pub fn start(
        &mut self,
        minutes: u32,
        task: &str,
        now: Instant,
        wall: DateTime<Local>,
    ) -> Result<(), String> {
        self.expect(&[Phase::Setup], "start")?;
        self.planned_ms = minutes_to_ms(minutes.clamp(MIN_MINUTES, MAX_MINUTES));
        self.task = task.chars().take(MAX_TASK_CHARS).collect();
        self.started_at = Some(wall);
        self.run_started = Some(now);
        self.accumulated_ms = 0;
        self.phase = Phase::Running;
        Ok(())
    }

    pub fn pause(&mut self, now: Instant) -> Result<(), String> {
        self.expect(&[Phase::Running], "pause")?;
        self.accumulated_ms = self.active_ms(now);
        self.run_started = None;
        self.phase = Phase::Paused;
        Ok(())
    }

    pub fn resume(&mut self, now: Instant) -> Result<(), String> {
        self.expect(&[Phase::Paused], "resume")?;
        self.run_started = Some(now);
        self.phase = Phase::Running;
        Ok(())
    }

    /// Back to Setup. Returns the stopped session so the caller can apply the
    /// 60 s logging rule.
    pub fn stop(&mut self, now: Instant) -> Result<Option<SessionRecord>, String> {
        self.expect(&[Phase::Running, Phase::Paused], "stop")?;
        let rec = self.record(now, Outcome::Stopped);
        self.reset();
        Ok(rec)
    }

    /// Completed → Setup after a successful LOG. `started_at` identifies the
    /// session that was logged, so a different session is never dismissed.
    pub fn finish_logged(&mut self, started_at: DateTime<Local>) -> Result<(), String> {
        self.expect(&[Phase::Completed], "finish logging")?;
        if self.started_at != Some(started_at) {
            return Err("session changed while logging".into());
        }
        self.reset();
        Ok(())
    }

    /// The current session as a log record; `None` if no session has started.
    pub fn record(&self, now: Instant, outcome: Outcome) -> Option<SessionRecord> {
        Some(SessionRecord {
            started_at: self.started_at?,
            planned_ms: self.planned_ms,
            elapsed_ms: self.active_ms(now),
            task: self.task.clone(),
            outcome,
        })
    }

    pub fn skip(&mut self) -> Result<(), String> {
        self.expect(&[Phase::Completed], "skip")?;
        self.reset();
        Ok(())
    }

    /// Switches Running → Completed once time is up. Returns true on that transition.
    pub fn complete_if_due(&mut self, now: Instant) -> bool {
        if self.phase != Phase::Running || self.remaining_ms(now) > 0 {
            return false;
        }
        // Cap so a completed session logs exactly the planned time.
        self.accumulated_ms = self.planned_ms;
        self.run_started = None;
        self.phase = Phase::Completed;
        true
    }

    /// Active time excluding pauses.
    pub fn active_ms(&self, now: Instant) -> u64 {
        let running = self
            .run_started
            .map(|t| now.saturating_duration_since(t).as_millis() as u64)
            .unwrap_or(0);
        self.accumulated_ms + running
    }

    pub fn remaining_ms(&self, now: Instant) -> u64 {
        self.planned_ms.saturating_sub(self.active_ms(now))
    }

    pub fn snapshot(&self, now: Instant) -> Snapshot {
        Snapshot {
            phase: self.phase,
            planned_ms: self.planned_ms,
            remaining_ms: self.remaining_ms(now),
            task: self.task.clone(),
        }
    }

    fn reset(&mut self) {
        self.phase = Phase::Setup;
        self.task.clear();
        self.started_at = None;
        self.run_started = None;
        self.accumulated_ms = 0;
    }

    fn expect(&self, allowed: &[Phase], action: &str) -> Result<(), String> {
        if allowed.contains(&self.phase) {
            Ok(())
        } else {
            Err(format!("cannot {action} while {:?}", self.phase))
        }
    }
}

fn minutes_to_ms(minutes: u32) -> u64 {
    u64::from(minutes) * 60_000
}

/// Whole seconds shown on screen. Rounds up, so a session shows its full
/// duration at start and 00:00 only when it is actually over.
pub fn display_secs(remaining_ms: u64) -> u64 {
    remaining_ms.div_ceil(1000)
}

pub fn format_mmss(remaining_ms: u64) -> String {
    let secs = display_secs(remaining_ms);
    format!("{:02}:{:02}", secs / 60, secs % 60)
}

// ---------------------------------------------------------------------------
// Managed state, commands and the ticker
// ---------------------------------------------------------------------------

pub type SharedTimer = Mutex<TimerState>;

fn lock(state: &SharedTimer) -> MutexGuard<'_, TimerState> {
    // A panic while holding the lock can't leave the state half-written in a
    // way that matters here, so recover rather than wedge the app.
    state.lock().unwrap_or_else(|e| e.into_inner())
}

/// Applies a transition and broadcasts the new state.
///
/// Events are emitted while the lock is held (here and in the ticker) so they
/// leave in the same order as the transitions; otherwise a tick computed just
/// before a pause could arrive after it and show a stale Running view. `emit`
/// only queues a script for the webview, so holding the lock is cheap.
fn apply(
    app: &AppHandle,
    state: &SharedTimer,
    f: impl FnOnce(&mut TimerState, Instant) -> Result<(), String>,
) -> Result<Snapshot, String> {
    let mut timer = lock(state);
    let now = Instant::now();
    f(&mut timer, now)?;
    let snap = timer.snapshot(now);
    let _ = app.emit(EVENT_STATE, &snap);
    Ok(snap)
}

#[tauri::command]
pub fn get_state(state: State<'_, SharedTimer>) -> Snapshot {
    lock(&state).snapshot(Instant::now())
}

#[tauri::command]
pub fn timer_start(
    app: AppHandle,
    state: State<'_, SharedTimer>,
    minutes: u32,
    task: String,
) -> Result<Snapshot, String> {
    let snap = apply(&app, &state, |t, now| t.start(minutes, &task, now, Local::now()))?;
    let last = (snap.planned_ms / 60_000) as u32;
    config::update(&app, |c| c.last_minutes = last);
    Ok(snap)
}

#[tauri::command]
pub fn timer_pause(app: AppHandle, state: State<'_, SharedTimer>) -> Result<Snapshot, String> {
    apply(&app, &state, |t, now| t.pause(now))
}

#[tauri::command]
pub fn timer_resume(app: AppHandle, state: State<'_, SharedTimer>) -> Result<Snapshot, String> {
    apply(&app, &state, |t, now| t.resume(now))
}

/// Returns to Setup at once; then writes a stopped line only if the session had
/// at least 60 s of active time (which may open the vault picker).
#[tauri::command]
pub async fn timer_stop(app: AppHandle) -> Result<Snapshot, String> {
    let mut rec = None;
    let snap = apply(&app, &app.state::<SharedTimer>(), |t, now| {
        rec = t.stop(now)?;
        Ok(())
    })?;
    if let Some(rec) = rec.filter(|r| logger::should_log_stop(r.elapsed_ms)) {
        logger::write_record(&app, &rec).await?;
    }
    Ok(snap)
}

/// Set while a LOG is in flight (e.g. the picker is open) to reject repeats.
static LOGGING: AtomicBool = AtomicBool::new(false);

/// Writes a completed line, then moves Completed → Setup. If the picker is
/// cancelled or the write fails, the state stays Completed so LOG can be retried.
#[tauri::command]
pub async fn log_session(app: AppHandle) -> Result<Snapshot, String> {
    if LOGGING.swap(true, Ordering::SeqCst) {
        return Err("already logging".into());
    }
    let result = log_completed(&app).await;
    LOGGING.store(false, Ordering::SeqCst);
    result
}

async fn log_completed(app: &AppHandle) -> Result<Snapshot, String> {
    let rec = {
        let state = app.state::<SharedTimer>();
        let timer = lock(&state);
        timer.expect(&[Phase::Completed], "log")?;
        timer
            .record(Instant::now(), Outcome::Completed)
            .ok_or("session has no start time")?
    };
    logger::write_record(app, &rec).await?;
    apply(app, &app.state::<SharedTimer>(), |t, _| {
        t.finish_logged(rec.started_at)
    })
}

/// Always opens the folder picker; returns the chosen vault, or `None` on cancel.
#[tauri::command]
pub async fn choose_vault(app: AppHandle) -> Result<Option<String>, String> {
    Ok(logger::choose_vault_inner(&app)
        .await?
        .map(|p| p.display().to_string()))
}

#[tauri::command]
pub fn timer_skip(app: AppHandle, state: State<'_, SharedTimer>) -> Result<Snapshot, String> {
    apply(&app, &state, |t, _| t.skip())
}

/// What the global shortcut does in each phase.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShortcutAction {
    Start,
    Pause,
    Resume,
}

/// Completed does nothing: LOG and SKIP stay deliberate clicks.
pub fn shortcut_action(phase: Phase) -> Option<ShortcutAction> {
    match phase {
        Phase::Setup => Some(ShortcutAction::Start),
        Phase::Running => Some(ShortcutAction::Pause),
        Phase::Paused => Some(ShortcutAction::Resume),
        Phase::Completed => None,
    }
}

/// Global shortcut handler: start with the last minutes (empty task), pause or resume.
pub fn shortcut_toggle(app: &AppHandle) {
    let state = app.state::<SharedTimer>();
    let mut started_minutes = None;
    let result = apply(app, &state, |t, now| {
        match shortcut_action(t.phase) {
            Some(ShortcutAction::Start) => {
                let minutes = (t.planned_ms / 60_000) as u32;
                t.start(minutes, "", now, Local::now())?;
                started_minutes = Some(minutes);
                Ok(())
            }
            Some(ShortcutAction::Pause) => t.pause(now),
            Some(ShortcutAction::Resume) => t.resume(now),
            None => Err("shortcut ignored while Completed".into()),
        }
    });
    match result {
        Ok(_) => {
            if let Some(m) = started_minutes {
                config::update(app, |c| c.last_minutes = m);
            }
        }
        Err(e) => eprintln!("shortcut: {e}"),
    }
}

/// One task for the app's lifetime: drives completion, tick events and the
/// menu bar title independently of the (throttleable) webview.
pub fn spawn_ticker(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut interval = tokio::time::interval(TICK_INTERVAL);
        interval.set_missed_tick_behavior(MissedTickBehavior::Skip);
        let mut last_second: Option<u64> = None;
        let mut title_set = false;

        loop {
            interval.tick().await;

            // Lock held while emitting; see `apply`.
            let (snap, new_second) = {
                let state = app.state::<SharedTimer>();
                let mut timer = lock(&state);
                let now = Instant::now();
                if timer.complete_if_due(now) {
                    let _ = app.emit(EVENT_COMPLETE, &timer.snapshot(now));
                }
                let snap = timer.snapshot(now);
                let second = display_secs(snap.remaining_ms);
                let new_second = snap.phase == Phase::Running && last_second != Some(second);
                if new_second {
                    last_second = Some(second);
                    let _ = app.emit(EVENT_TICK, &snap);
                }
                (snap, new_second)
            };

            if snap.phase == Phase::Running {
                if new_second {
                    set_tray_title(&app, Some(format_mmss(snap.remaining_ms)));
                    title_set = true;
                }
            } else {
                last_second = None;
                if title_set {
                    set_tray_title(&app, None);
                    title_set = false;
                }
            }
        }
    });
}

fn set_tray_title(app: &AppHandle, title: Option<String>) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let _ = tray.set_title(title);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    fn started(minutes: u32, t0: Instant) -> TimerState {
        let mut s = TimerState::default();
        s.start(minutes, "task", t0, Local::now()).unwrap();
        s
    }

    #[test]
    fn defaults_to_25_minute_setup() {
        let s = TimerState::default();
        let snap = s.snapshot(Instant::now());
        assert_eq!(snap.phase, Phase::Setup);
        assert_eq!(snap.planned_ms, 25 * 60_000);
        assert_eq!(snap.remaining_ms, 25 * 60_000);
    }

    #[test]
    fn remaining_is_derived_from_elapsed() {
        let t0 = Instant::now();
        let s = started(1, t0);
        assert_eq!(s.remaining_ms(t0), 60_000);
        assert_eq!(s.remaining_ms(t0 + ms(12_345)), 47_655);
        assert_eq!(s.remaining_ms(t0 + ms(90_000)), 0);
    }

    #[test]
    fn pause_and_resume_preserve_remaining() {
        let t0 = Instant::now();
        let mut s = started(1, t0);
        s.pause(t0 + ms(10_000)).unwrap();
        assert_eq!(s.phase, Phase::Paused);
        // Time passing while paused changes nothing.
        assert_eq!(s.remaining_ms(t0 + ms(10_000)), 50_000);
        assert_eq!(s.remaining_ms(t0 + ms(500_000)), 50_000);

        s.resume(t0 + ms(500_000)).unwrap();
        assert_eq!(s.remaining_ms(t0 + ms(505_000)), 45_000);
    }

    #[test]
    fn multiple_pauses_accumulate() {
        let t0 = Instant::now();
        let mut s = started(5, t0);
        s.pause(t0 + ms(1_000)).unwrap();
        s.resume(t0 + ms(2_000)).unwrap();
        s.pause(t0 + ms(4_000)).unwrap();
        s.resume(t0 + ms(10_000)).unwrap();
        // Active: 1 s + 2 s + 3 s.
        assert_eq!(s.active_ms(t0 + ms(13_000)), 6_000);
    }

    #[test]
    fn completes_only_when_due_and_caps_elapsed() {
        let t0 = Instant::now();
        let mut s = started(1, t0);
        assert!(!s.complete_if_due(t0 + ms(59_999)));
        assert_eq!(s.phase, Phase::Running);

        assert!(s.complete_if_due(t0 + ms(61_000)));
        assert_eq!(s.phase, Phase::Completed);
        assert_eq!(s.accumulated_ms, 60_000);
        assert_eq!(s.remaining_ms(t0 + ms(99_000)), 0);
        // Only fires once.
        assert!(!s.complete_if_due(t0 + ms(62_000)));
    }

    #[test]
    fn paused_session_never_completes() {
        let t0 = Instant::now();
        let mut s = started(1, t0);
        s.pause(t0 + ms(30_000)).unwrap();
        assert!(!s.complete_if_due(t0 + ms(600_000)));
    }

    #[test]
    fn invalid_transitions_are_rejected_without_change() {
        let t0 = Instant::now();
        let mut s = TimerState::default();
        assert!(s.pause(t0).is_err());
        assert!(s.resume(t0).is_err());
        assert!(s.stop(t0).is_err());
        assert!(s.skip().is_err());
        assert!(s.finish_logged(Local::now()).is_err());
        assert_eq!(s.phase, Phase::Setup);

        let mut s = started(1, t0);
        assert!(s.start(5, "again", t0, Local::now()).is_err());
        assert!(s.resume(t0).is_err());
        assert!(s.skip().is_err());
        assert_eq!(s.phase, Phase::Running);
        assert_eq!(s.planned_ms, 60_000);
    }

    #[test]
    fn stop_and_skip_return_to_setup_keeping_duration() {
        let t0 = Instant::now();
        let mut s = started(7, t0);
        s.stop(t0 + ms(1_000)).unwrap();
        assert_eq!(s.phase, Phase::Setup);
        assert_eq!(s.planned_ms, 7 * 60_000);
        assert!(s.task.is_empty());
        assert_eq!(s.remaining_ms(t0 + ms(5_000)), 7 * 60_000);

        let mut s = started(1, t0);
        s.complete_if_due(t0 + ms(60_000));
        s.skip().unwrap();
        assert_eq!(s.phase, Phase::Setup);
        assert_eq!(s.planned_ms, 60_000);
    }

    #[test]
    fn completed_record_uses_planned_time() {
        let t0 = Instant::now();
        let mut s = started(1, t0);
        assert!(s.complete_if_due(t0 + ms(61_500)));
        let rec = s.record(t0 + ms(70_000), Outcome::Completed).unwrap();
        assert_eq!(rec.elapsed_ms, 60_000);
        assert_eq!(rec.planned_ms, 60_000);
        assert_eq!(rec.task, "task");
        assert_eq!(Some(rec.started_at), s.started_at);
    }

    #[test]
    fn stopped_record_excludes_pauses() {
        let t0 = Instant::now();
        let mut s = started(25, t0);
        s.pause(t0 + ms(60_000)).unwrap();
        s.resume(t0 + ms(600_000)).unwrap();
        let rec = s.stop(t0 + ms(660_000)).unwrap().unwrap();
        assert_eq!(rec.elapsed_ms, 120_000);
        assert_eq!(rec.outcome, Outcome::Stopped);
        assert_eq!(s.phase, Phase::Setup);
    }

    #[test]
    fn finish_logged_only_dismisses_the_logged_session() {
        let t0 = Instant::now();
        let mut s = started(1, t0);
        s.complete_if_due(t0 + ms(60_000));
        let started_at = s.started_at.unwrap();
        assert!(s.finish_logged(started_at - chrono::Duration::seconds(1)).is_err());
        assert_eq!(s.phase, Phase::Completed);
        s.finish_logged(started_at).unwrap();
        assert_eq!(s.phase, Phase::Setup);
        assert_eq!(s.planned_ms, 60_000);
        assert!(s.task.is_empty());
    }

    #[test]
    fn with_minutes_clamps() {
        assert_eq!(TimerState::with_minutes(0).planned_ms, 60_000);
        assert_eq!(TimerState::with_minutes(50).planned_ms, 50 * 60_000);
        assert_eq!(TimerState::with_minutes(999).planned_ms, 120 * 60_000);
    }

    #[test]
    fn start_clamps_minutes_and_truncates_task() {
        let t0 = Instant::now();
        let mut s = TimerState::default();
        s.start(0, "", t0, Local::now()).unwrap();
        assert_eq!(s.planned_ms, 60_000);

        let mut s = TimerState::default();
        let long = "é".repeat(50);
        s.start(500, &long, t0, Local::now()).unwrap();
        assert_eq!(s.planned_ms, 120 * 60_000);
        assert_eq!(s.task.chars().count(), MAX_TASK_CHARS);
    }

    #[test]
    fn display_rounds_up_to_whole_seconds() {
        assert_eq!(display_secs(0), 0);
        assert_eq!(display_secs(1), 1);
        assert_eq!(display_secs(1_000), 1);
        assert_eq!(display_secs(1_001), 2);
        assert_eq!(format_mmss(25 * 60_000), "25:00");
        assert_eq!(format_mmss(59_001), "01:00");
        assert_eq!(format_mmss(59_000), "00:59");
        assert_eq!(format_mmss(0), "00:00");
        assert_eq!(format_mmss(120 * 60_000), "120:00");
    }

    #[test]
    fn shortcut_maps_phase_to_action() {
        assert_eq!(shortcut_action(Phase::Setup), Some(ShortcutAction::Start));
        assert_eq!(shortcut_action(Phase::Running), Some(ShortcutAction::Pause));
        assert_eq!(shortcut_action(Phase::Paused), Some(ShortcutAction::Resume));
        assert_eq!(shortcut_action(Phase::Completed), None);
    }

    #[test]
    fn snapshot_serializes_camel_case() {
        let snap = TimerState::default().snapshot(Instant::now());
        let json = serde_json::to_value(&snap).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "phase": "setup",
                "plannedMs": 1_500_000,
                "remainingMs": 1_500_000,
                "task": ""
            })
        );
    }
}
