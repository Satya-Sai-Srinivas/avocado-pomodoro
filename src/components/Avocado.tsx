import { useEffect, useMemo, useState } from "react";
import {
  BASE,
  FACES,
  PALETTE,
  SPRITE_COLS,
  SPRITE_ROWS,
  type Face,
} from "../sprite/avocado";

const SCALE = 8;
const BLINK_MS = 120;
const BLINK_MIN_GAP_MS = 4000;
const BLINK_MAX_GAP_MS = 6000;

type Run = { x: number; y: number; w: number; fill: string };

/** Merge horizontal runs of the same colour into one rect each. */
function toRuns(rows: readonly string[]): Run[] {
  const runs: Run[] = [];
  rows.forEach((row, y) => {
    let x = 0;
    while (x < row.length) {
      const ch = row[x];
      let end = x + 1;
      while (end < row.length && row[end] === ch) end++;
      const fill = PALETTE[ch];
      if (fill) runs.push({ x, y, w: end - x, fill });
      x = end;
    }
  });
  return runs;
}

/** Blinks at a random 4–6 s interval, only while the face is normal. */
function useBlink(enabled: boolean): boolean {
  const [blinking, setBlinking] = useState(false);

  useEffect(() => {
    if (!enabled) return;
    let timer: number | undefined;
    const schedule = () => {
      const gap = BLINK_MIN_GAP_MS + Math.random() * (BLINK_MAX_GAP_MS - BLINK_MIN_GAP_MS);
      timer = window.setTimeout(() => {
        setBlinking(true);
        timer = window.setTimeout(() => {
          setBlinking(false);
          schedule();
        }, BLINK_MS);
      }, gap);
    };
    schedule();
    return () => {
      window.clearTimeout(timer);
      setBlinking(false);
    };
  }, [enabled]);

  return enabled && blinking;
}

export function Avocado({ face }: { face: Face }) {
  const shown: Face = useBlink(face === "normal") ? "blink" : face;
  const runs = useMemo(() => {
    const frame = FACES[shown];
    return toRuns(BASE.map((row, i) => frame[i] ?? row));
  }, [shown]);

  return (
    <svg
      className="avocado"
      width={SPRITE_COLS * SCALE}
      height={SPRITE_ROWS * SCALE}
      viewBox={`0 0 ${SPRITE_COLS} ${SPRITE_ROWS}`}
      shapeRendering="crispEdges"
      aria-hidden="true"
    >
      {runs.map((r) => (
        <rect key={`${r.x},${r.y}`} x={r.x} y={r.y} width={r.w} height={1} fill={r.fill} />
      ))}
    </svg>
  );
}
