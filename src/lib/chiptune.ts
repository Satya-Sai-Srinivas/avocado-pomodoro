/** Web Audio alarm: a short square-wave arpeggio, played twice. */

const NOTES_HZ = [523.25, 659.25, 783.99, 1046.5, 783.99, 1046.5]; // C5 E5 G5 C6 G5 C6
const NOTE_S = 0.11;
const GAIN = 0.15;
const ATTACK_S = 0.005;
const RELEASE_S = 0.02;
const PHRASE_GAP_S = 0.2;
const REPEATS = 2;

let ctx: AudioContext | null = null;

/**
 * Creates or resumes the AudioContext. Call synchronously inside a user
 * gesture (the START click / Enter): WebKit keeps audio locked until then.
 */
export function unlockAudio(): void {
  try {
    ctx ??= new AudioContext();
    if (ctx.state === "suspended") void ctx.resume();
  } catch (err) {
    console.warn("audio unavailable:", err);
  }
}

/** Plays the alarm. Silent if audio was never unlocked. */
export function playAlarm(): void {
  if (!ctx) return;
  const ac = ctx;
  void ac.resume().catch(() => {});

  const out = ac.createGain();
  out.gain.value = GAIN;
  out.connect(ac.destination);

  const phraseS = NOTES_HZ.length * NOTE_S + PHRASE_GAP_S;
  const t0 = ac.currentTime + 0.05;

  for (let r = 0; r < REPEATS; r++) {
    NOTES_HZ.forEach((hz, i) => {
      const start = t0 + r * phraseS + i * NOTE_S;
      const end = start + NOTE_S;

      const osc = ac.createOscillator();
      osc.type = "square";
      osc.frequency.value = hz;

      // Per-note envelope so edges ramp instead of clicking.
      const env = ac.createGain();
      env.gain.setValueAtTime(0, start);
      env.gain.linearRampToValueAtTime(1, start + ATTACK_S);
      env.gain.setValueAtTime(1, end - RELEASE_S);
      env.gain.linearRampToValueAtTime(0, end);

      osc.connect(env).connect(out);
      osc.start(start);
      osc.stop(end + 0.01);
    });
  }

  const totalMs = (0.05 + REPEATS * phraseS + 0.1) * 1000;
  window.setTimeout(() => out.disconnect(), totalMs);
}
