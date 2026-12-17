use crate::bot::{BotBrain, CarView};
use crate::car::{DriveInput, decode_input, drive, forward_speed, yaw_of};
use crate::flags::{Flags, spread_point};
use crate::map::{GRID, Map, V2};
use crate::physics::{Contact, Physics, Tag};
use crate::rng::Rng;
use crate::rules::Match;
use crate::stats::{Handling, Stats};
use rapier3d::prelude::*;
use serde::Serialize;

pub const BOT_COUNT: usize = 5;
/// Floats per car in `car_transforms`.
pub const CAR_STRIDE: usize = 12;
pub const FIXED_DT: f32 = 1.0 / 60.0;
pub const MAX_SUBSTEPS: usize = 8;
/// Minimum change in horizontal velocity across the impact step, so grazing a wall at speed is survivable.
pub const EXPLODE_SPEED: f32 = 16.0;
pub const WRECK_TIME: f32 = 2.0;
pub const INVULN_TIME: f32 = 1.5;
pub const SPIN_TIME: f32 = 1.0;
pub const SPIN_YAW_RATE: f32 = 9.0;
pub const WALL_SPEED_KEEP: f32 = 0.6;
pub const FALL_Y: f32 = -5.0;
const RAM_TRANSFER: f32 = 0.6;
const REST_Y: f32 = 0.5;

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
}

struct Car {
    body: Option<RigidBodyHandle>,
    stats: Stats,
    handling: Handling,
    wreck: f32,
    invuln: f32,
    spin: f32,
    pose: [f32; 7],
    pre_speed: f32,
    pre_vel: Vector,
    brain: BotBrain,
    applied: DriveInput,
}

/// A whole match: world, cars, flags, clock.
pub struct Game {
    map: Map,
    physics: Physics,
    rng: Rng,
    flags: Flags,
    rules: Match,
    cars: Vec<Car>,
    events: Vec<Event>,
    acc: f32,
    bots_frozen: bool,
}

fn road_yaw(map: &Map, p: V2) -> f32 {
    let (a, b) = map.edges[map.nearest_edge(p)];
    let d = map.node_pos(b).sub(map.node_pos(a));
    d.x.atan2(d.z)
}

fn horizontal(v: Vector) -> Vector {
    Vector::new(v.x, 0.0, v.z)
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
            let mut car = Car {
                body: Some(body),
                stats,
                handling: stats.handling(),
                wreck: 0.0,
                invuln: 0.0,
                spin: 0.0,
                pose: [0.0; 7],
                pre_speed: 0.0,
                pre_vel: Vector::ZERO,
                brain: BotBrain::new(),
                applied: DriveInput { throttle: 0.0, steer: 0.0 },
            };
            car.pose = pose_of(physics.body(body));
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
        let view = CarView { pos: self.car_pos(h), yaw: yaw_of(b), speed: forward_speed(b), top_speed: self.cars[car].handling.top_speed, turn_rate: self.cars[car].handling.turn_rate };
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
            let v = horizontal(self.physics.body(h).linvel());
            self.cars[i].pre_vel = v;
            self.cars[i].pre_speed = v.length();
            self.cars[i].invuln = (self.cars[i].invuln - dt).max(0.0);
        }

        let contacts = self.physics.step(dt);
        for c in contacts {
            self.handle_contact(c);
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

    fn handle_contact(&mut self, c: Contact) {
        match (c.a, c.b) {
            (Tag::Car(i), Tag::Building) | (Tag::Building, Tag::Car(i)) => self.hit_building(i),
            (Tag::Car(0), Tag::Car(j)) | (Tag::Car(j), Tag::Car(0)) => self.player_contact(j),
            _ => {}
        }
    }

    fn hit_building(&mut self, i: usize) {
        let Some(h) = self.cars[i].body else { return };
        if i == 0 {
            let b = self.physics.body_mut(h);
            let v = b.linvel();
            let kept = Vector::new(v.x * WALL_SPEED_KEEP, 0.0, v.z * WALL_SPEED_KEEP);
            b.set_linvel(Vector::new(kept.x, v.y, kept.z), true);
            self.events.push(Event::PlayerBump { impact: (self.cars[0].pre_vel - kept).length() });
        } else if (self.cars[i].pre_vel - horizontal(self.physics.body(h).linvel())).length() >= EXPLODE_SPEED && self.cars[i].invuln <= 0.0 {
            let p = self.car_pos(h);
            self.physics.remove_car(h);
            self.cars[i].body = None;
            self.cars[i].wreck = WRECK_TIME;
            self.cars[i].spin = 0.0;
            self.events.push(Event::BotExploded { car: i, x: p.x, z: p.z });
        }
    }

    fn player_contact(&mut self, bot: usize) {
        let (Some(ph), Some(bh)) = (self.cars[0].body, self.cars[bot].body) else { return };
        self.events.push(Event::PlayerBump { impact: (self.cars[0].pre_vel - self.cars[bot].pre_vel).length() });
        let to_bot = horizontal(self.physics.body(bh).translation() - self.physics.body(ph).translation()).normalize_or_zero();
        let player_closing = self.cars[0].pre_vel.dot(to_bot);
        let bot_closing = -self.cars[bot].pre_vel.dot(to_bot);
        if player_closing <= bot_closing || player_closing <= 0.0 {
            return;
        }
        let push = self.cars[0].pre_vel.normalize_or_zero() * RAM_TRANSFER * self.cars[0].pre_speed;
        let sign = if self.rng.f32() < 0.5 { -1.0 } else { 1.0 };
        let b = self.physics.body_mut(bh);
        let v = b.linvel();
        b.set_linvel(v + push, true);
        b.set_angvel(Vector::new(0.0, sign * SPIN_YAW_RATE, 0.0), true);
        self.cars[bot].spin = SPIN_TIME;
        self.events.push(Event::CarHit { car: bot });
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
        let t = self.physics.body(h).translation();
        V2::new(t.x, t.z)
    }

    fn place_body(&mut self, h: RigidBodyHandle, p: V2, yaw: f32, speed: f32) {
        let b = self.physics.body_mut(h);
        b.set_translation(Vector::new(p.x, REST_Y, p.z), true);
        b.set_rotation(Rotation::from_rotation_y(yaw), true);
        b.set_linvel(Vector::new(yaw.sin(), 0.0, yaw.cos()) * speed, true);
        b.set_angvel(Vector::ZERO, true);
    }

    /// Takes the events produced since the last call.
    pub fn drain_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    /// `CAR_STRIDE` floats per car: x, y, z, qx, qy, qz, qw, forward speed,
    /// alive, lateral speed (+ = sliding right), applied steer, applied throttle.
    pub fn car_transforms(&self) -> Vec<f32> {
        let mut out = Vec::with_capacity(self.cars.len() * CAR_STRIDE);
        for c in &self.cars {
            out.extend_from_slice(&c.pose);
            match c.body {
                Some(h) => {
                    let b = self.physics.body(h);
                    let lateral = b.linvel().dot(*b.rotation() * Vector::NEG_X);
                    out.extend_from_slice(&[forward_speed(b), 1.0, lateral, c.applied.steer, c.applied.throttle]);
                }
                None => out.extend_from_slice(&[0.0, 0.0, 0.0, 0.0, 0.0]),
            }
        }
        out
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

fn pose_of(b: &RigidBody) -> [f32; 7] {
    let t = b.translation();
    let q = b.rotation();
    [t.x, t.y, t.z, q.x, q.y, q.z, q.w]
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
