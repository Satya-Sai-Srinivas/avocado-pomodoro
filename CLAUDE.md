# Avocado Pomodoro

A pixel-art avocado Pomodoro timer that sits on the macOS desktop (MacBook Air M3, 13"). It is frameless, transparent and draggable. Every control lives inside the avocado's brown pit. Finished sessions are appended to an Obsidian vault as Markdown.

Style reference: `reference/` holds 3 screenshots and a description PDF. Match the look and feel, but draw an original sprite. Don't trace the screenshots.

## Rules for Claude

- **Tauri v2 only.** Most Tauri code online is v1 and breaks here.
  - Imports: `invoke` comes from `@tauri-apps/api/core`, `listen` from `@tauri-apps/api/event`, and `getCurrentWindow` from `@tauri-apps/api/window`.
  - Permissions live in `src-tauri/capabilities/*.json`.
  - Never use `allowlist`, `@tauri-apps/api/tauri`, or v1 `window.__TAURI__` globals.
- **Never run `npm run tauri dev` or `npm run tauri build`.** I run those in my own terminal. Verify your work with:
  - `cargo check --manifest-path src-tauri/Cargo.toml`
  - `cargo test --manifest-path src-tauri/Cargo.toml`
  - `npx tsc --noEmit`
- **Phases:** work one phase at a time. At the end of each phase, stop and list exactly what I should test by hand.
- **Dependencies:** ask before adding anything not listed under Stack.
- **Git:** don't run `git commit`. I commit after each phase.
- **Files:** only `log_session` writes to the vault. Don't touch any other file outside this repo.

## Stack

- **App:** Tauri v2 (Rust) with React 18, TypeScript and Vite, from the `create-tauri-app` React-TS template.
- **Styling:** plain CSS in `src/styles/widget.css`. No Tailwind, because the whole UI is one absolutely positioned 200×280 layout.
- **Rust crates:**
  - `tauri`, with features `tray-icon` and `macos-private-api`
  - `serde`, `serde_json`, `chrono`, and `tokio` (feature `time`)
  - `tauri-plugin-window-state` and `tauri-plugin-dialog`
  - Phase 4 adds `tauri-plugin-global-shortcut` and `tauri-plugin-autostart`.
- **Plugins are driven from Rust,** so no plugin JS packages are needed.
- **Fonts:** VT323 and Silkscreen as `.woff2` in `src/assets/fonts/`. I'll download them myself; fall back to `ui-monospace` if they're missing.

## Architecture

Rust owns the timer and React is only a view. WebKit throttles JS timers when the window is covered, and the menu bar countdown must keep ticking regardless.

```
src-tauri/src/
  lib.rs        builder, plugins, setup (activation policy, tray, ticker task)
  timer.rs      TimerState (Mutex in managed state) + timer commands
  logger.rs     log-line formatting + append + unit tests
  config.rs     settings JSON in app_config_dir(): vault_path, last_minutes, keep_on_top
src/
  App.tsx                 hydrate via get_state, subscribe to events, render by phase
  components/Avocado.tsx  SVG sprite, face frames, blink
  components/Pit.tsx      setup / running / paused / completed views
  sprite/avocado.ts       pixel map + palette
  lib/ipc.ts              typed wrappers for commands and events
  lib/chiptune.ts         Web Audio alarm
  styles/widget.css
```

### Timer engine (`timer.rs`)

- **Phases:** `Setup → Running ⇄ Paused → Completed → Setup`.
- **State fields:** `planned_ms`, `task`, `started_at` (`chrono::Local`, used for the log), `run_started` (`std::time::Instant`) and `accumulated_ms`.
- **Remaining time** = `planned_ms − (accumulated_ms + run_started.elapsed())`. Never decrement a counter.
- **Sleep behavior:** on macOS, `Instant` doesn't advance during system sleep, so closing the lid effectively pauses a session. This is intended.
- **Ticker:** a single tokio task on a 250 ms interval. While the timer is Running, it:
  - emits `timer://tick` only when the displayed second changes;
  - sets the tray title to `MM:SS`;
  - when remaining time reaches 0 or less, switches to Completed and emits `timer://complete`.

  When the timer isn't running, the tray title is cleared.
- **Commands:**
  - Read state: `get_state`
  - Control the timer: `timer_start(minutes, task)`, `timer_pause`, `timer_resume`, `timer_stop`, `timer_skip`
  - Logging: `log_session`, `choose_vault`
- **Payload** for every event and for `get_state`: `{ phase, plannedMs, remainingMs, task }`, using serde's camelCase rename.

### Logging (`logger.rs`)

- **File location:** `<vault>/Pomodoro/pomodoro-log.md`.
  - Create the folder and file if they're missing. A new file starts with `# Pomodoro log\n\n`.
  - Make sure the file ends with a newline before appending.
- **Line format, exactly:** use em dashes, and the time is the session's local start time.
  ```
  - [x] 2026-11-03 14:06 — 25 min planned, 25:00 elapsed — "RAG eval" — completed
  - [ ] 2026-11-03 15:10 — 25 min planned, 07:42 elapsed — "RAG eval" — stopped
  ```
- **Elapsed** is active time excluding pauses, formatted `MM:SS`. The minutes part may exceed 99.
- **Task text:** trim it, turn newlines into spaces, and replace `"` with `'`. An empty task becomes `untitled`.
- **When to write:**
  - LOG writes a completed line.
  - STOP writes a stopped line only if elapsed is at least 60 s.
  - SKIP writes nothing.
- **No vault set yet:** `log_session` opens a folder picker (tauri-plugin-dialog, called from Rust), saves the choice, then writes.
- **Unit tests:** cover completed, stopped, quote escaping, empty task, and more than 99 minutes.

## Window and macOS behavior

- **`tauri.conf.json`:**
  - `app.macOSPrivateApi: true`, which is required for transparency.
  - Window `main`: `width 200`, `height 280`, `decorations false`, `transparent true`, `shadow false`, `resizable false`, `visibleOnAllWorkspaces true`, `alwaysOnTop false`.
- **Cargo feature:** confirm the `tauri` dependency has the `macos-private-api` feature, or transparency silently fails.
- **CSS basics:**
  - `html, body, #root { background: transparent; margin: 0; overflow: hidden; }`
  - `user-select: none`
  - Prevent the default context menu.
- **No Dock icon:** call `app.set_activation_policy(tauri::ActivationPolicy::Accessory)` in setup, macOS only.
- **Tray menu:** with no Dock icon and no close button, the tray menu is the only way to quit. Items:
  - Keep on top (checkbox)
  - Choose Obsidian vault…
  - Launch at login (checkbox, Phase 4)
  - Quit
- **Position:**
  - Persist it with tauri-plugin-window-state, using `StateFlags::POSITION` only.
  - On first launch, place the window bottom-right on the primary monitor with a 24 pt margin.
- **Dragging:**
  - Add a transparent drag-layer `div` with `data-tauri-drag-region` that covers the sprite and sits under the pit. In v2, only the element carrying the attribute starts a drag, not its children.
  - The capability `core:window:allow-start-dragging` is required.
- **Capabilities** (`capabilities/default.json`, window `main`): only `core:default` and `core:window:allow-start-dragging`. Everything else goes through custom commands.

## Design spec

### Sprite

- **Grid and rendering:** an original pixel avocado on a 24×34 grid, defined in `sprite/avocado.ts` as string rows plus a palette map. Render it as one inline SVG of `<rect>`s with `shape-rendering="crispEdges"`, scaled 8× to 192×272 px and centered in the window.
- **Parts, top to bottom:**
  - a two-leaf stem with a tiny white-lilac flower;
  - a rounded body with a dark outline and a two-tone green rind;
  - pale flesh with a few darker speckles;
  - a face in the upper third: square eyes with glints, a small mouth, and pink blush.
- **Face frames** (swap rows to switch):
  - `normal`
  - `blink`: eyes become a 1 px line for 120 ms, at a random 4–6 s interval
  - `happy`: `^ ^` arcs, shown only in Completed

### Palette

These are starting points; I'll refine them with Digital Color Meter.

| Element | Color |
|---|---|
| Outline | `#141A33` |
| Leaf dark | `#2E7D32` |
| Leaf light | `#6CC04A` |
| Rind | `#7DBB3C` |
| Rind light | `#A9D84E` |
| Flesh | `#EEF29A` |
| Flesh speckle | `#D7DC6A` |
| Eye | `#141A33` |
| Eye glint | `#FFFFFF` |
| Blush | `#F07C8C` |
| Pit | `#4A2A1A` |
| Pit fill | `#C9A36B` |
| Text | `#FFF4D6` |
| Muted text | `#B89B80` |

### Pit (HTML layered over the sprite)

- **Shape:** a smooth (not pixelated) circle, 112 px in diameter, centered horizontally, with its center at about 62% of the sprite's height.
- **Fonts:** VT323 for numbers and the countdown, Silkscreen for labels. Use `font-variant-numeric: tabular-nums`.
- **Setup view, top to bottom:**
  - a large duration number (click to edit, range 1–120, defaults to the last used value, which starts at 25);
  - `MIN`;
  - a task input with placeholder `(task)`, a dotted underline, and a 40-character max;
  - `↵ START`.

  Pressing Enter in either field starts the timer.
- **Running view:**
  - The task name in small caps, with an ellipsis if long, above `MM:SS`.
  - Progress is shown with `conic-gradient(var(--fill) calc(var(--p) * 1turn), var(--pit) 0)`, sweeping clockwise from 12 o'clock.
  - Clicking the pit shows PAUSE and STOP for 3 s.
- **Paused view:** the countdown at 50% opacity, with RESUME and STOP.
- **Completed view:**
  - Shows `COMPLETED!`, the task name, and LOG and SKIP buttons.
  - The face switches to happy and the chiptune plays.
  - After LOG, show `LOGGED ✓` for 1.5 s, then return to Setup with the same duration and an empty task.

### Alarm (`chiptune.ts`)

- **Sound:** Web Audio square wave playing C5 E5 G5 C6 G5 C6, about 110 ms per note. Use a gain of about 0.15 with a short release so the notes don't click. Play the phrase twice.
- **Unlocking audio:** create or resume the `AudioContext` inside the START click handler. WebKit blocks audio that a user gesture hasn't unlocked. A session started from the global shortcut before any click may play no sound, which is acceptable.

## Phases

### Phase 1: window and sprite (de-risk first)

**Build:**
- the transparent, frameless, shadowless window, with no Dock icon and visible on all Spaces;
- the tray icon with Keep on top and Quit;
- the sprite with the normal face;
- a static pit showing `25 / MIN`;
- the drag layer and position persistence.

**Done when:**
- there's no rectangle or shadow around the avocado on the wallpaper;
- dragging works from anywhere on the sprite;
- Quit works from the tray;
- relaunching restores the last position, and the very first launch lands bottom-right.

### Phase 2: timer engine and pit UI

**Build:**
- `TimerState`, the ticker, and the timer commands;
- the tray countdown title;
- the Setup, Running and Paused views;
- the conic progress fill;
- hydration from `get_state` on mount.

**Done when:**
- a 1-minute session counts down accurately;
- pause and resume preserve the remaining time;
- the tray title matches the widget;
- reloading the webview (⌘R in dev) restores the live state.

### Phase 3: completion and logging

**Build:**
- the Completed view, the happy face and the chiptune;
- LOG, SKIP and the STOP logging rule;
- `config.rs`, `choose_vault`, `logger.rs` and its unit tests;
- the tray item Choose Obsidian vault….

**Done when:**
- three test sessions (completed, stopped at 2 min, skipped) produce exactly two correctly formatted lines;
- the first LOG with no vault set opens the picker;
- `cargo test` passes.

### Phase 4: polish

**Build:**
- the blink animation;
- a global shortcut, ⌃⌥P, that starts with the last values, pauses, or resumes;
- the Launch at login tray toggle (tauri-plugin-autostart with `MacosLauncher::LaunchAgent`);
- a `src-tauri/Info.plist` with `LSAppNapIsDisabled = true`, so the alarm isn't delayed when the window is covered. It only applies to the built `.app`.

**Done when:**
- with the built `.app` covered by a full-screen window, the alarm fires within 1 s of 00:00;
- the shortcut works from any app;
- the app launches at login.

### Phase 5: optional

- **Breaks:** after LOG or SKIP, offer `BREAK 5`, or 15 after every 4th completed session.
- **Idle auto-pause:** pause after N minutes idle, using `CGEventSourceSecondsSinceLastEventType` from the `core-graphics` crate.
- **Covered-window notification:** a macOS notification on completion when the widget is covered.
