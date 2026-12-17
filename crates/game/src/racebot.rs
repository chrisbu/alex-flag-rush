use crate::bot::CarView;
use crate::car::DriveInput;
use crate::map::V2;
use crate::rng::Rng;
use crate::track::Track;
use std::f32::consts::PI;

const STEER_GAIN: f32 = 2.0;

/// Per-bot racing state.
#[derive(Clone, Debug)]
pub struct RaceBrain {
    pub bravery: f32,
}

fn wrap(a: f32) -> f32 {
    (a + PI).rem_euclid(2.0 * PI) - PI
}

impl RaceBrain {
    /// A bot with its own bravery and racing line.
    pub fn new(rng: &mut Rng) -> RaceBrain {
        RaceBrain { bravery: rng.range_f32(0.9, 1.08) }
    }

    /// Drives round the circuit; `hint` is the car's current sample index.
    pub fn think(&mut self, me: CarView, track: &Track, hint: usize, _others: &[V2], _dt: f32) -> DriveInput {
        let (_, s, _) = track.project(me.pos, hint);
        let (aim, _) = track.point_at(s + 8.0 + 0.35 * me.speed.max(0.0));
        let d = aim.sub(me.pos);
        let angle = wrap(d.x.atan2(d.z) - me.yaw);
        DriveInput { throttle: 0.6, steer: (-STEER_GAIN * angle).clamp(-1.0, 1.0) }
    }
}
