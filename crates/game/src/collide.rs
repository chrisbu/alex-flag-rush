use crate::car::{DriveInput, forward_speed};
use crate::game::Event;
use crate::map::V2;
use crate::physics::{Contact, Physics, Tag};
use crate::rng::Rng;
use crate::stats::{Handling, Stats};
use rapier3d::prelude::*;

/// Floats per car in `car_transforms`.
pub const CAR_STRIDE: usize = 12;
/// Minimum change in horizontal velocity across the impact step, so grazing a wall at speed is survivable.
pub const EXPLODE_SPEED: f32 = 16.0;
pub const WRECK_TIME: f32 = 2.0;
pub const INVULN_TIME: f32 = 1.5;
pub const SPIN_TIME: f32 = 1.0;
pub const SPIN_YAW_RATE: f32 = 9.0;
pub const WALL_SPEED_KEEP: f32 = 0.6;
const RAM_TRANSFER: f32 = 0.6;
const REST_Y: f32 = 0.5;

/// One car's body and crash state, with a mode-specific bot brain.
pub struct Car<B> {
    pub body: Option<RigidBodyHandle>,
    pub stats: Stats,
    pub handling: Handling,
    pub wreck: f32,
    pub invuln: f32,
    pub spin: f32,
    pub pose: [f32; 7],
    pub pre_speed: f32,
    pub pre_vel: Vector,
    pub brain: B,
    pub applied: DriveInput,
}

impl<B> Car<B> {
    /// A car on `body` with fresh crash state.
    pub fn new(body: RigidBodyHandle, stats: Stats, brain: B, physics: &Physics) -> Car<B> {
        Car {
            body: Some(body),
            stats,
            handling: stats.handling(),
            wreck: 0.0,
            invuln: 0.0,
            spin: 0.0,
            pose: pose_of(physics.body(body)),
            pre_speed: 0.0,
            pre_vel: Vector::ZERO,
            brain,
            applied: DriveInput { throttle: 0.0, steer: 0.0 },
        }
    }
}

/// The horizontal part of a velocity.
pub fn horizontal(v: Vector) -> Vector {
    Vector::new(v.x, 0.0, v.z)
}

/// Translation and rotation of a body as 7 floats.
pub fn pose_of(b: &RigidBody) -> [f32; 7] {
    let t = b.translation();
    let q = b.rotation();
    [t.x, t.y, t.z, q.x, q.y, q.z, q.w]
}

/// Ground-plane position of a body.
pub fn car_pos(physics: &Physics, h: RigidBodyHandle) -> V2 {
    let t = physics.body(h).translation();
    V2::new(t.x, t.z)
}

/// Teleports a body to rest height at `p`, facing `yaw`, moving forward at `speed`.
pub fn place_body(physics: &mut Physics, h: RigidBodyHandle, p: V2, yaw: f32, speed: f32) {
    let b = physics.body_mut(h);
    b.set_translation(Vector::new(p.x, REST_Y, p.z), true);
    b.set_rotation(Rotation::from_rotation_y(yaw), true);
    b.set_linvel(Vector::new(yaw.sin(), 0.0, yaw.cos()) * speed, true);
    b.set_angvel(Vector::ZERO, true);
}

/// Records the velocity going into the physics step and counts down invulnerability.
pub fn before_step<B>(car: &mut Car<B>, physics: &Physics, dt: f32) {
    let Some(h) = car.body else { return };
    let v = horizontal(physics.body(h).linvel());
    car.pre_vel = v;
    car.pre_speed = v.length();
    car.invuln = (car.invuln - dt).max(0.0);
}

/// Applies the shared crash rules for one physics contact.
pub fn handle_contact<B>(c: Contact, cars: &mut [Car<B>], physics: &mut Physics, rng: &mut Rng, events: &mut Vec<Event>) {
    match (c.a, c.b) {
        (Tag::Car(i), Tag::Building) | (Tag::Building, Tag::Car(i)) => hit_static(cars, i, physics, events),
        (Tag::Car(0), Tag::Car(j)) | (Tag::Car(j), Tag::Car(0)) => player_contact(cars, j, physics, rng, events),
        _ => {}
    }
}

/// The player bounces off and slows; a bot that stops hard enough explodes.
fn hit_static<B>(cars: &mut [Car<B>], i: usize, physics: &mut Physics, events: &mut Vec<Event>) {
    let Some(h) = cars[i].body else { return };
    if i == 0 {
        let b = physics.body_mut(h);
        let v = b.linvel();
        let kept = Vector::new(v.x * WALL_SPEED_KEEP, 0.0, v.z * WALL_SPEED_KEEP);
        b.set_linvel(Vector::new(kept.x, v.y, kept.z), true);
        events.push(Event::PlayerBump { impact: (cars[0].pre_vel - kept).length() });
    } else if (cars[i].pre_vel - horizontal(physics.body(h).linvel())).length() >= EXPLODE_SPEED && cars[i].invuln <= 0.0 {
        let p = car_pos(physics, h);
        physics.remove_car(h);
        cars[i].body = None;
        cars[i].wreck = WRECK_TIME;
        cars[i].spin = 0.0;
        events.push(Event::BotExploded { car: i, x: p.x, z: p.z });
    }
}

/// The player ramming a bot faster than it closes spins the bot out.
fn player_contact<B>(cars: &mut [Car<B>], bot: usize, physics: &mut Physics, rng: &mut Rng, events: &mut Vec<Event>) {
    let (Some(ph), Some(bh)) = (cars[0].body, cars[bot].body) else { return };
    events.push(Event::PlayerBump { impact: (cars[0].pre_vel - cars[bot].pre_vel).length() });
    let to_bot = horizontal(physics.body(bh).translation() - physics.body(ph).translation()).normalize_or_zero();
    let player_closing = cars[0].pre_vel.dot(to_bot);
    let bot_closing = -cars[bot].pre_vel.dot(to_bot);
    if player_closing <= bot_closing || player_closing <= 0.0 {
        return;
    }
    let push = cars[0].pre_vel.normalize_or_zero() * RAM_TRANSFER * cars[0].pre_speed;
    let sign = if rng.f32() < 0.5 { -1.0 } else { 1.0 };
    let b = physics.body_mut(bh);
    let v = b.linvel();
    b.set_linvel(v + push, true);
    b.set_angvel(Vector::new(0.0, sign * SPIN_YAW_RATE, 0.0), true);
    cars[bot].spin = SPIN_TIME;
    events.push(Event::CarHit { car: bot });
}

/// `CAR_STRIDE` floats per car: x, y, z, qx, qy, qz, qw, forward speed,
/// alive, lateral speed (+ = sliding right), applied steer, applied throttle.
pub fn car_transforms<B>(cars: &[Car<B>], physics: &Physics) -> Vec<f32> {
    let mut out = Vec::with_capacity(cars.len() * CAR_STRIDE);
    for c in cars {
        out.extend_from_slice(&c.pose);
        match c.body {
            Some(h) => {
                let b = physics.body(h);
                let lateral = b.linvel().dot(*b.rotation() * Vector::NEG_X);
                out.extend_from_slice(&[forward_speed(b), 1.0, lateral, c.applied.steer, c.applied.throttle]);
            }
            None => out.extend_from_slice(&[0.0, 0.0, 0.0, 0.0, 0.0]),
        }
    }
    out
}
