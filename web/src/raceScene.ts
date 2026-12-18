import * as THREE from "three";
import { seeThrough } from "./seeThrough";
import { mergeGeometries } from "three/addons/utils/BufferGeometryUtils.js";
import type { RaceHandle } from "./wasm/game.js";
import type { CarModels } from "./cars";
import { CAR_COLORS, createStage } from "./render";
import { GRASS_COLOR, OUTLINE_COLOR, PASTELS, ROAD_COLOR, buildingParts, windowTexture } from "./city";
import { toon } from "./toon";

const STRIDE = 6;
const KERB_TURN = 1 / 150;
const KERB_WIDTH = 1.2;
const KERB_BLOCK = 2;
const PAVEMENT = 2.5;
const PAVEMENT_COLOR = 0xc9c3b8;
const WALL_HEIGHT = 1.2;
const WALL_THICK = 0.6;
const WALL_PANEL = 4;
const WALL_PANEL_COLORS = [0xff4d6d, 0x3a86ff, 0xffbe0b, 0x8338ec];
const RAIL_Y = 0.6;
const RAIL_H = 0.35;
const POST_EVERY = 2;
const TUNNEL_ROOF = 5.5;
const TUNNEL_TOP = 12;
const TUNNEL_BLOCK = 10;
const QUAY_Z = -22;
const QUAY_X0 = -232;
const WATER_Y = -0.9;
const GANTRY_HEIGHT = 7;
const LAMPS = 5;
const STAND_TIERS = 5;

/** Per-sample signed turn rate (rad/m) from the sample directions; + turns right. */
export function turnRates(samples: ArrayLike<number>, step: number): number[] {
  const n = samples.length / STRIDE;
  return Array.from({ length: n }, (_, i) => {
    const a = ((i - 1 + n) % n) * STRIDE, b = ((i + 1) % n) * STRIDE;
    const ax = samples[a + 2], az = samples[a + 3], bx = samples[b + 2], bz = samples[b + 3];
    return Math.atan2(ax * bz - az * bx, ax * bx + az * bz) / (2 * step);
  });
}

/** Inclusive index runs where |turn rate| exceeds `threshold`. */
export function kerbRuns(rates: number[], threshold: number): [number, number][] {
  const runs: [number, number][] = [];
  rates.forEach((r, i) => {
    if (Math.abs(r) <= threshold) return;
    const last = runs[runs.length - 1];
    if (last && last[1] === i - 1) last[1] = i;
    else runs.push([i, i]);
  });
  return runs;
}

/** Two vertices per sample, at lateral offsets `edges(i)` (+ = right of travel), height `y`. */
export function stripPositions(samples: ArrayLike<number>, edges: (i: number) => [number, number], y: number): Float32Array {
  const n = samples.length / STRIDE;
  const out = new Float32Array(n * 6);
  for (let i = 0; i < n; i++) {
    const o = i * STRIDE;
    const [x, z, dx, dz] = [samples[o], samples[o + 1], samples[o + 2], samples[o + 3]];
    edges(i).forEach((lat, k) => out.set([x - dz * lat, y, z + dx * lat], i * 6 + k * 3));
  }
  return out;
}

/** A strip mesh joining consecutive samples where `keep(i)` holds for both ends (wrapping). */
function strip(samples: ArrayLike<number>, edges: (i: number) => [number, number], y: number, keep: (i: number) => boolean = () => true) {
  const n = samples.length / STRIDE;
  const idx: number[] = [];
  for (let i = 0; i < n; i++) {
    const j = (i + 1) % n;
    if (!keep(i) || !keep(j)) continue;
    idx.push(i * 2, i * 2 + 1, j * 2, i * 2 + 1, j * 2 + 1, j * 2);
  }
  const g = new THREE.BufferGeometry();
  g.setAttribute("position", new THREE.BufferAttribute(stripPositions(samples, edges, y), 3));
  g.setIndex(idx);
  g.computeVertexNormals();
  return g;
}

/** A vertex-coloured box of size (w, h, d) at (x, y, z), turned `yaw` about +Y. */
function box(x: number, y: number, z: number, w: number, h: number, d: number, yaw: number, color: number) {
  const g = new THREE.BoxGeometry(w, h, d).toNonIndexed();
  g.rotateY(yaw).translate(x, y, z);
  const c = new THREE.Color(color);
  const colors = new Float32Array(g.getAttribute("position").count * 3);
  for (let i = 0; i < colors.length; i += 3) c.toArray(colors, i);
  g.setAttribute("color", new THREE.BufferAttribute(colors, 3));
  return g;
}

/** Black-and-white squares for the start/finish line. */
function checkerTexture(): THREE.CanvasTexture {
  const c = document.createElement("canvas");
  c.width = 128;
  c.height = 16;
  const g = c.getContext("2d")!;
  for (let x = 0; x < 16; x++) for (let y = 0; y < 2; y++) {
    g.fillStyle = (x + y) % 2 ? "#111" : "#fff";
    g.fillRect(x * 8, y * 8, 8, 8);
  }
  const t = new THREE.CanvasTexture(c);
  t.magFilter = THREE.NearestFilter;
  t.colorSpace = THREE.SRGBColorSpace;
  return t;
}

/** Speckled crowd for grandstand tiers. */
function crowdTexture(): THREE.CanvasTexture {
  const c = document.createElement("canvas");
  c.width = c.height = 64;
  const g = c.getContext("2d")!;
  g.fillStyle = "#6b7280";
  g.fillRect(0, 0, 64, 64);
  const palette = ["#ff4d6d", "#ffd60a", "#3a86ff", "#ffffff", "#39e600", "#ff8a00"];
  for (let i = 0; i < 90; i++) {
    g.fillStyle = palette[i % palette.length];
    g.beginPath();
    g.arc((i * 37) % 64, (i * 23 + (i % 7) * 5) % 64, 4, 0, Math.PI * 2);
    g.fill();
  }
  const t = new THREE.CanvasTexture(c);
  t.wrapS = t.wrapT = THREE.RepeatWrapping;
  t.colorSpace = THREE.SRGBColorSpace;
  return t;
}

/** Frees every mesh's geometry and material under `group`, and instanced meshes' instance buffers. */
export function disposeGroup(group: THREE.Object3D) {
  group.traverse((o) => {
    if (!(o instanceof THREE.Mesh)) return;
    o.geometry.dispose();
    (o.material as THREE.Material).dispose();
    if (o instanceof THREE.InstancedMesh) o.dispose();
  });
}

/** The Harbour Ring: asphalt, kerbs, barriers, street blocks, tunnel, harbour, start gantry and stands. */
export function createRaceWorld(scene: THREE.Scene, race: RaceHandle, models: CarModels) {
  const stage = createStage(scene, race.body_kinds(), models);
  const group = new THREE.Group();
  scene.add(group);
  const textures: THREE.Texture[] = [];
  const add = (m: THREE.Mesh, cast = false, receive = true) => {
    m.castShadow = cast;
    m.receiveShadow = receive;
    group.add(m);
    return m;
  };

  const s = race.track_samples();
  const street = race.street_flags();
  const n = s.length / STRIDE;
  const len = race.track_length();
  const step = len / n;
  const hw = (i: number) => s[i * STRIDE + 4];
  const ro = (i: number) => s[i * STRIDE + 5];
  const at = (i: number, lat: number) => {
    const o = (((i % n) + n) % n) * STRIDE;
    return [s[o] - s[o + 3] * lat, s[o + 1] + s[o + 2] * lat] as const;
  };
  const yawAt = (i: number) => Math.atan2(s[i * STRIDE + 2], s[i * STRIDE + 3]);

  const ground = mergeGeometries([
    new THREE.PlaneGeometry(3000, 1500).rotateX(-Math.PI / 2).translate(0, -0.1, QUAY_Z + 750),
    new THREE.PlaneGeometry(1500 + QUAY_X0, 1500).rotateX(-Math.PI / 2).translate((-1500 + QUAY_X0) / 2, -0.1, QUAY_Z - 750),
  ]);
  add(new THREE.Mesh(ground, toon(GRASS_COLOR)));
  add(new THREE.Mesh(new THREE.PlaneGeometry(1500 - QUAY_X0, 1500).rotateX(-Math.PI / 2).translate((1500 + QUAY_X0) / 2, WATER_Y, QUAY_Z - 750), toon(0x2f9fe0)));
  add(new THREE.Mesh(box((1500 + QUAY_X0) / 2, (WATER_Y - 0.1) / 2, QUAY_Z, 1500 - QUAY_X0, -WATER_Y + 0.1, 1.2, 0, 0xd8cdb4), toon(0xffffff, { vertexColors: true })), true);

  add(new THREE.Mesh(strip(s, (i) => [-hw(i), hw(i)], 0.02), toon(ROAD_COLOR)));
  const paved = (i: number) => street[i] === 1;
  add(new THREE.Mesh(mergeGeometries([
    strip(s, (i) => [-hw(i) - WALL_THICK - PAVEMENT, -hw(i)], 0.01, paved),
    strip(s, (i) => [hw(i), hw(i) + WALL_THICK + PAVEMENT], 0.01, paved),
  ]), toon(PAVEMENT_COLOR)));

  const kerbs: THREE.BufferGeometry[] = [];
  for (const [a, b] of kerbRuns(turnRates(s, step), KERB_TURN)) {
    const side = turnRates(s, step)[Math.round((a + b) / 2)] > 0 ? 1 : -1;
    for (let i = a; i <= b; i++) {
      const w = Math.min(KERB_WIDTH, ro(i) + 0.5);
      const [x0, z0] = at(i, side * (hw(i) + w / 2));
      kerbs.push(box(x0, 0.04, z0, w, 0.08, step + 0.05, yawAt(i), Math.floor((i * step) / KERB_BLOCK) % 2 ? 0xffffff : 0xe63946));
    }
  }
  if (kerbs.length) add(new THREE.Mesh(mergeGeometries(kerbs), toon(0xffffff, { vertexColors: true })));

  const b = race.barriers();
  const sides: [number, number][][] = [];
  for (let k = 0; k < b.length; ) {
    const count = b[k++];
    sides.push(Array.from({ length: count }, (_, j) => [b[k + j * 2], b[k + j * 2 + 1]]));
    k += count * 2;
  }
  const nearestStreet = (x: number, z: number) => {
    let best = Infinity, which = 0;
    for (let i = 0; i < n; i++) {
      const d = (s[i * STRIDE] - x) ** 2 + (s[i * STRIDE + 1] - z) ** 2;
      if (d < best) [best, which] = [d, i];
    }
    return street[which] === 1;
  };
  const walls: THREE.BufferGeometry[] = [];
  const rails: THREE.BufferGeometry[] = [];
  const posts: THREE.Matrix4[] = [];
  const tmp = new THREE.Object3D();
  for (const pts of sides) {
    pts.forEach(([x0, z0], k) => {
      const [x1, z1] = pts[(k + 1) % pts.length];
      const segLen = Math.hypot(x1 - x0, z1 - z0);
      if (segLen < 1e-3) return;
      const yaw = Math.atan2(x1 - x0, z1 - z0);
      const [mx, mz] = [(x0 + x1) / 2, (z0 + z1) / 2];
      if (nearestStreet(mx, mz)) {
        const panel = Math.floor(k / WALL_PANEL) % 2 ? WALL_PANEL_COLORS[Math.floor(k / (WALL_PANEL * 2)) % WALL_PANEL_COLORS.length] : 0xf1f1f1;
        walls.push(box(mx, WALL_HEIGHT / 2, mz, WALL_THICK, WALL_HEIGHT, segLen + 0.05, yaw, panel));
      } else {
        rails.push(box(mx, RAIL_Y, mz, 0.15, RAIL_H, segLen + 0.05, yaw, 0xd0d5dc));
        if (k % POST_EVERY === 0) {
          tmp.position.set(x0, RAIL_Y / 2 + 0.2, z0);
          tmp.updateMatrix();
          posts.push(tmp.matrix.clone());
        }
      }
    });
  }
  add(new THREE.Mesh(mergeGeometries(walls), seeThrough(toon(0xffffff, { vertexColors: true }))), true);
  add(new THREE.Mesh(mergeGeometries(rails), toon(0xffffff, { vertexColors: true })), true);
  const postMesh = new THREE.InstancedMesh(new THREE.BoxGeometry(0.15, RAIL_Y + 0.4, 0.15), toon(0x6b7280), posts.length);
  posts.forEach((m, i) => postMesh.setMatrixAt(i, m));
  add(postMesh);

  const windows = windowTexture();
  textures.push(windows);
  const bodies: THREE.BufferGeometry[] = [];
  const shells: THREE.BufferGeometry[] = [];
  const bd = race.buildings();
  for (let i = 0, k = 0; i < bd.length; i += 6, k++) {
    const [cx, cz, hx, hz, yaw, h] = bd.subarray(i, i + 6);
    const from = [bodies.length, shells.length];
    buildingParts(k, 0, 0, hx * 2, hz * 2, h, bodies, shells);
    for (const g of [...bodies.slice(from[0]), ...shells.slice(from[1])]) g.rotateY(yaw).translate(cx, 0, cz);
  }

  const [t0, t1] = race.tunnel();
  const inTunnel = (i: number) => i * step >= t0 && i * step <= t1;
  const roofW = (i: number) => hw(i) + WALL_THICK + PAVEMENT;
  add(new THREE.Mesh(strip(s, (i) => [-roofW(i), roofW(i)], TUNNEL_ROOF, inTunnel), seeThrough(new THREE.MeshBasicMaterial({ color: 0x2b2d33, side: THREE.DoubleSide }))));
  const blockSamples = Math.round(TUNNEL_BLOCK / step);
  for (let i = Math.ceil(t0 / step), k = 0; i * step < t1; i += blockSamples, k++) {
    const mid = Math.min(i + Math.floor(blockSamples / 2), Math.floor(t1 / step));
    const [cx, cz] = at(mid, 0);
    const blockLen = Math.min(TUNNEL_BLOCK, t1 - i * step) + 1;
    const from = [bodies.length, shells.length];
    buildingParts(200 + k, 0, 0, roofW(mid) * 2, blockLen, TUNNEL_TOP - TUNNEL_ROOF, bodies, shells);
    for (const g of [...bodies.slice(from[0]), ...shells.slice(from[1])]) g.translate(0, TUNNEL_ROOF, 0).rotateY(yawAt(mid)).translate(cx, 0, cz);
  }
  const buildingMesh = add(new THREE.Mesh(mergeGeometries(bodies), seeThrough(toon(0xffffff, { vertexColors: true, map: windows }))), true);
  buildingMesh.receiveShadow = true;
  add(new THREE.Mesh(mergeGeometries(shells), seeThrough(new THREE.MeshBasicMaterial({ color: OUTLINE_COLOR, side: THREE.BackSide }))), false, false);
  bodies.forEach((g) => g.dispose());
  shells.forEach((g) => g.dispose());

  const checker = checkerTexture();
  textures.push(checker);
  const [lx, lz] = at(0, 0);
  const lineYaw = yawAt(0);
  add(new THREE.Mesh(new THREE.PlaneGeometry(hw(0) * 2, 2).rotateX(-Math.PI / 2).rotateY(lineYaw).translate(lx, 0.03, lz), new THREE.MeshBasicMaterial({ map: checker })));
  const gantry: THREE.BufferGeometry[] = [];
  const span = hw(0) + 2;
  for (const side of [-1, 1]) {
    const [px, pz] = at(-2, side * span);
    gantry.push(box(px, GANTRY_HEIGHT / 2, pz, 0.8, GANTRY_HEIGHT, 0.8, lineYaw, 0xe8e8e8));
  }
  const [gx, gz] = at(-2, 0);
  gantry.push(box(gx, GANTRY_HEIGHT, gz, span * 2 + 0.8, 1.6, 0.8, lineYaw, 0x1d1f24));
  add(new THREE.Mesh(mergeGeometries(gantry), toon(0xffffff, { vertexColors: true })), true);
  const lamps = new THREE.InstancedMesh(new THREE.SphereGeometry(0.35, 10, 8), new THREE.MeshBasicMaterial(), LAMPS);
  for (let k = 0; k < LAMPS; k++) {
    const [x, z] = at(-2.5, (k - (LAMPS - 1) / 2) * 1.6);
    tmp.position.set(x, GANTRY_HEIGHT, z);
    tmp.updateMatrix();
    lamps.setMatrixAt(k, tmp.matrix);
    lamps.setColorAt(k, new THREE.Color(0xff2020));
  }
  group.add(lamps);
  let lampsGreen = false;

  const marks: THREE.BufferGeometry[] = [];
  const g = race.grid();
  for (let k = 0; k < g.length; k += 3) {
    const [x, z, yaw] = [g[k], g[k + 1], g[k + 2]];
    const fx = Math.sin(yaw), fz = Math.cos(yaw);
    marks.push(box(x + fx * 2.4, 0.03, z + fz * 2.4, 3.2, 0.02, 0.25, yaw, 0xffffff));
    for (const side of [-1, 1]) marks.push(box(x + fx * 1.4 - fz * side * 1.6, 0.03, z + fz * 1.4 + fx * side * 1.6, 0.25, 0.02, 2.2, yaw, 0xffffff));
  }
  add(new THREE.Mesh(mergeGeometries(marks), new THREE.MeshBasicMaterial({ vertexColors: true })));

  const crowd = crowdTexture();
  textures.push(crowd);
  const stands: THREE.BufferGeometry[] = [];
  const crowdGeos: THREE.BufferGeometry[] = [];
  for (const sOff of [40, 110, 180]) {
    const i = Math.round(sOff / step);
    const yaw = yawAt(i);
    const back = hw(i) + ro(i) + 4;
    for (let t = 0; t < STAND_TIERS; t++) {
      const [x, z] = at(i, back + t * 1.6);
      stands.push(box(x, 0.6 + t * 0.9, z, 1.6, 1.2 + t * 1.8, 50, yaw, 0xdfe3ea));
      const seat = new THREE.PlaneGeometry(50, 1.2);
      const uv = seat.getAttribute("uv") as THREE.BufferAttribute;
      for (let v = 0; v < uv.count; v++) uv.setXY(v, uv.getX(v) * 12, uv.getY(v) * 0.4);
      crowdGeos.push(seat.rotateX(-Math.PI / 2 + 0.5).rotateY(yaw + Math.PI / 2).translate(x, 1.25 + t * 1.8, z));
    }
    for (const end of [-24, 24]) {
      const [x, z] = at(i + Math.round(end / step), back + 4 * 1.6);
      stands.push(box(x, 5.4, z, 0.5, 10.8, 0.5, yaw, 0x9aa3ad));
    }
    const [rx, rz] = at(i, back + 3.2);
    stands.push(box(rx, 11, rz, 9, 0.4, 52, yaw, 0xff4d6d));
  }
  add(new THREE.Mesh(mergeGeometries(stands), toon(0xffffff, { vertexColors: true })), true);
  add(new THREE.Mesh(mergeGeometries(crowdGeos), toon(0xffffff, { map: crowd, side: THREE.DoubleSide })));

  const boats = [[-150, -70, 0.3], [-40, -110, 2.1], [60, -64, 1.2], [170, -140, 0.7], [260, -85, 2.8], [-90, -200, 1.9]];
  const hulls = new THREE.InstancedMesh(new THREE.BoxGeometry(3, 1.4, 8), toon(0xffffff), boats.length);
  const cabins = new THREE.InstancedMesh(new THREE.BoxGeometry(2.2, 1.4, 3), toon(0xffffff), boats.length);
  const masts = new THREE.InstancedMesh(new THREE.CylinderGeometry(0.1, 0.1, 7), toon(0xe8e8e8), boats.length);
  boats.forEach((_, k) => hulls.setColorAt(k, new THREE.Color(CAR_COLORS[k % CAR_COLORS.length])));
  group.add(hulls, cabins, masts);
  const boatPart = new THREE.Matrix4();
  const placeBoats = (t: number) => {
    boats.forEach(([x, z, yaw], k) => {
      tmp.position.set(x, WATER_Y + 0.4 + Math.sin(t * 1.3 + k) * 0.15, z);
      tmp.rotation.set(0, yaw, Math.sin(t * 0.9 + k * 2) * 0.05);
      tmp.updateMatrix();
      hulls.setMatrixAt(k, tmp.matrix);
      cabins.setMatrixAt(k, boatPart.makeTranslation(0, 1.4, -0.8).premultiply(tmp.matrix));
      masts.setMatrixAt(k, boatPart.makeTranslation(0, 4.2, 1.2).premultiply(tmp.matrix));
    });
    for (const m of [hulls, cabins, masts]) m.instanceMatrix.needsUpdate = true;
  };
  placeBoats(0);

  return {
    cars: stage.cars,
    blink: stage.blink,
    /** Frees everything this world created except the shared car models. */
    dispose() {
      disposeGroup(group);
      textures.forEach((t) => t.dispose());
      scene.remove(group);
      stage.dispose();
    },
    update(t: number, dt: number) {
      stage.update(race.transforms(), t, dt);
      placeBoats(t);
      const green = race.countdown() <= 0;
      if (green !== lampsGreen) {
        lampsGreen = green;
        for (let k = 0; k < LAMPS; k++) lamps.setColorAt(k, new THREE.Color(green ? 0x22e05a : 0xff2020));
        lamps.instanceColor!.needsUpdate = true;
      }
    },
  };
}
