use crate::bot::CarView;
use crate::car::{DriveInput, decode_input, drive, forward_speed, yaw_of};
use crate::collide::{Car, before_step, car_pos, car_transforms, handle_contact, horizontal, place_body, pose_of, INVULN_TIME};
#[cfg(test)]
use crate::collide::CAR_STRIDE;
use crate::game::{BOT_COUNT, Event, FALL_Y, FIXED_DT, MAX_SUBSTEPS};
use crate::map::V2;
use crate::physics::Physics;
use crate::racebot::RaceBrain;
use crate::rng::Rng;
use crate::stats::Stats;
use crate::track::{CHECKPOINTS, SAMPLE_STEP, Track};
use rapier3d::prelude::*;

pub const LAPS: u32 = 3;
pub const COUNTDOWN: f32 = 3.0;
/// Off the asphalt a car can't go faster than this fraction of its top speed.
const GRASS_FRACTION: f32 = 0.5;
const GRASS_BLEED: f32 = 20.0;
const RESPAWN_CLEARANCE: f32 = 6.0;
const RESPAWN_NUDGE: f32 = 2.0;
/// Larger jumps along the lap in one tick are teleports and never cross checkpoints.
const MAX_STEP_S: f32 = 50.0;
const CORNER_CURVATURE: f32 = 1.0 / 130.0;
const CORNER_MIN_AHEAD: f32 = 15.0;
const CORNER_SEARCH: f32 = 400.0;
const CORNER_FALLBACK: f32 = 100.0;

/// Where a car is in the race.
#[derive(Clone, Copy, Debug)]
struct Progress {
    /// Lap being driven; 0 until the car first crosses the line from the grid.
    lap: u32,
    next_cp: usize,
    s: f32,
    idx: usize,
    finished_at: Option<f32>,
    best_lap: f32,
    lap_start: f32,
}

/// A 3-lap race round the Harbour Ring.
pub struct Race {
    track: Track,
    physics: Physics,
    rng: Rng,
    cars: Vec<Car<RaceBrain>>,
    progress: Vec<Progress>,
    events: Vec<Event>,
    acc: f32,
    countdown: f32,
    time: f32,
    over: bool,
    bots_frozen: bool,
    /// The player's car drives itself with its race brain (tests and debugging).
    autopilot: bool,
}

/// Signed shortest distance from `a` to `b` round a loop of `len`.
fn wrap_s(d: f32, len: f32) -> f32 {
    (d + len / 2.0).rem_euclid(len) - len / 2.0
}

impl Race {
    /// Lines the player up in a slot picked by `grid_seed`, with five random bots.
    pub fn new(player: Stats, grid_seed: u32) -> Race {
        let track = Track::harbour_ring();
        let mut physics = Physics::new(&track.statics());
        let mut rng = Rng::new(grid_seed as u64 ^ 0x6A1D_0000);
        let mut slots: Vec<usize> = (0..track.grid.len()).collect();
        for i in (1..slots.len()).rev() {
            slots.swap(i, rng.range_usize(0, i + 1));
        }
        let mut cars = Vec::new();
        let mut progress = Vec::new();
        for i in 0..=BOT_COUNT {
            let (p, yaw) = track.grid[slots[i]];
            let stats = if i == 0 { player } else { Stats::random(&mut rng) };
            let body = physics.add_car(i, p, yaw);
            cars.push(Car::new(body, stats, RaceBrain::new(&mut rng), &physics));
            let (idx, s, _) = track.project(p, 0);
            progress.push(Progress { lap: 0, next_cp: 0, s, idx, finished_at: None, best_lap: f32::INFINITY, lap_start: 0.0 });
        }
        Race {
            track,
            physics,
            rng,
            cars,
            progress,
            events: vec![Event::Countdown { n: COUNTDOWN as u32 }],
            acc: 0.0,
            countdown: COUNTDOWN,
            time: 0.0,
            over: false,
            bots_frozen: false,
            autopilot: false,
        }
    }

    /// Advances by `dt` seconds of wall time in fixed ticks.
    pub fn step(&mut self, dt: f32, input_bits: u32) {
        if self.over {
            return;
        }
        self.acc += dt;
        let mut n = 0;
        while self.acc >= FIXED_DT && n < MAX_SUBSTEPS && !self.over {
            self.tick(input_bits);
            self.acc -= FIXED_DT;
            n += 1;
        }
        if n == MAX_SUBSTEPS {
            self.acc = self.acc.min(FIXED_DT);
        }
    }

    fn tick(&mut self, input_bits: u32) {
        let dt = FIXED_DT;
        let racing = self.countdown <= 0.0;
        if racing {
            self.time += dt;
        } else {
            let before = self.countdown.ceil() as u32;
            self.countdown = (self.countdown - dt).max(0.0);
            let now = self.countdown.ceil() as u32;
            if now < before {
                self.events.push(Event::Countdown { n: now });
            }
        }

        let others: Vec<V2> = self.cars.iter().filter_map(|c| c.body.map(|h| car_pos(&self.physics, h))).collect();
        for i in 0..self.cars.len() {
            self.cars[i].applied = DriveInput { throttle: 0.0, steer: 0.0 };
            let Some(h) = self.cars[i].body else { continue };
            let speed0 = horizontal(self.physics.body(h).linvel()).length();
            if self.cars[i].spin > 0.0 {
                self.cars[i].spin -= dt;
            } else {
                let input = if !racing || (i > 0 && self.bots_frozen) {
                    DriveInput { throttle: 0.0, steer: 0.0 }
                } else if i == 0 && !self.autopilot {
                    decode_input(input_bits)
                } else {
                    self.bot_input(i, h, &others)
                };
                let hd = self.cars[i].handling;
                drive(self.physics.body_mut(h), &hd, input, dt);
                self.cars[i].applied = input;
            }
            self.grass(i, h, speed0);
            before_step(&mut self.cars[i], &self.physics, dt);
        }

        for c in self.physics.step(dt) {
            handle_contact(c, &mut self.cars, &mut self.physics, &mut self.rng, &mut self.events);
        }

        for i in 0..self.cars.len() {
            match self.cars[i].body {
                Some(h) => {
                    if self.physics.body(h).translation().y < FALL_Y {
                        let (_, s, _) = self.track.project(car_pos(&self.physics, h), self.progress[i].idx);
                        let (p, d) = self.track.point_at(s);
                        place_body(&mut self.physics, h, p, d.x.atan2(d.z), 0.0);
                    }
                    self.advance(i, car_pos(&self.physics, h));
                    self.cars[i].pose = pose_of(self.physics.body(h));
                }
                None => {
                    self.cars[i].wreck -= dt;
                    if self.cars[i].wreck <= 0.0 {
                        self.respawn(i);
                    }
                }
            }
            if self.over {
                return;
            }
        }
    }

    fn bot_input(&mut self, i: usize, h: RigidBodyHandle, others: &[V2]) -> DriveInput {
        let b = self.physics.body(h);
        let hd = self.cars[i].handling;
        let view = CarView { pos: car_pos(&self.physics, h), yaw: yaw_of(b), speed: forward_speed(b), top_speed: hd.top_speed, turn_rate: hd.turn_rate, grip: hd.grip };
        let others: Vec<V2> = others.iter().copied().filter(|o| o.dist(view.pos) > 0.1).collect();
        self.cars[i].brain.think(view, &self.track, self.progress[i].idx, &others, FIXED_DT)
    }

    /// Off the asphalt, the drive can't push a car past the grass cap and excess speed bleeds off.
    fn grass(&mut self, i: usize, h: RigidBodyHandle, speed0: f32) {
        let (idx, _, lat) = self.track.project(car_pos(&self.physics, h), self.progress[i].idx);
        if self.track.on_track(idx, lat) {
            return;
        }
        let cap = GRASS_FRACTION * self.cars[i].handling.top_speed;
        let b = self.physics.body_mut(h);
        let v = b.linvel();
        let speed = horizontal(v).length();
        if speed <= cap {
            return;
        }
        let target = cap.max(speed.min(speed0 - GRASS_BLEED * FIXED_DT));
        let k = target / speed;
        b.set_linvel(Vector::new(v.x * k, v.y, v.z * k), true);
    }

    /// Moves car `i`'s lap position to `p`, passing a checkpoint if it drove over the next one.
    fn advance(&mut self, i: usize, p: V2) {
        let len = self.track.length;
        let pr = self.progress[i];
        let (idx, s, _) = self.track.project(p, pr.idx);
        let ds = wrap_s(s - pr.s, len);
        let ahead = (self.track.checkpoints[pr.next_cp] - pr.s).rem_euclid(len);
        self.progress[i].idx = idx;
        self.progress[i].s = s;
        if ds > 0.0 && ds < MAX_STEP_S && ahead > 0.0 && ahead <= ds {
            self.pass_checkpoint(i);
        }
    }

    fn pass_checkpoint(&mut self, i: usize) {
        let time = self.time;
        let pr = &mut self.progress[i];
        if pr.next_cp == 0 {
            if pr.lap >= 1 {
                let t = time - pr.lap_start;
                pr.best_lap = pr.best_lap.min(t);
                self.events.push(Event::LapCompleted { car: i, lap: pr.lap, time: t });
                if pr.lap == LAPS && pr.finished_at.is_none() {
                    pr.finished_at = Some(time);
                }
            }
            pr.lap += 1;
            pr.lap_start = time;
        }
        pr.next_cp = (pr.next_cp + 1) % CHECKPOINTS;
        if i == 0 && self.progress[0].finished_at.is_some() && !self.over {
            self.over = true;
            self.events.push(Event::RaceFinished { order: self.positions(), player_time: time, best_lap: self.progress[0].best_lap });
        }
    }

    /// Puts a wrecked bot back at its last checkpoint, nudged forward clear of other cars.
    fn respawn(&mut self, i: usize) {
        let pr = self.progress[i];
        let others: Vec<V2> = self.cars.iter().filter_map(|c| c.body.map(|h| car_pos(&self.physics, h))).collect();
        let mut s = self.track.checkpoints[(pr.next_cp + CHECKPOINTS - 1) % CHECKPOINTS];
        let (p, d) = loop {
            let (p, d) = self.track.point_at(s);
            if others.iter().all(|o| o.dist(p) >= RESPAWN_CLEARANCE) {
                break (p, d);
            }
            s += RESPAWN_NUDGE;
        };
        let h = self.physics.add_car(i, p, d.x.atan2(d.z));
        let car = &mut self.cars[i];
        car.body = Some(h);
        car.invuln = INVULN_TIME;
        car.wreck = 0.0;
        car.pose = pose_of(self.physics.body(h));
        let (idx, s, _) = self.track.project(p, pr.idx);
        self.progress[i].idx = idx;
        self.progress[i].s = s;
        self.events.push(Event::BotRespawned { car: i });
    }

    /// Distance driven since the start line on lap 1 (negative on the grid).
    fn distance(&self, i: usize) -> f32 {
        let pr = &self.progress[i];
        let len = self.track.length;
        let last = self.track.checkpoints[(pr.next_cp + CHECKPOINTS - 1) % CHECKPOINTS];
        (pr.lap as f32 - 1.0) * len + last + wrap_s(pr.s - last, len)
    }

    /// Car indices in race order: finishers by finish time, then the rest by distance.
    pub fn positions(&self) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.cars.len()).collect();
        order.sort_by(|&a, &b| match (self.progress[a].finished_at, self.progress[b].finished_at) {
            (Some(x), Some(y)) => x.total_cmp(&y),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => self.distance(b).total_cmp(&self.distance(a)),
        });
        order
    }

    /// Completed laps per car, at most `LAPS`.
    pub fn laps(&self) -> Vec<u32> {
        self.progress.iter().map(|p| p.lap.saturating_sub(1).min(LAPS)).collect()
    }

    /// The player's current lap time; 0 before the first crossing of the line.
    pub fn lap_time(&self) -> f32 {
        let pr = &self.progress[0];
        if pr.lap == 0 { 0.0 } else { self.time - pr.lap_start }
    }

    /// The player's best lap, infinite until one is completed.
    pub fn best_lap(&self) -> f32 {
        self.progress[0].best_lap
    }

    /// Seconds left before GO.
    pub fn countdown(&self) -> f32 {
        self.countdown
    }

    /// The next tight corner ahead of the player.
    pub fn next_corner(&self) -> V2 {
        let s0 = self.progress[0].s;
        let mut d = CORNER_MIN_AHEAD;
        while d < CORNER_SEARCH {
            if self.track.curvature_at(s0 + d) > CORNER_CURVATURE {
                return self.track.point_at(s0 + d).0;
            }
            d += SAMPLE_STEP;
        }
        self.track.point_at(s0 + CORNER_FALLBACK).0
    }

    /// Whether the player has finished.
    pub fn is_over(&self) -> bool {
        self.over
    }

    /// The circuit.
    pub fn track(&self) -> &Track {
        &self.track
    }

    /// Takes the events produced since the last call.
    pub fn drain_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    /// Same layout as `Game::car_transforms`.
    pub fn car_transforms(&self) -> Vec<f32> {
        car_transforms(&self.cars, &self.physics)
    }

    /// Every car's stats, player first.
    pub fn car_stats(&self) -> Vec<Stats> {
        self.cars.iter().map(|c| c.stats).collect()
    }

    /// Every car's top speed, player first.
    pub fn top_speeds(&self) -> Vec<f32> {
        self.cars.iter().map(|c| c.handling.top_speed).collect()
    }

    #[cfg(test)]
    fn place_car(&mut self, car: usize, pos: V2, yaw: f32, speed: f32) {
        let h = self.cars[car].body.unwrap();
        place_body(&mut self.physics, h, pos, yaw, speed);
        self.cars[car].pose = pose_of(self.physics.body(h));
    }

    #[cfg(test)]
    fn freeze_bots(&mut self, on: bool) {
        self.bots_frozen = on;
    }

    #[cfg(test)]
    fn skip_countdown(&mut self) {
        self.countdown = 0.0;
        self.events.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Event;

    fn stats() -> Stats {
        Stats { speed: 5, cornering: 5, grip: 5 }
    }

    fn race() -> Race {
        let mut r = Race::new(stats(), 1);
        r.freeze_bots(true);
        r.skip_countdown();
        r
    }

    fn run(r: &mut Race, secs: f32, bits: u32) -> Vec<Event> {
        let mut out = Vec::new();
        for _ in 0..(secs / FIXED_DT).round() as usize {
            r.step(FIXED_DT, bits);
            out.extend(r.drain_events());
        }
        out
    }

    /// Teleports `car` along the centreline from `s0` to `s1` in 10 m hops, one tick each.
    fn hop(r: &mut Race, car: usize, s0: f32, s1: f32) -> Vec<Event> {
        let mut out = Vec::new();
        let mut s = s0;
        while s <= s1 {
            let (p, d) = r.track().point_at(s);
            r.place_car(car, p, d.x.atan2(d.z), 0.0);
            r.step(FIXED_DT, 0);
            out.extend(r.drain_events());
            s += 10.0;
        }
        out
    }

    fn laps_done(events: &[Event], car: usize) -> Vec<u32> {
        events.iter().filter_map(|e| match e {
            Event::LapCompleted { car: c, lap, .. } if *c == car => Some(*lap),
            _ => None,
        }).collect()
    }

    fn pos(r: &Race, car: usize) -> V2 {
        let t = r.car_transforms();
        V2::new(t[car * CAR_STRIDE], t[car * CAR_STRIDE + 2])
    }

    #[test]
    fn countdown_blocks_input() {
        let mut r = Race::new(stats(), 1);
        r.freeze_bots(true);
        let start = pos(&r, 0);
        let mut counts = r.drain_events();
        for _ in 0..174 {
            r.step(FIXED_DT, 1);
            counts.extend(r.drain_events());
        }
        assert!(pos(&r, 0).dist(start) < 0.5);
        for _ in 0..12 {
            r.step(FIXED_DT, 1);
            counts.extend(r.drain_events());
        }
        let ns: Vec<u32> = counts.iter().filter_map(|e| match e {
            Event::Countdown { n } => Some(*n),
            _ => None,
        }).collect();
        assert_eq!(ns, vec![3, 2, 1, 0]);
        run(&mut r, 1.0, 1);
        assert!(pos(&r, 0).dist(start) > 3.0);
    }

    #[test]
    fn player_slot_varies_with_seed() {
        let mut slots = std::collections::HashSet::new();
        for seed in 0..20 {
            let r = Race::new(stats(), seed);
            let p = pos(&r, 0);
            let slot = r.track().grid.iter().position(|(g, _)| g.dist(p) < 1.0).unwrap();
            slots.insert(slot);
        }
        assert!(slots.len() >= 3, "{slots:?}");
    }

    #[test]
    fn full_lap_counts() {
        let mut r = race();
        let len = r.track().length;
        let mut ev = hop(&mut r, 0, len - 20.0, len + 5.0);
        assert!(laps_done(&ev, 0).is_empty(), "crossing from the grid starts lap 1");
        ev.extend(hop(&mut r, 0, 5.0, len + 5.0));
        assert_eq!(laps_done(&ev, 0), vec![1]);
        assert_eq!(r.laps()[0], 1);
    }

    #[test]
    fn skipping_checkpoint_does_not_count() {
        let mut r = race();
        let len = r.track().length;
        hop(&mut r, 0, len - 20.0, len + 5.0);
        let cp3 = r.track().checkpoints[3];
        let mut ev = hop(&mut r, 0, 5.0, cp3 - 30.0);
        ev.extend(hop(&mut r, 0, cp3 + 30.0, len + 5.0));
        assert!(laps_done(&ev, 0).is_empty());
        assert_eq!(r.laps()[0], 0);
    }

    #[test]
    fn reverse_over_line_does_not_count() {
        let mut r = race();
        let len = r.track().length;
        hop(&mut r, 0, len - 20.0, len + 5.0);
        let mut ev = Vec::new();
        for s in [3.0, -5.0, -15.0, -5.0, 3.0, 13.0] {
            let (p, d) = r.track().point_at(s);
            r.place_car(0, p, d.x.atan2(d.z), 0.0);
            r.step(FIXED_DT, 0);
            ev.extend(r.drain_events());
        }
        assert!(laps_done(&ev, 0).is_empty());
    }

    #[test]
    fn grass_caps_speed() {
        let mut r = race();
        let (p, d) = r.track().point_at(60.0);
        let s = &r.track().samples[30];
        let off = p.add(crate::track::right_of(d).scale(s.half_width + 4.0));
        let top = r.top_speeds()[0];
        r.place_car(0, off, d.x.atan2(d.z), top);
        run(&mut r, 2.0, 1);
        let t = r.car_transforms();
        assert!(t[7] <= 0.5 * top + 1.0, "speed {} top {top}", t[7]);
    }

    fn wreck_bot(r: &mut Race, car: usize) -> Vec<Event> {
        let s = r.track().samples.iter().find(|s| s.street && s.s > r.track().tunnel.1 + 30.0).copied().unwrap();
        let right = crate::track::right_of(s.dir);
        let at = s.pos.add(right.scale(s.half_width - 3.0));
        r.place_car(car, at, right.x.atan2(right.z), 25.0);
        run(r, 0.5, 0)
    }

    #[test]
    fn bot_wall_explodes_and_respawns_at_checkpoint() {
        let mut r = race();
        let ev = wreck_bot(&mut r, 2);
        assert!(ev.iter().any(|e| matches!(e, Event::BotExploded { car: 2, .. })), "{ev:?}");
        let ev = run(&mut r, 2.1, 0);
        assert!(ev.iter().any(|e| matches!(e, Event::BotRespawned { car: 2 })));
        let p = pos(&r, 2);
        let (i, s, lat) = r.track().project(p, 0);
        assert!(r.track().on_track(i, lat));
        let cp7 = r.track().checkpoints[7];
        assert!(s >= cp7 && s < cp7 + 40.0, "respawned at s={s}, checkpoint {cp7}");
    }

    #[test]
    fn respawn_avoids_cars() {
        let mut r = race();
        let cp7 = r.track().checkpoints[7];
        for (k, car) in [0usize, 1, 3, 4, 5].into_iter().enumerate() {
            let (p, d) = r.track().point_at(cp7 + 3.0 * k as f32);
            r.place_car(car, p, d.x.atan2(d.z), 0.0);
        }
        wreck_bot(&mut r, 2);
        run(&mut r, 2.1, 0);
        let me = pos(&r, 2);
        for car in [0usize, 1, 3, 4, 5] {
            assert!(pos(&r, car).dist(me) >= 6.0, "car {car} at {}", pos(&r, car).dist(me));
        }
    }

    #[test]
    fn finish_after_three_laps() {
        let mut r = race();
        let len = r.track().length;
        let mut ev = hop(&mut r, 0, len - 20.0, len + 5.0);
        for _ in 0..3 {
            ev.extend(hop(&mut r, 0, 5.0, len + 5.0));
        }
        assert_eq!(laps_done(&ev, 0), vec![1, 2, 3]);
        let fin: Vec<&Event> = ev.iter().filter(|e| matches!(e, Event::RaceFinished { .. })).collect();
        assert_eq!(fin.len(), 1);
        let Event::RaceFinished { order, best_lap, .. } = fin[0] else { unreachable!() };
        assert_eq!(order[0], 0);
        assert_eq!(order.len(), 6);
        assert!(best_lap.is_finite());
        assert!(r.is_over());
    }

    #[test]
    fn positions_rank_by_progress() {
        let mut r = race();
        let len = r.track().length;
        hop(&mut r, 3, len - 20.0, len + 5.0);
        hop(&mut r, 3, 5.0, 400.0);
        hop(&mut r, 1, len - 20.0, len + 5.0);
        hop(&mut r, 1, 5.0, 200.0);
        let order = r.positions();
        assert_eq!(&order[..2], &[3, 1]);
    }

    struct BotRun {
        laps: Vec<u32>,
        explosions: usize,
        stuck: Vec<usize>,
        secs: f32,
    }

    /// Bots race alone (player parked in the infield) until all finish or 6 minutes pass.
    fn bot_runs() -> &'static Vec<BotRun> {
        static RUNS: std::sync::OnceLock<Vec<BotRun>> = std::sync::OnceLock::new();
        RUNS.get_or_init(|| {
            (0..5).map(|seed| {
                let mut r = Race::new(stats(), seed);
                r.skip_countdown();
                r.place_car(0, V2::new(150.0, 150.0), 0.0, 0.0);
                let mut explosions = 0;
                let mut anchor: Vec<(f32, f32)> = (0..6).map(|i| (r.distance(i), 0.0)).collect();
                let mut stuck = Vec::new();
                let mut t = 0.0;
                while t < 360.0 && r.laps()[1..].iter().any(|&l| l < LAPS) {
                    r.step(FIXED_DT, 0);
                    t += FIXED_DT;
                    for e in r.drain_events() {
                        if matches!(e, Event::BotExploded { .. }) {
                            explosions += 1;
                        }
                    }
                    for i in 1..6 {
                        let d = r.distance(i);
                        if r.cars[i].body.is_none() || d > anchor[i].0 + 5.0 {
                            anchor[i] = (d, t);
                        } else if t - anchor[i].1 > 8.0 && !stuck.contains(&i) {
                            stuck.push(i);
                        }
                    }
                }
                BotRun { laps: r.laps()[1..].to_vec(), explosions, stuck, secs: t }
            }).collect()
        })
    }

    #[test]
    fn bots_finish_races() {
        let runs = bot_runs();
        let total: usize = runs.iter().map(|r| r.explosions).sum();
        for (seed, r) in runs.iter().enumerate() {
            eprintln!("seed {seed}: laps {:?} explosions {} in {:.0}s", r.laps, r.explosions, r.secs);
        }
        for r in runs {
            assert!(r.laps.iter().all(|&l| l == LAPS), "laps {:?}", r.laps);
        }
        let rate = total as f32 / (5.0 * 5.0 * LAPS as f32);
        assert!(rate < 1.0, "explosions per bot per lap {rate}");
    }

    #[test]
    fn bots_not_stuck() {
        for (seed, r) in bot_runs().iter().enumerate() {
            assert!(r.stuck.is_empty(), "seed {seed}: stuck bots {:?}", r.stuck);
        }
    }

    #[test]
    fn scripted_player_competitive() {
        let mut podiums = 0;
        for seed in 0..5 {
            let mut r = Race::new(stats(), seed);
            r.skip_countdown();
            r.autopilot = true;
            r.cars[0].brain.bravery = 1.0;
            let mut t = 0.0;
            let mut place = None;
            while t < 360.0 && place.is_none() {
                r.step(FIXED_DT, 0);
                t += FIXED_DT;
                for e in r.drain_events() {
                    if let Event::RaceFinished { order, .. } = e {
                        place = order.iter().position(|&c| c == 0);
                    }
                }
            }
            eprintln!("seed {seed}: player place {place:?} after {t:.0}s");
            if place.is_some_and(|p| p < 3) {
                podiums += 1;
            }
        }
        assert!(podiums >= 3, "podiums {podiums}");
    }

}
