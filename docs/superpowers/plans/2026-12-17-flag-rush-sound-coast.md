# Flag Rush — Sound and Coasting Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add drag-like coasting and synthesised game sounds.

**Architecture:**
- Rust changes the coast deceleration and emits a player-bump event.
- A TS `audio.ts` module synthesises the engine, skid, bash, boom and ding with Web Audio, driven
  by per-frame car data and sim events.

**Tech Stack:** Rust/rapier3d, wasm-bindgen; TypeScript, Web Audio API, vitest.

**Spec:** `docs/superpowers/specs/2026-12-17-flag-rush-sound-coast-design.md`

## Global Constraints
- **Coasting:** `COAST_BASE` 4.6 m/s² and `COAST_PER_SPEED` 0.15 /s.
- **Sound:**
  - No sound files.
  - Only the player's engine plays.
  - M toggles mute.
  - The `AudioContext` is created or resumed on the START click.

## Review Focus
1. **Play Again repeated:** engine and skid voices from the old match are stopped, so they don't
   stack. Task 3, Step 4.
2. **Muted when the match starts:** mute persists across matches. Task 3, Step 4.
3. **Many explosions at once:** gain is capped by a compressor on the master bus, so there is no
   clipping blow-out. Task 3.
4. **Background tab:** sound stops when the page is hidden (`visibilitychange` suspends the context).
   Task 3.
5. **Coasting changes bot behaviour:** the bot scoring tests still pass. Task 1.

---

### Task 1: Drag-like coasting and the PlayerBump event (Rust)

**Files:** `crates/game/src/car.rs`, `crates/game/src/game.rs`

**Interfaces:**
- Produces `Event::PlayerBump { impact: f32 }`, serialised as `{"type":"PlayerBump","impact":…}`.

- [ ] **Step 1: Write failing tests.**
  - `car.rs` `coast_is_drag_like`: from 45 m/s with throttle 0:
    - speed at 2.5 s is within 18..26;
    - speed at 4 s is > 2;
    - speed at 7 s is < 0.5.
  - `game.rs` `player_bump_on_building`: reuse the wall setup from `player_bounces_off_building`.
    A `PlayerBump` with impact > 5 is emitted.
  - `game.rs` `player_bump_on_bot`: reuse the ram setup. A `PlayerBump` is emitted along with
    `CarHit`.
- [ ] **Step 2: Run `cargo test -p game --lib`.** Expected: FAIL.
- [ ] **Step 3: Implement.**
  - Coast: `v_f -= sign * min((COAST_BASE + COAST_PER_SPEED*|v|)*dt, |v|)`.
  - Bump in `hit_building(0)`: impact = `|pre_vel − new horizontal vel|`.
  - Bump in `player_contact` before the closing-speed early return: impact =
    `|pre_vel0 − pre_vel_bot|`.
- [ ] **Step 4: Verify.** Run `cargo test -p game --lib`; expected all pass, including
  `bots_score_in_real_match`.
- [ ] **Step 5: Commit.**

### Task 2: Pure audio helpers

**Files:** `web/src/sound.ts`, `web/src/sound.test.ts`

**Interfaces:**
- `engineNote(speed: number, topSpeed: number, throttle: number): { freq: number; gain: number }`
- `bashGain(impact: number): number`, 0..1
- `distanceGain(d: number): number`, 0..1

- [ ] **Step 1: Write failing tests.**
  - `engineNote(0, 50, 0).freq` is about 55.
  - The note rises within a gear.
  - The note drops across a shift: freq at 0.199·top > freq at 0.201·top.
  - The note stays ≤ 220 at top speed.
  - Throttle 1 has a higher gain than throttle 0 at the same speed.
  - `bashGain(1)` is 0; `bashGain(30)` is 1; `bashGain(10)` is strictly between.
  - `distanceGain(0)` is 1; `distanceGain(250)` is 0; it is monotonic.
- [ ] **Step 2: Run `npm test`.** Expected: FAIL.
- [ ] **Step 3: Implement.**
  - Gears are 5 equal speed bands.
  - `rpm = 0.35 + 0.65 * within-band fraction`.
  - `freq = 55 + rpm * 165 * (0.6 + 0.4 * gearIndex/4)`, capped at 220.
  - `gain = 0.25 + 0.35*throttle⁺ + 0.2*speedFrac`.
  - `bashGain = clamp((impact-2)/20)`.
  - `distanceGain = (1 - d/250)²`, clamped.
- [ ] **Step 4: Verify.** Run `npm test`; expected PASS.
- [ ] **Step 5: Commit.**

### Task 3: Web Audio voices and wiring

**Files:** `web/src/audio.ts`, `web/src/main.ts`, `web/src/hud.ts` (mute indicator)

**Interfaces:**
- `createAudio(): { unlock(): void; startMatch(): MatchSound; toggleMute(): boolean; muted: boolean }`
- `MatchSound = { update(speed, topSpeed, throttle, skid): void; bash(impact): void;
  boom(distance): void; ding(): void; stop(): void }`

- [ ] **Step 1: Implement the voices.**
  - **Master chain:** master gain → `DynamicsCompressor` → destination.
  - **Engine:** a sawtooth plus a square an octave down, through a lowpass (cutoff about
    4×freq), into a gain. `setTargetAtTime` smooths the changes.
  - **Skid:** looped white noise through a bandpass at 2.5 kHz, plus a triangle at 950 Hz with a
    7 Hz vibrato. Gain = skid × 0.35.
  - **Bash:** a 60 Hz sine thump with fast decay, plus a noise burst through a highpass at
    1.5 kHz for the clang. Gain = `bashGain`.
  - **Boom:** a noise burst through a lowpass sweeping 1200 → 80 Hz over 1.2 s, plus a sine
    falling 90 → 30 Hz. Gain = `distanceGain`.
  - **Ding:** two sines, 1320 Hz then 1760 Hz, each 0.12 s.
  - **Context control:** `visibilitychange` suspends or resumes the context.
- [ ] **Step 2: Wire into `main.ts`.**
  - Unlock on the START click.
  - Start a match sound in `start()`; stop it in `disposeMatch` and in `finish`.
  - Each frame, update with player speed, top speed, applied throttle and `skidIntensity`.
  - Events: `PlayerBump` → `bash`; `BotExploded` → `boom(distance to player)`;
    `FlagCollected` by car 0 → `ding`.
  - The M key toggles mute, and the HUD shows "🔇" when muted.
- [ ] **Step 3: Verify.** Run `npm test && npm run build`; expected exit 0.
- [ ] **Step 4: Headless check.** Use a temporary hook to read `audio.ctx.state` after START
  (expect "running"). Then press M (expect muted, master gain 0). Restart 3 times; the count of
  live engine oscillators stays at 2.
- [ ] **Step 5: Commit.**
