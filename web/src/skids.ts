import * as THREE from "three";
import type { CarRig } from "./cars";
import { CAR_STRIDE } from "./render";

const SLIDE_MIN = 4;
const RATIO_START = 0.35;
const RATIO_FULL = 0.8;
const BRAKE_THROTTLE = -0.5;
const BRAKE_SPEED = 8;
const BRAKE_INTENSITY = 0.6;
const MARK_CAP = 4000;
const MARK_LIFE = 6;
const MARK_HALF_WIDTH = 0.14;
const MARK_Y = 0.05;
const MIN_SEGMENT = 0.3;
const SMOKE_CAP = 150;
const FADE_EVERY = 0.1;
const MARK_RGB = [0.03, 0.03, 0.035, 0];
const SMOKE_RATE = 30;
const SMOKE_LIFE = 1;

/** 0..1 tyre-mark strength: real slides and hard braking only, not ordinary cornering. */
export function skidIntensity(lateral: number, throttle: number, speed: number): number {
  const lat = Math.abs(lateral);
  const ratio = lat / Math.max(Math.abs(speed), 1);
  const slide = lat > SLIDE_MIN && ratio > RATIO_START ? Math.min(1, (ratio - RATIO_START) / (RATIO_FULL - RATIO_START)) : 0;
  const brake = throttle <= BRAKE_THROTTLE && Math.abs(speed) > BRAKE_SPEED ? BRAKE_INTENSITY : 0;
  return Math.max(slide, brake);
}

/** Opacity of a mark of `strength` laid at `born`, fading to zero over its life; 0 for unused slots. */
export function markAlpha(strength: number, born: number, now: number): number {
  if (strength === 0) return 0;
  return Math.max(0, strength * 0.9 * (1 - (now - born) / MARK_LIFE));
}

/** Fixed-capacity slot allocator that overwrites the oldest slot when full. */
export class Ring {
  private next = 0;
  private used = 0;
  constructor(private readonly capacity: number) {}
  /** Index of the slot to write next. */
  push(): number {
    const i = this.next;
    this.next = (this.next + 1) % this.capacity;
    this.used = Math.min(this.used + 1, this.capacity);
    return i;
  }
  get size(): number {
    return this.used;
  }
}

/** Soft round puff texture for smoke sprites. */
function puffTexture(): THREE.CanvasTexture {
  const c = document.createElement("canvas");
  c.width = c.height = 64;
  const g = c.getContext("2d")!;
  const grad = g.createRadialGradient(32, 32, 4, 32, 32, 30);
  grad.addColorStop(0, "rgba(255,255,255,1)");
  grad.addColorStop(0.6, "rgba(240,240,240,0.8)");
  grad.addColorStop(1, "rgba(240,240,240,0)");
  g.fillStyle = grad;
  g.fillRect(0, 0, 64, 64);
  return new THREE.CanvasTexture(c);
}

type Smoke = { sprite: THREE.Sprite; age: number; vel: THREE.Vector3 };

/** Fading rear-wheel tyre marks and tyre smoke for every car. */
export function createSkids(scene: THREE.Scene, cars: CarRig[]) {
  const positions = new Float32Array(MARK_CAP * 4 * 3);
  const colors = new Float32Array(MARK_CAP * 4 * 4);
  const born = new Float32Array(MARK_CAP).fill(-Infinity);
  const strength = new Float32Array(MARK_CAP);
  const index = new Uint32Array(MARK_CAP * 6);
  for (let i = 0; i < MARK_CAP; i++) index.set([i * 4, i * 4 + 1, i * 4 + 2, i * 4, i * 4 + 2, i * 4 + 3], i * 6);
  const geo = new THREE.BufferGeometry();
  const posAttr = new THREE.BufferAttribute(positions, 3).setUsage(THREE.DynamicDrawUsage);
  const colAttr = new THREE.BufferAttribute(colors, 4).setUsage(THREE.DynamicDrawUsage);
  geo.setAttribute("position", posAttr);
  geo.setAttribute("color", colAttr);
  geo.setIndex(new THREE.BufferAttribute(index, 1));
  const mat = new THREE.MeshBasicMaterial({ vertexColors: true, transparent: true, side: THREE.DoubleSide, depthWrite: false, polygonOffset: true, polygonOffsetFactor: -2, polygonOffsetUnits: -2 });
  const marks = new THREE.Mesh(geo, mat);
  marks.frustumCulled = false;
  scene.add(marks);
  const ring = new Ring(MARK_CAP);
  let fadeAccum = 0;

  const puff = puffTexture();
  const free: THREE.Sprite[] = Array.from({ length: SMOKE_CAP }, () => {
    const s = new THREE.Sprite(new THREE.SpriteMaterial({ map: puff, transparent: true, depthWrite: false }));
    s.visible = false;
    scene.add(s);
    return s;
  });
  const live: Smoke[] = [];
  const last: (THREE.Vector3 | null)[][] = cars.map(() => [null, null]);
  const owed = cars.map(() => 0);
  const p = new THREE.Vector3();

  /** Writes one quad from a to b into the next ring slot. */
  function addSegment(a: THREE.Vector3, b: THREE.Vector3, k: number, now: number) {
    const dx = b.x - a.x, dz = b.z - a.z;
    const len = Math.hypot(dx, dz);
    const nx = (-dz / len) * MARK_HALF_WIDTH, nz = (dx / len) * MARK_HALF_WIDTH;
    const i = ring.push();
    positions.set([a.x + nx, MARK_Y, a.z + nz, a.x - nx, MARK_Y, a.z - nz, b.x - nx, MARK_Y, b.z - nz, b.x + nx, MARK_Y, b.z + nz], i * 12);
    born[i] = now;
    strength[i] = k;
    posAttr.addUpdateRange(i * 12, 12);
    posAttr.needsUpdate = true;
    for (let v = 0; v < 4; v++) {
      colors.set(MARK_RGB, (i * 4 + v) * 4);
      colors[(i * 4 + v) * 4 + 3] = markAlpha(k, now, now);
    }
    colAttr.addUpdateRange(i * 16, 16);
    colAttr.needsUpdate = true;
  }

  return {
    /** Lays marks and spawns smoke from this frame's car data, then fades everything. */
    update(tr: Float32Array, now: number, dt: number) {
      cars.forEach((rig, c) => {
        const o = c * CAR_STRIDE;
        const k = tr[o + 8] === 1 ? skidIntensity(tr[o + 9], tr[o + 11], tr[o + 7]) : 0;
        for (let w = 0; w < 2; w++) {
          if (k === 0) {
            last[c][w] = null;
            continue;
          }
          rig.wheels[2 + w].getWorldPosition(p);
          p.y = MARK_Y;
          const prev = last[c][w];
          if (!prev) last[c][w] = p.clone();
          else if (prev.distanceTo(p) >= MIN_SEGMENT) {
            addSegment(prev, p, k, now);
            prev.copy(p);
          }
        }
        owed[c] += k * SMOKE_RATE * dt;
        while (owed[c] >= 1) {
          owed[c] -= 1;
          const s = free.pop();
          if (!s) break;
          rig.wheels[2 + Math.floor(Math.random() * 2)].getWorldPosition(s.position);
          s.scale.setScalar(0.8);
          s.visible = true;
          live.push({ sprite: s, age: 0, vel: new THREE.Vector3((Math.random() - 0.5) * 1.5, 1.2, (Math.random() - 0.5) * 1.5) });
        }
        if (k === 0) owed[c] = 0;
      });
      fadeAccum += dt;
      if (fadeAccum >= FADE_EVERY) {
        fadeAccum = 0;
        let lo = MARK_CAP, hi = -1;
        for (let i = 0; i < MARK_CAP; i++) {
          if (strength[i] === 0) continue;
          const a = markAlpha(strength[i], born[i], now);
          if (a === 0) strength[i] = 0;
          for (let v = 0; v < 4; v++) colors[(i * 4 + v) * 4 + 3] = a;
          lo = Math.min(lo, i);
          hi = i;
        }
        if (hi >= 0) {
          colAttr.addUpdateRange(lo * 16, (hi - lo + 1) * 16);
          colAttr.needsUpdate = true;
        }
      }
      for (let i = live.length - 1; i >= 0; i--) {
        const s = live[i];
        s.age += dt;
        if (s.age >= SMOKE_LIFE) {
          s.sprite.visible = false;
          free.push(s.sprite);
          live.splice(i, 1);
          continue;
        }
        s.sprite.position.addScaledVector(s.vel, dt);
        s.sprite.scale.setScalar(0.7 + s.age * 1.8);
        (s.sprite.material as THREE.SpriteMaterial).opacity = 0.55 * (1 - s.age / SMOKE_LIFE);
      }
    },
    dispose() {
      scene.remove(marks);
      geo.dispose();
      mat.dispose();
      [...free, ...live.map((s) => s.sprite)].forEach((s) => {
        scene.remove(s);
        s.material.dispose();
      });
      puff.dispose();
    },
  };
}
