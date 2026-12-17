pub mod bot;
pub mod car;
pub mod collide;
pub mod flags;
pub mod game;
pub mod map;
pub mod physics;
pub mod race;
pub mod racebot;
pub mod rng;
pub mod rules;
pub mod stats;
pub mod track;

use game::Game;
use stats::Stats;
use wasm_bindgen::prelude::*;

/// Body style index (0 wedge, 1 hot-rod, 2 chunky) for a stat split.
#[wasm_bindgen]
pub fn body_for_stats(speed: u8, cornering: u8, grip: u8) -> u8 {
    Stats { speed, cornering, grip }.body() as u8
}

/// JS-facing handle to one match. Thin delegation to `Game`.
#[wasm_bindgen]
pub struct GameHandle(Game);

#[wasm_bindgen]
impl GameHandle {
    /// Starts a match; fails if the stat split is invalid.
    #[wasm_bindgen(constructor)]
    pub fn new(seed: u32, speed: u8, cornering: u8, grip: u8) -> Result<GameHandle, JsError> {
        let stats = Stats::new(speed, cornering, grip)?;
        Ok(GameHandle(Game::new(seed, stats)))
    }

    /// Advances real time `dt` seconds with the player's key bitmask.
    pub fn step(&mut self, dt: f32, input: u32) {
        self.0.step(dt, input);
    }

    /// 12 floats per car: x, y, z, qx, qy, qz, qw, forward speed, alive,
    /// lateral speed, applied steer, applied throttle.
    pub fn transforms(&self) -> Vec<f32> {
        self.0.car_transforms()
    }

    /// 5 floats per box (cx, cz, hx, hz, height): buildings, then walls.
    pub fn buildings(&self) -> Vec<f32> {
        let m = self.0.map();
        m.buildings
            .iter()
            .chain(m.walls.iter())
            .flat_map(|b| [b.center.x, b.center.z, b.half.x, b.half.z, b.height])
            .collect()
    }

    /// 4 floats per road edge: x0, z0, x1, z1.
    pub fn roads(&self) -> Vec<f32> {
        let m = self.0.map();
        m.edges
            .iter()
            .flat_map(|&(a, b)| {
                let (p, q) = (m.node_pos(a), m.node_pos(b));
                [p.x, p.z, q.x, q.z]
            })
            .collect()
    }

    /// 2 floats per tree: x, z.
    pub fn trees(&self) -> Vec<f32> {
        self.0.map().trees.iter().flat_map(|t| [t.x, t.z]).collect()
    }

    /// Road surface width in metres.
    pub fn road_width(&self) -> f32 {
        self.0.map().road_width
    }

    /// 3 floats per flag: x, z, active (0/1).
    pub fn flags(&self) -> Vec<f32> {
        self.0
            .flags()
            .list
            .iter()
            .flat_map(|f| [f.pos.x, f.pos.z, if f.is_active() { 1.0 } else { 0.0 }])
            .collect()
    }

    /// Up to 3 × (x, z) of the active flags nearest the player.
    pub fn nearest_flags(&self) -> Vec<f32> {
        self.0.nearest_flags(3).iter().flat_map(|p| [p.x, p.z]).collect()
    }

    /// Flags collected per car, player first.
    pub fn scores(&self) -> Vec<u32> {
        self.0.scores().to_vec()
    }

    /// 3 per car: speed, cornering, grip.
    pub fn car_stats(&self) -> Vec<u8> {
        self.0.car_stats().iter().flat_map(|s| [s.speed, s.cornering, s.grip]).collect()
    }

    /// Body style index per car, player first.
    pub fn body_kinds(&self) -> Vec<u8> {
        self.0.car_stats().iter().map(|s| s.body() as u8).collect()
    }

    /// Top speed (m/s) per car, player first.
    pub fn top_speeds(&self) -> Vec<f32> {
        self.0.top_speeds()
    }

    /// Seconds left in the match.
    pub fn time_left(&self) -> f32 {
        self.0.time_left()
    }

    /// JSON array of events since the last call.
    pub fn drain_events(&mut self) -> String {
        serde_json::to_string(&self.0.drain_events()).expect("events serialize")
    }
}
