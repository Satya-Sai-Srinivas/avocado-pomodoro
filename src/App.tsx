import { useEffect, useMemo, useState } from "react";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { Avocado } from "./components/Avocado";
import { Pit, type PitActions } from "./components/Pit";
import {
  getState,
  onTimer,
  timerPause,
  timerResume,
  timerSkip,
  timerStart,
  timerStop,
  type TimerSnapshot,
} from "./lib/ipc";

/** Commands' results arrive as `timer://state` events, which Rust emits in order
 * with ticks, so return values are ignored and only errors are surfaced. */
function fire(p: Promise<unknown>) {
  p.catch((err) => console.warn("timer command rejected:", err));
}

export default function App() {
  const [snap, setSnap] = useState<TimerSnapshot | null>(null);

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

  const actions = useMemo<PitActions>(
    () => ({
      start: (minutes, task) => fire(timerStart(minutes, task)),
      pause: () => fire(timerPause()),
      resume: () => fire(timerResume()),
      stop: () => fire(timerStop()),
      skip: () => fire(timerSkip()),
    }),
    [],
  );

  return (
    <div className="widget">
      <Avocado face="normal" />
      {/* Only the element carrying the attribute starts a drag in Tauri v2. */}
      <div className="drag-layer" data-tauri-drag-region />
      {snap && <Pit snap={snap} actions={actions} />}
    </div>
  );
}
