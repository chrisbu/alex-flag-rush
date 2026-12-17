# Flag Rush — sound and coasting (short design)

## Intent
The look pass made the game feel good to see. This round makes it feel good to hear, and fixes
coasting, which barely slows the car (4 m/s², about 11 s from top speed to a stop).

## Decided with the user
- **Coasting:** the car loses about half its speed in 2–3 s after you release the accelerator, and
  rolls to a stop in about 6 s from top speed. This is drag-like: strong at speed, gentle near the end.
- **Sound:**
  - Synthesised in the browser with Web Audio; no sound files.
  - **Engine:** pitch and loudness follow speed and throttle, with fake gear shifts. Only the
    player's engine plays.
  - **Skids:** tyre squeal plus hiss, using the same "real slide or hard brake" rule as the tyre
    marks.
  - **Bash:** a thud and clang when the player hits a building or a bot, louder for harder hits.
  - **Boom:** a cartoon explosion for exploding bots, quieter with distance.
  - **Ding:** when the player grabs a flag.
  - **Controls:** M mutes; sound starts on the START click, because browsers need a user gesture.

## Approaches
- **Chosen:** Web Audio synthesis. No assets and no licensing, and it is easy to drive from game
  data.
- **Not chosen:** recorded samples. They sound more realistic but need sourcing and licences, and
  a looping engine sample is hard to pitch convincingly.

## Design
- **Rust:**
  - Coast deceleration becomes `COAST_BASE + COAST_PER_SPEED * |v|`, with 4.6 m/s² and 0.15 /s.
    Solved for v₀ = 45: about 21 m/s after 2.5 s, stopped at about 6 s.
  - New event `PlayerBump { impact }`, emitted when the player hits a building or a car.
    `impact` is the speed lost (building) or the closing speed (car), in m/s.
  - Bots must still score normally; the existing bot tests guard this.
- **TS `audio.ts`:**
  - One `AudioContext` for the session, with master gain and mute.
  - Per match, start engine and skid voices and stop them at the end.
  - One-shot voices: bash, boom, ding.
  - Pure helpers, unit-tested:
    - `engineNote(speed, topSpeed, throttle) → {freq, gain}`
    - `bashGain(impact)`
    - `distanceGain(d)`

## Builder's calls
- **Gears:** 5 fake gears. The note runs 55–220 Hz, and each upshift drops it back.
- **Boom range:** inaudible beyond 250 m.
- **Bash threshold:** silent below 2 m/s of impact.
- **Bot pickups:** silent, so dings always mean you scored.
