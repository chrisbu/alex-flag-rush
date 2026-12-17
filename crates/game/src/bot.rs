use crate::car::DriveInput;
use crate::flags::Flags;
use crate::map::{Map, V2};
use std::f32::consts::PI;

const REPLAN_EVERY: f32 = 1.0;
const WAYPOINT_REACHED: f32 = 9.0;
const STEER_GAIN: f32 = 2.0;
const BRAKE_THROTTLE: f32 = -0.3;
const SHARP_ANGLE: f32 = 0.6;
const SHARP_SPEED_FRAC: f32 = 0.45;
const CORNER_LOOKAHEAD: f32 = 25.0;
const CORNER_TURN: f32 = 1.0;
const CORNER_SPEED: f32 = 22.0;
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
            self.waypoints.remove(0);
        }
        let Some(&wp) = self.waypoints.first() else {
            return DriveInput { throttle: 0.0, steer: 0.0 };
        };

        let angle = wrap(heading(wp.sub(me.pos)) - me.yaw);
        let steer = (-STEER_GAIN * angle).clamp(-1.0, 1.0);
        let mut throttle = 1.0;
        if angle.abs() > SHARP_ANGLE && me.speed > SHARP_SPEED_FRAC * me.top_speed {
            throttle = BRAKE_THROTTLE;
        }
        if let Some(&next) = self.waypoints.get(1) {
            let turn = wrap(heading(next.sub(wp)) - heading(wp.sub(me.pos))).abs();
            if wp.dist(me.pos) < CORNER_LOOKAHEAD && turn > CORNER_TURN && me.speed > CORNER_SPEED {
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

    fn replan(&mut self, pos: V2, map: &Map, flags: &Flags) {
        self.replan_in = REPLAN_EVERY;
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
                c > 0 && c < GRID - 1 && n + GRID < GRID * GRID && nb.contains(&(n - 1)) && nb.contains(&(n + 1)) && nb.contains(&(n + GRID))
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
        CarView { pos: p, yaw: 0.0, speed, top_speed: 45.0 }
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
