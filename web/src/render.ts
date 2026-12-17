import * as THREE from "three";
import type { GameHandle } from "./wasm/game.js";

/** Floats per car in `GameHandle.transforms()`; matches the sim's CAR_STRIDE. */
export const CAR_STRIDE = 12;

/** Matches the sim's post-respawn invulnerability window. */
export const INVULN_TIME = 1.5;
const BLINK_HZ = 10;

/** Whether a car mesh should be drawn this frame; invulnerable cars flash. */
export function blinkVisible(alive: boolean, blinking: boolean, t: number): boolean {
  return alive && (!blinking || Math.floor(t * BLINK_HZ) % 2 === 0);
}

export const CAR_COLORS = [0xe63946, 0x2a9df4, 0xffb703, 0x8ac926, 0x9b5de5, 0xff6fb5];

function pastel(i: number): THREE.Color {
  const h = ((i * 2654435761) >>> 0) / 4294967296;
  return new THREE.Color().setHSL(h, 0.55, 0.72);
}

function makeCar(color: number): THREE.Group {
  const g = new THREE.Group();
  const paint = new THREE.MeshStandardMaterial({ color, roughness: 0.4 });
  const body = new THREE.Mesh(new THREE.BoxGeometry(2, 0.8, 4), paint);
  body.position.y = -0.1;
  const cabin = new THREE.Mesh(new THREE.BoxGeometry(1.6, 0.6, 1.8), new THREE.MeshStandardMaterial({ color: 0x223344 }));
  cabin.position.set(0, 0.6, -0.3);
  g.add(body, cabin);
  return g;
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
export function createWorld(scene: THREE.Scene, game: GameHandle) {
  scene.background = new THREE.Color(0x9fd8ff);
  scene.fog = new THREE.Fog(0x9fd8ff, 150, 600);
  scene.add(new THREE.HemisphereLight(0xffffff, 0x6b8e4e, 1.6));
  const sun = new THREE.DirectionalLight(0xffffff, 1.6);
  sun.position.set(80, 150, 40);
  scene.add(sun);

  const ground = new THREE.Mesh(new THREE.PlaneGeometry(2000, 2000), new THREE.MeshStandardMaterial({ color: 0x7cc35a }));
  ground.rotation.x = -Math.PI / 2;
  ground.position.y = -0.1;
  scene.add(ground);

  const rw = game.road_width();
  const roadMat = new THREE.MeshStandardMaterial({ color: 0x4a4e57 });
  const roads = game.roads();
  for (let i = 0; i < roads.length; i += 4) {
    const [x0, z0, x1, z1] = roads.subarray(i, i + 4);
    const len = Math.hypot(x1 - x0, z1 - z0) + rw;
    const horiz = z0 === z1;
    const m = new THREE.Mesh(new THREE.BoxGeometry(horiz ? len : rw, 0.04, horiz ? rw : len), roadMat);
    m.position.set((x0 + x1) / 2, 0.02, (z0 + z1) / 2);
    scene.add(m);
  }

  const boxes = game.buildings();
  const box = new THREE.BoxGeometry(1, 1, 1);
  for (let i = 0, n = 0; i < boxes.length; i += 5, n++) {
    const [cx, cz, hx, hz, h] = boxes.subarray(i, i + 5);
    const isWall = h <= 6;
    const m = new THREE.Mesh(box, new THREE.MeshStandardMaterial({ color: isWall ? 0x8d6e63 : pastel(n) }));
    m.scale.set(hx * 2, h, hz * 2);
    m.position.set(cx, h / 2, cz);
    scene.add(m);
  }

  const cars = Array.from({ length: game.transforms().length / CAR_STRIDE }, (_, i) => {
    const c = makeCar(CAR_COLORS[i % CAR_COLORS.length]);
    scene.add(c);
    return c;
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
    update(game: GameHandle, t: number) {
      const tr = game.transforms();
      cars.forEach((c, i) => {
        const o = i * CAR_STRIDE;
        c.visible = blinkVisible(tr[o + 8] === 1, t < blinkUntil[i], t);
        c.position.set(tr[o], tr[o + 1], tr[o + 2]);
        c.quaternion.set(tr[o + 3], tr[o + 4], tr[o + 5], tr[o + 6]);
      });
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
