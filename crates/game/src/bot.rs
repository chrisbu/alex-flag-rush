use crate::car::DriveInput;
use crate::flags::Flags;
use crate::map::{Map, V2};
use std::f32::consts::PI;

const REPLAN_EVERY: f32 = 1.0;
const WAYPOINT_REACHED: f32 = 9.0;
/// Distance ahead along the current road segment that the bot steers at.
const LOOKAHEAD: f32 = 12.0;
const STEER_GAIN: f32 = 2.0;
const BRAKE_THROTTLE: f32 = -0.3;
const SHARP_ANGLE: f32 = 0.6;
/// Throttle while turning sharply below corner speed, to keep the arc tight.
const CRAWL_THROTTLE: f32 = 0.6;
/// Beyond this angle the target is behind and the bot needs a U-turn.
const TURNAROUND_ANGLE: f32 = 1.6;
/// U-turns must fit inside one road width.
const TURNAROUND_SPEED: f32 = 5.0;
const CORNER_TURN: f32 = 1.0;
/// Corner entry speed per rad/s of turn rate (≈ a 8 m turning radius).
const CORNER_SPEED_PER_TURN: f32 = 6.0;
/// Deceleration assumed when planning, below the real brake so bots arrive slow.
const PLAN_DECEL: f32 = 25.0;
const CORNER_MARGIN: f32 = WAYPOINT_REACHED + 6.0;
const STUCK_SPEED: f32 = 2.0;
const STUCK_AFTER: f32 = 1.5;
const UNSTICK_FOR: f32 = 1.0;

/// What a bot knows about its own car.
#[derive(Clone, Copy, Debug)]
pub struct CarView {
    pub pos: V2,
    pub yaw: f32,
    /// Signed forward speed.
    pub speed: f32,
    pub top_speed: f32,
    pub turn_rate: f32,
    /// Lateral slide decay rate, 1/s.
    pub grip: f32,
}

/// Per-bot driving state: current flag target and route.
#[derive(Clone, Debug, Default)]
pub struct BotBrain {
    target: Option<usize>,
    waypoints: Vec<V2>,
    stuck_for: f32,
    unstick_for: f32,
    replan_in: f32,
    last_steer: f32,
    prev: Option<V2>,
}

fn wrap(a: f32) -> f32 {
    (a + PI).rem_euclid(2.0 * PI) - PI
}

fn heading(d: V2) -> f32 {
    d.x.atan2(d.z)
}

impl BotBrain {
    /// A brain with no target; it plans on the first `think`.
    pub fn new() -> BotBrain {
        BotBrain::default()
    }

    /// Chooses this tick's controls: route to the nearest active flag along
    /// roads, slow for sharp turns, and reverse out when wedged.
    pub fn think(&mut self, me: CarView, map: &Map, flags: &Flags, dt: f32) -> DriveInput {
        if self.unstick_for > 0.0 {
            self.unstick_for -= dt;
            return DriveInput { throttle: -1.0, steer: -self.last_steer };
        }

        self.replan_in -= dt;
        let target_gone = self.target.is_none_or(|t| !flags.list[t].is_active());
        if target_gone || self.replan_in <= 0.0 {
            self.replan(me.pos, map, flags);
        }
        while self.waypoints.len() > 1 && self.waypoints[0].dist(me.pos) < WAYPOINT_REACHED {
            self.prev = Some(self.waypoints.remove(0));
        }
        let Some(&wp) = self.waypoints.first() else {
            return DriveInput { throttle: 0.0, steer: 0.0 };
        };

        let aim = self.aim_point(me.pos, wp);
        let angle = wrap(heading(aim.sub(me.pos)) - me.yaw);
        let steer = (-STEER_GAIN * angle).clamp(-1.0, 1.0);
        let entry = CORNER_SPEED_PER_TURN * me.turn_rate;
        let mut throttle = 1.0;
        if angle.abs() > SHARP_ANGLE {
            let limit = if angle.abs() > TURNAROUND_ANGLE { TURNAROUND_SPEED } else { entry };
            throttle = if me.speed > limit { BRAKE_THROTTLE } else { CRAWL_THROTTLE };
        }
        if let Some(&next) = self.waypoints.get(1) {
            let turn = wrap(heading(next.sub(wp)) - heading(wp.sub(me.pos))).abs();
            let brake_dist = (me.speed * me.speed - entry * entry) / (2.0 * PLAN_DECEL) + CORNER_MARGIN;
            if turn > CORNER_TURN && me.speed > entry && wp.dist(me.pos) < brake_dist {
                throttle = BRAKE_THROTTLE;
            }
        }

        if throttle > 0.0 && me.speed.abs() < STUCK_SPEED {
            self.stuck_for += dt;
            if self.stuck_for >= STUCK_AFTER {
                self.stuck_for = 0.0;
                self.unstick_for = UNSTICK_FOR;
            }
        } else {
            self.stuck_for = 0.0;
        }
        self.last_steer = steer;
        DriveInput { throttle, steer }
    }

    fn aim_point(&self, pos: V2, wp: V2) -> V2 {
        let Some(a) = self.prev else { return wp };
        let ab = wp.sub(a);
        let len = ab.len();
        if len < 1e-3 {
            return wp;
        }
        let along = ((pos.x - a.x) * ab.x + (pos.z - a.z) * ab.z) / len;
        if along + LOOKAHEAD >= len { wp } else { a.add(ab.scale((along.max(0.0) + LOOKAHEAD) / len)) }
    }

    fn replan(&mut self, pos: V2, map: &Map, flags: &Flags) {
        self.replan_in = REPLAN_EVERY;
        self.prev = Some(map.nearest_road_point(pos));
        self.target = (0..flags.list.len())
            .filter(|&i| flags.list[i].is_active())
            .min_by(|&a, &b| flags.list[a].pos.dist(pos).total_cmp(&flags.list[b].pos.dist(pos)));
        self.waypoints = match self.target {
            Some(t) => map.route(pos, flags.list[t].pos),
            None => Vec::new(),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flags::Flag;
    use crate::map::GRID;

    const DT: f32 = 1.0 / 60.0;

    fn cross_node(m: &Map) -> usize {
        (0..GRID * GRID)
            .find(|&n| {
                let nb = m.neighbors(n);
                let c = n % GRID;
                c > 0 && c < GRID - 1 && n >= GRID && n + GRID < GRID * GRID && nb.contains(&(n - GRID)) && nb.contains(&(n - 1)) && nb.contains(&(n + 1)) && nb.contains(&(n + GRID))
            })
            .unwrap()
    }

    fn flags_at(ps: &[V2]) -> Flags {
        Flags { list: ps.iter().map(|&pos| Flag { pos, respawn_in: 0.0 }).collect() }
    }

    fn mid(m: &Map, a: usize, b: usize) -> V2 {
        m.node_pos(a).lerp(m.node_pos(b), 0.5)
    }

    fn view(p: V2, speed: f32) -> CarView {
        CarView { pos: p, yaw: 0.0, speed, top_speed: 45.0, turn_rate: 2.0, grip: 5.75 }
    }

    #[test]
    fn steers_toward_target_side() {
        let m = Map::generate(42);
        let n = cross_node(&m);
        let mut b = BotBrain::new();
        let left_of_us = flags_at(&[mid(&m, n, n - 1)]);
        assert!(b.think(view(m.node_pos(n), 10.0), &m, &left_of_us, DT).steer > 0.0);
        let mut b = BotBrain::new();
        let right_of_us = flags_at(&[mid(&m, n, n + 1)]);
        assert!(b.think(view(m.node_pos(n), 10.0), &m, &right_of_us, DT).steer < 0.0);
    }

    #[test]
    fn full_throttle_when_aligned() {
        let m = Map::generate(42);
        let n = cross_node(&m);
        let mut b = BotBrain::new();
        let ahead = flags_at(&[mid(&m, n, n + GRID)]);
        let inp = b.think(view(m.node_pos(n), 10.0), &m, &ahead, DT);
        assert_eq!(inp.throttle, 1.0);
        assert!(inp.steer.abs() < 0.1);
    }

    #[test]
    fn brakes_for_sharp_turn_at_speed() {
        let m = Map::generate(42);
        let n = cross_node(&m);
        let mut b = BotBrain::new();
        let side = flags_at(&[mid(&m, n, n - 1)]);
        assert!(b.think(view(m.node_pos(n), 0.8 * 45.0), &m, &side, DT).throttle < 0.0);
    }

    #[test]
    fn brakes_early_for_corner_at_high_speed() {
        let m = Map::generate(42);
        let n = cross_node(&m);
        let corner = m.node_pos(n + GRID);
        let mut b = BotBrain::new();
        b.waypoints = vec![corner, corner.add(V2::new(-40.0, 0.0))];
        b.target = Some(0);
        b.replan_in = 10.0;
        let f = flags_at(&[corner.add(V2::new(-40.0, 0.0))]);
        let me = CarView { pos: corner.add(V2::new(0.0, -40.0)), yaw: 0.0, speed: 45.0, top_speed: 50.0, turn_rate: 2.0, grip: 5.75 };
        assert!(b.think(me, &m, &f, DT).throttle < 0.0);
        let slow = CarView { speed: 12.0, ..me };
        assert_eq!(b.think(slow, &m, &f, DT).throttle, 1.0);
    }

    #[test]
    fn pulls_back_to_road_centre() {
        let m = Map::generate(42);
        let n = cross_node(&m);
        let a = m.node_pos(n);
        let end = m.node_pos(n + GRID);
        let f = flags_at(&[end.add(V2::new(0.0, 5.0))]);
        let mut b = BotBrain::new();
        b.prev = Some(a);
        b.waypoints = vec![end, end.add(V2::new(0.0, 5.0))];
        b.target = Some(0);
        b.replan_in = 10.0;
        let me = CarView { pos: a.add(V2::new(-6.0, 20.0)), yaw: 0.0, speed: 20.0, top_speed: 50.0, turn_rate: 2.0, grip: 5.75 };
        assert!(b.think(me, &m, &f, DT).steer < -0.7);
    }

    #[test]
    fn turns_around_slowly() {
        let m = Map::generate(42);
        let n = cross_node(&m);
        let behind = flags_at(&[mid(&m, n, n - GRID)]);
        let mut b = BotBrain::new();
        assert!(b.think(view(m.node_pos(n), 8.0), &m, &behind, DT).throttle < 0.0);
        let mut b = BotBrain::new();
        let crawl = b.think(view(m.node_pos(n), 3.0), &m, &behind, DT).throttle;
        assert!(crawl > 0.0 && crawl < 1.0, "{crawl}");
    }

    #[test]
    fn retargets_when_flag_taken() {
        let m = Map::generate(42);
        let n = cross_node(&m);
        let mut f = flags_at(&[mid(&m, n, n + GRID), mid(&m, n, n - 1).add(V2::new(-60.0, 0.0))]);
        let mut b = BotBrain::new();
        b.think(view(m.node_pos(n), 10.0), &m, &f, DT);
        assert_eq!(b.target, Some(0));
        f.list[0].respawn_in = 10.0;
        b.think(view(m.node_pos(n), 10.0), &m, &f, DT);
        assert_eq!(b.target, Some(1));
    }

    #[test]
    fn unsticks_when_wedged() {
        let m = Map::generate(42);
        let n = cross_node(&m);
        let f = flags_at(&[mid(&m, n, n + GRID)]);
        let mut b = BotBrain::new();
        let mut last = DriveInput { throttle: 0.0, steer: 0.0 };
        for _ in 0..(1.6 / DT) as usize {
            last = b.think(view(m.node_pos(n), 0.0), &m, &f, DT);
        }
        assert_eq!(last.throttle, -1.0);
        for _ in 0..(1.1 / DT) as usize {
            last = b.think(view(m.node_pos(n), 0.0), &m, &f, DT);
        }
        assert!(last.throttle > 0.0);
    }
}
