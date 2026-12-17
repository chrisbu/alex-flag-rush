use crate::stats::Handling;
use rapier3d::prelude::*;

const BRAKE: f32 = 35.0;
const REVERSE_ACCEL: f32 = 15.0;
const REVERSE_MAX: f32 = 12.0;
const COAST_BASE: f32 = 4.6;
const COAST_PER_SPEED: f32 = 0.15;
const STEER_FULL_SPEED: f32 = 8.0;
const HIGH_SPEED_STEER_LOSS: f32 = 0.35;

/// Driver controls, each in -1..=1. `steer` +1 turns right.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DriveInput {
    pub throttle: f32,
    pub steer: f32,
}

/// Decodes the key bitmask: 1 accelerate, 2 brake/reverse, 4 left, 8 right.
pub fn decode_input(bits: u32) -> DriveInput {
    let on = |b: u32| if bits & b != 0 { 1.0 } else { 0.0 };
    DriveInput { throttle: on(1) - on(2), steer: on(8) - on(4) }
}

/// Heading about +Y; 0 faces +Z, positive turns toward +X.
pub fn yaw_of(body: &RigidBody) -> f32 {
    let f = *body.rotation() * Vector::Z;
    f.x.atan2(f.z)
}

/// Signed speed along the car's forward axis.
pub fn forward_speed(body: &RigidBody) -> f32 {
    body.linvel().dot(*body.rotation() * Vector::Z)
}

/// Arcade drive model: sets the body's horizontal velocity and yaw rate
/// directly from the input and handling, keeping vertical velocity.
pub fn drive(body: &mut RigidBody, h: &Handling, input: DriveInput, dt: f32) {
    let yaw = yaw_of(body);
    let fwd = Vector::new(yaw.sin(), 0.0, yaw.cos());
    let right = Vector::new(-yaw.cos(), 0.0, yaw.sin());
    let v = body.linvel();
    let mut v_f = v.dot(fwd);
    let mut v_lat = v.dot(right);

    if input.throttle > 0.0 {
        v_f = (v_f + h.accel * input.throttle * dt).min(h.top_speed.max(v_f));
    } else if input.throttle < 0.0 && v_f > 0.5 {
        v_f = (v_f - BRAKE * dt).max(0.0);
    } else if input.throttle < 0.0 {
        v_f = (v_f - REVERSE_ACCEL * dt).max(-REVERSE_MAX);
    } else {
        v_f -= v_f.signum() * ((COAST_BASE + COAST_PER_SPEED * v_f.abs()) * dt).min(v_f.abs());
    }
    v_lat *= (-h.grip * dt).exp();

    let speed_frac = (v_f.abs() / h.top_speed).clamp(0.0, 1.0);
    let low_speed = (v_f.abs() / STEER_FULL_SPEED).clamp(0.0, 1.0);
    let yaw_rate = -input.steer * h.turn_rate * low_speed * (1.0 - HIGH_SPEED_STEER_LOSS * speed_frac) * v_f.signum();

    body.set_linvel(fwd * v_f + right * v_lat + Vector::Y * v.y, true);
    body.set_angvel(Vector::new(0.0, yaw_rate, 0.0), true);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::{Map, V2};
    use crate::physics::{Contact, Physics, Tag};
    use crate::rng::Rng;
    use crate::stats::Stats;
    use rapier3d::prelude::{RigidBody, RigidBodyHandle, Vector};

    const DT: f32 = 1.0 / 60.0;

    fn open_world() -> Physics {
        let mut m = Map::generate(42);
        m.buildings.clear();
        m.walls.clear();
        Physics::new(&m.statics())
    }

    fn h(s: u8, c: u8, g: u8) -> crate::stats::Handling {
        Stats { speed: s, cornering: c, grip: g }.handling()
    }

    fn run(p: &mut Physics, car: RigidBodyHandle, hd: &crate::stats::Handling, inp: DriveInput, secs: f32) -> Vec<Contact> {
        let mut out = Vec::new();
        for _ in 0..(secs / DT).round() as usize {
            drive(p.body_mut(car), hd, inp, DT);
            out.extend(p.step(DT));
        }
        out
    }

    fn set_forward(p: &mut Physics, car: RigidBodyHandle, speed: f32) {
        let b = p.body_mut(car);
        let f = *b.rotation() * Vector::Z;
        b.set_linvel(f * speed, true);
    }

    fn lateral(b: &RigidBody) -> f32 {
        let r = *b.rotation() * Vector::X;
        b.linvel().dot(r)
    }

    const NONE: DriveInput = DriveInput { throttle: 0.0, steer: 0.0 };

    #[test]
    fn decode_opposites_cancel() {
        assert_eq!(decode_input(1 | 2).throttle, 0.0);
        assert_eq!(decode_input(4 | 8).steer, 0.0);
        assert_eq!(decode_input(8).steer, 1.0);
        assert_eq!(decode_input(4).steer, -1.0);
        assert_eq!(decode_input(1).throttle, 1.0);
        assert_eq!(decode_input(2).throttle, -1.0);
        let z = decode_input(0);
        assert_eq!((z.throttle, z.steer), (0.0, 0.0));
    }

    #[test]
    fn accelerates_to_top_speed_and_caps() {
        let mut p = open_world();
        let car = p.add_car(0, V2::new(0.0, 0.0), 0.0);
        let hd = h(5, 5, 5);
        run(&mut p, car, &hd, DriveInput { throttle: 1.0, steer: 0.0 }, 10.0);
        let v = forward_speed(p.body(car));
        assert!(v > 0.9 * hd.top_speed && v <= hd.top_speed + 0.5, "v={v}");
    }

    #[test]
    fn coast_is_drag_like() {
        let mut p = open_world();
        let car = p.add_car(0, V2::new(0.0, 0.0), 0.0);
        let hd = h(10, 1, 4);
        run(&mut p, car, &hd, NONE, 0.2);
        set_forward(&mut p, car, 45.0);
        run(&mut p, car, &hd, NONE, 2.5);
        let v = forward_speed(p.body(car));
        assert!((18.0..26.0).contains(&v), "2.5 s: v={v}");
        run(&mut p, car, &hd, NONE, 1.5);
        let v = forward_speed(p.body(car));
        assert!(v > 2.0, "4 s: v={v}");
        run(&mut p, car, &hd, NONE, 3.0);
        let v = forward_speed(p.body(car));
        assert!(v < 0.5, "7 s: v={v}");
    }

    #[test]
    fn brake_stops_then_reverses() {
        let mut p = open_world();
        let car = p.add_car(0, V2::new(0.0, 0.0), 0.0);
        let hd = h(5, 5, 5);
        run(&mut p, car, &hd, NONE, 0.2);
        set_forward(&mut p, car, 30.0);
        let brake = DriveInput { throttle: -1.0, steer: 0.0 };
        run(&mut p, car, &hd, brake, 0.9);
        assert!(forward_speed(p.body(car)).abs() < 1.0, "{}", forward_speed(p.body(car)));
        run(&mut p, car, &hd, brake, 3.0);
        let v = forward_speed(p.body(car));
        assert!(v < 0.0 && v >= -12.0, "v={v}");
    }

    #[test]
    fn steer_right_turns_right() {
        let mut p = open_world();
        let car = p.add_car(0, V2::new(0.0, 0.0), 0.0);
        let hd = h(5, 5, 5);
        run(&mut p, car, &hd, NONE, 0.2);
        set_forward(&mut p, car, 20.0);
        let y0 = yaw_of(p.body(car));
        run(&mut p, car, &hd, DriveInput { throttle: 0.0, steer: 1.0 }, 0.5);
        assert!(yaw_of(p.body(car)) < y0 - 0.1, "{} -> {}", y0, yaw_of(p.body(car)));
    }

    #[test]
    fn no_turning_when_stationary() {
        let mut p = open_world();
        let car = p.add_car(0, V2::new(0.0, 0.0), 0.3);
        let hd = h(5, 5, 5);
        run(&mut p, car, &hd, DriveInput { throttle: 0.0, steer: 1.0 }, 1.0);
        assert!((yaw_of(p.body(car)) - 0.3).abs() < 0.01);
    }

    #[test]
    fn grip_kills_drift() {
        let mut rem = Vec::new();
        for (sp, co, g) in [(4, 1, 10), (10, 4, 1)] {
            let mut p = open_world();
            let car = p.add_car(0, V2::new(0.0, 0.0), 0.0);
            let hd = h(sp, co, g);
            run(&mut p, car, &hd, NONE, 0.2);
            p.body_mut(car).set_linvel(Vector::new(15.0, 0.0, 0.0), true);
            run(&mut p, car, &hd, NONE, 0.5);
            rem.push(lateral(p.body(car)).abs());
        }
        assert!(rem[0] < rem[1] && rem[1] < 15.0, "{rem:?}");
    }

    #[test]
    fn car_stays_upright() {
        let mut p = Physics::new(&Map::generate(42).statics());
        let car = p.add_car(0, V2::new(Map::generate(42).xs[4], 10.0), 0.0);
        let hd = h(10, 1, 4);
        let mut rng = Rng::new(2);
        for _ in 0..10 {
            let inp = DriveInput { throttle: rng.range_f32(-1.0, 1.0), steer: rng.range_f32(-1.0, 1.0) };
            run(&mut p, car, &hd, inp, 0.5);
        }
        let up = *p.body(car).rotation() * Vector::Y;
        assert!(up.y > 0.99, "{up:?}");
    }

    #[test]
    fn tree_contact_reported() {
        let m = Map::generate(42);
        let tree = m.trees[0];
        let start = m.nearest_road_point(tree);
        let d = tree.sub(start);
        let mut p = Physics::new(&m.statics());
        let car = p.add_car(0, start, d.x.atan2(d.z));
        let hd = h(5, 5, 5);
        run(&mut p, car, &hd, NONE, 0.2);
        set_forward(&mut p, car, 20.0);
        let mut hit = false;
        for _ in 0..90 {
            drive(p.body_mut(car), &hd, DriveInput { throttle: 1.0, steer: 0.0 }, DT);
            for c in p.step(DT) {
                hit |= matches!((c.a, c.b), (Tag::Car(0), Tag::Building) | (Tag::Building, Tag::Car(0)));
            }
            let t = p.body(car).translation();
            assert!(V2::new(t.x, t.z).dist(tree) > 0.6, "passed through tree");
        }
        assert!(hit);
    }

    #[test]
    fn building_contact_reported() {
        let m = Map::generate(42);
        let b = m.buildings[0];
        let mut p = Physics::new(&m.statics());
        let car = p.add_car(0, V2::new(b.center.x, b.center.z - b.half.z - 8.0), 0.0);
        let hd = h(5, 5, 5);
        run(&mut p, car, &hd, NONE, 0.2);
        set_forward(&mut p, car, 30.0);
        let mut hit = false;
        for _ in 0..120 {
            drive(p.body_mut(car), &hd, DriveInput { throttle: 1.0, steer: 0.0 }, DT);
            for c in p.step(DT) {
                hit |= matches!((c.a, c.b), (Tag::Car(0), Tag::Building) | (Tag::Building, Tag::Car(0)));
            }
            let t = p.body(car).translation();
            assert!(!((t.x - b.center.x).abs() < b.half.x && (t.z - b.center.z).abs() < b.half.z), "inside building");
        }
        assert!(hit);
    }
}
