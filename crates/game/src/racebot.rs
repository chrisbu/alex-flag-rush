use crate::bot::CarView;
use crate::car::DriveInput;
use crate::map::V2;
use crate::rng::Rng;
use crate::track::{SAMPLE_STEP, Track, right_of};
use std::f32::consts::{PI, TAU};

const LOOKAHEAD_BASE: f32 = 8.0;
const LOOKAHEAD_PER_SPEED: f32 = 0.35;
const STEER_GAIN: f32 = 2.0;
/// Matches the drive model's speed for full steering authority.
const STEER_FULL_SPEED: f32 = 8.0;
/// Beyond this heading error (or below full-steer speed) the bot just points at the road ahead.
const PURSUIT_ANGLE: f32 = 1.0;
const PREVIEW_TIME: f32 = 0.15;
const HEADING_GAIN: f32 = 8.0;
const LATERAL_GAIN: f32 = 2.5;
const CURVE_SPAN: f32 = 4.0;
/// Matches the drive model's yaw-rate loss at top speed.
const HIGH_SPEED_STEER_LOSS: f32 = 0.35;
/// Deceleration assumed when planning, below the real brake so bots arrive slow.
const PLAN_DECEL: f32 = 22.0;
const PLAN_MARGIN: f32 = 10.0;
/// Largest slip angle (rad) a bot plans to carry; steady slip is speed × curvature / grip.
const SLIP_MAX: f32 = 0.35;
const MAX_BRAVERY: f32 = 1.08;
const MISTAKE_EVERY: f32 = 4.0;
/// Chance per roll for the boldest bot; a bot at `MISTAKE_CALM` bravery never errs.
const MISTAKE_CHANCE: f32 = 0.35;
const MISTAKE_CALM: f32 = 0.85;
const MISTAKE_TIME: f32 = 3.0;
const OVERCOOK: f32 = 1.7;
const BRAKE_BAND: f32 = 0.5;
const LINE_AMPLITUDE: f32 = 2.0;
const LINE_WAVELENGTH: f32 = 150.0;
const LINE_EDGE: f32 = 2.0;
const OVERTAKE_SHIFT: f32 = 3.0;
const OVERTAKE_RANGE: f32 = 6.0;
const OVERTAKE_CONE: f32 = 15.0 * PI / 180.0;
const STUCK_SPEED: f32 = 2.0;
const STUCK_AFTER: f32 = 1.5;
const UNSTICK_FOR: f32 = 1.0;

/// Per-bot racing state.
#[derive(Clone, Debug)]
pub struct RaceBrain {
    /// Multiplier on the corner speed the bot thinks it can carry; above 1 it overcooks corners.
    pub bravery: f32,
    phase: f32,
    dice: Rng,
    mistake_in: f32,
    overcook_for: f32,
    stuck_for: f32,
    unstick_for: f32,
    last_steer: f32,
}

fn wrap(a: f32) -> f32 {
    (a + PI).rem_euclid(TAU) - PI
}

/// Rate of change of track heading at `s`, + turning toward +x (left).
fn signed_curvature(track: &Track, s: f32) -> f32 {
    let (_, a) = track.point_at(s - CURVE_SPAN / 2.0);
    let (_, b) = track.point_at(s + CURVE_SPAN / 2.0);
    wrap(b.x.atan2(b.z) - a.x.atan2(a.z)) / CURVE_SPAN
}

/// Fastest speed the drive model can hold round curvature `k`.
pub fn corner_speed(k: f32, turn_rate: f32, top_speed: f32) -> f32 {
    turn_rate / (k + HIGH_SPEED_STEER_LOSS * turn_rate / top_speed)
}

impl RaceBrain {
    /// A bot with its own bravery and racing line.
    pub fn new(rng: &mut Rng) -> RaceBrain {
        RaceBrain { bravery: rng.range_f32(0.9, MAX_BRAVERY), phase: rng.range_f32(0.0, TAU), dice: Rng::new(rng.next_u64()), mistake_in: MISTAKE_EVERY, overcook_for: 0.0, stuck_for: 0.0, unstick_for: 0.0, last_steer: 0.0 }
    }

    /// Drives round the circuit; `hint` is the car's current sample index.
    pub fn think(&mut self, me: CarView, track: &Track, hint: usize, others: &[V2], dt: f32) -> DriveInput {
        if self.unstick_for > 0.0 {
            self.unstick_for -= dt;
            return DriveInput { throttle: -1.0, steer: -self.last_steer };
        }
        self.roll_mistake(dt);
        let (i, s, lat) = track.project(me.pos, hint);
        let speed = me.speed.max(0.0);

        let hw = track.samples[i].half_width;
        let mut offset = (LINE_AMPLITUDE * (s / LINE_WAVELENGTH * TAU + self.phase).sin()).clamp(-(hw - LINE_EDGE), hw - LINE_EDGE);
        let fwd = V2::new(me.yaw.sin(), me.yaw.cos());
        let blocked = others.iter().any(|o| {
            let d = o.sub(me.pos);
            let ahead = d.x * fwd.x + d.z * fwd.z;
            ahead > 0.0 && d.len() < OVERTAKE_RANGE + speed * 0.3 && wrap(d.x.atan2(d.z) - me.yaw).abs() < OVERTAKE_CONE
        });
        if blocked {
            offset = if offset > 0.0 { offset - OVERTAKE_SHIFT } else { offset + OVERTAKE_SHIFT };
            offset = offset.clamp(-(hw - LINE_EDGE), hw - LINE_EDGE);
        }

        let (_, here) = track.point_at(s);
        let heading_err = wrap(here.x.atan2(here.z) - me.yaw);
        let steer = if speed < STEER_FULL_SPEED || heading_err.abs() > PURSUIT_ANGLE {
            let (p, d) = track.point_at(s + LOOKAHEAD_BASE + LOOKAHEAD_PER_SPEED * speed);
            let to = p.add(right_of(d).scale(offset)).sub(me.pos);
            (-STEER_GAIN * wrap(to.x.atan2(to.z) - me.yaw)).clamp(-1.0, 1.0)
        } else {
            let available = me.turn_rate * (1.0 - HIGH_SPEED_STEER_LOSS * (speed / me.top_speed).min(1.0));
            let e = lat - offset;
            let wanted = speed * signed_curvature(track, s + PREVIEW_TIME * speed) + HEADING_GAIN * (heading_err + (LATERAL_GAIN * e / (speed + 2.0)).atan());
            (-wanted / available).clamp(-1.0, 1.0)
        };
        let window = speed * speed / (2.0 * PLAN_DECEL) + PLAN_MARGIN;
        let mut target = f32::INFINITY;
        let mut ahead = 0.0;
        while ahead <= window {
            let k = track.curvature_at(s + ahead);
            let v = self.nerve() * corner_speed(k, me.turn_rate, me.top_speed).min(SLIP_MAX * me.grip / k.max(1e-4));
            target = target.min((v * v + 2.0 * PLAN_DECEL * ahead).sqrt());
            ahead += SAMPLE_STEP;
        }
        let throttle = if speed > target + BRAKE_BAND { -1.0 } else { 1.0 };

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
}

impl RaceBrain {
    /// Every few seconds a bolder bot may misjudge the next corner for a moment.
    fn roll_mistake(&mut self, dt: f32) {
        self.overcook_for = (self.overcook_for - dt).max(0.0);
        self.mistake_in -= dt;
        if self.mistake_in <= 0.0 {
            self.mistake_in = MISTAKE_EVERY;
            if self.dice.f32() < MISTAKE_CHANCE * (self.bravery - MISTAKE_CALM) / (MAX_BRAVERY - MISTAKE_CALM) {
                self.overcook_for = MISTAKE_TIME;
            }
        }
    }

    /// Multiplier on planned corner speed right now.
    fn nerve(&self) -> f32 {
        if self.overcook_for > 0.0 { self.bravery * OVERCOOK } else { self.bravery }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corner_speed_limits() {
        assert!((corner_speed(0.0, 2.0, 45.0) - 45.0 / 0.35).abs() < 1e-3);
        assert!((corner_speed(1.0 / 15.0, 2.0, 45.0) - 24.32).abs() < 0.05);
    }
}
