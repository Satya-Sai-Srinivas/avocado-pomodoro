// Avocado sprite: 24 cols x 34 rows, one char per pixel ("." = transparent). Edit the rows directly.
export const SPRITE_COLS = 24;
export const SPRITE_ROWS = 34;

export const PALETTE: Record<string, string> = {
  o: "#141A33", // outline
  g: "#2E7D32", // leaf dark
  G: "#6CC04A", // leaf light
  r: "#7DBB3C", // rind
  R: "#A9D84E", // rind light
  y: "#EEF29A", // flesh
  d: "#D7DC6A", // flesh speckle
  e: "#141A33", // eye
  w: "#FFFFFF", // eye glint
  b: "#F07C8C", // blush
  s: "#6B4A2E", // stem
  f: "#F1ECFA", // flower petal
  F: "#B9A7E3", // flower centre
};

/** Body with no face; face rows (9-12) come from FACES. */
export const BASE: readonly string[] = [
  "...........o............", // 0
  ".....ooo..ofo...ooo.....", // 1
  "....oGGGoofFfoooGGGo....", // 2
  ".....ogGGgofoogGGgo.....", // 3
  "......oogggssgggoo......", // 4
  "........oooooooo........", // 5
  "......oorrrrrrrroo......", // 6
  ".....orrRRRRRRdRrro.....", // 7
  "....orRRyyyyyyyyRRro....", // 8
  "...orRyyyyyyyyyyyyRro...", // 9
  "...orRyyyyyyyyyyyyRro...", // 10
  "..orRyyyyyyyyyyyyyyRro..", // 11
  "..orRyyyyyyyyyyyyyyRro..", // 12
  "..orRyyyyyyyyyyyyydRro..", // 13
  ".orRyyyyyyyyyyyyyyyyRro.", // 14
  ".orRdyyyyyyyyyyyyyyyRro.", // 15
  ".orRyyyyyyyyyyyyyyyyRro.", // 16
  "orRyyyyyyyyyyyyyyyydyRro", // 17
  "orRyyyyyyyyyyyyyyyyyyRro", // 18
  "orRyyyyyyyyyyyyyyyyyyRro", // 19
  "orRyyyyyyyyyyyyyyyyyyRro", // 20
  "orRyyyyyyyyyyyyyyyyyyRro", // 21
  "orRyyyyyyyyyyyyyyyyyyRro", // 22
  "orRdyyyyyyyyyyyyyyyyyRro", // 23
  "orRyyyyyyyyyyyyyyyyyyRro", // 24
  "orRyyyyyyyyyyyyyyyyydRro", // 25
  "orRyyyyyyyyyyyyyyyyyyRro", // 26
  "orRyyyyyyyyyyyyyyyyyyRro", // 27
  "orRyyyyyyyyyyyyyyyyyyRro", // 28
  ".orRyyyyyyyyyyyydyyyRro.", // 29
  ".orrryydyyyyyyyyyyyrrro.", // 30
  "..orrrrrrrrrrrrrrrrrro..", // 31
  "...oorrrrrrrrrrrrrroo...", // 32
  ".....oooooooooooooo.....", // 33
];

export type Face = "normal" | "blink" | "happy";

/** Full replacement rows, keyed by row index. Swapping frames = swapping these rows. */
export const FACES: Record<Face, Readonly<Record<number, string>>> = {
  normal: {
    9: "...orRyweeyyyyweeyRro...",
    10: "...orRyeeeyyyyeeeyRro...",
    11: "..orRyyeeeyyyyeeeyyRro..",
    12: "..orRybbyyyeeyyybbyRro..",
  },
  blink: {
    9: "...orRyyyyyyyyyyyyRro...",
    10: "...orRyyyyyyyyyyyyRro...",
    11: "..orRyyeeeyyyyeeeyyRro..",
    12: "..orRybbyyyeeyyybbyRro..",
  },
  happy: {
    9: "...orRyyyyyyyyyyyyRro...",
    10: "...orRyyeyyyyyyeyyRro...",
    11: "..orRyyeyeyyyyeyeyyRro..",
    12: "..orRybbyyyeeyyybbyRro..",
  },
};
