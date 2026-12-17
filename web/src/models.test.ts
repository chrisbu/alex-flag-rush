import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

type Node = { name?: string; children?: number[]; mesh?: number; translation?: number[]; rotation?: number[]; scale?: number[] };
type Gltf = {
  scenes: { nodes: number[] }[];
  nodes: Node[];
  meshes: { primitives: { attributes: { POSITION: number }; indices?: number; material?: number }[] }[];
  accessors: { count: number; min?: number[]; max?: number[] }[];
  materials: { name: string }[];
};

function readGltf(path: string): Gltf {
  const buf = readFileSync(path);
  const len = buf.readUInt32LE(12);
  return JSON.parse(buf.subarray(20, 20 + len).toString("utf8"));
}

const BODIES = ["body_wedge", "body_hotrod", "body_chunky"];
const WHEELS = ["wheel_FL", "wheel_FR", "wheel_RL", "wheel_RR"];
const MATERIALS = ["Paint", "Glass", "Trim", "Chrome", "Rim", "Tyre", "Outline", "Flames"];

const g = readGltf(new URL("../public/models/cars.glb", import.meta.url).pathname);
/** Blender suffixes repeated object names (".001"); the loader strips them too. */
const base = (n?: string) => (n ?? "").replace(/\.\d+$/, "");
const byName = (n: string) => g.nodes.findIndex((x) => x.name === n);
const childNames = (i: number) => (g.nodes[i].children ?? []).map((c) => base(g.nodes[c].name));

function walk(i: number, off: number[], visit: (node: Node, off: number[]) => void) {
  const n = g.nodes[i];
  const t = n.translation ?? [0, 0, 0];
  const o = [off[0] + t[0], off[1] + t[1], off[2] + t[2]];
  visit(n, o);
  for (const c of n.children ?? []) walk(c, o, visit);
}

describe("cars.glb", () => {
  it("has bodies with chassis and four named wheels", () => {
    for (const b of BODIES) {
      const i = byName(b);
      expect(i, b).toBeGreaterThanOrEqual(0);
      expect(childNames(i).sort()).toEqual(["chassis", ...WHEELS].sort());
    }
  });

  it("has every material", () => {
    const names = g.materials.map((m) => m.name);
    for (const m of MATERIALS) expect(names).toContain(m);
  });

  it("keeps every body inside the physics fit", () => {
    for (const b of BODIES) {
      const lo = [Infinity, Infinity, Infinity], hi = [-Infinity, -Infinity, -Infinity];
      for (const c of g.nodes[byName(b)].children ?? []) {
        walk(c, [0, 0, 0], (n, o) => {
          expect(n.rotation, `${b}/${n.name} rotation`).toBeUndefined();
          expect(n.scale, `${b}/${n.name} scale`).toBeUndefined();
          if (n.mesh === undefined) return;
          for (const p of g.meshes[n.mesh].primitives) {
            const a = g.accessors[p.attributes.POSITION];
            for (let k = 0; k < 3; k++) {
              lo[k] = Math.min(lo[k], a.min![k] + o[k]);
              hi[k] = Math.max(hi[k], a.max![k] + o[k]);
            }
          }
        });
      }
      expect(lo[0], `${b} x min`).toBeGreaterThanOrEqual(-1.1);
      expect(hi[0], `${b} x max`).toBeLessThanOrEqual(1.1);
      expect(lo[1], `${b} y min`).toBeGreaterThanOrEqual(-0.5 - 0.05);
      expect(hi[1], `${b} y max`).toBeLessThanOrEqual(0.9);
      expect(lo[2], `${b} z min`).toBeGreaterThanOrEqual(-2.15);
      expect(hi[2], `${b} z max`).toBeLessThanOrEqual(2.15);
    }
  });

  it("stays within the triangle budget", () => {
    for (const b of BODIES) {
      let tris = 0;
      walk(byName(b), [0, 0, 0], (n) => {
        if (n.mesh === undefined) return;
        for (const p of g.meshes[n.mesh].primitives) tris += g.accessors[p.indices!].count / 3;
      });
      expect(tris, b).toBeLessThanOrEqual(6000);
    }
  });

  it("puts wheels on the ground", () => {
    for (const b of BODIES) {
      for (const w of WHEELS) {
        const n = g.nodes[byName(b)].children!.map((c) => g.nodes[c]).find((x) => base(x.name) === w)!;
        const a = g.accessors[g.meshes[n.mesh!].primitives[0].attributes.POSITION];
        const radius = (a.max![1] - a.min![1]) / 2;
        expect(Math.abs(n.translation![1] - radius - -0.5), `${b}/${w}`).toBeLessThan(0.05);
      }
    }
  });
});
