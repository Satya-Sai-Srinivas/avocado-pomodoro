import { useEffect, useMemo, useRef, useState } from "react";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { Avocado } from "./components/Avocado";
import { Pit, type PitActions } from "./components/Pit";
import { playAlarm } from "./lib/chiptune";
import {
  getState,
  logSession,
  onComplete,
  onTimer,
  timerPause,
  timerResume,
  timerSkip,
  timerStart,
  timerStop,
  type TimerSnapshot,
} from "./lib/ipc";

const LOGGED_FLASH_MS = 1500;

/** Commands' results arrive as `timer://state` events, which Rust emits in order
 * with ticks, so return values are ignored and only errors are surfaced. */
function fire(p: Promise<unknown>) {
  p.catch((err) => console.warn("timer command rejected:", err));
}

/** Rust moves to Setup as soon as LOG succeeds; this overlay shows `LOGGED ✓`
 * meanwhile. "logging" covers the gap between the Setup event and the command
 * resolving, so Setup never flickers in first. */
type LogFlash = "none" | "logging" | "logged";

export default function App() {
  const [snap, setSnap] = useState<TimerSnapshot | null>(null);
  const [flash, setFlash] = useState<LogFlash>("none");
  const flashTimer = useRef<number | undefined>(undefined);

  useEffect(() => {
    let cancelled = false;
    let gotEvent = false;
    let unlisten: UnlistenFn | undefined;

    // Subscribe first, then hydrate, so nothing is missed in between. If an
    // event lands before get_state resolves, it is newer, so keep it.
    onTimer((s) => {
      gotEvent = true;
      if (!cancelled) setSnap(s);
    })
      .then(async (u) => {
        if (cancelled) return u();
        unlisten = u;
        const s = await getState();
        if (!cancelled && !gotEvent) setSnap(s);
      })
      .catch((err) => console.error("timer hydration failed:", err));

    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);

  // The alarm is tied to the event, not the phase, so reloading while
  // Completed doesn't replay it.
  useEffect(() => {
    let unlisten: UnlistenFn | undefined;
    let cancelled = false;
    onComplete(() => playAlarm())
      .then((u) => (cancelled ? u() : (unlisten = u)))
      .catch((err) => console.error("alarm listener failed:", err));
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);

  useEffect(() => () => window.clearTimeout(flashTimer.current), []);

  const actions = useMemo<PitActions>(
    () => ({
      start: (minutes, task) => fire(timerStart(minutes, task)),
      pause: () => fire(timerPause()),
      resume: () => fire(timerResume()),
      stop: () => fire(timerStop()),
      skip: () => fire(timerSkip()),
      log: async () => {
        setFlash("logging");
        try {
          await logSession();
        } catch (err) {
          setFlash("none");
          throw err;
        }
        setFlash("logged");
        window.clearTimeout(flashTimer.current);
        flashTimer.current = window.setTimeout(() => setFlash("none"), LOGGED_FLASH_MS);
      },
    }),
    [],
  );

  const showLogged = flash === "logged" || (flash === "logging" && snap?.phase === "setup");
  const happy = showLogged || snap?.phase === "completed";

  return (
    <div className="widget">
      <Avocado face={happy ? "happy" : "normal"} />
      {/* Only the element carrying the attribute starts a drag in Tauri v2. */}
      <div className="drag-layer" data-tauri-drag-region />
      {snap && <Pit snap={snap} actions={actions} logged={showLogged} />}
    </div>
  );
}
