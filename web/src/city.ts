import * as THREE from "three";
import { seeThrough } from "./seeThrough";
import { mergeGeometries } from "three/addons/utils/BufferGeometryUtils.js";
import type { GameHandle } from "./wasm/game.js";
import { toon } from "./toon";

export const PASTELS = [0xffc8dd, 0xbde0fe, 0xcaffbf, 0xfdffb6, 0xffd6a5, 0xd0bfff, 0xa0e7e5, 0xffadad];
const WALL_COLOR = 0xb5654a;
export const ROAD_COLOR = 0x4a4e57;
export const GRASS_COLOR = 0x7cc35a;
const KERB_COLOR = 0xe8e8e8;
export const OUTLINE_COLOR = 0x111111;
/** Matches the sim's TREE_RADIUS so the trunk is exactly what you hit. */
export const TRUNK_RADIUS = 0.6;
const CROWN_BASE = 2.6;
const TREE_GREENS = [0x3fa34d, 0x5cc85c, 0x2e8b57];
const WINDOW_PITCH = 3;
const OUTLINE = 0.15;
const CAP = 0.6;
const DASH_LEN = 3;
const DASH_EVERY = 6;
const KERB_H = 0.24;
const KERB_W = 0.4;

type Prop = "tank" | "vent" | "billboard";
type Style = { color: number; stepBack: { lowerHeight: number; upperScale: number } | null; props: Prop[] };

/** Small deterministic hash-based RNG for per-index styling. */
function rng(seed: number) {
  let s = (seed * 2654435761 + 0x9e3779b9) >>> 0;
  return () => {
    s ^= s << 13;
    s ^= s >>> 17;
    s ^= s << 5;
    return (s >>> 0) / 4294967296;
  };
}

/** Deterministic look for building `index`: colour, optional step-back, roof props. */
export function buildingStyle(index: number, height: number): Style {
  const r = rng(index + 1);
  const color = PASTELS[Math.floor(r() * PASTELS.length)];
  const stepBack = r() < 0.375 ? { lowerHeight: height * (0.55 + r() * 0.25), upperScale: 0.6 + r() * 0.25 } : null;
  const kinds: Prop[] = ["tank", "vent", "billboard"];
  const props = Array.from({ length: Math.floor(r() * 4) }, () => kinds[Math.floor(r() * 3)]);
  return { color, stepBack, props };
}

/** Repeating window texture; corners stay white so roofs and walls can sample plain colour. */
export function windowTexture(): THREE.CanvasTexture {
  const c = document.createElement("canvas");
  c.width = c.height = 64;
  const g = c.getContext("2d")!;
  g.fillStyle = "#ffffff";
  g.fillRect(0, 0, 64, 64);
  g.fillStyle = "#5d7290";
  g.fillRect(18, 16, 28, 30);
  g.fillStyle = "#8fb0d6";
  g.fillRect(20, 18, 24, 12);
  const t = new THREE.CanvasTexture(c);
  t.wrapS = t.wrapT = THREE.RepeatWrapping;
  t.colorSpace = THREE.SRGBColorSpace;
  t.anisotropy = 4;
  return t;
}

/** A box at (x, y, z) of full size (w, h, d), vertex-coloured, with world-scaled window UVs on its sides. */
function piece(x: number, y: number, z: number, w: number, h: number, d: number, color: number, windows: boolean) {
  const g = new THREE.BoxGeometry(w, h, d);
  const uv = g.getAttribute("uv") as THREE.BufferAttribute;
  const faceSize = [[d, h], [d, h], [w, d], [w, d], [w, h], [w, h]];
  for (let f = 0; f < 6; f++) {
    for (let v = 0; v < 4; v++) {
      const i = f * 4 + v;
      const side = f !== 2 && f !== 3;
      if (windows && side) uv.setXY(i, (uv.getX(i) * faceSize[f][0]) / WINDOW_PITCH, (uv.getY(i) * faceSize[f][1]) / WINDOW_PITCH);
      else uv.setXY(i, 0.02, 0.02);
    }
  }
  g.translate(x, y, z);
  const c = new THREE.Color(color);
  const colors = new Float32Array(g.getAttribute("position").count * 3);
  for (let i = 0; i < colors.length; i += 3) c.toArray(colors, i);
  g.setAttribute("color", new THREE.BufferAttribute(colors, 3));
  return g;
}

/** Plain box for outline shells, grown by OUTLINE per side. */
function shell(x: number, y: number, z: number, w: number, h: number, d: number) {
  return new THREE.BoxGeometry(w + OUTLINE * 2, h + OUTLINE * 2, d + OUTLINE * 2).translate(x, y, z);
}

/** Fills an InstancedMesh from a list of matrices (and optional colours). */
function instanced(geo: THREE.BufferGeometry, mat: THREE.Material, mats: THREE.Matrix4[], colors?: number[]) {
  const m = new THREE.InstancedMesh(geo, mat, Math.max(mats.length, 1));
  m.count = mats.length;
  mats.forEach((mx, i) => {
    m.setMatrixAt(i, mx);
    if (colors) m.setColorAt(i, new THREE.Color(colors[i]));
  });
  return m;
}

const tmp = new THREE.Object3D();
/** A matrix from position, Y rotation and scale. */
function mtx(x: number, y: number, z: number, sx: number, sy: number, sz: number, ry = 0): THREE.Matrix4 {
  tmp.position.set(x, y, z);
  tmp.rotation.set(0, ry, 0);
  tmp.scale.set(sx, sy, sz);
  tmp.updateMatrix();
  return tmp.matrix.clone();
}

/** Seeded canopy blobs for tree `seed`, positioned relative to the trunk; their bottoms stay above car roofs. */
export function treeCrowns(seed: number): { dx: number; dz: number; y: number; size: number; ry: number; color: number }[] {
  const r = rng(seed + 101);
  const blobs = 2 + Math.floor(r() * 2);
  return Array.from({ length: blobs }, (_, b) => {
    const size = 1.5 + r() * 0.8;
    return { dx: (r() - 0.5) * 1.4, dz: (r() - 0.5) * 1.4, y: CROWN_BASE + size + b * 0.9, size, ry: r() * 6, color: TREE_GREENS[Math.floor(r() * TREE_GREENS.length)] };
  });
}

/**
 * Appends the styled body pieces and outline shells of building `n` (footprint w × d, height h,
 * centred at cx, cz) and returns the size of its top floor.
 */
export function buildingParts(n: number, cx: number, cz: number, w: number, d: number, h: number, bodies: THREE.BufferGeometry[], shells: THREE.BufferGeometry[]) {
  const st = buildingStyle(n, h);
  let topW = w, topD = d;
  if (st.stepBack) {
    const lh = st.stepBack.lowerHeight;
    topW = w * st.stepBack.upperScale;
    topD = d * st.stepBack.upperScale;
    bodies.push(piece(cx, lh / 2, cz, w, lh, d, st.color, true));
    bodies.push(piece(cx, lh + CAP / 2, cz, w, CAP, d, new THREE.Color(st.color).multiplyScalar(0.8).getHex(), false));
    shells.push(shell(cx, lh / 2, cz, w, lh, d));
    bodies.push(piece(cx, (lh + h) / 2, cz, topW, h - lh, topD, st.color, true));
    shells.push(shell(cx, (lh + h) / 2, cz, topW, h - lh, topD));
  } else {
    bodies.push(piece(cx, h / 2, cz, w, h, d, st.color, true));
    shells.push(shell(cx, h / 2, cz, w, h, d));
  }
  bodies.push(piece(cx, h + CAP / 2, cz, topW + 0.4, CAP, topD + 0.4, new THREE.Color(st.color).multiplyScalar(0.8).getHex(), false));
  return { topW, topD };
}

/** Builds ground, roads with markings and kerbs, buildings, roof props and trees. */
export function buildCity(scene: THREE.Scene, game: GameHandle): { dispose(): void } {
  const group = new THREE.Group();
  scene.add(group);
  const windows = windowTexture();

  const ground = new THREE.Mesh(new THREE.PlaneGeometry(2000, 2000), toon(GRASS_COLOR));
  ground.rotation.x = -Math.PI / 2;
  ground.position.y = -0.1;
  ground.receiveShadow = true;
  group.add(ground);

  const rw = game.road_width();
  const roads = game.roads();
  const roadGeos: THREE.BufferGeometry[] = [];
  const marks: THREE.Matrix4[] = [];
  const kerbs: THREE.Matrix4[] = [];
  for (let i = 0; i < roads.length; i += 4) {
    const [x0, z0, x1, z1] = roads.subarray(i, i + 4);
    const len = Math.hypot(x1 - x0, z1 - z0);
    const horiz = z0 === z1;
    roadGeos.push(new THREE.BoxGeometry(horiz ? len + rw : rw, 0.04, horiz ? rw : len + rw).translate((x0 + x1) / 2, 0.02, (z0 + z1) / 2));
    const dx = (x1 - x0) / len, dz = (z1 - z0) / len;
    const ry = Math.atan2(dx, dz);
    const at = (d: number, side: number) => [x0 + dx * d + dz * side, z0 + dz * d - dx * side] as const;
    for (let d = rw / 2 + 4 + DASH_LEN / 2; d < len - rw / 2 - 4; d += DASH_EVERY) {
      const [x, z] = at(d, 0);
      marks.push(mtx(x, 0.045, z, 0.3, 1, DASH_LEN, ry));
    }
    for (const end of [rw / 2 + 1.8, len - rw / 2 - 1.8]) {
      for (let s = 0; s < 6; s++) {
        const [x, z] = at(end, (s - 2.5) * (rw / 7));
        marks.push(mtx(x, 0.045, z, 0.9, 1, 2.6, ry));
      }
    }
    const kerbLen = len - rw;
    for (const side of [-1, 1]) {
      const [x, z] = at(len / 2, side * (rw / 2 + KERB_W / 2));
      kerbs.push(mtx(x, KERB_H / 2 - 0.1, z, KERB_W, KERB_H, kerbLen, ry));
    }
  }
  const roadMesh = new THREE.Mesh(mergeGeometries(roadGeos), toon(ROAD_COLOR));
  roadMesh.receiveShadow = true;
  group.add(roadMesh);
  roadGeos.forEach((g) => g.dispose());
  const flat = new THREE.BoxGeometry(1, 0.01, 1);
  group.add(instanced(flat, new THREE.MeshBasicMaterial({ color: 0xf4f4f4 }), marks));
  const kerbMesh = instanced(new THREE.BoxGeometry(1, 1, 1), toon(KERB_COLOR), kerbs);
  kerbMesh.receiveShadow = true;
  group.add(kerbMesh);

  const boxes = game.buildings();
  const bodies: THREE.BufferGeometry[] = [];
  const shells: THREE.BufferGeometry[] = [];
  const props: Record<Prop, THREE.Matrix4[]> = { tank: [], vent: [], billboard: [] };
  const billboardColors: number[] = [];
  for (let i = 0, n = 0; i < boxes.length; i += 5, n++) {
    const [cx, cz, hx, hz, h] = boxes.subarray(i, i + 5);
    const w = hx * 2, d = hz * 2;
    if (h <= 6) {
      bodies.push(piece(cx, h / 2, cz, w, h, d, WALL_COLOR, false));
      shells.push(shell(cx, h / 2, cz, w, h, d));
      continue;
    }
    const st = buildingStyle(n, h);
    const { topW, topD } = buildingParts(n, cx, cz, w, d, h, bodies, shells);
    const r = rng(n * 7 + 3);
    st.props.forEach((p) => {
      const x = cx + (r() - 0.5) * topW * 0.6, z = cz + (r() - 0.5) * topD * 0.6;
      if (p === "tank") props.tank.push(mtx(x, h + CAP + 1.6, z, 1.4, 3.2, 1.4));
      else if (p === "vent") props.vent.push(mtx(x, h + CAP + 0.6, z, 1.6, 1.2, 1.6, r() * Math.PI));
      else {
        props.billboard.push(mtx(x, h + CAP + 2, z, 5, 2.4, 0.3, r() * Math.PI));
        billboardColors.push(PASTELS[Math.floor(r() * PASTELS.length)]);
      }
    });
  }
  const buildingMesh = new THREE.Mesh(mergeGeometries(bodies), seeThrough(toon(0xffffff, { vertexColors: true, map: windows })));
  buildingMesh.castShadow = buildingMesh.receiveShadow = true;
  const outlineMat = new THREE.MeshBasicMaterial({ color: OUTLINE_COLOR, side: THREE.BackSide });
  group.add(buildingMesh, new THREE.Mesh(mergeGeometries(shells), seeThrough(outlineMat.clone())));
  bodies.forEach((g) => g.dispose());
  shells.forEach((g) => g.dispose());
  group.add(
    instanced(new THREE.CylinderGeometry(0.5, 0.5, 1, 12), toon(0xd9dde3), props.tank),
    instanced(new THREE.BoxGeometry(1, 1, 1), toon(0x9aa3ad), props.vent),
    instanced(new THREE.BoxGeometry(1, 1, 1), toon(0xffffff), props.billboard, billboardColors),
  );

  const trees = game.trees();
  const trunks: THREE.Matrix4[] = [];
  const crowns: THREE.Matrix4[] = [];
  const crownShells: THREE.Matrix4[] = [];
  const greens: number[] = [];
  for (let i = 0; i < trees.length; i += 2) {
    const [x, z] = [trees[i], trees[i + 1]];
    trunks.push(mtx(x, 1.4, z, 1, 3, 1));
    for (const c of treeCrowns(i)) {
      crowns.push(mtx(x + c.dx, c.y, z + c.dz, c.size, c.size, c.size, c.ry));
      crownShells.push(mtx(x + c.dx, c.y, z + c.dz, c.size + 0.12, c.size + 0.12, c.size + 0.12, c.ry));
      greens.push(c.color);
    }
  }
  const trunkMesh = instanced(new THREE.CylinderGeometry(TRUNK_RADIUS * 0.75, TRUNK_RADIUS, 1, 10), toon(0x8b5a2b), trunks);
  const blob = new THREE.IcosahedronGeometry(1, 0);
  const crownMesh = instanced(blob, toon(0xffffff), crowns, greens);
  trunkMesh.castShadow = crownMesh.castShadow = true;
  group.add(trunkMesh, crownMesh, instanced(blob, outlineMat, crownShells));

  return {
    dispose() {
      scene.remove(group);
      group.traverse((o) => {
        const m = o as THREE.Mesh;
        if (!m.isMesh) return;
        m.geometry.dispose();
        (Array.isArray(m.material) ? m.material : [m.material]).forEach((x) => x.dispose());
        if ((m as unknown as THREE.InstancedMesh).isInstancedMesh) (m as unknown as THREE.InstancedMesh).dispose();
      });
      windows.dispose();
    },
  };
}
