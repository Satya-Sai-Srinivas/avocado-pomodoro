import { useEffect, useRef, useState, type CSSProperties, type KeyboardEvent } from "react";
import { unlockAudio } from "../lib/chiptune";
import {
  formatMmss,
  MAX_MINUTES,
  MAX_TASK_CHARS,
  MIN_MINUTES,
  NO_VAULT_ERROR,
  type TimerSnapshot,
} from "../lib/ipc";

export interface PitActions {
  start: (minutes: number, task: string) => void;
  pause: () => void;
  resume: () => void;
  stop: () => void;
  skip: () => void;
  /** Rejects with Rust's error string if the picker is cancelled or the write fails. */
  log: () => Promise<void>;
}

interface Props {
  snap: TimerSnapshot;
  actions: PitActions;
}

const CONTROLS_VISIBLE_MS = 3000;
const LOG_ERROR_MS = 2000;

export function Pit({ snap, actions, logged }: Props & { logged: boolean }) {
  const showProgress = snap.phase === "running" || snap.phase === "paused";
  const progress = snap.plannedMs > 0 ? 1 - snap.remainingMs / snap.plannedMs : 0;
  const style = showProgress ? ({ "--p": progress } as CSSProperties) : undefined;

  return (
    <div className={showProgress ? "pit pit--progress" : "pit"} style={style}>
      {/* Keyed by phase so each view mounts fresh, e.g. Setup starts with an empty task. */}
      {logged && <LoggedView key="logged" />}
      {!logged && snap.phase === "setup" && (
        <SetupView key="setup" snap={snap} actions={actions} />
      )}
      {snap.phase === "running" && <RunningView key="running" snap={snap} actions={actions} />}
      {snap.phase === "paused" && <PausedView key="paused" snap={snap} actions={actions} />}
      {!logged && snap.phase === "completed" && (
        <CompletedView key="completed" snap={snap} actions={actions} />
      )}
    </div>
  );
}

function clampMinutes(n: number): number {
  return Math.min(MAX_MINUTES, Math.max(MIN_MINUTES, Math.round(n)));
}

function SetupView({ snap, actions }: Props) {
  const [minutes, setMinutes] = useState(() => clampMinutes(snap.plannedMs / 60_000));
  const [draft, setDraft] = useState<string | null>(null); // non-null while editing
  const [task, setTask] = useState("");

  /** Applies the draft (if any) and returns the effective minutes. */
  const commitDraft = (): number => {
    if (draft === null) return minutes;
    const parsed = parseInt(draft, 10);
    const next = Number.isNaN(parsed) ? minutes : clampMinutes(parsed);
    setMinutes(next);
    setDraft(null);
    return next;
  };

  const start = () => {
    // Must run inside the gesture, or WebKit keeps the alarm muted.
    unlockAudio();
    actions.start(commitDraft(), task);
  };

  const onEnter = (e: KeyboardEvent<HTMLInputElement>) => {
    if (e.key === "Enter") {
      e.preventDefault();
      start();
    } else if (e.key === "Escape" && draft !== null) {
      setDraft(null);
    }
  };

  return (
    <div className="pit-view">
      {draft === null ? (
        <button
          type="button"
          className="pit-minutes"
          title="Click to edit"
          onClick={() => setDraft(String(minutes))}
        >
          {minutes}
        </button>
      ) : (
        <input
          className="pit-minutes pit-minutes-input"
          inputMode="numeric"
          autoFocus
          onFocus={(e) => e.currentTarget.select()}
          value={draft}
          maxLength={3}
          onChange={(e) => setDraft(e.target.value.replace(/\D/g, ""))}
          onBlur={commitDraft}
          onKeyDown={onEnter}
        />
      )}
      <div className="pit-label">MIN</div>
      <input
        className="pit-task-input"
        placeholder="(task)"
        maxLength={MAX_TASK_CHARS}
        spellCheck={false}
        autoComplete="off"
        value={task}
        onChange={(e) => setTask(e.target.value)}
        onKeyDown={onEnter}
      />
      <button type="button" className="pit-btn" onClick={start}>
        ↵ START
      </button>
    </div>
  );
}

function Readout({ snap, dim }: { snap: TimerSnapshot; dim?: boolean }) {
  return (
    <div className={dim ? "pit-readout pit-readout--dim" : "pit-readout"}>
      {snap.task && <div className="pit-task">{snap.task}</div>}
      <div className="pit-time">{formatMmss(snap.remainingMs)}</div>
    </div>
  );
}

function RunningView({ snap, actions }: Props) {
  const [showControls, setShowControls] = useState(false);
  const hideTimer = useRef<number | undefined>(undefined);

  useEffect(() => () => window.clearTimeout(hideTimer.current), []);

  // UI-only timeout for revealing buttons; it has no bearing on timing.
  const reveal = () => {
    setShowControls(true);
    window.clearTimeout(hideTimer.current);
    hideTimer.current = window.setTimeout(() => setShowControls(false), CONTROLS_VISIBLE_MS);
  };

  return (
    <div className="pit-view pit-view--clickable" onClick={reveal}>
      <Readout snap={snap} />
      <div className={showControls ? "pit-controls" : "pit-controls pit-controls--hidden"}>
        <button type="button" className="pit-btn" onClick={stopping(actions.pause)}>
          PAUSE
        </button>
        <button type="button" className="pit-btn" onClick={stopping(actions.stop)}>
          STOP
        </button>
      </div>
    </div>
  );
}

function PausedView({ snap, actions }: Props) {
  return (
    <div className="pit-view">
      <Readout snap={snap} dim />
      <div className="pit-controls">
        <button type="button" className="pit-btn" onClick={actions.resume}>
          RESUME
        </button>
        <button type="button" className="pit-btn" onClick={actions.stop}>
          STOP
        </button>
      </div>
    </div>
  );
}

function CompletedView({ snap, actions }: Props) {
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const errorTimer = useRef<number | undefined>(undefined);

  useEffect(() => () => window.clearTimeout(errorTimer.current), []);

  const log = () => {
    if (pending) return;
    setPending(true);
    setError(null);
    // On success the parent swaps this view for LOGGED ✓.
    actions.log().catch((err) => {
      setPending(false);
      setError(String(err) === NO_VAULT_ERROR ? "NO VAULT" : "LOG FAILED");
      console.warn("log_session failed:", err);
      window.clearTimeout(errorTimer.current);
      errorTimer.current = window.setTimeout(() => setError(null), LOG_ERROR_MS);
    });
  };

  return (
    <div className="pit-view">
      <div className="pit-readout">
        <div className="pit-done">COMPLETED!</div>
        {snap.task && <div className="pit-task">{snap.task}</div>}
      </div>
      {error && <div className="pit-error">{error}</div>}
      <div className="pit-controls">
        <button type="button" className="pit-btn" onClick={log} disabled={pending}>
          LOG
        </button>
        <button type="button" className="pit-btn" onClick={actions.skip} disabled={pending}>
          SKIP
        </button>
      </div>
    </div>
  );
}

function LoggedView() {
  return (
    <div className="pit-view">
      <div className="pit-readout">
        <div className="pit-done">LOGGED ✓</div>
      </div>
    </div>
  );
}

/** Keeps a button click from also re-triggering the pit's reveal handler. */
function stopping(fn: () => void) {
  return (e: { stopPropagation: () => void }) => {
    e.stopPropagation();
    fn();
  };
}
