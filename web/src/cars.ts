import * as THREE from "three";
import { GLTFLoader } from "three/addons/loaders/GLTFLoader.js";
import { toon } from "./toon";
import { approach, leanTarget, wheelSpin } from "./carMotion";

export type BodyKind = 0 | 1 | 2;
export type CarModels = Record<BodyKind, THREE.Object3D>;
export type CarRig = {
  root: THREE.Group;
  chassis: THREE.Object3D;
  /** FL, FR, RL, RR. */
  wheels: THREE.Object3D[];
  radii: number[];
  spin: number;
  roll: number;
  pitch: number;
  paint: THREE.MeshToonMaterial;
};

const NAMES = ["body_wedge", "body_hotrod", "body_chunky"];
const WHEELS = ["wheel_FL", "wheel_FR", "wheel_RL", "wheel_RR"];
const STEER_ANGLE = 0.45;
const LEAN_RATE = 8;
/** Blender suffixes repeats ".001"; GLTFLoader then strips the dot. */
const base = (n: string) => n.replace(/\.?\d{3}$/, "");

const FIXED: Record<string, () => THREE.Material> = {
  Glass: () => toon(0x1d2b4f, { emissive: 0x0a1530 }),
  Trim: () => toon(0x222226),
  Chrome: () => toon(0xdfe6ee, { emissive: 0x333a44 }),
  Rim: () => toon(0xffd23f),
  Tyre: () => toon(0x1c1c1f),
  Light: () => new THREE.MeshBasicMaterial({ color: 0xfff6c0 }),
  Tail: () => new THREE.MeshBasicMaterial({ color: 0xff2a2a }),
  Flames: () => toon(0xffc21a, { emissive: 0x663300 }),
  Outline: () => new THREE.MeshBasicMaterial({ color: 0x111111 }),
};

/** Loads cars.glb and swaps its materials for toon ones (Paint stays a placeholder per rig). */
export async function loadCarModels(url: string): Promise<CarModels> {
  const gltf = await new GLTFLoader().loadAsync(url);
  const cache = new Map<string, THREE.Material>();
  gltf.scene.traverse((o) => {
    o.name = base(o.name);
    const mesh = o as THREE.Mesh;
    if (!mesh.isMesh) return;
    const name = (mesh.material as THREE.Material).name;
    if (!cache.has(name)) cache.set(name, FIXED[name]?.() ?? toon(0xffffff));
    mesh.material = cache.get(name)!;
    mesh.userData.paint = name === "Paint";
    mesh.castShadow = name !== "Outline";
  });
  const pick = (n: string) => gltf.scene.getObjectByName(n)!;
  return { 0: pick(NAMES[0]), 1: pick(NAMES[1]), 2: pick(NAMES[2]) };
}

/** A fresh car instance of `kind` painted `color`. */
export function makeCarRig(models: CarModels, kind: BodyKind, color: number): CarRig {
  const body = models[kind].clone(true);
  const paint = toon(color);
  body.traverse((o) => {
    if (o.userData.paint) (o as THREE.Mesh).material = paint;
  });
  const root = new THREE.Group();
  root.add(body);
  const wheels = WHEELS.map((n) => body.getObjectByName(n)!);
  const radii = wheels.map((w) => new THREE.Box3().setFromObject(w).getSize(new THREE.Vector3()).y / 2);
  return { root, chassis: body.getObjectByName("chassis")!, wheels, radii, spin: 0, roll: 0, pitch: 0, paint };
}

/** Spins and steers wheels and leans the chassis from this frame's motion. */
export function updateCarRig(rig: CarRig, m: { speed: number; steer: number; throttle: number }, dt: number): void {
  rig.spin = wheelSpin(rig.spin, m.speed, rig.radii[2], dt);
  rig.wheels.forEach((w, i) => {
    const spin = (rig.spin * rig.radii[2]) / rig.radii[i];
    w.rotation.set(spin, i < 2 ? -m.steer * STEER_ANGLE : 0, 0, "YXZ");
  });
  const t = leanTarget(m.steer, m.speed, m.throttle);
  rig.roll = approach(rig.roll, t.roll, LEAN_RATE, dt);
  rig.pitch = approach(rig.pitch, t.pitch, LEAN_RATE, dt);
  rig.chassis.rotation.set(rig.pitch, 0, rig.roll);
}
