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
use physics::Static;
use race::Race;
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

/// JS-facing handle to one Grand Prix race. Thin delegation to `Race`.
#[wasm_bindgen]
pub struct RaceHandle(Race);

#[wasm_bindgen]
impl RaceHandle {
    /// Lines up a race; `grid_seed` picks the player's slot and the bots. Fails if the stat split is invalid.
    #[wasm_bindgen(constructor)]
    pub fn new(grid_seed: u32, speed: u8, cornering: u8, grip: u8) -> Result<RaceHandle, JsError> {
        let stats = Stats::new(speed, cornering, grip)?;
        Ok(RaceHandle(Race::new(stats, grid_seed)))
    }

    /// Advances real time `dt` seconds with the player's key bitmask.
    pub fn step(&mut self, dt: f32, input: u32) {
        self.0.step(dt, input);
    }

    /// Same layout as `GameHandle::transforms`.
    pub fn transforms(&self) -> Vec<f32> {
        self.0.car_transforms()
    }

    /// Body style index per car, player first.
    pub fn body_kinds(&self) -> Vec<u8> {
        self.0.car_stats().iter().map(|s| s.body() as u8).collect()
    }

    /// Top speed (m/s) per car, player first.
    pub fn top_speeds(&self) -> Vec<f32> {
        self.0.top_speeds()
    }

    /// JSON array of events since the last call.
    pub fn drain_events(&mut self) -> String {
        serde_json::to_string(&self.0.drain_events()).expect("events serialize")
    }

    /// 6 floats per centreline sample: x, z, dir x, dir z, half width, runoff.
    pub fn track_samples(&self) -> Vec<f32> {
        self.0.track().samples.iter().flat_map(|s| [s.pos.x, s.pos.z, s.dir.x, s.dir.z, s.half_width, s.runoff]).collect()
    }

    /// 1 per sample: whether it is in the street half.
    pub fn street_flags(&self) -> Vec<u8> {
        self.0.track().samples.iter().map(|s| s.street as u8).collect()
    }

    /// Left then right closed barrier polylines, each as a count n followed by n × (x, z).
    pub fn barriers(&self) -> Vec<f32> {
        self.0.track().barriers.iter().flat_map(|side| std::iter::once(side.len() as f32).chain(side.iter().flat_map(|p| [p.x, p.z]))).collect()
    }

    /// 6 floats per street building: cx, cz, hx, hz, yaw, height.
    pub fn buildings(&self) -> Vec<f32> {
        self.0
            .track()
            .buildings
            .iter()
            .flat_map(|b| match *b {
                Static::Box { center, half, yaw, height } => [center.x, center.z, half.x, half.z, yaw, height],
                Static::Cylinder { .. } => unreachable!("street buildings are boxes"),
            })
            .collect()
    }

    /// Tunnel start and end along the lap, metres.
    pub fn tunnel(&self) -> Vec<f32> {
        let (a, b) = self.0.track().tunnel;
        vec![a, b]
    }

    /// Lap length in metres.
    pub fn track_length(&self) -> f32 {
        self.0.track().length
    }

    /// 3 floats per grid slot, pole first: x, z, yaw.
    pub fn grid(&self) -> Vec<f32> {
        self.0.track().grid.iter().flat_map(|&(p, yaw)| [p.x, p.z, yaw]).collect()
    }

    /// Car indices in race order.
    pub fn positions(&self) -> Vec<u32> {
        self.0.positions().into_iter().map(|i| i as u32).collect()
    }

    /// Completed laps per car, player first.
    pub fn laps(&self) -> Vec<u32> {
        self.0.laps()
    }

    /// The player's current lap time, seconds.
    pub fn lap_time(&self) -> f32 {
        self.0.lap_time()
    }

    /// The player's best lap, or a negative number before one is set.
    pub fn best_lap(&self) -> f32 {
        let b = self.0.best_lap();
        if b.is_finite() { b } else { -1.0 }
    }

    /// Seconds before GO.
    pub fn countdown(&self) -> f32 {
        self.0.countdown()
    }

    /// x, z of the next corner ahead of the player.
    pub fn next_corner(&self) -> Vec<f32> {
        let p = self.0.next_corner();
        vec![p.x, p.z]
    }

    /// Whether the player has finished.
    pub fn is_over(&self) -> bool {
        self.0.is_over()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn race_handle_smoke() {
        let mut r = RaceHandle::new(7, 5, 5, 5).unwrap();
        r.step(1.0, 1);
        assert_eq!(r.transforms().len(), 72);
        let samples = r.track_samples();
        assert!(!samples.is_empty() && samples.len() % 6 == 0);
        assert_eq!(r.street_flags().len(), samples.len() / 6);
        let b = r.barriers();
        let n_left = b[0] as usize;
        let n_right = b[1 + 2 * n_left] as usize;
        assert_eq!(b.len(), 2 + 2 * (n_left + n_right));
        assert_eq!(r.buildings().len() % 6, 0);
        assert_eq!(r.grid().len(), 18);
        assert_eq!(r.positions().len(), 6);
        assert!(r.drain_events().contains("Countdown"));
    }
}
