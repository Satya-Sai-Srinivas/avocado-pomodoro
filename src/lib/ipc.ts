import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type Phase = "setup" | "running" | "paused" | "completed";

/** Mirrors `timer::Snapshot` in Rust. */
export interface TimerSnapshot {
  phase: Phase;
  plannedMs: number;
  remainingMs: number;
  task: string;
}

export const MIN_MINUTES = 1;
export const MAX_MINUTES = 120;
export const MAX_TASK_CHARS = 40;

export const getState = () => invoke<TimerSnapshot>("get_state");
export const timerStart = (minutes: number, task: string) =>
  invoke<TimerSnapshot>("timer_start", { minutes, task });
export const timerPause = () => invoke<TimerSnapshot>("timer_pause");
export const timerResume = () => invoke<TimerSnapshot>("timer_resume");
export const timerStop = () => invoke<TimerSnapshot>("timer_stop");
export const timerSkip = () => invoke<TimerSnapshot>("timer_skip");
/** Writes a completed line (may open the vault picker), then returns to Setup. */
export const logSession = () => invoke<TimerSnapshot>("log_session");
/** Opens the vault picker; resolves to the chosen path, or null if cancelled. */
export const chooseVault = () => invoke<string | null>("choose_vault");

/** Rust's error string when the vault picker is cancelled. */
export const NO_VAULT_ERROR = "no vault chosen";

const TIMER_EVENTS = ["timer://tick", "timer://complete", "timer://state"] as const;

/** Subscribes to every timer event. Resolves once all listeners are attached. */
export async function onTimer(cb: (snap: TimerSnapshot) => void): Promise<UnlistenFn> {
  const unlistens = await Promise.all(
    TIMER_EVENTS.map((name) => listen<TimerSnapshot>(name, (e) => cb(e.payload))),
  );
  return () => unlistens.forEach((u) => u());
}

/** Same rounding as Rust's `format_mmss`: whole seconds, rounded up. */
export function formatMmss(ms: number): string {
  const secs = Math.ceil(Math.max(0, ms) / 1000);
  const mm = String(Math.floor(secs / 60)).padStart(2, "0");
  const ss = String(secs % 60).padStart(2, "0");
  return `${mm}:${ss}`;
}

/** Fires only when a session reaches 00:00, never on hydration. */
export function onComplete(cb: (snap: TimerSnapshot) => void): Promise<UnlistenFn> {
  return listen<TimerSnapshot>("timer://complete", (e) => cb(e.payload));
}
