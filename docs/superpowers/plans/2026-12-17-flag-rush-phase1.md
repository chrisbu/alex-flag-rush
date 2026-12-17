# Flag Rush — Phase 1 ("make it work") Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A playable browser racer with primitive graphics. It has the full rules: a seeded city
grid, arcade cars with stats, 5 bots, 8 flags, a 3-minute timer, collisions and explosions, a
HUD and start/end screens.

**Architecture:**
- A Rust crate (`crates/game`) owns the whole simulation: the `rapier3d` crate for physics,
  plus map generation, bot AI, flags and scoring. It is compiled to wasm with `wasm-pack`.
- A thin TypeScript + Vite + three.js app (`web/`) handles input, draws the scene from flat
  arrays Rust returns each frame, and shows the HUD and menus.

**Tech Stack:** Rust 1.95, rapier3d 0.36.1, wasm-bindgen 0.2.130, serde/serde_json, wasm-pack
0.15; TypeScript, Vite 8, three 0.187, vitest.

**Spec:** `docs/superpowers/specs/2026-12-17-racing-game-design.md`

## Global Constraints

- All game logic lives in Rust/wasm. TS only renders, reads input and shows UI.
- Physics uses the `rapier3d` Rust crate, never the Rapier JS package.
- Coordinates: Y is up and the map lies in the X/Z plane, centred on the origin. A car's local
  forward is +Z. `yaw` is rotation about +Y, so a positive yaw turns +Z toward +X.
- Steering sign: `steer = +1` means turn right. Facing +Z, right is −X.
- Car 0 is the player and cars 1..=5 are bots.
- Rules:
  - 5 bots, 8 active flags, 180 s match;
  - a flag respawns 10 s after pickup, at a new spread-out spot;
  - the 3 nearest flags are measured in a straight line;
  - stats total 15 points, each 1..=10.
- Phase 1 uses primitives only (boxes, cylinders, planes). No Blender, no audio.
- No unrequested features. Doc comments on public functions. No inline comments unless the
  *why* is non-obvious.
- rapier3d 0.36 changed its API from older tutorials (e.g. `BroadPhaseBvh`, a `SoftBodySet`
  argument to `step`, glam-style `Vector`). Check docs.rs for 0.36.1 and the crate's
  `examples3d/` before writing rapier calls.

## Review Focus

1. **Frame-time spike** (tab backgrounded, `dt` = 5 s): the sim advances at most 8 fixed
   substeps per `step` call, and nothing tunnels. Test in Task 6.
2. **A car leaves the world** (falls below y = −5): it is reset onto the nearest road point,
   upright and stationary. Test in Task 6.
3. **A bot is wedged** against a wall or another car: it reverses out within about 3 s and
   carries on. Test in Task 7.
4. **No flag spot meets the spread distance:** placement returns the best candidate and never
   loops forever. Test in Task 4.
5. **Opposite keys held together** (left+right, up+down): they cancel to 0, with no NaN or
   drift. Test in Task 5.

---

### Task 1: Repo and toolchain skeleton

**Files:**
- Create: `.gitignore`, `Cargo.toml` (workspace with `crates/game`)
- Create: `crates/game/Cargo.toml`, `crates/game/src/lib.rs`
- Create: `web/package.json`, `web/tsconfig.json`, `web/vite.config.ts`, `web/index.html`,
  `web/src/main.ts`

**Interfaces:**
- Produces: `#[wasm_bindgen] pub fn version() -> String` (temporary smoke test, removed in
  Task 8).
- Produces: `npm run wasm` builds into `web/src/wasm/`. `npm run dev` runs wasm then vite.
  `npm test` runs vitest.

- [ ] **Step 1: Initialise the repo.**
  - Run `git init` in `/home/chris/projects/racing-game`.
  - `.gitignore` covers `target/`, `web/node_modules/`, `web/src/wasm/` and `web/dist/`.
- [ ] **Step 2: Set up the crate.**
  - `crates/game/Cargo.toml`: `crate-type = ["cdylib", "rlib"]`.
  - Dependencies: `rapier3d = "0.36.1"`, `wasm-bindgen = "0.2.130"`,
    `serde = { version = "1", features = ["derive"] }`, `serde_json = "1"`.
  - Release profile: `opt-level = 3`, `lto = true`.
  - `lib.rs` exports `version()`, returning `"flag-rush 0.1"`, with a native test asserting
    that value.
- [ ] **Step 3: Run `cargo test -p game`.** Expected: 1 passed.
- [ ] **Step 4: Set up the web app.**
  - `web/package.json` scripts:
    - `"wasm": "wasm-pack build ../crates/game --target web --out-dir ../../web/src/wasm"`
    - `"dev": "npm run wasm && vite"`
    - `"build": "npm run wasm && tsc --noEmit && vite build"`
    - `"test": "vitest run"`
  - Install `three @types/three typescript vite vitest`.
  - `main.ts`: `await init()` from `./wasm/game.js`, then render a spinning three.js cube and
    show `version()` in a corner div.
- [ ] **Step 5: Run `npm run build` in `web/`.** Expected: exits 0. `web/dist/` contains a
  `.wasm` file.
- [ ] **Step 6: Commit.** Include the spec and this plan. Message: why the Rust-sim /
  TS-renderer split.

### Task 2: Seeded RNG and car stats

**Files:**
- Create: `crates/game/src/rng.rs`, `crates/game/src/stats.rs` (inline `#[cfg(test)]` tests)
- Modify: `crates/game/src/lib.rs` (add `mod`s)

**Interfaces:**
- Produces:
  - `pub struct Rng`: a deterministic SplitMix64, so there is no `getrandom` on wasm.
  - `Rng::new(seed: u64)`, `next_u64(&mut self) -> u64`, `f32(&mut self) -> f32`
    (in [0, 1)), `range_f32(&mut self, lo: f32, hi: f32) -> f32`,
    `range_usize(&mut self, lo: usize, hi_excl: usize) -> usize`.
- Produces:
  - `pub struct Stats { pub speed: u8, pub cornering: u8, pub grip: u8 }`
  - `pub const STAT_BUDGET: u8 = 15`, `STAT_MIN: u8 = 1`, `STAT_MAX: u8 = 10`
  - `Stats::new(speed, cornering, grip) -> Result<Stats, StatsError>`
  - `Stats::random(rng: &mut Rng) -> Stats`
  - `Stats::handling(&self) -> Handling`
- Produces:
  `pub struct Handling { pub top_speed: f32, pub accel: f32, pub turn_rate: f32, pub grip: f32 }`
  - `top_speed` in m/s, `accel` in m/s², `turn_rate` in rad/s, `grip` in 1/s (the rate
    lateral velocity is damped).

- [ ] **Step 1: Write failing tests.**
  - `rng_is_deterministic`: two `Rng::new(42)` give equal sequences of 100 values. `Rng::new(43)`
    differs.
  - `stats_new_rejects_bad_budget`: `Stats::new(5,5,6)` is `Err`, and so are `Stats::new(0,5,10)`
    and `Stats::new(11,2,2)`. `Stats::new(5,5,5)` is `Ok`.
  - `stats_random_always_valid`: 1000 draws all satisfy the sum and range rules.
  - `handling_values`:
    - `Stats{10,1,4}.handling().top_speed == 60.0`;
    - `Stats{1,10,4}.handling().turn_rate == 3.0` (±1e-5);
    - `Stats{1,4,10}.handling().grip == 10.0`.
  - `handling_monotonic`: more speed gives higher `top_speed` and `accel`.
- [ ] **Step 2: Run `cargo test -p game`.** Expected: compile failure (missing items).
- [ ] **Step 3: Implement.**
  - Handling formulas (s, c, g = stat values):
    - `top_speed = 30 + 3.0*s`
    - `accel = 14 + 1.6*s`
    - `turn_rate = 1.3 + 0.17*c`
    - `grip = 1.5 + 0.85*g`
  - `Stats::random`: start at 1/1/1, then add the 12 remaining points one at a time to random
    stats below 10.
- [ ] **Step 4: Run `cargo test -p game`.** Expected: all pass.
- [ ] **Step 5: Commit.**

### Task 3: Seeded city map

**Files:**
- Create: `crates/game/src/map.rs` (inline tests)

**Interfaces:**
- Consumes: `Rng`.
- Produces: `#[derive(Clone, Copy, Debug, PartialEq)] pub struct V2 { pub x: f32, pub z: f32 }`,
  with `dist`, `sub`, `add`, `scale`, `len`, `lerp`.
- Produces:
  - `pub type NodeId = usize`. The id is `row * GRID + col`, where `pub const GRID: usize = 9`
    (9×9 intersections, 8×8 blocks).
  - `pub struct Building { pub center: V2, pub half: V2, pub height: f32 }`
- Produces `pub struct Map` with fields:
  - `pub xs: Vec<f32>`, `pub zs: Vec<f32>` (road line positions);
  - `pub edges: Vec<(NodeId, NodeId)>`;
  - `pub buildings: Vec<Building>`, `pub walls: Vec<Building>`;
  - `pub road_width: f32`.
- Produces `Map` methods:
  - `Map::generate(seed: u32) -> Map`
  - `node_pos(&self, id: NodeId) -> V2`
  - `neighbors(&self, id: NodeId) -> Vec<NodeId>`
  - `random_road_point(&self, rng: &mut Rng) -> V2`
  - `nearest_road_point(&self, p: V2) -> V2`
  - `route(&self, from: V2, to: V2) -> Vec<V2>`: waypoints along roads, the last one being `to`.
  - `is_on_road(&self, p: V2) -> bool`: within `road_width/2` of an edge's centreline.

- [ ] **Step 1: Write failing tests** (seed 42 unless stated).
  - `generate_is_deterministic`: two `generate(42)` give the same edges and buildings.
    `generate(7)` differs.
  - `graph_is_connected`: a BFS from node 0 reaches all 81 nodes, for seeds 0..50.
  - `perimeter_edges_kept`: every edge between two border nodes along the border exists.
  - `some_interior_edges_removed`: across seeds 0..20, the average removed interior edge count
    is ≥ 5.
  - `road_points_never_in_buildings`: 2000 `random_road_point`s are each outside every building
    and wall rectangle, and `is_on_road`.
  - `route_follows_edges`: for 200 random pairs:
    - the route ends at `to`;
    - each consecutive pair of interior waypoints are the positions of nodes joined by an edge;
    - the first waypoint is an endpoint of the edge nearest `from`.
- [ ] **Step 2: Run `cargo test -p game map`.** Expected: compile failure.
- [ ] **Step 3: Implement `Map::generate`.**
  - Line positions: nominal pitch 48 m, centred on the origin. Jitter each interior line by
    `range_f32(-6, 6)`. `road_width = 14.0`.
  - Edges: all grid neighbours. Visit interior edges (those not on the border) in shuffled
    order. Remove each with probability 0.14, but only if the graph stays connected and both
    endpoints keep degree ≥ 1.
  - Buildings: one per block, inset 3 m from each road edge. Height is `range_f32(12, 40)`.
    For each removed edge, add a filler building over that road segment, between the two
    intersection squares, width `road_width + 6`, so the neighbouring blocks merge.
  - Walls: 4 boxes, height 6, 2 m thick, placed just outside the outer road edge.
  - `random_road_point`: pick a random edge and `t` in [0.15, 0.85], plus a lateral offset of
    ±`(road_width/2 − 2)`.
  - `route`:
    1. Find the nearest edge to `from` and the nearest edge to `to`.
    2. Run A* (Euclidean heuristic) between each of the 2×2 endpoint combinations.
    3. Pick the shortest total including the first and last legs.
    4. Return node positions, then `to`.
- [ ] **Step 4: Run `cargo test -p game map`.** Expected: all pass.
- [ ] **Step 5: Commit.**

### Task 4: Flags and match scoring

**Files:**
- Create: `crates/game/src/flags.rs`, `crates/game/src/rules.rs` (inline tests)

**Interfaces:**
- Consumes: `Map`, `V2`, `Rng`.
- Produces:
  - `pub const FLAG_COUNT: usize = 8`, `PICKUP_RADIUS: f32 = 4.0`, `FLAG_RESPAWN: f32 = 10.0`,
    `FLAG_SPREAD: f32 = 40.0`.
  - `pub struct Flag { pub pos: V2, pub respawn_in: f32 }`, with `is_active()` meaning
    `respawn_in <= 0`.
  - `pub struct Pickup { pub flag: usize, pub car: usize }`.
- Produces `pub struct Flags { pub list: Vec<Flag> }` with:
  - `Flags::new(map: &Map, rng: &mut Rng) -> Flags`
  - `update(&mut self, dt: f32, cars: &[Option<V2>], map: &Map, rng: &mut Rng) -> Vec<Pickup>`.
    A `None` car is dead or exploded and cannot pick up.
  - `nearest_active(&self, from: V2, n: usize) -> Vec<V2>`, sorted nearest first.
- Produces `pub fn spread_point(map: &Map, rng: &mut Rng, avoid: &[V2]) -> V2`.
- Produces:
  - `pub const MATCH_SECONDS: f32 = 180.0`
  - `pub struct Match { pub time_left: f32, pub scores: Vec<u32> }`
  - `Match::new(cars: usize)`
  - `tick(&mut self, dt: f32) -> bool`: true only on the tick it reaches 0.
  - `award(&mut self, car: usize)`
  - `is_over(&self) -> bool`
  - `winners(&self) -> Vec<usize>`: all cars tied on the top score.

- [ ] **Step 1: Write failing tests.**
  - `pickup_inside_radius`: a car at a flag's position gets `Pickup{flag, car}`. The flag
    becomes inactive with `respawn_in == 10.0`.
  - `no_pickup_outside_radius`: a car 4.5 m away gets no pickup.
  - `dead_car_cannot_pickup`: a `None` entry at the flag position gets no pickup.
  - `contested_flag_goes_to_closest`: two cars in radius; only the nearer one is awarded.
  - `flag_respawns_after_10s_elsewhere`: after a pickup, it is still inactive after 9.9 s
    total. After 10.1 s it is active, at a position ≠ old, that `is_on_road`.
  - `initial_flags_spread`: on seed 42, all 8 flags are pairwise ≥ 40 m apart.
  - `spread_point_terminates_when_impossible`: with `avoid` = 500 road points covering the map,
    it returns within the test and gives an on-road point.
  - `nearest_active_sorted_and_capped`: it returns ≤ n items, skips inactive flags, and is
    ascending by distance.
  - `match_ends_once`: `tick(179.9)` is false; the next `tick(0.2)` is true; a further `tick`
    is false; `is_over()` holds.
  - `winners_ties`: scores [3, 5, 5, 1] give winners [1, 2].
- [ ] **Step 2: Run `cargo test -p game`.** Expected: compile failure.
- [ ] **Step 3: Implement.**
  - `spread_point`: try 50 `random_road_point`s. Return the first that is ≥ `FLAG_SPREAD` from
    every point in `avoid`. Otherwise return the candidate with the largest minimum distance.
  - On respawn, avoid the currently active flags.
- [ ] **Step 4: Run `cargo test -p game`.** Expected: all pass.
- [ ] **Step 5: Commit.**

### Task 5: Physics world and arcade drive model

**Files:**
- Create: `crates/game/src/physics.rs`, `crates/game/src/car.rs` (inline tests)

**Interfaces:**
- Consumes: `Map`, `Building`, `V2`, `Handling`.
- Produces: `#[derive(Clone, Copy, PartialEq, Debug)] pub enum Tag { Ground, Building, Car(usize) }`.
  Walls are tagged `Building`. Store the tag in each collider's `user_data`.
- Produces: `pub struct Contact { pub a: Tag, pub b: Tag }`, one per *started* collision.
- Produces `pub struct Physics` (owns all rapier sets and the pipeline) with:
  - `Physics::new(map: &Map) -> Physics`
  - `add_car(&mut self, car: usize, pos: V2, yaw: f32) -> RigidBodyHandle`
  - `remove_car(&mut self, h: RigidBodyHandle)`
  - `step(&mut self, dt: f32) -> Vec<Contact>`
  - `body(&self, h) -> &RigidBody`, `body_mut(&mut self, h) -> &mut RigidBody`
- Produces:
  - `pub struct DriveInput { pub throttle: f32, pub steer: f32 }` (each in −1..=1)
  - `pub fn decode_input(bits: u32) -> DriveInput`. Bits: 1 = accelerate, 2 = brake/reverse,
    4 = left, 8 = right.
  - `pub fn drive(body: &mut RigidBody, h: &Handling, input: DriveInput, dt: f32)`
  - `pub fn yaw_of(body: &RigidBody) -> f32`
  - `pub fn forward_speed(body: &RigidBody) -> f32` (signed)

- [ ] **Step 1: Write failing tests.** Use a `Physics` built from `Map::generate(42)`. Put the
  car mid-way along a long edge, facing along it, with `Stats{5,5,5}` handling unless stated.
  - `decode_opposites_cancel`: `decode_input(1|2)` gives throttle 0. `decode_input(4|8)` gives
    steer 0. `decode_input(8)` gives steer +1. `decode_input(0)` gives all zero.
  - `accelerates_to_top_speed_and_caps`: hold throttle for 10 s at 60 Hz with no
    collisions: build `Physics` from a clone of `Map::generate(42)` with `buildings` and
    `walls` cleared. Then `forward_speed` > 0.9 × `top_speed` and
    ≤ `top_speed` + 0.5.
  - `brake_stops_then_reverses`: from 30 m/s, brake for 1 s gives < 1 m/s. Another 3 s gives
    a negative speed ≥ −12.
  - `steer_right_turns_right`: facing +Z at 20 m/s, steer +1 for 0.5 s makes the yaw
    *decrease* (turning toward −X).
  - `no_turning_when_stationary`: steer +1 at speed 0 for 1 s leaves yaw unchanged (±0.01).
  - `grip_kills_drift`: give the car 15 m/s sideways velocity and 0 forward. After 0.5 s,
    a grip-10 car has less remaining lateral speed than a grip-1 car, and both are < 15.
  - `car_stays_upright`: after 5 s of random inputs, the body's up vector has y > 0.99.
  - `building_contact_reported`: drive a car at 30 m/s into a building and run 2 s. A
    `Contact` with `{Car(0), Building}` (either order) appears, and the car's centre never
    enters the building rectangle.
- [ ] **Step 2: Run `cargo test -p game car`.** Expected: compile failure.
- [ ] **Step 3: Implement `Physics`.**
  - Gravity is −20.
  - Ground: a large static cuboid, top at y = 0, friction 0.
  - Buildings and walls: static cuboids, restitution 0.4.
  - Car: a dynamic body with rotations locked except yaw, CCD on, spawned at y = 0.6.
    Collider is a cuboid with half extents (1.0, 0.5, 2.0), density 150, friction 0,
    restitution 0.3, collision events active.
  - Collect started events through rapier's collision event collector and map collider
    `user_data` to `Tag`.
- [ ] **Step 4: Implement `drive`.** This is a velocity-level arcade model.
  1. Split the body's horizontal linvel into `v_f` (along forward) and `v_lat`. Keep the
     vertical velocity as it is.
  2. Throttle > 0: `v_f += accel*dt`, capped at `top_speed`.
  3. Throttle < 0 and `v_f > 0.5`: `v_f -= 35*dt`.
  4. Throttle < 0 otherwise: reverse with `v_f -= 15*dt`, floored at −12.
  5. Throttle 0: coast with `v_f` moving toward 0 by `4*dt`.
  6. Damp sideways slide: `v_lat *= exp(-grip*dt)`.
  7. Yaw rate: `-steer * turn_rate * clamp(|v_f|/8, 0, 1) * (1 - 0.35*clamp(|v_f|/top_speed, 0, 1)) * signum(v_f)`.
  8. Write linvel and angvel back.
- [ ] **Step 5: Run `cargo test -p game`.** Expected: all pass.
- [ ] **Step 6: Commit.**

### Task 6: Game loop — collisions, explosions, flags, timer

**Files:**
- Create: `crates/game/src/game.rs` (inline tests with `#[cfg(test)]` helpers)

**Interfaces:**
- Consumes: everything above. Bot steering in this task is a stub
  `DriveInput { throttle: 0, steer: 0 }`. Task 7 replaces it via `BotBrain::think`.
- Produces constants:
  - `BOT_COUNT = 5`, `FIXED_DT = 1/60`, `MAX_SUBSTEPS = 8`
  - `EXPLODE_SPEED = 12.0`, `WRECK_TIME = 2.0`, `INVULN_TIME = 1.5`
  - `SPIN_TIME = 1.0`, `SPIN_YAW_RATE = 9.0`, `WALL_SPEED_KEEP = 0.6`, `FALL_Y = -5.0`
- Produces:
  `#[derive(Serialize)] #[serde(tag = "type")] pub enum Event { FlagCollected{flag, car}, CarHit{car}, BotExploded{car, x, z}, BotRespawned{car}, GameOver{winners: Vec<usize>} }`
- Produces `pub struct Game` with:
  - `Game::new(seed: u32, player: Stats) -> Game`
  - `step(&mut self, dt: f32, input_bits: u32)`
  - `drain_events(&mut self) -> Vec<Event>`
  - `car_transforms(&self) -> Vec<f32>`: 9 floats per car: x, y, z, qx, qy, qz, qw,
    forward speed, alive (1/0). A dead car reports its last pose with alive = 0.
  - Accessors: `map()`, `flags()`, `scores()`, `time_left()`, `nearest_flags(n)`,
    `car_stats() -> Vec<Stats>`.
- Produces (cfg(test)): `place_car(&mut self, car, pos: V2, yaw, forward_speed)` and
  `freeze_bots(&mut self, on: bool)`.

- [ ] **Step 1: Write failing tests** (seed 42, player `Stats{5,5,5}`).
  - `spawn_layout`: 6 cars, all alive. Each is on a road, at a distinct intersection, and
    ≥ 20 m from the others. Bots' stats are valid.
  - `player_wall_bounce_slows`: place the player 6 m from a building, facing it, at 30 m/s.
    Within 1 s its speed drops to ≤ 30 × 0.6 and it is moving away or stopped.
  - `bot_fast_wall_hit_explodes`: place bot 1 facing a building at 25 m/s. Within 1 s a
    `BotExploded{car:1}` event fires and alive = 0. After about 2 s more, `BotRespawned{car:1}`
    fires, alive = 1, it is on a road, and its score is unchanged.
  - `bot_slow_wall_bump_survives`: the same at 6 m/s gives no explosion.
  - `invulnerable_after_respawn`: a bot slammed into a wall within 1.5 s of respawning does
    not explode.
  - `player_rams_bot_spins_it`: the player at 30 m/s hits a stationary bot. `CarHit{car}`
    fires for the bot, its |yaw rate| > 3 right after, and its AI input is ignored for 1 s.
  - `bot_hits_player_is_plain_physics`: a bot ramming the stationary player gives no
    `CarHit{car:0}`.
  - `flag_pickup_scores`: place the player on an active flag. Next step gives a `FlagCollected`
    event and `scores()[0] == 1`.
  - `timer_ends_match_once`: stepping 181 s total gives exactly one `GameOver` with the
    winners. Further `step`s change nothing: the time stays 0 and no new events fire.
  - `dt_spike_is_capped`: `step(5.0, 0)` reduces `time_left` by ≤ `MAX_SUBSTEPS * FIXED_DT`
    (+1e-4).
  - `fallen_car_is_reset`: place the player, then set its body translation y to −10 via
    `physics.body_mut`. After one step it is on a road with
    y > −1 and speed ≈ 0.
- [ ] **Step 2: Run `cargo test -p game game`.** Expected: compile failure.
- [ ] **Step 3: Implement `Game`.**
  - **Spawning:** pick 6 distinct random intersections. Face each car along one of its
    node's edges.
  - **`step`:** accumulate `dt` and run up to `MAX_SUBSTEPS` fixed ticks, dropping the
    leftover beyond that. Each tick:
    1. Work out inputs: the player's from bits; a bot's from AI, or zero while it is spinning.
    2. `drive` each live car.
    3. Record each car's pre-step speed.
    4. `Physics::step`.
    5. Handle contacts:
       - player–Building: scale horizontal linvel by `WALL_SPEED_KEEP`;
       - bot–Building: if the pre-step speed ≥ `EXPLODE_SPEED` and the bot is not
         invulnerable, remove the body, set the wreck timer and emit `BotExploded`;
       - player–bot: give the bot the player's velocity direction × 0.6 × the player's speed,
         and angvel.y = ±`SPIN_YAW_RATE` (random sign); set `spin = SPIN_TIME` and emit
         `CarHit`.
    6. `Flags::update`, then `Match::award` and `FlagCollected` for each pickup.
    7. Respawn wrecks whose timer has run out at `spread_point` away from the other cars,
       with `invuln = INVULN_TIME`.
    8. Reset fallen cars.
    9. `Match::tick`; on end, emit `GameOver`.
  - Once the match is over, `step` does nothing.
- [ ] **Step 4: Run `cargo test -p game`.** Expected: all pass.
- [ ] **Step 5: Commit.**

### Task 7: Bot AI

**Files:**
- Create: `crates/game/src/bot.rs` (inline tests)
- Modify: `crates/game/src/game.rs` (replace the stub with `BotBrain::think`)

**Interfaces:**
- Consumes: `Map::route`, `Flags::list`, `DriveInput`, `V2`.
- Produces:
  - `pub struct CarView { pub pos: V2, pub yaw: f32, pub speed: f32, pub top_speed: f32 }`,
    where `speed` is the signed forward speed.
  - `pub struct BotBrain` (private fields: target flag, waypoints, stuck timer, unstick timer,
    replan timer, last steer).
  - `BotBrain::new() -> BotBrain`
  - `think(&mut self, me: CarView, map: &Map, flags: &Flags, dt: f32) -> DriveInput`

- [ ] **Step 1: Write failing tests.**
  - `steers_toward_target_side`: the bot is at a node facing +Z and the only active flag is at
    a neighbour in the −X direction. `steer > 0`. Mirrored (flag at +X): `steer < 0`.
  - `full_throttle_when_aligned`: with the target straight ahead, `throttle == 1`.
  - `brakes_for_sharp_turn_at_speed`: the target is 90° off and speed is 0.8 × top, so
    `throttle < 0`.
  - `retargets_when_flag_taken`: once the target flag goes inactive, the next `think`
    routes to another active flag.
  - `unsticks_when_wedged`: feed `speed = 0` with the target ahead for 1.6 s of `think`
    calls. Throttle then becomes −1 for about 1 s, then returns to positive.
  - `bots_score_in_real_match` (in `game.rs` tests): `Game::new(42, ..)`, player idle, 60 s
    simulated. The sum of bot scores is ≥ 3, and at least one bot has ≥ 1.
- [ ] **Step 2: Run `cargo test -p game bot`.** Expected: compile failure.
- [ ] **Step 3: Implement `think`.**
  - **Target and route:** replan when the target is inactive, or every 1.0 s. The target is
    the nearest active flag in a straight line, and `waypoints = map.route(me.pos, flag.pos)`.
  - **Waypoint following:** pop a waypoint within 9 m.
  - **Steering:** `steer = clamp(-2.0 * signed_angle_to_waypoint, -1, 1)`, where the angle is
    measured with positive yaw toward +X, so a target to the right gives positive steer.
  - **Throttle:** 1, but −0.3 when either holds:
    - |angle| > 0.6 and speed > 0.45 × top;
    - the next waypoint is < 25 m away, the turn there is > 1.0 rad, and speed > 22.
  - **Unstick:** if throttle > 0 and |speed| < 2 for 1.5 s, reverse (throttle −1,
    steer = −last steer) for 1.0 s.
- [ ] **Step 4: Run `cargo test -p game`.** Expected: all pass.
- [ ] **Step 5: Commit.**

### Task 8: wasm API

**Files:**
- Modify: `crates/game/src/lib.rs` (remove `version()`)

**Interfaces:**
- Consumes: `Game`, `Stats::new`.
- Produces `#[wasm_bindgen] pub struct GameHandle` with:
  - `#[wasm_bindgen(constructor)] new(seed: u32, speed: u8, cornering: u8, grip: u8) -> Result<GameHandle, JsError>`
  - `step(&mut self, dt: f32, input: u32)`
  - `transforms() -> Vec<f32>`: 9 per car, as in Task 6.
  - `buildings() -> Vec<f32>`: 5 per box (cx, cz, hx, hz, height). Buildings, then walls.
  - `roads() -> Vec<f32>`: 4 per edge (x0, z0, x1, z1).
  - `road_width() -> f32`
  - `flags() -> Vec<f32>`: 3 per flag (x, z, active 0/1).
  - `nearest_flags() -> Vec<f32>`: up to 3 × (x, z), from the player.
  - `scores() -> Vec<u32>`
  - `car_stats() -> Vec<u8>`: 3 per car.
  - `time_left() -> f32`
  - `drain_events() -> String`: a JSON array of `Event`.

- [ ] **Step 1: Implement `GameHandle`** as thin delegation to `Game`. No logic.
- [ ] **Step 2: Run `cargo test -p game`.** Expected: all prior tests pass.
- [ ] **Step 3: Run `npm run wasm` in `web/`.** Expected: success, and `web/src/wasm/game.d.ts`
  declares `class GameHandle` with the methods above.
- [ ] **Step 4: Commit.**

### Task 9: Drivable 3D scene

**Files:**
- Create: `web/src/input.ts`, `web/src/render.ts`, `web/src/camera.ts`
- Modify: `web/src/main.ts`
- Test: `web/src/input.test.ts`

**Interfaces:**
- Consumes: `GameHandle` (Task 8).
- Produces:
  - `input.ts`: `createInput(target: Window) -> { bits(): number }`. WASD and the arrow keys map
    to 1/2/4/8, and `preventDefault` stops the arrow keys scrolling the page.
  - `input.ts`: `keysToBits(keys: Set<string>): number`, which is pure.
- Produces `render.ts`: `createWorld(scene: THREE.Scene, game: GameHandle) -> { update(game: GameHandle, t: number): void }`. It builds:
  - a ground plane and road planes;
  - building boxes with random pastel colours from a seeded hash of their index;
  - wall boxes;
  - 6 car meshes (a body box plus a cabin box). The player is red and bots get distinct bright
    colours;
  - 8 flags: a pole, a coloured cloth and a tall translucent beam so they can be seen over
    buildings.
  
  `update` copies the car transforms, hides dead cars, and shows/hides and bobs the flags.
- Produces `camera.ts`: `createChaseCam(cam: THREE.PerspectiveCamera) -> { update(x, y, z, qx, qy, qz, qw, speed, topSpeed, dt): void }`.
  - It sits 9 m behind and 4 m above, with exponential smoothing.
  - FOV is `70 + 18*clamp(speed/topSpeed, 0, 1)`.
  - Shake has amplitude 0.15 m above 85% of top speed.

- [ ] **Step 1: Write a failing vitest `input.test.ts`.**
  - `keysToBits(new Set(['KeyW']))` is 1.
  - `['ArrowUp','KeyD']` gives 9.
  - `['KeyA','ArrowLeft']` gives 4.
  - An empty set gives 0.
- [ ] **Step 2: Run `npm test`.** Expected: FAIL (module missing).
- [ ] **Step 3: Implement** `input.ts`, `render.ts` and `camera.ts`. Then rewrite `main.ts`:
  - create `GameHandle(randomSeed, 5, 5, 5)` and build the world;
  - each frame, `game.step(dt, input.bits())`, then update the world and the camera.
- [ ] **Step 4: Run `npm test && npm run build`.** Expected: both exit 0.
- [ ] **Step 5: Open the app and look.**
  - Run `npm run dev` in the background and open it in Chrome via claude-in-chrome.
  - Take a screenshot showing the city, the cars and flag beams.
  - Drive with the keys: the car moves, turns the correct way and bounces off buildings.
  - Bots move toward flags.
- [ ] **Step 6: Commit.**

### Task 10: Start screen, HUD, end screen, placeholder FX

**Files:**
- Create: `web/src/menu.ts`, `web/src/hud.ts`, `web/src/fx.ts`, `web/src/style.css`
- Modify: `web/src/main.ts`, `web/index.html`
- Test: `web/src/menu.test.ts`

**Interfaces:**
- Consumes: `GameHandle`, `createWorld`, `createChaseCam`.
- Produces `menu.ts`:
  - `type StatValues = { speed: number; cornering: number; grip: number }`
  - `rebalance(s: StatValues, key: keyof StatValues, value: number): StatValues` (pure)
  - `parseSeed(text: string): number | null` (pure)
  - `showStart(onStart: (seed: number, s: StatValues) => void)`
  - `showEnd(scores: number[], winners: number[], onAgain: () => void)`
- Produces `hud.ts`: `createHud() -> { update(timeLeft, scores: number[], nearest: number[], player: {x, z}, camYaw: number): void }`.
  - It shows the timer as `m:ss` and a scoreboard (player first, labelled "YOU"; bots
    "BOT 1"–"BOT 5" in their car colours).
  - It shows 3 arrows at the top centre, each rotated to the flag's bearing relative to the
    camera heading, with its distance in metres.
- Produces `fx.ts`: `createFx(scene) -> { explode(x, z): void; spin(carIndex): void; update(dt): void }`.
  - Placeholder explosion: an expanding orange/yellow sphere that fades, plus about 12 small
    boxes flung upward with gravity, plus a brief "BOOM!" sprite.
  - Spin: a few star sprites circling the car for 1 s.

- [ ] **Step 1: Write a failing vitest `menu.test.ts`.**
  - `rebalance({5,5,5}, 'speed', 10)` gives `{10,2,3}`. Points are taken one at a time from
    whichever other stat is largest; on a tie, the first in the order speed, cornering, grip.
  - `rebalance({10,2,3}, 'speed', 4)` gives `{4,6,5}`. Points are given one at a time to
    whichever other stat is smallest, with the same tie rule.
  - `rebalance({5,5,5}, 'grip', 0)` gives grip 1, a sum of 15, and each stat in 1..10.
  - `rebalance({5,5,5}, 'speed', 99)` gives speed 10.
  - `parseSeed('123')` is 123. `parseSeed('')`, `parseSeed('abc')` and `parseSeed('-4')` are
    all null. `parseSeed('4294967295')` is 4294967295, and `parseSeed('4294967296')` is null.
- [ ] **Step 2: Run `npm test`.** Expected: FAIL.
- [ ] **Step 3: Implement the screens.**
  - Start screen: three sliders wired through `rebalance`; a seed field prefilled with a
    random u32, with a 🎲 button; and Start.
  - Flow: start → game → on a `GameOver` event, `showEnd` → Play again returns to the start
    screen with the same seed prefilled.
  - Each frame, route the events from `drain_events` to `fx`.
- [ ] **Step 4: Run `npm test && npm run build`.** Expected: both exit 0.
- [ ] **Step 5: Play a full match in Chrome via claude-in-chrome.** Check that:
  - the sliders keep the total at 15;
  - the timer counts down from 3:00;
  - the arrows point at flags (drive toward one and it gets collected, raising "YOU");
  - ramming a bot shows the spin;
  - a bot explosion appears at some point (watch for about 60 s);
  - the end screen shows the winner(s).
  
  Save a GIF recording, `flag_rush_phase1.gif`.
- [ ] **Step 6: Commit.**

### Task 11: Playtest tuning pass

**Files:**
- Modify: the constants in `stats.rs`, `car.rs`, `game.rs`, `bot.rs` and `camera.ts`, as
  needed.

- [ ] **Step 1: Play 2–3 matches with extreme stat splits:** 10/1/4, 1/10/4 and 4/1/10.
  Write down what feels off: too slow, too twitchy, bots exploding too often or too rarely,
  bots never scoring.
- [ ] **Step 2: Adjust constants.**
  - Keep the Task 2 handling-formula tests in step with any formula change. Update their
    expected values in the same commit.
  - Targets:
    - Top speed feels fast.
    - Stat differences are clearly noticeable.
    - Bots score a few flags each per match.
    - About 1 explosion every 20–40 s across all bots.
- [ ] **Step 3: Run `cargo test -p game && (cd web && npm test && npm run build)`.**
  Expected: all pass.
- [ ] **Step 4: Commit.** Say in the message what was tuned and why.
