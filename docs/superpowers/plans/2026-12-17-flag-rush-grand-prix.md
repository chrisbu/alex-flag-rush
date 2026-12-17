# Flag Rush — Grand Prix Race Mode Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add a selectable 3-lap race on the hand-designed "Harbour Ring" circuit, with a grid start, laps, positions, bots that race and sometimes explode, and a results screen.

**Architecture:**
- A new Rust `Race` simulation sits beside `Game` and shares the car drive, physics wrapper, stats, RNG and collision rules.
- The track is a closed spline in `track.rs`. Rust samples it for colliders, progress and bot lines, then exports the samples to TS, which builds meshes from them.
- TS gets a mode toggle, a race scene, a race HUD and a results screen. Cars, effects, skids, sound and speed lines are reused.

**Tech Stack:** Rust 2024, rapier3d 0.36.1, wasm-bindgen; TypeScript, three 0.187, Web Audio, vitest.

**Spec:** `docs/superpowers/specs/2026-12-17-flag-rush-grand-prix-design.md` (phase-1 spec `…racing-game-design.md` for shared rules).

## Global Constraints
- **Flag mode is behaviourally unchanged.** All existing tests stay green, and the same seed gives the same map and colliders.
- **Track:**
  - the lap is 1.8–2.2 km, clockwise, in the sketch order;
  - the open half is about 14 m wide with 10–14 m runoff;
  - the street half is about 11 m wide with runoff 0;
  - the minimum centreline radius is ≥ 13 m.
- **Race rules:**
  - 3 laps;
  - 8 checkpoints, with checkpoint 0 at the start line;
  - a 3 s countdown, with inputs ignored until GO;
  - on grass, speed is capped at 0.5 × top speed and anything above bleeds off at 20 m/s².
- **Shared collision rules:** `EXPLODE_SPEED` 16, `WRECK_TIME` 2, `INVULN_TIME` 1.5, `WALL_SPEED_KEEP` 0.6, ram spin as in flag mode.
- **Grid:** 6 slots, 2-wide stagger, 8 m apart, behind the line; the player's slot is random.
- **Performance:** ≤ 400 draw calls in race mode.
- **Original designs only:** no real-world brand names or logos on the track.

## Review Focus
1. **Driving the wrong way round:** reversing over the line must not count a lap or a checkpoint. Task 4 test.
2. **Respawn overlap:** a bot wrecked next to other cars must not respawn inside one. Task 4 test.
3. **Bots driving round:** over 5 seeds, every bot completes 3 laps within 6 minutes of race time, never gets permanently stuck, and averages < 1 explosion per bot per lap. Task 5 test.
4. **Play Again after a race:** the race scene, HUD and audio are disposed, and the mode is remembered. Task 7, Step 4 check.
5. **Leaving the track at the hairpin:** a car that goes off at the hairpin can rejoin; barriers have no gaps to escape through, and the grass cap applies. Task 2 tests (closed barriers) and Task 4 grass test.

---

### Task 1: Physics takes a static shape list

**Files:** `crates/game/src/physics.rs`, `crates/game/src/map.rs`, `crates/game/src/game.rs`

**Interfaces:**
- Produces:
  - `pub enum Static { Box { center: V2, half: V2, yaw: f32, height: f32 }, Cylinder { center: V2, radius: f32, height: f32 } }`
  - `Physics::new(statics: &[Static])`
  - `Map::statics(&self) -> Vec<Static>` (buildings, walls, trees, in that order)
- Every static is tagged `Building`.

- [ ] **Step 1: Write a failing test.** `physics.rs` `rotated_box_blocks_car`: build a world with a single `Static::Box` at yaw 0.785, drive a car into it at 20 m/s, and expect a `{Car(0), Building}` contact while the car stays outside the box.
- [ ] **Step 2: Run `cargo test -p game --lib`.** Expected: compile failure.
- [ ] **Step 3: Implement**, and update the callers to `Physics::new(&map.statics())`.
- [ ] **Step 4: Verify.** Run `cargo test -p game --lib`; expected all pass.
- [ ] **Step 5: Commit.**

### Task 2: Harbour Ring track geometry

**Files:** `crates/game/src/track.rs` (new), `crates/game/src/lib.rs` (mod)

**Interfaces:**
- Types:
  - `pub struct TrackSample { pub pos: V2, pub dir: V2, pub half_width: f32, pub runoff: f32, pub s: f32, pub street: bool }`
  - `pub struct Track { pub samples: Vec<TrackSample>, pub length: f32, pub barriers: [Vec<V2>; 2], pub buildings: Vec<Static>, pub tunnel: (f32, f32), pub checkpoints: [f32; 8], pub grid: [(V2, f32); 6] }`
  - `barriers` is ordered [left, right]; each `grid` entry is (pos, yaw).
- Functions:
  - `Track::harbour_ring() -> Track`
  - `Track::project(&self, p: V2, hint: usize) -> (usize, f32, f32)`, returning (index, s, lateral, + = right of travel)
  - `Track::point_at(&self, s: f32) -> (V2, V2)`
  - `Track::curvature_at(&self, s: f32) -> f32`
  - `Track::statics(&self) -> Vec<Static>`: barrier segments as thin boxes (0.6 m thick, 1.2 m high), plus buildings
  - `Track::on_track(&self, i: usize, lateral: f32) -> bool`
- Constants: `SAMPLE_STEP = 2.0`.

- [ ] **Step 1: Write failing tests in `track.rs`.**
  - `lap_length_in_range`: length is within 1800..2200.
  - `is_clockwise`: the shoelace signed area of the centreline is < 0 in x/z.
  - `min_radius`: 1/curvature ≥ 13 at every sample, evaluated over a 3-sample window.
  - `street_half_narrow_open_half_wide`: street samples have half_width ≈ 5.5 and runoff 0; open samples have half_width ≈ 7 and runoff ≥ 10.
  - `project_roundtrip`: for every 10th sample, `project(point_at(s) + right*2)` gives that s ± 2 and lateral ≈ 2.
  - `barriers_clear_of_track`: every barrier vertex is ≥ half_width + runoff − 0.5 from the nearest centreline sample, and never closer than half_width + 0.3.
  - `barriers_closed`: consecutive barrier vertices are ≤ 4 m apart, including last to first.
  - `buildings_off_track`: no building box contains a point within half_width + 0.5 of any centreline sample.
  - `grid_behind_line_on_track`: all 6 grid slots have s in (length − 60, length), project on-track, and are ≥ 7 m apart.
  - `checkpoints_ordered`: 8 strictly increasing values in [0, length), with the first at 0.
  - `tunnel_in_street_half`: every sample in the tunnel range is a street sample.
- [ ] **Step 2: Run `cargo test -p game --lib track`.** Expected: compile failure.
- [ ] **Step 3: Implement.**
  - Closed centripetal Catmull-Rom through about 24–30 hand-placed control points `(x, z, half_width, runoff, street)`, following the spec sketch.
  - Resample by arc length at `SAMPLE_STEP`.
  - Barriers: offset each sample by ±(half_width + runoff) along the right normal. Then remove self-overlap on the inside of tight bends: drop vertices closer to the centreline than the offset, and keep the rest in order.
  - Street buildings: boxes 8–16 m deep, set 1 m behind the outer barriers of street samples, every ~14 m, aligned to the sample's `dir`.
  - Tunnel: about 120 m of street section.
  - Iterate on the points until all the tests pass.
- [ ] **Step 4: Verify.** Run `cargo test -p game --lib`; expected all pass.
- [ ] **Step 5: Look at the layout.** Write a top-down SVG via `cargo test -- --ignored dump_svg` (an ignored test that writes to the scratchpad), and check that it reads as the sketch.
- [ ] **Step 6: Commit.**

### Task 3: Shared collision rules

**Files:** `crates/game/src/collide.rs` (new), `crates/game/src/game.rs`

**Interfaces:**
- `pub struct Crash` (car-level state: body, pre_vel, pre_speed, invuln, spin, wreck).
- `pub fn hit_static(...)` and `pub fn player_contact(...)`, which return the events to push.
- The constants move here; `game.rs` re-exports them.

- [ ] **Step 1: Refactor.** Move `hit_building`, `player_contact` and their constants into free functions over the cars slice, physics and rng. `game.rs` calls them. No behaviour change.
- [ ] **Step 2: Verify.** Run `cargo test -p game --lib`; expected all 67+ pass unchanged.
- [ ] **Step 3: Commit.**

### Task 4: Race simulation

**Files:** `crates/game/src/race.rs` (new)

**Interfaces:**
- `Race::new(player: Stats, grid_seed: u32) -> Race`
- `step(dt, input_bits)`
- `car_transforms()` (stride 12, as `Game`)
- `drain_events()`
- `positions() -> Vec<usize>`
- `laps() -> Vec<u32>` (completed laps)
- `lap_time()` (player)
- `best_lap()` (player, `f32::INFINITY` if none)
- `countdown()`
- `next_corner() -> V2`
- `track()`
- `top_speeds()`
- `car_stats()`
- `is_over()`

**Events** (added to `game::Event`, serde tag `type`):
- `Countdown { n: u32 }`
- `LapCompleted { car: usize, lap: u32, time: f32 }`
- `RaceFinished { order: Vec<usize>, player_time: f32, best_lap: f32 }`

Also uses the existing `CarHit`, `PlayerBump`, `BotExploded` and `BotRespawned`.

- [ ] **Step 1: Write failing tests.** Tests use `place_car`/`freeze_bots` cfg(test) helpers, as in `game.rs`.
  - `countdown_blocks_input`: with full throttle for 2.9 s the player hasn't moved more than 0.5 m. `Countdown` 3, 2, 1, 0 are emitted at 0, 1, 2 and 3 s.
  - `player_slot_varies_with_seed`: over seeds 0..20 the player starts in at least 3 different grid slots.
  - `full_lap_counts`: teleport the player through the checkpoints in order, then over the line, and get `LapCompleted { car: 0, lap: 1 }`.
  - `skipping_checkpoint_does_not_count`: going over the line with one checkpoint missed gives no lap.
  - `reverse_over_line_does_not_count`: driving backwards over the line and back again gives no lap.
  - `grass_caps_speed`: a player placed off-track at full speed drops to ≤ 0.5 × top + 1 within 2 s.
  - `bot_wall_explodes_and_respawns_at_checkpoint`: a bot driven into a street barrier at 25 m/s gives `BotExploded`. After 2.1 s it gives `BotRespawned`, and the bot is on-track near its last checkpoint s.
  - `respawn_avoids_cars`: park cars around the checkpoint point; the respawned bot is ≥ 6 m from all of them.
  - `finish_after_three_laps`: three teleported laps give `RaceFinished` with the player in `order`, and `is_over`.
  - `positions_rank_by_progress`: with cars placed at different laps and s values, `positions()` is in the expected order.
- [ ] **Step 2: Run `cargo test -p game --lib race`.** Expected: compile failure.
- [ ] **Step 3: Implement.**
  - Progress is tracked per car via `project` with a hint.
  - A checkpoint is "crossed" when the previous s is < cp ≤ the current s, moving forward with |Δs| < 50. The finish line uses wraparound.
  - The grass bleed applies after `drive`.
  - Bots use the stub `RaceBrain` until Task 5. For now it holds throttle at 0.6 and steers to the lookahead point.
- [ ] **Step 4: Verify.** Run `cargo test -p game --lib`; expected all pass.
- [ ] **Step 5: Commit.**

### Task 5: Race bots

**Files:** `crates/game/src/racebot.rs` (new), `crates/game/src/race.rs`

**Interfaces:**
- `RaceBrain::new(rng: &mut Rng) -> RaceBrain`, holding a per-bot `bravery` in 0.9..1.08 and a lateral line phase.
- `think(&mut self, me: CarView, track: &Track, hint: usize, others: &[V2], dt) -> DriveInput`

- [ ] **Step 1: Write failing tests** in `race.rs`, as full sims at a fixed dt:
  - `bots_finish_races`: for seeds 0..5, bots only (player frozen at the grid), run until every bot completes 3 laps or 360 s pass. Every bot finishes. Total explosions / (5 bots × 3 laps) is < 1.0.
  - `bots_not_stuck`: in the same sims, no bot's s stays unchanged (±5 m) for more than 8 s outside a wreck.
  - `scripted_player_competitive`: a test driver drives the player with `RaceBrain` at bravery 1.0 and 5/5/5 stats. Over seeds 0..5 it finishes in the top 3 in at least 3 races.
- [ ] **Step 2: Run the tests.** Expected: FAIL (the stub brain crawls or crashes).
- [ ] **Step 3: Implement the brain as the spec describes.**
  - Pure pursuit with `LOOKAHEAD = 8 + 0.35·v`, toward the centreline plus a lateral offset.
  - The offset is ±2 m, varying slowly (sin of s/150 + phase), clamped to half_width − 2.
  - Target speed is the minimum `v_max(κ)·bravery` over the stopping window. Brake when over target.
  - Overtake shift: +3 m lateral when a car is within 6 m ahead in a ±15° cone.
  - Unstick: reverse after 1.5 s stuck.
  - Tune the constants until the tests pass. Ledger the final values.
- [ ] **Step 4: Verify.** Run `cargo test -p game --lib`; expected all pass. Ledger the measured explosion rate.
- [ ] **Step 5: Commit.**

### Task 6: wasm RaceHandle

**Files:** `crates/game/src/lib.rs`

**Interfaces:** `#[wasm_bindgen] pub struct RaceHandle(Race)`, with:
- `new(grid_seed: u32, speed: u8, cornering: u8, grip: u8) -> Result<RaceHandle, JsError>`
- `step`, `transforms`, `body_kinds`, `top_speeds`, `drain_events`
- `track_samples()`: 6 floats per sample — x, z, dirx, dirz, half_width, runoff
- `street_flags() -> Vec<u8>`
- `barriers()`: two polylines, as [nLeft, xs…, zs…] flattened as `[n, x0, z0, x1, z1, …]` per side
- `buildings()`: 6 floats each — cx, cz, hx, hz, yaw, height
- `tunnel()`: [s0, s1]
- `track_length()`
- `grid()`: x, z, yaw × 6
- `positions() -> Vec<u32>`, `laps() -> Vec<u32>`
- `lap_time()`, `best_lap()`, `countdown()`, `next_corner()`: [x, z]
- `is_over()`

- [ ] **Step 1: Write a failing test.** `race_handle_smoke`: construct it, step 1 s, and check that transforms have length 72 and track_samples a length that is a multiple of 6.
- [ ] **Step 2: Implement.**
- [ ] **Step 3: Verify.** Run `cargo test -p game --lib && cd web && npm run wasm`; expected pass, and `web/src/wasm/game.d.ts` contains `RaceHandle`.
- [ ] **Step 4: Commit.**

### Task 7: Mode choice, race HUD, results, wiring

**Files:**
- Modify: `web/src/menu.ts`, `web/src/main.ts`, `web/src/audio.ts` (countdown beeps), `web/src/style.css`
- Create: `web/src/raceHud.ts`, `web/src/raceHud.test.ts`

**Interfaces:**
- `type Mode = "flags" | "race"`
- `showStart(onStart: (seed, stats, mode) => void, initial?: { seed; stats; mode }, onStats?)`
- `showRaceEnd(order: number[], names: string[], playerTime: number, bestLap: number, onAgain)`
- pure `formatTime(s: number): string` ("1:05.32"; "--:--.--" for Infinity)
- pure `ordinal(pos: number, total: number): string` ("P3/6")
- `createRaceHud(names)` with `update(countdown, lap, laps, lapTime, bestLap, posIndex, total, cornerBearing)`, `remove()`, `setMuted()`
- `MatchSound.beep(go: boolean)`

- [ ] **Step 1: Write failing tests.**
  - `formatTime(65.321)` gives "1:05.32"; `formatTime(Infinity)` gives "--:--.--".
  - `ordinal(0, 6)` gives "P1/6".
  - `menu.test`: `rebalance` is unchanged (existing tests).
- [ ] **Step 2: Implement.**
  - **Menu:** a mode toggle (two pill buttons, FLAG RUSH and GRAND PRIX, with the selected one highlighted). The seed row is hidden in race mode.
  - **`main.ts`:** `Match` gains a `mode` and a `sim` interface covering what both handles provide. `start()` branches the scene (`createWorld` for flags, `createRaceWorld` stubbed to a flat grey ribbon until Task 8), the HUD and the end-of-race handling.
  - **Events:** `Countdown` → `beep`; `LapCompleted` for car 0 → `ding`; `RaceFinished` → `showRaceEnd`.
  - **Mode memory:** `last` stores the mode.
- [ ] **Step 3: Verify.** Run `npm test && npm run build`; expected exit 0.
- [ ] **Step 4: Headless check** with a temporary hook. Choose GRAND PRIX and start:
  - the countdown shows, and the car doesn't move before GO;
  - after GO it drives;
  - force the finish by teleporting through the checkpoints with a test-only wasm method — or, if none, by a 3-lap run with the RaceBrain driving the player via a debug flag. Not committed.
  - Then: the results show, Play Again returns to the start with GRAND PRIX selected, and restarting 3 times keeps `renderer.info.memory` flat.
- [ ] **Step 5: Commit.**

### Task 8: Race scene

**Files:** `web/src/raceScene.ts` (new), `web/src/raceScene.test.ts`

**Interfaces:**
- `createRaceWorld(scene, race: RaceHandle, models)`, returning the same shape as `createWorld`: `cars`, `update`, `blink`, `dispose`.
- Pure `kerbRuns(curvatures: number[], threshold: number): [number, number][]`, which gives index runs to kerb.
- Pure `ribbon(samples: Float32Array, widthIndex: number, offset: number): Float32Array`, which gives triangle-strip positions.

- [ ] **Step 1: Write failing tests.**
  - `kerbRuns([0,.1,.1,0,.1], .05)` gives `[[1,2],[4,4]]`.
  - `ribbon` of two samples gives 4 vertices at ±half_width.
- [ ] **Step 2: Implement the scene** from the spec's list:
  - asphalt ribbon, kerbs, grass, harbour water plane with toon boats;
  - barriers: rails in the open half, walls with coloured panels in the street half;
  - street buildings using `buildingStyle`;
  - tunnel roof and walls with a darker interior;
  - chequered start line, gantry and grid boxes, grandstands.
  - Shared sky, sun, cars and blinking come from `render.ts` helpers, extracted as needed.
- [ ] **Step 3: Verify.** `npm test && npm run build` exits 0.
- [ ] **Step 4: Headless screenshots:**
  - the grid at the countdown;
  - the fast right-hander;
  - the tunnel interior;
  - the hairpin;
  - a top-down overview.

  Draw calls must be ≤ 400.
- [ ] **Step 5: Commit.**

### Task 9: Full race pass

- [ ] **Step 1: Headless full race.** Run with the RaceBrain driving the player via a temporary hook, taking screenshots each lap. Check that:
  - the positions on the HUD change;
  - bots explode mostly in the street half;
  - the results are correct.
- [ ] **Step 2: Fix what's off,** then run `cargo test -p game --lib && cd web && npm test && npm run build`. Expected: all pass, and `grep -rn "__m" web/src` is empty.
- [ ] **Step 3: Commit.**
