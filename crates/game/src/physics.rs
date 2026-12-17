use crate::map::V2;
use rapier3d::prelude::*;
use std::sync::mpsc::{Receiver, channel};

const GRAVITY: f32 = -20.0;
const CAR_HALF: Vector = Vector::new(1.0, 0.5, 2.0);
const CAR_DENSITY: f32 = 150.0;
const SPAWN_Y: f32 = 0.6;

/// What a collider belongs to, stored in its `user_data`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tag {
    Ground,
    Building,
    Car(usize),
}

impl Tag {
    fn encode(self) -> u128 {
        match self {
            Tag::Ground => 0,
            Tag::Building => 1,
            Tag::Car(i) => 2 + i as u128,
        }
    }

    fn decode(v: u128) -> Tag {
        match v {
            0 => Tag::Ground,
            1 => Tag::Building,
            n => Tag::Car((n - 2) as usize),
        }
    }
}

/// A collision that started during the last step.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Contact {
    pub a: Tag,
    pub b: Tag,
}

/// Owns the rapier world for one match.
pub struct Physics {
    pipeline: PhysicsPipeline,
    params: IntegrationParameters,
    islands: IslandManager,
    broad_phase: BroadPhaseBvh,
    narrow_phase: NarrowPhase,
    bodies: RigidBodySet,
    colliders: ColliderSet,
    impulse_joints: ImpulseJointSet,
    multibody_joints: MultibodyJointSet,
    soft_bodies: SoftBodySet,
    ccd: CCDSolver,
    events: ChannelEventCollector,
    collisions: Receiver<CollisionEvent>,
}

/// A fixed obstacle; every static is tagged `Building`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Static {
    Box { center: V2, half: V2, yaw: f32, height: f32 },
    Cylinder { center: V2, radius: f32, height: f32 },
}

fn collider(s: &Static) -> Collider {
    let b = match *s {
        Static::Box { center, half, yaw, height } => ColliderBuilder::cuboid(half.x, height / 2.0, half.z)
            .translation(Vector::new(center.x, height / 2.0, center.z))
            .rotation(Vector::new(0.0, yaw, 0.0)),
        Static::Cylinder { center, radius, height } => ColliderBuilder::cylinder(height / 2.0, radius).translation(Vector::new(center.x, height / 2.0, center.z)),
    };
    b.restitution(0.4).user_data(Tag::Building.encode()).build()
}

impl Physics {
    /// Builds the ground plane plus `statics`.
    pub fn new(statics: &[Static]) -> Physics {
        let mut colliders = ColliderSet::new();
        colliders.insert(
            ColliderBuilder::cuboid(1000.0, 0.5, 1000.0)
                .translation(Vector::new(0.0, -0.5, 0.0))
                .friction(0.0)
                .user_data(Tag::Ground.encode())
                .build(),
        );
        for st in statics {
            colliders.insert(collider(st));
        }
        let (tx, rx) = channel();
        let (ftx, _) = channel();
        let (stx, _) = channel();
        Physics {
            pipeline: PhysicsPipeline::new(),
            params: IntegrationParameters::default(),
            islands: IslandManager::new(),
            broad_phase: BroadPhaseBvh::new(),
            narrow_phase: NarrowPhase::new(),
            bodies: RigidBodySet::new(),
            colliders,
            impulse_joints: ImpulseJointSet::new(),
            multibody_joints: MultibodyJointSet::new(),
            soft_bodies: SoftBodySet::new(),
            ccd: CCDSolver::new(),
            events: ChannelEventCollector::new(tx, ftx, stx),
            collisions: rx,
        }
    }

    /// Spawns car `car` upright at `pos` facing `yaw`.
    pub fn add_car(&mut self, car: usize, pos: V2, yaw: f32) -> RigidBodyHandle {
        let body = RigidBodyBuilder::dynamic()
            .translation(Vector::new(pos.x, SPAWN_Y, pos.z))
            .rotation(Vector::new(0.0, yaw, 0.0))
            .enabled_rotations(false, true, false)
            .ccd_enabled(true)
            .build();
        let h = self.bodies.insert(body);
        let col = ColliderBuilder::cuboid(CAR_HALF.x, CAR_HALF.y, CAR_HALF.z)
            .density(CAR_DENSITY)
            .friction(0.0)
            .restitution(0.3)
            .active_events(ActiveEvents::COLLISION_EVENTS)
            .user_data(Tag::Car(car).encode())
            .build();
        self.colliders.insert_with_parent(col, h, &mut self.bodies);
        h
    }

    /// Removes a car body and its collider.
    pub fn remove_car(&mut self, h: RigidBodyHandle) {
        self.bodies.remove(
            h,
            &mut self.islands,
            &mut self.colliders,
            &mut self.impulse_joints,
            &mut self.multibody_joints,
            &mut self.soft_bodies,
            true,
        );
    }

    /// Advances the world by `dt` and returns the collisions that started.
    pub fn step(&mut self, dt: f32) -> Vec<Contact> {
        self.params.dt = dt;
        self.pipeline.step(
            Vector::new(0.0, GRAVITY, 0.0),
            &self.params,
            &mut self.islands,
            &mut self.broad_phase,
            &mut self.narrow_phase,
            &mut self.bodies,
            &mut self.colliders,
            &mut self.impulse_joints,
            &mut self.multibody_joints,
            &mut self.soft_bodies,
            &mut self.ccd,
            &(),
            &self.events,
        );
        let mut out = Vec::new();
        while let Ok(ev) = self.collisions.try_recv() {
            if !ev.started() {
                continue;
            }
            let tag = |h| self.colliders.get(h).map(|c| Tag::decode(c.user_data));
            if let (Some(a), Some(b)) = (tag(ev.collider1()), tag(ev.collider2())) {
                out.push(Contact { a, b });
            }
        }
        out
    }

    /// Read access to a body.
    pub fn body(&self, h: RigidBodyHandle) -> &RigidBody {
        &self.bodies[h]
    }

    /// Write access to a body.
    pub fn body_mut(&mut self, h: RigidBodyHandle) -> &mut RigidBody {
        &mut self.bodies[h]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::car::{DriveInput, drive, forward_speed};
    use crate::stats::Stats;

    #[test]
    fn rotated_box_blocks_car() {
        let wall = Static::Box { center: V2::new(0.0, 20.0), half: V2::new(6.0, 1.0), yaw: 0.785, height: 4.0 };
        let mut p = Physics::new(&[wall]);
        let car = p.add_car(0, V2::new(0.0, 0.0), 0.0);
        let hd = Stats { speed: 5, cornering: 5, grip: 5 }.handling();
        let mut hit = false;
        for _ in 0..120 {
            drive(p.body_mut(car), &hd, DriveInput { throttle: 1.0, steer: 0.0 }, 1.0 / 60.0);
            for c in p.step(1.0 / 60.0) {
                hit |= matches!((c.a, c.b), (Tag::Car(0), Tag::Building) | (Tag::Building, Tag::Car(0)));
            }
            let t = p.body(car).translation();
            let (dx, dz) = (t.x, t.z - 20.0);
            let (c, s) = (0.785f32.cos(), 0.785f32.sin());
            let (lx, lz) = (dx * c - dz * s, dx * s + dz * c);
            assert!(lx.abs() > 6.0 || lz.abs() > 1.0, "car centre inside wall at ({}, {})", t.x, t.z);
        }
        assert!(hit);
        assert!(forward_speed(p.body(car)).is_finite());
    }
}
