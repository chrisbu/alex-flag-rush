use crate::map::{Building, Map, TREE_RADIUS, V2};
use rapier3d::prelude::*;
use std::sync::mpsc::{Receiver, channel};

const GRAVITY: f32 = -20.0;
const CAR_HALF: Vector = Vector::new(1.0, 0.5, 2.0);
const CAR_DENSITY: f32 = 150.0;
const SPAWN_Y: f32 = 0.6;
const TREE_HALF_HEIGHT: f32 = 2.0;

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

fn solid(b: &Building) -> Collider {
    ColliderBuilder::cuboid(b.half.x, b.height / 2.0, b.half.z)
        .translation(Vector::new(b.center.x, b.height / 2.0, b.center.z))
        .restitution(0.4)
        .user_data(Tag::Building.encode())
        .build()
}

impl Physics {
    /// Builds static ground, buildings and walls for `map`.
    pub fn new(map: &Map) -> Physics {
        let mut colliders = ColliderSet::new();
        colliders.insert(
            ColliderBuilder::cuboid(1000.0, 0.5, 1000.0)
                .translation(Vector::new(0.0, -0.5, 0.0))
                .friction(0.0)
                .user_data(Tag::Ground.encode())
                .build(),
        );
        for b in map.buildings.iter().chain(map.walls.iter()) {
            colliders.insert(solid(b));
        }
        for t in &map.trees {
            colliders.insert(
                ColliderBuilder::cylinder(TREE_HALF_HEIGHT, TREE_RADIUS)
                    .translation(Vector::new(t.x, TREE_HALF_HEIGHT, t.z))
                    .restitution(0.4)
                    .user_data(Tag::Building.encode())
                    .build(),
            );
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
