use crate::bot::{BotBrain, CarView};
use crate::car::{DriveInput, decode_input, drive, forward_speed, yaw_of};
pub use crate::collide::{CAR_STRIDE, EXPLODE_SPEED, INVULN_TIME, SPIN_TIME, SPIN_YAW_RATE, WALL_SPEED_KEEP, WRECK_TIME};
use crate::collide::{Car, before_step, car_pos, car_transforms, handle_contact, place_body, pose_of};
use crate::flags::{Flags, spread_point};
use crate::map::{GRID, Map, V2};
use crate::physics::Physics;
use crate::rng::Rng;
use crate::rules::Match;
use crate::stats::Stats;
use rapier3d::prelude::*;
use serde::Serialize;

pub const BOT_COUNT: usize = 5;
pub const FIXED_DT: f32 = 1.0 / 60.0;
pub const MAX_SUBSTEPS: usize = 8;
pub const FALL_Y: f32 = -5.0;

/// Things the renderer reacts to.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "type")]
pub enum Event {
    FlagCollected { flag: usize, car: usize },
    CarHit { car: usize },
    /// The player hit a building or a car; `impact` is speed lost or closing speed, m/s.
    PlayerBump { impact: f32 },
    BotExploded { car: usize, x: f32, z: f32 },
    BotRespawned { car: usize },
    GameOver { winners: Vec<usize> },
    /// Seconds left on the start lights; 0 is GO.
    Countdown { n: u32 },
    LapCompleted { car: usize, lap: u32, time: f32 },
    RaceFinished { order: Vec<usize>, player_time: f32, best_lap: f32 },
}

/// A whole match: world, cars, flags, clock.
pub struct Game {
    map: Map,
    physics: Physics,
    rng: Rng,
    flags: Flags,
    rules: Match,
    cars: Vec<Car<BotBrain>>,
    events: Vec<Event>,
    acc: f32,
    bots_frozen: bool,
}

fn road_yaw(map: &Map, p: V2) -> f32 {
    let (a, b) = map.edges[map.nearest_edge(p)];
    let d = map.node_pos(b).sub(map.node_pos(a));
    d.x.atan2(d.z)
}

impl Game {
    /// Starts a match on map `seed` with the player's chosen stats.
    pub fn new(seed: u32, player: Stats) -> Game {
        let map = Map::generate(seed);
        let mut physics = Physics::new(&map.statics());
        let mut rng = Rng::new(seed as u64 ^ 0xF1A6_0000);
        let flags = Flags::new(&map, &mut rng);

        let mut nodes: Vec<usize> = (0..GRID * GRID).collect();
        for i in (1..nodes.len()).rev() {
            nodes.swap(i, rng.range_usize(0, i + 1));
        }
        let mut cars = Vec::new();
        for i in 0..=BOT_COUNT {
            let n = nodes[i];
            let nb = map.neighbors(n)[0];
            let d = map.node_pos(nb).sub(map.node_pos(n));
            let stats = if i == 0 { player } else { Stats::random(&mut rng) };
            let pos = map.node_pos(n);
            let yaw = d.x.atan2(d.z);
            let body = physics.add_car(i, pos, yaw);
            let car = Car::new(body, stats, BotBrain::new(), &physics);
            cars.push(car);
        }
        let n = cars.len();
        Game { map, physics, rng, flags, rules: Match::new(n), cars, events: Vec::new(), acc: 0.0, bots_frozen: false }
    }

    /// Advances real time `dt` in fixed ticks (at most `MAX_SUBSTEPS`).
    pub fn step(&mut self, dt: f32, input_bits: u32) {
        if self.rules.is_over() {
            return;
        }
        self.acc += dt;
        let mut n = 0;
        while self.acc >= FIXED_DT && n < MAX_SUBSTEPS && !self.rules.is_over() {
            self.tick(input_bits);
            self.acc -= FIXED_DT;
            n += 1;
        }
        if n == MAX_SUBSTEPS {
            self.acc = self.acc.min(FIXED_DT);
        }
    }

    fn bot_input(&mut self, car: usize, h: RigidBodyHandle) -> DriveInput {
        let b = self.physics.body(h);
        let view = CarView { pos: self.car_pos(h), yaw: yaw_of(b), speed: forward_speed(b), top_speed: self.cars[car].handling.top_speed, turn_rate: self.cars[car].handling.turn_rate, grip: self.cars[car].handling.grip };
        self.cars[car].brain.think(view, &self.map, &self.flags, FIXED_DT)
    }

    fn tick(&mut self, input_bits: u32) {
        let dt = FIXED_DT;
        for i in 0..self.cars.len() {
            self.cars[i].applied = DriveInput { throttle: 0.0, steer: 0.0 };
            let Some(h) = self.cars[i].body else { continue };
            if self.cars[i].spin > 0.0 {
                self.cars[i].spin -= dt;
            } else {
                let input = if i == 0 {
                    decode_input(input_bits)
                } else if self.bots_frozen {
                    DriveInput { throttle: 0.0, steer: 0.0 }
                } else {
                    self.bot_input(i, h)
                };
                let hd = self.cars[i].handling;
                drive(self.physics.body_mut(h), &hd, input, dt);
                self.cars[i].applied = input;
            }
            before_step(&mut self.cars[i], &self.physics, dt);
        }

        let contacts = self.physics.step(dt);
        for c in contacts {
            handle_contact(c, &mut self.cars, &mut self.physics, &mut self.rng, &mut self.events);
        }

        let positions: Vec<Option<V2>> = self.cars.iter().map(|c| c.body.map(|h| self.car_pos(h))).collect();
        for p in self.flags.update(dt, &positions, &self.map, &mut self.rng) {
            self.rules.award(p.car);
            self.events.push(Event::FlagCollected { flag: p.flag, car: p.car });
        }

        for i in 0..self.cars.len() {
            if self.cars[i].body.is_none() {
                self.cars[i].wreck -= dt;
                if self.cars[i].wreck <= 0.0 {
                    self.respawn(i);
                }
            }
        }

        for i in 0..self.cars.len() {
            let Some(h) = self.cars[i].body else { continue };
            if self.physics.body(h).translation().y < FALL_Y {
                let p = self.map.nearest_road_point(self.car_pos(h));
                let yaw = road_yaw(&self.map, p);
                self.place_body(h, p, yaw, 0.0);
            }
            self.cars[i].pose = pose_of(self.physics.body(h));
        }

        if self.rules.tick(dt) {
            self.events.push(Event::GameOver { winners: self.rules.winners() });
        }
    }

    fn respawn(&mut self, i: usize) {
        let others: Vec<V2> = self.cars.iter().filter_map(|c| c.body.map(|h| self.car_pos(h))).collect();
        let p = spread_point(&self.map, &mut self.rng, &others);
        let h = self.physics.add_car(i, p, road_yaw(&self.map, p));
        let car = &mut self.cars[i];
        car.body = Some(h);
        car.invuln = INVULN_TIME;
        car.wreck = 0.0;
        car.brain = BotBrain::new();
        car.pose = pose_of(self.physics.body(h));
        self.events.push(Event::BotRespawned { car: i });
    }

    fn car_pos(&self, h: RigidBodyHandle) -> V2 {
        car_pos(&self.physics, h)
    }

    fn place_body(&mut self, h: RigidBodyHandle, p: V2, yaw: f32, speed: f32) {
        place_body(&mut self.physics, h, p, yaw, speed);
    }

    /// Takes the events produced since the last call.
    pub fn drain_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    /// `CAR_STRIDE` floats per car: x, y, z, qx, qy, qz, qw, forward speed,
    /// alive, lateral speed (+ = sliding right), applied steer, applied throttle.
    pub fn car_transforms(&self) -> Vec<f32> {
        car_transforms(&self.cars, &self.physics)
    }

    /// The city.
    pub fn map(&self) -> &Map {
        &self.map
    }

    /// All flags.
    pub fn flags(&self) -> &Flags {
        &self.flags
    }

    /// Flags collected per car.
    pub fn scores(&self) -> &[u32] {
        &self.rules.scores
    }

    /// Seconds remaining.
    pub fn time_left(&self) -> f32 {
        self.rules.time_left
    }

    /// Up to `n` active flags nearest the player.
    pub fn nearest_flags(&self, n: usize) -> Vec<V2> {
        let p = &self.cars[0].pose;
        self.flags.nearest_active(V2::new(p[0], p[2]), n)
    }

    /// Stats per car, player first.
    pub fn car_stats(&self) -> Vec<Stats> {
        self.cars.iter().map(|c| c.stats).collect()
    }

    /// Top speed per car, player first.
    pub fn top_speeds(&self) -> Vec<f32> {
        self.cars.iter().map(|c| c.handling.top_speed).collect()
    }

    #[cfg(test)]
    fn place_car(&mut self, car: usize, pos: V2, yaw: f32, speed: f32) {
        let h = self.cars[car].body.unwrap();
        self.place_body(h, pos, yaw, speed);
        self.cars[car].pose = pose_of(self.physics.body(h));
    }

    #[cfg(test)]
    fn freeze_bots(&mut self, on: bool) {
        self.bots_frozen = on;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::GRID;

    fn game() -> Game {
        let mut g = Game::new(42, Stats::new(5, 5, 5).unwrap());
        g.freeze_bots(true);
        g
    }

    fn alive(g: &Game, car: usize) -> bool {
        g.car_transforms()[car * CAR_STRIDE + 8] == 1.0
    }

    fn pos(g: &Game, car: usize) -> (V2, f32) {
        let t = g.car_transforms();
        (V2::new(t[car * CAR_STRIDE], t[car * CAR_STRIDE + 2]), t[car * CAR_STRIDE + 1])
    }

    fn run(g: &mut Game, secs: f32, bits: u32) -> Vec<Event> {
        let mut ev = Vec::new();
        for _ in 0..(secs / FIXED_DT).round() as usize {
            g.step(FIXED_DT, bits);
            ev.extend(g.drain_events());
        }
        ev
    }

    fn wall_spot(g: &Game) -> V2 {
        let b = g.map().buildings[0];
        V2::new(b.center.x, b.center.z - b.half.z - 8.0)
    }

    fn open_road(g: &Game) -> (V2, V2) {
        let &(a, b) = g.map().edges.iter().find(|&&(a, b)| b == a + GRID && a % GRID == 4).unwrap();
        (g.map().node_pos(a), g.map().node_pos(b))
    }

    #[test]
    fn spawn_layout() {
        let g = game();
        assert_eq!(g.car_transforms().len(), 6 * CAR_STRIDE);
        let nodes: Vec<V2> = (0..GRID * GRID).map(|n| g.map().node_pos(n)).collect();
        for i in 0..6 {
            assert!(alive(&g, i));
            let (p, _) = pos(&g, i);
            assert!(g.map().is_on_road(p));
            assert!(nodes.iter().any(|n| n.dist(p) < 0.5), "car {i} not at an intersection");
            for j in 0..i {
                assert!(pos(&g, j).0.dist(p) >= 20.0);
            }
        }
        for s in &g.car_stats()[1..] {
            assert!(Stats::new(s.speed, s.cornering, s.grip).is_ok());
        }
    }

    #[test]
    fn player_wall_bounce_slows() {
        let mut g = game();
        g.place_car(0, wall_spot(&g), 0.0, 30.0);
        run(&mut g, 1.0, 0);
        let v = g.car_transforms()[7];
        assert!(v <= 0.5 && v.abs() <= 18.0, "v={v}");
    }

    #[test]
    fn player_bump_on_building() {
        let mut g = game();
        g.place_car(0, wall_spot(&g), 0.0, 30.0);
        let ev = run(&mut g, 1.0, 0);
        assert!(ev.iter().any(|e| matches!(e, Event::PlayerBump { impact } if *impact > 5.0)), "{ev:?}");
    }

    #[test]
    fn player_bump_on_bot() {
        let mut g = game();
        let (a, _) = open_road(&g);
        g.place_car(1, a.add(V2::new(0.0, 20.0)), 0.0, 0.0);
        g.place_car(0, a.add(V2::new(0.0, 5.0)), 0.0, 30.0);
        let ev = run(&mut g, 1.0, 1);
        assert!(ev.iter().any(|e| matches!(e, Event::CarHit { car: 1 })));
        assert!(ev.iter().any(|e| matches!(e, Event::PlayerBump { impact } if *impact > 5.0)), "{ev:?}");
    }

    #[test]
    fn bot_fast_wall_hit_explodes() {
        let mut g = game();
        g.place_car(1, wall_spot(&g), 0.0, 25.0);
        let ev = run(&mut g, 1.0, 0);
        assert!(ev.iter().any(|e| matches!(e, Event::BotExploded { car: 1, .. })));
        assert!(!alive(&g, 1));
        let ev = run(&mut g, 2.2, 0);
        assert!(ev.iter().any(|e| matches!(e, Event::BotRespawned { car: 1 })));
        assert!(alive(&g, 1));
        assert!(g.map().is_on_road(pos(&g, 1).0));
        assert_eq!(g.scores()[1], 0);
    }

    #[test]
    fn bot_fast_wall_scrape_survives() {
        let mut g = game();
        let b = g.map().buildings[0];
        let start = V2::new(b.center.x - b.half.x + 3.0, b.center.z - b.half.z - 1.4);
        g.place_car(1, start, std::f32::consts::FRAC_PI_2 - 0.15, 30.0);
        let ev = run(&mut g, 0.5, 0);
        assert!(!ev.iter().any(|e| matches!(e, Event::BotExploded { .. })), "{ev:?}");
        let (p, _) = pos(&g, 1);
        assert!(p.x > start.x + 5.0, "never moved along the wall");
    }

    #[test]
    fn bot_slow_wall_bump_survives() {
        let mut g = game();
        g.place_car(1, wall_spot(&g), 0.0, 6.0);
        let ev = run(&mut g, 3.0, 0);
        assert!(!ev.iter().any(|e| matches!(e, Event::BotExploded { .. })));
        assert!(alive(&g, 1));
    }

    #[test]
    fn invulnerable_after_respawn() {
        let mut g = game();
        g.place_car(1, wall_spot(&g), 0.0, 25.0);
        run(&mut g, 3.2, 0);
        assert!(alive(&g, 1));
        g.place_car(1, wall_spot(&g), 0.0, 25.0);
        let ev = run(&mut g, 1.0, 0);
        assert!(!ev.iter().any(|e| matches!(e, Event::BotExploded { .. })));
    }

    #[test]
    fn player_rams_bot_spins_it() {
        let mut g = game();
        let (a, _) = open_road(&g);
        g.place_car(1, a.add(V2::new(0.0, 20.0)), 0.0, 0.0);
        g.place_car(0, a.add(V2::new(0.0, 5.0)), 0.0, 30.0);
        for _ in 0..60 {
            g.step(FIXED_DT, 1);
            if g.drain_events().iter().any(|e| matches!(e, Event::CarHit { car: 1 })) {
                let b = g.physics.body(g.cars[1].body.unwrap());
                assert!(b.angvel().y.abs() > 3.0, "yaw rate {}", b.angvel().y);
                assert!(g.cars[1].spin > 0.9);
                return;
            }
        }
        panic!("no CarHit");
    }

    #[test]
    fn bot_hits_player_is_plain_physics() {
        let mut g = game();
        let (a, _) = open_road(&g);
        g.place_car(0, a.add(V2::new(0.0, 20.0)), 0.0, 0.0);
        g.place_car(1, a.add(V2::new(0.0, 5.0)), 0.0, 30.0);
        let ev = run(&mut g, 1.0, 0);
        assert!(!ev.iter().any(|e| matches!(e, Event::CarHit { .. })));
    }

    #[test]
    fn flag_pickup_scores() {
        let mut g = game();
        let f = g.flags().list[0].pos;
        g.place_car(0, f, 0.0, 0.0);
        g.step(FIXED_DT, 0);
        let ev = g.drain_events();
        assert!(ev.iter().any(|e| matches!(e, Event::FlagCollected { flag: 0, car: 0 })));
        assert_eq!(g.scores()[0], 1);
    }

    #[test]
    fn timer_ends_match_once() {
        let mut g = game();
        let mut overs = 0;
        for _ in 0..1810 {
            g.step(0.1, 0);
            overs += g.drain_events().iter().filter(|e| matches!(e, Event::GameOver { .. })).count();
        }
        assert_eq!(overs, 1);
        g.step(0.1, 1);
        assert_eq!(g.time_left(), 0.0);
        assert!(g.drain_events().is_empty());
    }

    #[test]
    fn dt_spike_is_capped() {
        let mut g = game();
        let t0 = g.time_left();
        g.step(5.0, 0);
        assert!(t0 - g.time_left() <= MAX_SUBSTEPS as f32 * FIXED_DT + 1e-4);
    }

    #[test]
    fn fallen_car_is_reset() {
        let mut g = game();
        let h = g.cars[0].body.unwrap();
        g.physics.body_mut(h).set_translation(Vector::new(0.0, -10.0, 0.0), true);
        g.step(FIXED_DT, 0);
        let (p, y) = pos(&g, 0);
        assert!(g.map().is_on_road(p));
        assert!(y > -1.0);
        assert!(g.car_transforms()[7].abs() < 0.5);
    }

    #[test]
    fn bots_score_in_real_match() {
        let mut g = Game::new(42, Stats::new(5, 5, 5).unwrap());
        for _ in 0..(60.0 / FIXED_DT) as usize {
            g.step(FIXED_DT, 0);
        }
        let s = &g.scores()[1..];
        assert!(s.iter().sum::<u32>() >= 3, "{s:?}");
        assert!(s.iter().any(|&x| x >= 1));
    }

    #[test]
    fn cars_stay_inside_walls() {
        for seed in 0..6u32 {
            let mut g = Game::new(seed, Stats::new(10, 1, 4).unwrap());
            let lim = g.map().xs[GRID - 1] + g.map().road_width / 2.0 + 0.5;
            let mut rng = crate::rng::Rng::new(seed as u64);
            for t in 0..(30.0 / FIXED_DT) as usize {
                let bits = if t % 90 < 60 { 1 } else { 1 | if rng.f32() < 0.5 { 4 } else { 8 } };
                g.step(FIXED_DT, bits);
                for c in 0..6 {
                    let (p, _) = pos(&g, c);
                    assert!(p.x.abs() <= lim && p.z.abs() <= lim, "seed {seed} car {c} escaped to {p:?} at tick {t}");
                }
            }
        }
    }

    #[test]
    fn inputs_echoed() {
        let mut g = game();
        run(&mut g, 0.5, 1 | 8);
        let t = g.car_transforms();
        assert_eq!((t[10], t[11]), (1.0, 1.0));
    }

    #[test]
    fn lateral_sign_when_sliding_right() {
        let mut g = game();
        let (a, _) = open_road(&g);
        g.place_car(0, a.add(V2::new(0.0, 10.0)), 0.0, 0.0);
        let h = g.cars[0].body.unwrap();
        g.physics.body_mut(h).set_linvel(Vector::new(-10.0, 0.0, 0.0), true);
        g.step(FIXED_DT, 0);
        assert!(g.car_transforms()[9] > 5.0, "{}", g.car_transforms()[9]);
    }

    #[test]
    fn spinning_bot_reports_zero_inputs() {
        let mut g = Game::new(42, Stats::new(5, 5, 5).unwrap());
        let (a, _) = open_road(&g);
        g.place_car(1, a.add(V2::new(0.0, 20.0)), 0.0, 0.0);
        g.place_car(0, a.add(V2::new(0.0, 5.0)), 0.0, 30.0);
        for _ in 0..60 {
            g.step(FIXED_DT, 1);
            if g.drain_events().iter().any(|e| matches!(e, Event::CarHit { car: 1 })) {
                g.step(FIXED_DT, 1);
                let t = g.car_transforms();
                assert_eq!((t[CAR_STRIDE + 10], t[CAR_STRIDE + 11]), (0.0, 0.0));
                return;
            }
        }
        panic!("no CarHit");
    }

    #[test]
    fn events_serialize_with_type_tag() {
        let s = serde_json::to_string(&Event::CarHit { car: 2 }).unwrap();
        assert_eq!(s, r#"{"type":"CarHit","car":2}"#);
    }
}
