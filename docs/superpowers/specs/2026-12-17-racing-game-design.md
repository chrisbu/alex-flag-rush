# Flag Rush — browser 3D arcade racer (design)

Working title. Date: 2026-12-17.

## Intent

A quick, single-player browser game for teens: cartoon-styled cars that feel genuinely fast,
racing bots around a seeded city grid to grab the most flags in 3 minutes. It is a "throw it
together" project, not a product. Order of work: **make it work first, then make it look good.**

## Goals

- Fun within seconds: pick stats, press start, drive.
- Cars feel fast (high top speed, snappy acceleration, camera that sells speed).
- Car stats visibly change how a car handles.
- Comedy: rammed bots spin out; bots that hit buildings explode in a silly way.
- Same seed → same map.

## Non-goals

- Multiplayer, accounts, persistence, leaderboards, mobile/touch controls, gamepad.
- Realistic vehicle simulation (suspension, rollover).
- Polished art in the first phase.

## Anti-goals

- Driving that feels floaty or sluggish: a game that works but isn't fast fails.
- Bots that get stuck forever or never score: the race has to be a contest.
- Over-engineering: no ECS frameworks, plugin systems or abstraction for its own sake.

## Gameplay rules

**Decided by the user**
- Player vs bot cars. Each car has three stats: **speed**, **cornering** and **grip**.
- Bots get random stats. The player sets their stats on the start screen.
- Map: a slightly randomised road grid generated from a seed, with solid buildings in the blocks.
- Flags sit at random spots on the roads. A car collects one by driving through it.
- Bots collect flags too. Most flags when the 3-minute timer runs out wins.
- A collected flag respawns after 10 s.
- The HUD has direction indicators pointing at the 3 flags closest to the player.
- Controls: WASD and arrow keys (left/right steer, up/W accelerate, down/S brake and then reverse).
- Player hits a building: bounces off and loses speed.
- Player hits a bot: the bot swerves or spins out.
- Bot hits a building: explodes humorously.

**Builder's calls (defaults, adjustable)**
- 5 bots.
- Stat budget: 15 points across the three stats, each from 1 to 10. Bots get a random valid
  split. The start screen has three sliders that rebalance to keep the total at 15.
- Map: a grid of about 8×8 blocks. Variation comes from:
  - slight per-block size jitter;
  - merging some adjacent blocks into big buildings (removing the road between them);
  - a few dead ends or missing segments.
  
  Every road cell must stay reachable from every other one.
- 8 flags active at once, each at a road position, spread out so they don't cluster.
- Exploded bot: the wreck lingers about 2 s, then the bot respawns on a random road spot with
  a short invulnerability blink. It keeps the flags it already scored.
- Seed: random by default, shown on the start screen and editable, so a good map can be replayed.
- Ties: shared win.
- A respawned flag appears at a new spread-out road spot, not where it was collected, so
  routes change all game.
- "3 nearest flags" means nearest in a straight line.
- A bot ramming the player is ordinary physics; only player→bot hits trigger the spin-out.
- The map edge is a ring of solid buildings or walls; there are no open edges to drive off.
- Camera: third-person chase cam. Field of view widens and a little shake kicks in at high
  speed to sell it.

## Constraints

- Runs in a modern desktop browser.
- All game logic in Rust compiled to WebAssembly: physics, map generation, bot AI, flags,
  timer and scoring.
- Rendering in three.js. Physics via the `rapier3d` Rust crate (not the Rapier JS package).
- Blender (`~/opt/blender-5.3.1-linux-x64/blender`) is available for the art phase.
- Test-driven where it pays off: the Rust game logic is unit-tested natively with `cargo test`.

## Approaches considered

**Car physics** (user chose the arcade model):
1. **Arcade model — chosen.** Each car is one Rapier dynamic body with roll and pitch locked.
   Custom driving code sets forces and velocities, so each stat maps to one parameter. Easy to
   make fast and fun.
2. Rapier's `DynamicRayCastVehicleController`: real wheels, suspension, rollover. Rejected:
   harder to tune at speed, the stats spread across many parameters, twitchy in tight streets.

**Rust/JS split** — one sensible way given the stack:
- Rust owns the whole simulation (`rapier3d` crate, built with `wasm-pack`). JS/TS is a thin
  shell for rendering, input, HUD and menus.
- Rejected: Rust rules plus the Rapier JS package. It puts physics state on the JS side and
  means two wasm modules.
- Rejected: Rust rendering (e.g. Bevy) instead of three.js. It drops the chosen renderer and
  slows iteration.

## Architecture

```
crates/game (Rust → wasm via wasm-bindgen / wasm-pack)
  map.rs      seeded grid generation → road graph + building boxes (pure, testable)
  car.rs      stats → handling params; arcade drive model applied to a Rapier body
  bot.rs      route on road graph (A*) to the best flag; waypoint steering; unstick logic
  flags.rs    spawn, pickup, 10 s respawn
  game.rs     world setup, step(), collision events → swerve / bounce / explode, timer, scores
  lib.rs      wasm-bindgen API
web/ (TypeScript + Vite + three.js)
  main.ts     start screen, game loop, input
  render.ts   scene build from map data; sync meshes from transform buffer
  hud.ts      timer, scores, 3 flag direction arrows
  fx.ts       explosions, spin-out effects (driven by Rust events)
```

**Boundary (per frame):** JS sends an input bitmask and `dt`. Rust steps the simulation at a fixed
60 Hz with an accumulator, then exposes:
- a `Float32Array` view of car transforms: position, quaternion and speed for each car;
- a drained list of events: `FlagCollected`, `FlagRespawned`, `BotExploded`, `BotRespawned`,
  `CarHit`, `GameOver`;
- read-only accessors for the timer, scores and the 3 nearest flags.

The map is sent once at start as data (road segments plus building boxes). JS builds meshes
from it.

**Arcade drive model, per car per tick:**
- forward force up to a top speed;
- steering yaw rate that falls off a little at high speed;
- lateral velocity damped toward zero at a rate set by grip, so low grip drifts;
- braking and reverse.

The stats feed these parameters through one mapping function.

**Collisions** (Rapier contact events, filtered by collider type):
- Player vs building: restitution bounce plus a speed penalty.
- Player vs bot: an impulse plus a spin torque on the bot, and its steering is overridden for
  about 1 s.
- Bot vs building, above a minimum impact speed: an explode event. The bot body is removed and
  respawns later. The minimum speed stops grazing scrapes from triggering explosions.
- Bot vs bot: ordinary physics.

## Phases

1. **Make it work:** primitive meshes (boxes for cars and buildings, flat road planes, pole
   flags), full rules, bots, HUD, start and end screens.
2. **Make it look good:** cartoon cars and buildings made with Blender Python scripts and exported
   as glTF, toon shading/outlines, explosion particles and debris, speed lines, sound if time
   allows.

## Testing

Native `cargo test` on:
- map generation: determinism per seed, connectivity, no flags inside buildings;
- the stats → parameters mapping;
- flag pickup and respawn timing;
- timer, scoring and the winner/tie result;
- bot route-finding on the road graph.

Driving feel and rendering are checked by playing.

## Left to the builder

- Exact tuning numbers: speeds, forces, grip curves, camera.
- Explosion comedy details.
- Visual style specifics in phase 2.
- Bot target choice beyond "nearest reachable flag".
