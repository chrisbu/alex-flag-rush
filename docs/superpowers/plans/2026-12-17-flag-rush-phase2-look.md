# Flag Rush — Phase 2 "make it look good" Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace the phase-1 box graphics with a cartoon look:
- three original toy-supercar bodies, built by a Blender script, with outlines and vibrant paint;
- toon shading, sky and shadows;
- a dressed toy-town city with solid trees;
- skid marks and smoke, flag pickup effects, flipping-wreck explosions and speed lines;
- a car preview on the start screen.

**Architecture:**
- **Rust** gains the per-car data the visuals need (lateral slip, applied steer and throttle), the stat-to-body rule, and trees: seeded with the map and solid in physics.
- **Blender** (headless, Python) generates `web/public/models/cars.glb`, which is committed.
- **TypeScript** splits rendering into focused modules (toon, cars, city, flags, skids, fx, speed lines, preview). Each has its pure helpers unit-tested.

**Tech Stack:** Rust + rapier3d 0.36.1 + wasm-bindgen; Blender 5.3.1 Python (`bpy`, glTF exporter); TypeScript, three 0.187 (`GLTFLoader`, `InstancedMesh`, `MeshToonMaterial`), vitest.

**Spec:** `docs/superpowers/specs/2026-12-17-flag-rush-look-design.md`. Phase-1 spec: `docs/superpowers/specs/2026-12-17-racing-game-design.md`.

## Global Constraints

- **Logic lives in Rust; TS only draws.** Gameplay doesn't change, except that trees become solid colliders tagged `Building`.
- **Body rule:** speed → wedge (0), cornering → hot-rod (1), grip → chunky (2). Ties go in the order speed, cornering, grip.
- **Body fit:** every body fits x ±1.1, z ±2.15, y −0.5..+0.9 in car-local metres (front +Z, ground at y = −0.5). Physics stays a ±1 × ±0.5 × ±2 cuboid.
- **Polygons:** ≤ 6000 triangles per body, wheels and outlines included.
- **Original designs only:** no brand names, logos or real-car copies.
- **Colours:** the player is palette slot 0 (no colour picker). The palette has 6 vivid hues and every car is distinct.
- **Skids:**
  - slide when |lateral| > 4 m/s **and** |lateral| / max(speed, 1) > 0.35, rising to intensity 1 at a ratio of 0.8;
  - hard brake when throttle ≤ −0.5 at speed > 8 m/s, at intensity 0.6.
- **Wrecks** and flying wheels are visual only.
- **Performance:** target 60 fps at 1080p on integrated graphics, 50 fps minimum. Proxy check: `renderer.info.render.calls` ≤ 400 in a match.
- **Blender:** the binary is at `$BLENDER_BIN`, defaulting to `~/opt/blender-5.3.1-linux-x64/blender`. The game build must not need Blender.
- **Code style (from CLAUDE.md):** doc comments on functions, and no inline comments unless the *why* is non-obvious.

## Review Focus

1. **Play Again repeated 5 times:** GPU geometry and texture counts (`renderer.info.memory`) stay flat. Old scenes, skid buffers and particle pools are disposed. Check in Task 10.
2. **Many skids and explosions at once:** mark and particle storage is capped (ring buffer or pool) and never grows. Tests in Tasks 7 and 8.
3. **Model doesn't match physics:** the glb bounds and names test fails if a body breaks the fit rules. Test in Task 3.
4. **Trees on narrow verges, dead ends or filler gaps:** a tree is never on a road or inside a building, on any of 50 seeds. Test in Task 2.
5. **Window resize or high-DPI screen:** the speed-line canvas, camera and renderer all follow the new size. Check in Task 8, Step 5.

---

### Task 1: Per-car motion data and body kinds (Rust + stride update)

**Files:**
- Modify: `crates/game/src/stats.rs`, `crates/game/src/game.rs`, `crates/game/src/lib.rs`
- Modify: `web/src/render.ts` (stride), `web/src/main.ts` (stride)

**Interfaces:**
- Produces:
  - `#[repr(u8)] pub enum BodyKind { Wedge = 0, Hotrod = 1, Chunky = 2 }` and `Stats::body(&self) -> BodyKind`, in `stats.rs`.
  - `pub const CAR_STRIDE: usize = 12` in `game.rs`.
  - `Game::car_transforms()` returns 12 floats per car: x, y, z, qx, qy, qz, qw, forward speed, alive, lateral, steer, throttle.
    - lateral = linvel · (car-local −X in world), so + means sliding to the car's right;
    - steer and throttle are the input applied this tick, 0 while spinning or dead.
- Produces in `lib.rs`:
  - `#[wasm_bindgen] pub fn body_for_stats(speed: u8, cornering: u8, grip: u8) -> u8` (no validation);
  - `GameHandle::body_kinds() -> Vec<u8>`.
- Produces in TS: `export const CAR_STRIDE = 12` in `render.ts`, which every stride user imports.

- [ ] **Step 1: Write failing tests.**
  - `stats.rs`, `body_kind_table`:
    - `{10,1,4}` → Wedge;
    - `{1,10,4}` → Hotrod;
    - `{1,4,10}` → Chunky;
    - `{5,5,5}` → Wedge;
    - `{3,6,6}` → Hotrod;
    - `{4,4,7}` → Chunky.
  - `game.rs`, `transforms_have_stride_12`: `car_transforms().len() == 6 * CAR_STRIDE`.
  - `game.rs`, `inputs_echoed`: the player holding bits `1|8` for 0.5 s gives throttle 1 and steer 1 in the player's slots 11 and 10.
  - `game.rs`, `lateral_sign_when_sliding_right`: place the player facing +Z with linvel (−10, 0, 0), which is a slide to its right. After one step, slot 9 is > 5.
  - `game.rs`, `spinning_bot_reports_zero_inputs`: reuse the ram setup from `player_rams_bot_spins_it`. After `CarHit`, the bot's steer and throttle are both 0.
  - Update existing test helpers from `* 9` to `* CAR_STRIDE`.
- [ ] **Step 2: Run `cargo test -p game --lib`.** Expected: compile failure.
- [ ] **Step 3: Implement.**
  - Store `applied: DriveInput` per `Car`. Set it where `drive` is called, and reset it to zero when spinning, dead or frozen.
  - Extend `car_transforms`.
  - Add `body_for_stats` and `body_kinds` to `lib.rs`.
  - In TS, replace the `9`s in `render.ts` and `main.ts` with `CAR_STRIDE`.
- [ ] **Step 4: Verify.** Run `cargo test -p game --lib`; expected all pass. Then run `cd web && npm run build && npm test`; expected exit 0.
- [ ] **Step 5: Commit.**

### Task 2: Solid trees on the verges (Rust)

**Files:**
- Modify: `crates/game/src/map.rs`, `crates/game/src/physics.rs`, `crates/game/src/lib.rs`

**Interfaces:**
- Produces:
  - `Map.trees: Vec<V2>`
  - `pub const TREE_RADIUS: f32 = 0.6`, `TREE_SPACING: f32 = 9.0`
  - `GameHandle::trees() -> Vec<f32>` (x, z pairs)
  - Physics adds a fixed cylinder (half-height 2, radius 0.6) at each tree, tagged `Building`.

- [ ] **Step 1: Write failing tests** in `map.rs` and `car.rs`.
  - `trees_deterministic`: `generate(42).trees == generate(42).trees`, and the result is non-empty.
  - `trees_off_road_and_out_of_buildings` (seeds 0..50), for every tree:
    - distance to the nearest edge centreline ≥ `road_width/2 + TREE_RADIUS`;
    - not inside any building or wall rectangle grown by `TREE_RADIUS`;
    - more than `road_width/2 + 4` from every node.
  - `trees_spaced`: pairwise distance ≥ `TREE_SPACING`.
  - `tree_count_reasonable`: seed 42 has between 20 and 200 trees.
  - `car.rs`, `tree_contact_reported`: drive a car at 20 m/s at `map.trees[0]` from 10 m away. A `{Car(0), Building}` contact fires and the car's centre stays more than 0.6 m from the tree.
- [ ] **Step 2: Run `cargo test -p game --lib`.** Expected: compile failure.
- [ ] **Step 3: Implement the tree placement** in `Map::generate`, after the buildings. Use a separate `Rng` stream (`seed ^ 0x7EE5`) so the existing maps don't change.
  1. For each edge and each side (offset ±(`road_width/2` + 1.5)), walk candidates every 10 m.
  2. Skip candidates within `road_width/2 + 4` of either end node, and any inside a grown building or wall rect.
  3. Keep each with probability 0.35, then enforce spacing against the trees already kept.
- [ ] **Step 4: Add the colliders** in `Physics::new`, and add `trees()` to `GameHandle`.
- [ ] **Step 5: Verify.** Run `cargo test -p game --lib`; expected all pass. That includes `cars_stay_inside_walls` and `bots_score_in_real_match`, so trees mustn't break the bots.
- [ ] **Step 6: Commit.**

### Task 3: Blender car models

**Files:**
- Create: `tools/blender/make_cars.py`, `web/public/models/cars.glb` (generated, committed)
- Create: `web/src/models.test.ts`
- Modify: `web/package.json`: add `"models": "${BLENDER_BIN:-$HOME/opt/blender-5.3.1-linux-x64/blender} -b --factory-startup -P ../tools/blender/make_cars.py -- public/models/cars.glb"`

**Interfaces:**
- **glb root nodes:** `body_wedge`, `body_hotrod`, `body_chunky`.
- **Children of each root:**
  - `chassis`, with transforms applied (identity);
  - `wheel_FL`, `wheel_FR`, `wheel_RL`, `wheel_RR`, translated to the hub with no rotation or scale; each wheel mesh is centred on its node.
- **Materials (by name):** `Paint`, `Glass`, `Trim`, `Chrome`, `Rim`, `Tyre`, `Outline`, `Flames` (hot-rod only).
- **Outline shells:**
  - baked in Blender: duplicate the mesh, add a Solidify modifier (thickness 0.035, offset 1, flip normals) on the `Outline` material, and apply it;
  - `Outline` is black with backface culling, so the glTF has `doubleSided: false`.
- **Axes:** model in Blender with front at −Y and up at +Z. The glTF exporter's +Y-up conversion then gives front +Z and up +Y in three.

- [ ] **Step 1: Write the failing test** `models.test.ts`.
  - Read the glb with `fs` and parse the JSON chunk: the header is 12 bytes, then the chunk length and type, then JSON.
  - `has_bodies_and_wheels`: each of the 3 root names exists and has a `chassis` child plus 4 wheel children with the exact names.
  - `has_materials`: every listed material name is present.
  - `bodies_fit_physics`: walk each body's subtree, adding node translations, and take each mesh's POSITION accessor min/max. The overall body bounds stay within x ±1.1, y −0.5..0.9, z ±2.15. The test also fails if any child node has rotation or scale.
  - `triangle_budget`: the sum over each body's primitives of index count ÷ 3 is ≤ 6000.
  - `wheels_touch_ground`: for each wheel, hub y − radius (radius = half the POSITION extent in y) is within 0.05 of −0.5.
- [ ] **Step 2: Run `cd web && npx vitest run src/models.test.ts`.** Expected: FAIL (file missing).
- [ ] **Step 3: Write `make_cars.py`.** It clears the scene, defines the materials and builds three original bodies. Shapes:
  - **Wedge:** a low wedge built from a subdivided, beveled cube with its nose vertices pulled down and forward. Also a canopy, side intakes, a rear wing on two struts, and wheels of radius 0.36 front and 0.4 rear.
  - **Hot-rod:** a longer bonnet, a cabin set back, a chrome blower box with a scoop poking through the bonnet, side exhaust cylinders, flame decal planes just above the paint, and wheels of radius 0.34 front and 0.44 rear.
  - **Chunky:** a rounded, squashed bubble body (subdivision surface on a scaled cube), raked so it is higher at the rear, with a small spoiler and wheels of radius 0.32 front and 0.48 rear.
  - **Wheels:** a cylinder tyre, a rim disc and outline shells.

  Apply all transforms and modifiers, then export glTF binary (`export_format='GLB'`, Y-up, apply modifiers) to the path given after `--`.
- [ ] **Step 4: Generate the models.** Run `cd web && npm run models`; expected: the glb is written with no Python errors. Then run `npx vitest run src/models.test.ts`; expected: PASS.
- [ ] **Step 5: Look at the bodies.** Render a quick check from Blender (Eevee or Workbench): a PNG of each body at 3/4 view in the scratchpad. Iterate on the shapes until each reads as fast and cool, not a block.
- [ ] **Step 6: Commit** the script, the glb and the test.

### Task 4: Toon rendering foundation and car rigs

**Files:**
- Create: `web/src/toon.ts`, `web/src/cars.ts`, `web/src/carMotion.ts`, `web/src/carMotion.test.ts`
- Modify: `web/src/render.ts` (palette, use car rigs, sky, sun and shadows), `web/src/main.ts` (load models before the first match)

**Interfaces:**
- Produces in `toon.ts`:
  - `gradientMap(): THREE.DataTexture`, a shared 3-step map;
  - `toon(color: THREE.ColorRepresentation): THREE.MeshToonMaterial`;
  - `boxOutline(mesh: THREE.Mesh, thickness: number): THREE.Mesh`, a black back-face copy scaled by thickness.
- Produces in `cars.ts`:
  - `type CarModels = Record<0|1|2, THREE.Object3D>`
  - `loadCarModels(url: string): Promise<CarModels>`, which converts materials by name to toon/basic materials once.
  - `type CarRig = { root: THREE.Group; chassis: THREE.Object3D; wheels: THREE.Object3D[]; radii: number[]; spin: number }`
  - `makeCarRig(models: CarModels, kind: 0|1|2, color: number): CarRig`. It clones the body with a per-rig `Paint` material.
  - `updateCarRig(rig: CarRig, m: { speed: number; steer: number; throttle: number }, dt: number): void`
- Produces in `carMotion.ts`, all pure:
  - `wheelSpin(angle: number, speed: number, radius: number, dt: number): number`
  - `leanTarget(steer: number, speed: number, throttle: number): { roll: number; pitch: number }`
  - `approach(current: number, target: number, rate: number, dt: number): number`
- Produces in `render.ts`:
  - `CAR_COLORS` becomes `[0xff2d2d, 0x00b3ff, 0x39e600, 0xff2e88, 0xff8a00, 0xa64dff]`;
  - `createWorld(scene, game, models)`.

- [ ] **Step 1: Write the failing `carMotion.test.ts`.**
  - `wheelSpin(0, 10, 0.5, 0.1)` gives 2.
  - Negative speed spins backwards.
  - `leanTarget(1, 40, 0)`: roll = −0.105 (clamped, ±1e-6), pitch 0.
  - `leanTarget(0, 0, 1)`: pitch = −0.052 (squat). `leanTarget(0, 20, -1)`: pitch = +0.052 (dive).
  - `leanTarget(-1, 10, 0).roll > 0`.
  - `approach(0, 1, 10, 0.05)` is between 0 and 1, and `approach(0, 1, 10, 10)` gives 1.
- [ ] **Step 2: Run `npm test`.** Expected: FAIL.
- [ ] **Step 3: Implement the helpers.**
  - `roll = clamp(-steer * speed * 0.004, ±0.105)`
  - `pitch = clamp(-throttle * 0.052, ±0.052)`, but only braking (throttle < 0 at speed > 2) gives dive.
  - `approach` is exponential: `target + (current - target) * exp(-rate * dt)`.
- [ ] **Step 4: Implement the toon foundation, rigs and wiring.**
  - Rig motion: wheels spin about X; front wheels yaw by `steer · 0.45`; the chassis rotation gets roll and pitch via `approach` at rate 8.
  - Car meshes cast shadows.
  - Sky: a large back-side sphere with a vertical gradient shader. Fog colour matches the horizon.
  - Sun: shadow map 2048, shadow camera ±60 m around the player, updated each frame.
  - Cars use `body_kinds()` and `CAR_COLORS`, and `blinkVisible` still applies.
- [ ] **Step 5: Verify.** `npm test && npm run build` exits 0. Then take headless screenshots: the start of a match, and a 3/4 close-up with the camera moved temporarily via a debug hook that isn't committed. Cars must show their body shapes, outlines and colours, wheels must turn, and the flag beams must still be visible.
- [ ] **Step 6: Commit.**

### Task 5: Toy-town city

**Files:**
- Create: `web/src/city.ts`, `web/src/city.test.ts`
- Modify: `web/src/render.ts` (move ground, roads and buildings into `buildCity`)

**Interfaces:**
- Produces:
  - `buildCity(scene: THREE.Scene, game: GameHandle): { dispose(): void }`
  - pure `buildingStyle(index: number, height: number): { color: number; stepBack: { lowerHeight: number; upperScale: number } | null; props: ("tank" | "vent" | "billboard")[] }`

- [ ] **Step 1: Write the failing `city.test.ts`.**
  - `buildingStyle` is deterministic for the same index.
  - `stepBack.lowerHeight` is within [0.55h, 0.8h] and `upperScale` within [0.6, 0.85].
  - Over indices 0..200, about 25–50% have step-backs.
  - There are ≤ 3 props, and colours come from the pastel list.
- [ ] **Step 2: Run `npm test`.** Expected: FAIL.
- [ ] **Step 3: Implement `buildingStyle` and `buildCity`.**
  - **Buildings:** toon pastel with a canvas window texture. Set the UVs from world size so windows are about 3 m apart. A step-back is two boxes. Each building gets an outline box with thickness 0.15.
  - **Roofs:** a slightly darker cap slab, plus props as `InstancedMesh` per prop type.
  - **Walls:** brick-coloured toon.
  - **Roads:**
    - asphalt toon boxes (top at y 0.04, as in phase 1);
    - lane dashes 3 m long every 6 m, instanced, skipping junction squares;
    - zebra crossings: 6 stripes on each road mouth at a junction, instanced;
    - kerbs: 0.12 m high, 0.4 m wide strips along both road edges, skipping junction squares, instanced.
  - **Trees:** from `trees()`; an instanced trunk cylinder plus 2–3 overlapping canopy icospheres in greens, with outlines.
  - **Ground:** grass toon at y −0.1, with the camera near plane kept at 0.5 (phase-1 depth fix).
- [ ] **Step 4: Verify.** `npm test && npm run build` exits 0. Take headless screenshots: chase view at speed, plus a top-down shot with the temporary hook. Check the roads read clearly, kerbs and crossings show, trees sit on the verges, and buildings look toy-town. Then check `renderer.info.render.calls` ≤ 400 via the hook.
- [ ] **Step 5: Commit.**

### Task 6: Flags and pickup effects

**Files:**
- Create: `web/src/flags.ts`
- Modify: `web/src/render.ts` (use `createFlags`), `web/src/main.ts` (route `FlagCollected` with the car colour)

**Interfaces:**
- Produces `createFlags(scene: THREE.Scene, count: number) -> { update(flags: Float32Array, t: number): void; pickup(x: number, z: number, color: number): void; dispose(): void }`.

- [ ] **Step 1: Implement the flags.**
  - The flag is a toon pole with a gold ball on top, plus a chequered canvas-textured cloth whose vertices wave in a vertex shader or via CPU sin updates on a 10×6 plane. Keep the existing beam.
  - `pickup`: 24 small star sprites burst outward and fade over 0.8 s, from a pool capped at 120. A "+1" canvas sprite tinted with the car colour rises and fades over 1 s.
- [ ] **Step 2: Verify.** Build exits 0. Take a headless screenshot just after driving through a flag: the burst and "+1" are visible.
- [ ] **Step 3: Commit.**

### Task 7: Skid marks and tyre smoke

**Files:**
- Create: `web/src/skids.ts`, `web/src/skids.test.ts`
- Modify: `web/src/main.ts`

**Interfaces:**
- Produces:
  - pure `skidIntensity(lateral: number, throttle: number, speed: number): number`
  - pure `class Ring { constructor(capacity: number); push(): number; get size(): number }`. `push` returns the slot index to write, wrapping and overwriting the oldest.
  - `createSkids(scene: THREE.Scene, cars: CarRig[]) -> { update(tr: Float32Array, now: number, dt: number): void; dispose(): void }`

- [ ] **Step 1: Write the failing `skids.test.ts`.**
  - `skidIntensity(3, 0, 20) === 0`: under 4 m/s.
  - `skidIntensity(6, 0, 20) === 0`: ratio 0.3.
  - `skidIntensity(10, 0, 20) > 0`: ratio 0.5.
  - `skidIntensity(16, 0, 20) === 1`: ratio 0.8.
  - `skidIntensity(0, -1, 20) === 0.6`; `skidIntensity(0, -0.3, 20) === 0`; `skidIntensity(0, -1, 5) === 0`.
  - A slide and a hard brake together give the max of the two.
  - Ring: capacity 3 gives `push` results 0, 1, 2, 0, 1, and size stays at 3.
- [ ] **Step 2: Run `npm test`.** Expected: FAIL.
- [ ] **Step 3: Implement `createSkids`.**
  - Marks: one `BufferGeometry` with 4000 quad segments and a vertex alpha attribute, in a transparent dark material, at y 0.05 with polygon offset.
  - For each live car with intensity > 0, take the two rear-wheel world positions (from rig wheels RL/RR). Add a quad from the last position to the current one, for each wheel, into the slot from `Ring.push`. Restart the strip when intensity was 0 last frame.
  - Alpha = intensity × (1 − age/6 s). Ages are tracked per slot and refreshed each frame.
  - Smoke: pooled soft white sprites, capped at 150, spawned at rear wheels at about 30 per second × intensity. They grow, rise and fade over 1 s.
- [ ] **Step 4: Verify.** `npm test && npm run build` exits 0. Take a headless screenshot: low-grip player stats (10/4/1), holding W plus D at speed. Marks and smoke must show behind the car, and no marks may appear in a straight run.
- [ ] **Step 5: Commit.**

### Task 8: Cartoon explosions and speed lines

**Files:**
- Modify: `web/src/fx.ts`, which takes `models: CarModels` and the car rigs
- Create: `web/src/speedlines.ts`, `web/src/speedlines.test.ts`, `web/src/pool.ts`, `web/src/pool.test.ts`
- Modify: `web/src/main.ts`

**Interfaces:**
- Produces:
  - pure `speedLineIntensity(speed: number, topSpeed: number): number`
  - `createSpeedLines(): { update(intensity: number, dt: number): void; resize(): void; dispose(): void }`, a fixed 2D canvas overlay
  - `class Pool<T> { constructor(make: () => T, cap: number); take(): T | null; release(t: T): void; get live(): number }`
  - `createFx(scene, cars: CarRig[], models: CarModels, kinds: number[])` with the same `explode`, `spin`, `update` and `dispose`. `explode(x, z, car)` now also receives the car index.

- [ ] **Step 1: Write failing tests.**
  - Speed lines:
    - `speedLineIntensity(20, 50) === 0`: below 70%;
    - `speedLineIntensity(35, 50) === 0`;
    - `speedLineIntensity(42.5, 50) ≈ 0.5`;
    - `speedLineIntensity(60, 50) === 1`;
    - negative speeds use the absolute value.
  - Pool: cap 2 gives `take`, `take`, then `take() === null`. After a `release`, `take` succeeds again, and `live` is tracked.
- [ ] **Step 2: Run `npm test`.** Expected: FAIL.
- [ ] **Step 3: Implement.**
  - **Explosion on `BotExploded`:**
    - clone that car's body kind with a charred material (dark grey toon, keeping its outline);
    - launch it at 9 m/s up with random tumble, under gravity −25; it lands (y clamp at rest height), settles on its roof or side, and stays until `BotRespawned`, then vanishes in a puff;
    - the 4 cloned wheels fly out radially and bounce twice;
    - an orange toon fireball, 8–12 toon smoke-puff spheres expanding from grey to white, plus BOOM and stars as before.
    - Every particle comes from a `Pool` (cap 300).
    - `main.ts` passes the car index and calls `fx.respawned(car)` on `BotRespawned`.
  - **Speed lines:** 40 radial streaks drawn from the screen edges toward the centre. Opacity and length scale with intensity, re-randomised each frame. The canvas uses devicePixelRatio and follows window resize.
- [ ] **Step 4: Verify.** `npm test && npm run build` exits 0. Take headless screenshots: an explosion sequence at 0.2 s, 0.8 s and 1.8 s (triggered via the temporary hook), and the speed lines when holding W on a long straight with speed stat 10.
- [ ] **Step 5: Check resize.** Resize the viewport in playwright: the overlay matches the new size with no stretching.
- [ ] **Step 6: Commit.**

### Task 9: Start-screen car preview

**Files:**
- Create: `web/src/preview.ts`
- Modify: `web/src/menu.ts` (`showStart` takes a preview mount callback), `web/src/main.ts`, `web/src/style.css`

**Interfaces:**
- Produces `createPreview(container: HTMLElement, models: CarModels): { setKind(kind: 0|1|2): void; dispose(): void }`. It has its own small renderer: a slowly turning car on a turntable disc, in player colour `CAR_COLORS[0]`, with toon lighting.
- `showStart(onStart, initial?, onStats?: (s: StatValues) => void)`: `onStats` is called on load and on every slider change. `main.ts` maps it to `preview.setKind(body_for_stats(...))`.

- [ ] **Step 1: Implement** the preview, the callback and the layout. The preview sits to the right of the sliders, 260×160, with the body name ("WEDGE", "HOT-ROD", "CHUNKY") under it.
- [ ] **Step 2: Verify.** `npm test && npm run build` exits 0. Take headless screenshots of the start screen at stats 10/1/4, 1/10/4 and 1/4/10: three different bodies. The preview must be disposed when the match starts.
- [ ] **Step 3: Commit.**

### Task 10: Restart disposal, performance and visual pass

**Files:**
- Modify: `web/src/main.ts`, `web/src/render.ts`, `web/src/fx.ts`, `web/src/flags.ts`, `web/src/skids.ts`, `web/src/city.ts` (`dispose` wiring)

- [ ] **Step 1: Wire disposal.** `start()` calls a `dispose()` on the previous match: world, city, flags, skids, fx, speed lines and the scene traverse (geometries, materials, textures). The shared car models and gradient map are kept.
- [ ] **Step 2: Measure** with the temporary headless hook. Run 5× start → 10 s → force end (temporary hook) → Play Again. `renderer.info.memory.geometries` and `.textures` after the 5th start must be within ±5% of the values after the 1st. Then measure `renderer.info.render.calls` mid-match; it must be ≤ 400.
- [ ] **Step 3: Visual pass.** Play a full match headless with screenshots every 20 s. Check:
  - flag beams and HUD arrows are readable;
  - no z-fighting on roads, marks or kerbs;
  - cars look right from the chase camera;
  - explosions are funny.

  Fix what's off.
- [ ] **Step 4: Verify.** Run `cargo test -p game --lib && cd web && npm test && npm run build`; expected all pass. Remove the temporary hooks (`grep -n "__m" web/src` prints nothing).
- [ ] **Step 5: Commit.**
