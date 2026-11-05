import { useMemo } from "react";
import {
  BASE,
  FACES,
  PALETTE,
  SPRITE_COLS,
  SPRITE_ROWS,
  type Face,
} from "../sprite/avocado";

const SCALE = 8;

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

export function Avocado({ face }: { face: Face }) {
  const runs = useMemo(() => {
    const frame = FACES[face];
    return toRuns(BASE.map((row, i) => frame[i] ?? row));
  }, [face]);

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
