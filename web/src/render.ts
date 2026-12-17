import * as THREE from "three";
import type { GameHandle } from "./wasm/game.js";
import { makeCarRig, updateCarRig, type BodyKind, type CarModels, type CarRig } from "./cars";
import { toon } from "./toon";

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

function pastel(i: number): THREE.Color {
  const h = ((i * 2654435761) >>> 0) / 4294967296;
  return new THREE.Color().setHSL(h, 0.55, 0.72);
}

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

function makeFlag(): THREE.Group {
  const g = new THREE.Group();
  const pole = new THREE.Mesh(new THREE.CylinderGeometry(0.12, 0.12, 5), new THREE.MeshStandardMaterial({ color: 0xffffff }));
  pole.position.y = 2.5;
  const clothShape = new THREE.Shape([new THREE.Vector2(0, 0), new THREE.Vector2(2.2, -0.7), new THREE.Vector2(0, -1.4)]);
  const cloth = new THREE.Mesh(new THREE.ShapeGeometry(clothShape), new THREE.MeshStandardMaterial({ color: 0xffd60a, side: THREE.DoubleSide, emissive: 0x664400 }));
  cloth.position.y = 5;
  cloth.name = "cloth";
  const beam = new THREE.Mesh(
    new THREE.CylinderGeometry(1.5, 1.5, 80, 16, 1, true),
    new THREE.MeshBasicMaterial({ color: 0xffd60a, transparent: true, opacity: 0.22, blending: THREE.AdditiveBlending, depthWrite: false, side: THREE.DoubleSide }),
  );
  beam.position.y = 40;
  g.add(pole, cloth, beam);
  return g;
}

/** Builds static city meshes plus cars and flags, and syncs them each frame. */
export function createWorld(scene: THREE.Scene, game: GameHandle, models: CarModels) {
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

  const ground = new THREE.Mesh(new THREE.PlaneGeometry(2000, 2000), toon(0x7cc35a));
  ground.rotation.x = -Math.PI / 2;
  ground.position.y = -0.1;
  ground.receiveShadow = true;
  scene.add(ground);

  const rw = game.road_width();
  const roadMat = toon(0x4a4e57);
  const roads = game.roads();
  for (let i = 0; i < roads.length; i += 4) {
    const [x0, z0, x1, z1] = roads.subarray(i, i + 4);
    const len = Math.hypot(x1 - x0, z1 - z0) + rw;
    const horiz = z0 === z1;
    const m = new THREE.Mesh(new THREE.BoxGeometry(horiz ? len : rw, 0.04, horiz ? rw : len), roadMat);
    m.position.set((x0 + x1) / 2, 0.02, (z0 + z1) / 2);
    m.receiveShadow = true;
    scene.add(m);
  }

  const boxes = game.buildings();
  const box = new THREE.BoxGeometry(1, 1, 1);
  for (let i = 0, n = 0; i < boxes.length; i += 5, n++) {
    const [cx, cz, hx, hz, h] = boxes.subarray(i, i + 5);
    const isWall = h <= 6;
    const m = new THREE.Mesh(box, toon(isWall ? 0x8d6e63 : pastel(n)));
    m.scale.set(hx * 2, h, hz * 2);
    m.position.set(cx, h / 2, cz);
    m.castShadow = m.receiveShadow = true;
    scene.add(m);
  }

  const kinds = game.body_kinds();
  const cars: CarRig[] = Array.from(kinds, (k, i) => {
    const rig = makeCarRig(models, k as BodyKind, CAR_COLORS[i % CAR_COLORS.length]);
    scene.add(rig.root);
    return rig;
  });
  const flags = Array.from({ length: game.flags().length / 3 }, () => {
    const f = makeFlag();
    scene.add(f);
    return f;
  });

  const blinkUntil = cars.map(() => 0);

  return {
    cars,
    blink(car: number, now: number) {
      blinkUntil[car] = now + INVULN_TIME;
    },
    update(game: GameHandle, t: number, dt: number) {
      const tr = game.transforms();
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
      const fl = game.flags();
      flags.forEach((f, i) => {
        f.visible = fl[i * 3 + 2] === 1;
        f.position.set(fl[i * 3], 0, fl[i * 3 + 1]);
        const cloth = f.getObjectByName("cloth")!;
        cloth.position.y = 5 + Math.sin(t * 3 + i) * 0.25;
        cloth.rotation.y = t * 1.5 + i;
      });
    },
  };
}
