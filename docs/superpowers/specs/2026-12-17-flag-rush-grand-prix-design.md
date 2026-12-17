# Flag Rush — Grand Prix race mode (design)

## Intent and why
The game is a "throw it together" arcade racer for teens. Flag mode is a chaotic free-for-all.
The user wants a second mode on the start screen: a proper race on a designed circuit, in the spirit
of Brands Hatch and Monaco. All six cars line up on a grid and race 3 laps. Bots still explode when
they slam into things, which is the game's signature joke. A single hand-designed track was chosen
over seeded layouts, because racing is about learning corners and improving.

## Goals
- A start-screen mode choice: **FLAG RUSH** (unchanged) or **GRAND PRIX**.
- One original circuit, "Harbour Ring", about 2 km long, flat. The user approved this sketch;
  the lap runs clockwise, in the order start/finish straight → sweeping right-hander → back
  straight → street section with tunnel and chicane → hairpin → fast esses → straight:

```
        ┌──────── back straight ─────────┐
   fast │                                 │ sweeping
  esses ╲                                 ╱ right-hander
         ╲__    ┌─ tunnel ──┐            │
            ╲__╱            ╲   chicane  │
   hairpin  (               │  ╱╲╱      │
   ◄──╮     │   street      ╰─╯          │
      ╰─────╯   section                  │
              ═══ START / FINISH STRAIGHT ═══ (grid here, harbour wall alongside)
```

  - **Open half:** a long start/finish straight along a harbour wall, a fast sweeping right-hander
    and a back straight. Grass run-off before the barriers.
  - **Street half:** buildings tight to the barriers, a chicane, a short tunnel you drive through,
    and a slow hairpin. Fast esses link it back to the straight.
- **Grid and start:**
  - The grid is two staggered columns behind the start line, and the player gets a random slot.
  - A 3-2-1-GO countdown; no car moves before GO.
- **Laps:**
  - 3 laps. A lap counts only if the car passed every checkpoint in order.
  - Grass slows cars, so cutting a corner doesn't pay.
- **Collisions** are as in flag mode:
  - The player bounces off barriers and buildings and slows down.
  - A player ramming a bot makes the bot spin out.
  - A bot hitting a barrier or building at ≥ 16 m/s impact explodes.
- **Wrecked bots** reappear on the track centreline at their last checkpoint after the usual 2 s,
  facing the race direction, blinking while invulnerable, and carry on racing.
- **HUD:**
  - Position (P3/6), lap (2/3), the current lap time and best lap.
  - One arrow toward the next corner, replacing the flag arrows.
  - The countdown, big in the centre.
- **Finish:**
  - The race ends when the player crosses the line after lap 3.
  - The results screen shows the finishing order. Cars that already finished rank by finish time;
    the rest rank by laps done, then by distance round the lap.
  - Also shown: the player's total time and best lap.
  - Play Again returns to the start screen with GRAND PRIX selected and the same stats, as in
    flag mode. Each race rolls a fresh grid slot and fresh bot stats.
- **Everything from the look and sound passes works in race mode:** car bodies and colours, skids,
  explosions, speed lines, the engine and other sounds, M to mute, and the car preview.

## Non-goals
- Elevation, banking, jumps.
- Multiple tracks, a track editor, seeded tracks.
- Saved lap records across sessions.
- Changing flag mode in any way.
- Car-to-car damage, pit stops, penalties.

## Anti-goals
- Bots exploding constantly. Fewer than about one explosion per bot per lap on average is the bar;
  most should happen in the street half.
- Bots that can't get round the track: stuck on barriers, turning round, or driving the wrong way.
- A track where corner cutting or barrier-riding beats driving properly.
- The player losing with no chance. Bots must be beatable. Since bots roll random stats, this is
  checked as a test condition: a scripted 5/5/5 driver following the racing line should finish
  in the top 3.

## Constraints
- Logic in Rust; TS only draws, plays sound and handles input. This is the same as phase 1.
- The car drive model (`car.rs`) and the stat formulas are shared with flag mode. Race mode adds
  only a grass speed cap.
- Performance target as before: 60 fps on integrated graphics, under 400 draw calls.

## Approaches
- **Chosen:** a separate race simulation (`Race`, new `RaceHandle`), sharing the car drive,
  physics wrapper, stats and RNG. The track is a closed centreline spline defined in Rust code.
  Rust samples it for colliders, progress and bot lines; TS samples the same data (exported from
  Rust) for meshes. This keeps flag mode untouched and both modes simple.
- **Rejected:** adding a `Mode` enum inside `Game`. Flags, the map grid, routing and scoring are
  woven through it, so every function would branch.
- **Rejected:** modelling the track in Blender and loading a collision mesh. Rust would need to
  parse glTF or receive a trimesh, the track becomes harder to tweak, and progress and bot lines
  still need a centreline.

## Design

### Rust
- **`track.rs`:**
  - `Track::harbour_ring()` builds a closed Catmull-Rom centreline from hand-placed control
    points, each with `(x, z, half_width, runoff)`.
  - It samples every ~2 m into `samples: Vec<TrackSample { pos, dir, half_width, runoff, s }>`,
    where `s` is arc length.
  - Derived data:
    - **Barriers:** polylines on both sides at `half_width + runoff`, as straight segments.
    - **Street buildings:** oriented boxes just outside the barriers on the street-half samples.
    - **Tunnel span:** an `s` range.
    - **Checkpoints:** `CHECKPOINTS` = 8 evenly spaced in `s`; checkpoint 0 is the start line.
    - **Grid slots:** 6 slots behind the start line in a 2-wide stagger, 8 m apart.
  - Queries:
    - `project(p, hint) -> (index, s, lateral)`: a local search around the hint index, for speed.
    - `on_track(lateral, sample)`: |lateral| ≤ half_width.
    - `point_at(s) -> (pos, dir)`.
    - `curvature_at(s)`.
- **`physics.rs`:** `Physics::new` takes a list of static shapes, `Static::Box { center, half,
  yaw, height }` or `Static::Cylinder`. `Map` converts itself into that list, so flag mode
  behaves identically.
- **`race.rs`:**
  - `Race::new(player: Stats, grid_seed: u32)`:
    - shuffles grid slots with the seed, so the player gets a random slot;
    - bots get `Stats::random`, as in flag mode;
    - `countdown = 3.0`, and inputs are ignored until it reaches 0.
  - Per car: `lap`, `next_checkpoint`, `s`, `finished_at: Option<f32>`, `best_lap`, `lap_start`.
  - **Lap rule:** passing checkpoint k (its `s` crossed going forward) advances
    `next_checkpoint`. Crossing the start line with `next_checkpoint == 0` (all 8 done) completes
    a lap.
  - **Grass:** if a car is off-track, its forward speed is capped at `GRASS_TOP` = 0.5 × its top
    speed. Speed above the cap bleeds off at 20 m/s².
  - **Collisions:** the same rules and constants as `game.rs`. The shared rules move to a module
    both use: wall bounce for the player, explode for bots, ram spin, `PlayerBump`.
  - **Respawn:** a wrecked bot reappears at its last passed checkpoint on the centreline, nudged
    forward to the nearest spot ≥ 6 m from any other car.
  - **Events (serde tag `type`):**
    - existing: `CarHit`, `PlayerBump`, `BotExploded`, `BotRespawned`;
    - new: `Countdown { n }` (3, 2, 1, 0 = GO), `LapCompleted { car, lap, time }` and
      `RaceFinished { order: Vec<usize>, player_time, best_lap }`.
- **`racebot.rs`:**
  - **Steering:** pure pursuit toward a point `LOOKAHEAD = 8 + 0.35 × speed` metres ahead along
    the centreline, offset by a per-bot preferred lateral line (±2 m, slowly varying).
  - **Speed:** look ahead along `s` over the stopping distance. Target speed is the minimum over
    that window of `v_max(κ) = turn_rate / (κ + 0.35·turn_rate/top_speed)`, which is the drive
    model's yaw-rate limit, times a per-bot `bravery` in 0.9–1.08. Braking happens when current
    speed exceeds the target allowed by `PLAN_DECEL`. Bravery above 1 is what makes some bots crash.
  - **Unstick:** reverse after 1.5 s stuck, as in flag mode.
  - **Spacing:** if another car is within 6 m ahead in a ±15° cone, shift the lateral line to
    overtake.
- **`lib.rs`:**
  - `RaceHandle` mirrors `GameHandle`'s common methods: `step`, `transforms`, `body_kinds`,
    `top_speeds`, `drain_events`.
  - Track getters:
    - `track_samples()`: x, z, dirx, dirz, half_width, runoff per sample;
    - `barriers()`;
    - `street_buildings()`;
    - `tunnel()`: s0, s1;
    - `start_line()`;
    - `grid()`.
  - Race state: `positions()` (car order), `laps()`, `lap_time()`, `best_lap()`, `countdown()`,
    and `next_corner()` (the position of the next sample with κ above a threshold).

### TS
- **Menu:**
  - The start screen gets a mode toggle (two big pill buttons above the sliders). The seed field is
    shown only for FLAG RUSH.
  - `showStart` reports the mode; Play Again keeps it.
- **`raceScene.ts`:** builds the circuit from the exported track data:
  - asphalt ribbon mesh;
  - red-and-white kerb strips on the inside of corners where κ is high;
  - grass;
  - barriers: armco-style rails in the open half, concrete walls with sponsor-free coloured
    panels in the street half;
  - toy-town street buildings reusing `city.ts` building styling;
  - tunnel: a roof plus walls, darker inside;
  - harbour water plane with a few toon boats;
  - a chequered start/finish line with a gantry, and grid boxes;
  - grandstand blocks on the open straight.
- **`main.ts`:** splits into per-mode match setup. Cars, skids, fx, speed lines and audio are reused
  unchanged; flags and the city are flag-mode only.
- **`raceHud.ts`:** position, lap, lap timer and best lap, the corner arrow, and the countdown
  (with a beep per number and a higher GO beep via `audio.ts`).
- **Results:** `showRaceEnd(order, names, playerTime, bestLap, onAgain)`, styled like `showEnd`.

## Builder's calls
- Play Again matches flag mode: back to the start screen with the mode remembered, then a fresh
  grid and fresh bots.
- Bots that have finished keep driving laps until the race ends; they can still explode.
- Cars start behind the line with checkpoint 0 already passed, so crossing the line first starts
  lap 1.

## Left to the builder
- The exact control points, so long as the lap is 1.8–2.2 km and the shape matches the sketch.
  Widths: about 14 m in the open half (runoff 10–14 m), about 11 m in the street half (runoff 0).
  Minimum radius about 14 m at the hairpin.
- Tuning constants: lookahead, bravery range, grass bleed, kerb threshold.
- Prop dressing details: boats, grandstands, gantry.
