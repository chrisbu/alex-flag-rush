import * as THREE from "three";
import type { GameHandle } from "./wasm/game.js";
import { makeCarRig, updateCarRig, type BodyKind, type CarModels, type CarRig } from "./cars";
import { buildCity } from "./city";
import { createFlags } from "./flags";

/** Floats per car in `GameHandle.transforms()`; matches the sim's CAR_STRIDE. */
export const CAR_STRIDE = 12;

/** Matches the sim's post-respawn invulnerability window. */
export const INVULN_TIME = 1.5;
const BLINK_HZ = 10;

/** Whether a car mesh should be drawn this frame; invulnerable cars flash. */
export function blinkVisible(alive: boolean, blinking: boolean, t: number): boolean {
  return alive && (!blinking || Math.floor(t * BLINK_HZ) % 2 === 0);
}

export const CAR_COLORS = [0xff2d2d, 0x00b3ff, 0x39e600, 0xff2e88, 0xff8a00, 0xa64dff];

const SKY_TOP = 0x3d8bff;
const SKY_HORIZON = 0xbfe6ff;
const SHADOW_RANGE = 60;

/** Large inside-out sphere with a vertical gradient. */
function makeSky(): THREE.Mesh {
  const mat = new THREE.ShaderMaterial({
    side: THREE.BackSide,
    depthWrite: false,
    fog: false,
    uniforms: { top: { value: new THREE.Color(SKY_TOP) }, horizon: { value: new THREE.Color(SKY_HORIZON) } },
    vertexShader: "varying vec3 vDir; void main() { vDir = normalize(position); gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0); }",
    fragmentShader: "uniform vec3 top; uniform vec3 horizon; varying vec3 vDir; void main() { float t = clamp(vDir.y * 2.5, 0.0, 1.0); gl_FragColor = vec4(mix(horizon, top, t), 1.0); }",
  });
  const sky = new THREE.Mesh(new THREE.SphereGeometry(1200, 24, 12), mat);
  sky.renderOrder = -1;
  return sky;
}

/** Sky, lights, a sun whose shadows follow the player, and the cars; shared by both modes. */
export function createStage(scene: THREE.Scene, kinds: ArrayLike<number>, models: CarModels) {
  scene.fog = new THREE.Fog(SKY_HORIZON, 180, 700);
  const sky = makeSky();
  scene.add(sky);
  scene.add(new THREE.HemisphereLight(0xffffff, 0x88aa66, 1.4));
  const sun = new THREE.DirectionalLight(0xfff4e0, 2.2);
  const sunOffset = new THREE.Vector3(60, 120, 30);
  sun.castShadow = true;
  sun.shadow.mapSize.set(2048, 2048);
  Object.assign(sun.shadow.camera, { left: -SHADOW_RANGE, right: SHADOW_RANGE, top: SHADOW_RANGE, bottom: -SHADOW_RANGE, near: 1, far: 400 });
  sun.shadow.bias = -0.0005;
  scene.add(sun, sun.target);

  const cars: CarRig[] = Array.from(kinds, (k, i) => {
    const rig = makeCarRig(models, k as BodyKind, CAR_COLORS[i % CAR_COLORS.length]);
    scene.add(rig.root);
    return rig;
  });
  const blinkUntil = cars.map(() => 0);

  return {
    cars,
    /** Frees everything the stage created except the shared car models. */
    dispose() {
      cars.forEach((c) => {
        scene.remove(c.root);
        c.paint.dispose();
      });
      scene.remove(sky, sun, sun.target);
      sky.geometry.dispose();
      (sky.material as THREE.Material).dispose();
      sun.dispose();
    },
    blink(car: number, now: number) {
      blinkUntil[car] = now + INVULN_TIME;
    },
    /** Poses cars from `transforms()` output and moves sky and sun with the player. */
    update(tr: ArrayLike<number>, t: number, dt: number) {
      cars.forEach((c, i) => {
        const o = i * CAR_STRIDE;
        c.root.visible = blinkVisible(tr[o + 8] === 1, t < blinkUntil[i], t);
        c.root.position.set(tr[o], tr[o + 1], tr[o + 2]);
        c.root.quaternion.set(tr[o + 3], tr[o + 4], tr[o + 5], tr[o + 6]);
        updateCarRig(c, { speed: tr[o + 7], steer: tr[o + 10], throttle: tr[o + 11] }, dt);
      });
      sky.position.set(tr[0], 0, tr[2]);
      sun.target.position.set(tr[0], 0, tr[2]);
      sun.position.copy(sun.target.position).add(sunOffset);
    },
  };
}

/** Builds static city meshes plus cars and flags, and syncs them each frame. */
export function createWorld(scene: THREE.Scene, game: GameHandle, models: CarModels) {
  const stage = createStage(scene, game.body_kinds(), models);
  const city = buildCity(scene, game);
  const flags = createFlags(scene, game.flags().length / 3);
  return {
    cars: stage.cars,
    city,
    flags,
    blink: stage.blink,
    /** Frees everything this world created except the shared car models. */
    dispose() {
      city.dispose();
      flags.dispose();
      stage.dispose();
    },
    update(t: number, dt: number) {
      stage.update(game.transforms(), t, dt);
      flags.update(game.flags(), t);
    },
  };
}
