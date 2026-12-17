# Flag Rush — Phase 2 "make it look good" (design)

Date: 2026-12-17. Builds on `2026-12-17-racing-game-design.md` and the merged phase 1 (`main`).

## Intent

Phase 1 plays well but looks like grey boxes. Phase 2 gives it a cartoon toy-car look: stylised supercars that look cool and fast, in vibrant colours, in a bright toy-town city. The user's reference is a cartoon take on die-cast toy cars. All designs are original; nothing copies an existing brand, logo or real car.

## Goals

- **Cars** look like fast, cool toy supercars, not blocks. Each has its own vibrant colour.
- **Skids:** tyre marks and tyre smoke when cars slide, brake hard or spin out.
- **City:** looks like a cartoon toy town. It frames the cars without competing with them.
- **Pickups and crashes** are more fun to watch.
- **Speed** is clearly felt at the top end.

## Non-goals

- Sound.
- Gameplay or tuning changes. The one exception is that trees become solid (see Decided).
- Mobile/touch.
- New game modes or maps.

## Anti-goals

- Visuals that hide game information: flag beams and HUD arrows must stay readable.
- Models that don't match their collision shapes: you mustn't hit invisible things or pass through visible ones.
- Dropping below ~50 fps on a typical laptop integrated GPU.
- Copying Hot Wheels or any other brand: no logos, names, livery or real car shapes.

## Decided with the user

**Car bodies.** There are three original body styles, mixed across the field:
- **Wedge supercar:** a low, sharp nose, glass canopy, side intake and a big rear wing. Coloured wheel rims.
- **Chunky toy:** a bubbly, squashed body with huge rear wheels and a raked stance.
- **Hot-rod supercar:** a supercar cabin with a chrome blower through the bonnet, side exhaust pipes and flame paint.

Each car has a thick black cartoon outline and glossy, vibrant paint, and every car has a different colour.

**Body follows a car's strongest stat:**

| Strongest stat | Body |
|---|---|
| speed | wedge |
| cornering | hot-rod |
| grip | chunky |

Ties are broken in the order speed, cornering, grip. The player's car follows the start-screen sliders, and the start screen shows a live, rotating preview of it. The player's colour is fixed to palette slot 0 (there is no colour picker), so bots keep distinct colours and the HUD colours still match by car index.

**Motion:** wheels spin with speed, front wheels steer, and the body leans into corners and squats or dives under throttle and braking. All of this is visual only.

**Skids:** dark tyre marks from the rear wheels fade over a few seconds, with puffs of white tyre smoke. They appear when a car slides sideways, brakes hard, or spins after being rammed. Low-grip cars drift more, so they leave more marks.

**City:**
- **Buildings:** soft pastels so the cars pop, with window grids, rooftop props (water tanks, vents, the odd billboard) and some step-backs.
- **Roads:** lane dashes, crossings at junctions and kerbs.
- **Trees:** cartoon trees on the grass verges.

**Shading:** cartoon (banded) shading with thick outlines on cars and buildings, a soft sun, and shadows under the cars.

**Flags:** a chunky chequered flag on a pole. The glowing beam stays. A pickup gives a sparkle burst and a "+1" pop.

**Explosions:**
- cartoon smoke-puff clouds;
- the car flips up into the air;
- its wheels bounce away separately;
- it lands as a charred wreck;
- "BOOM!" and stars stay.

**Speed lines:** streaks at the screen edges near top speed. They add to the existing FOV widening and shake.

## Approaches (the user handed over the how; these are the builder's picks)

1. **Car models: a Blender Python script, chosen over code-built geometry in three.js.**
   - The script outputs one glTF file with three bodies. Wheels are separate nodes. Paint is a named material that the game tints at runtime.
   - Trade-off: it adds a tool step. But Blender's curves and bevels give the "not blocks" look the user asked for, and the user supplied Blender for this.
2. **Outlines: inverted hull, chosen over a screen-space edge-detection pass.**
   - Cars: the outline shell is baked in Blender (Solidify modifier with flipped normals, black material).
   - Buildings, trees and props: three.js adds a slightly larger back-face copy.
   - Trade-off: it doesn't outline every crease. But it's cheap, crisp at speed, and needs no post-processing pipeline.
3. **Skid and lean data comes from Rust, rather than being derived in TS from frame deltas.**
   - Rust already knows each car's lateral slip and inputs. It exposes them, and TS only decides how to draw.
   - This keeps phase 1's "all logic in Rust" split.

## Design

### Rust (`crates/game`) changes
- **Car data:** `car_transforms` grows from 9 to 12 floats per car. The new fields are lateral speed (signed, m/s, + = sliding right), applied steer (−1..1), and applied throttle (−1..1). A spinning bot reports 0 for steer and throttle.
- **Trees, generated with the map:**
  - `Map` gains `trees: Vec<V2>`. They're seeded, placed on the 3 m verges between kerb and building, never at junction corners or across a filler-building gap, and spaced at least 9 m apart.
  - Physics adds a static cylinder per tree (radius 0.6 m, height 4 m), tagged `Building`. A tree therefore bounces the player and can explode a bot, like any solid.
- **Wasm API:**
  - `GameHandle` gains `trees() -> Vec<f32>` (x, z pairs).
  - `GameHandle` gains `body_kinds() -> Vec<u8>` (0 = wedge, 1 = hot-rod, 2 = chunky, from `car_stats`).
  - The body rule lives in Rust, so TS never duplicates it. The start screen calls a wasm-exported free function `body_for_stats(speed, cornering, grip) -> u8`.

### Models (`tools/blender/make_cars.py` → `web/public/models/cars.glb`)
- **Running it:** headless Blender (`$BLENDER_BIN -b -P …`), via the npm script `models`. The `.glb` is committed, so building the game doesn't need Blender.
- **Node naming:** root nodes `body_wedge`, `body_hotrod` and `body_chunky`. Each has children:
  - `chassis` (meshes using materials `Paint`, `Glass`, `Trim`, `Chrome`, `Outline`);
  - `wheel_FL`, `wheel_FR`, `wheel_RL`, `wheel_RR`, each a wheel with its own outline, origin at the hub, spinning about local X.
- **Size and position:**
  - Local origin at the physics body centre.
  - The ground plane is at y = −0.5.
  - Front is +Z.
  - Each body fits within x ±1.1, z ±2.15, y −0.5..+0.9. Physics is ±1 × ±2 × ±0.5, so wheels may poke out up to 0.1 m sideways, and wings and blowers rise above the box.
- **Polygon budget:** ≤ 6k triangles per body, wheels included.
- **Flame decal:** the hot-rod's flames are a separate `Flames` material mesh, a coloured contrast against the paint.

### Rendering (`web/src`)
- **Toon shading:** `MeshToonMaterial` with a shared 3-step gradient map everywhere.
- **Shadows:** a directional sun casts shadows, with the shadow camera following the player.
- **Sky:** a gradient sky dome with matching fog.
- **Cars:**
  - load `cars.glb` once and clone the body for each car;
  - replace `Paint` with the car's vibrant colour from a new palette (6 hues, high saturation);
  - per frame: wheel spin `angle += speed / r · dt`, front-wheel yaw `= steer · 0.45 rad`;
  - body roll `= clamp(−steer · speed · k, ±6°)` and pitch from throttle (±3°), both smoothed;
  - `blinkVisible` (phase 1) still applies.
- **City:**
  - **Buildings:** toon pastel material with a canvas-generated window texture, mapped in world units. Some get a step-back made from two boxes, both inside the collision box: a lower full-footprint block, and a narrower upper block up to full height. Rooftop props are drawn with `InstancedMesh`, chosen from a hash of the building index. Each building gets a scaled back-face outline box.
  - **Roads:** dark asphalt; lane dashes and junction crossings as instanced thin quads; a kerb strip at road edges 0.12 m high, visual only.
  - **Trees:** toon trunk plus a rounded canopy, instanced, at `trees()` positions.
- **Flags:** a chequered canvas texture on a waving cloth, plus the beam (kept). On `FlagCollected`, a sparkle burst and a "+1" sprite tinted with the collecting car's colour.
- **Skids:**
  - The emission rule is a pure function, `skidIntensity(lateralSpeed, throttle, speed)` → 0..1. Marks are for real slides, not every corner. Measured steady-state slip is about v·ω/grip, around 6 m/s for a 5/5/5 car at 20 m/s. So the rule is:
    - **Slide:** |lateral| > 4 m/s **and** |lateral| / max(speed, 1) > 0.35. Intensity rises to 1 at a ratio of 0.8.
    - **Hard brake:** throttle ≤ −0.5 at speed > 8 m/s, at intensity 0.6. Bot corner braking (−0.3) leaves no marks, but the player's full brake does.
    - **Spin-out:** produces large lateral slip, so it marks through the slide rule.
    - **Expected result:** low-grip cars drift and mark often, and grippy cars mark only when thrown around.
  - **Marks:** quads from both rear-wheel positions go into one ring-buffer mesh (cap 4000 segments). Alpha fades out over 6 s.
  - **Smoke:** pooled sprites, at a rate proportional to intensity.
- **Explosions (on `BotExploded`):**
  - the car's model is cloned with a charred material, launched up with tumble, and lands and rests for `WRECK_TIME`;
  - its 4 wheels fly off and bounce;
  - toon smoke-puff spheres and the fireball;
  - BOOM text and stars;
  - when `BotRespawned` arrives, the wreck disappears in a puff.
- **Speed lines:** a 2D canvas overlay of radial streaks. The pure function `speedLineIntensity(speed, topSpeed)` → 0 below 70% of top speed, rising to 1 at 100%.
- **Start screen:** the stat panel gets a small three.js preview of the player's body (from `body_for_stats`), in the player's colour (palette slot 0), turning slowly.

### Performance
Instancing for dashes, props and trees. Static city meshes are merged where possible, and shadow casting is limited to cars and buildings. Target: 60 fps at 1080p on integrated graphics; 50 fps minimum.

## Testing
- **Rust:**
  - the new transform fields (sign of lateral speed while drifting; inputs echoed; zero while spinning);
  - `body_for_stats` table and ties;
  - trees deterministic, on verges, spaced, never on road or in buildings;
  - a tree bounces the player.
- **TS (vitest):** `skidIntensity`, `speedLineIntensity`, wheel-spin and lean helpers, and a glb check. The check parses `cars.glb`'s JSON chunk and asserts the required node and material names, plus the bounds of the body accessors (min/max) from the size rules.
- **Visual:** headless-browser screenshots of each body, a skid, an explosion sequence and the city. Checks: frame rate, and that the flag beams are still readable.

## Builder's calls (adjustable)
- There is no colour picker. The player is always palette slot 0.
- Exploding bots' flipping wrecks and loose wheels are visual only, so they can be driven through. Rust removes the body on explosion, as in phase 1, and making wrecks solid would be a gameplay change (a non-goal).
- The palette, roll and pitch limits, outline thickness, tree spacing and the props list.
- Tree colliders are cylinders. The user approved trees on the verges, and making them solid follows the "nothing visible is fake" anti-goal.

## Left to the builder
Exact model shapes within the size rules, texture art, particle counts and timings, and the sky colours.
