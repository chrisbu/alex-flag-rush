import { describe, expect, it } from "vitest";
import { kerbRuns, stripPositions, turnRates } from "./raceScene";

describe("kerbRuns", () => {
  it("groups consecutive tight samples", () => {
    expect(kerbRuns([0, 0.1, 0.1, 0, 0.1], 0.05)).toEqual([[1, 2], [4, 4]]);
  });

  it("treats left and right turns alike", () => {
    expect(kerbRuns([0, -0.1, -0.1, 0], 0.05)).toEqual([[1, 2]]);
  });
});

describe("stripPositions", () => {
  it("puts two vertices per sample at the given lateral offsets", () => {
    const samples = [0, 0, 0, 1, 7, 12, 0, 2, 0, 1, 7, 12];
    const p = stripPositions(samples, (i) => [-samples[i * 6 + 4], samples[i * 6 + 4]], 0.5);
    expect(Array.from(p)).toEqual([7, 0.5, 0, -7, 0.5, 0, 7, 0.5, 2, -7, 0.5, 2]);
  });
});

describe("turnRates", () => {
  it("is positive for right-hand turns", () => {
    const dirs = [[0, 1], [-0.1, 0.995], [-0.2, 0.98]];
    const samples = dirs.flatMap(([dx, dz], i) => [0, i * 2, dx, dz, 7, 12]);
    expect(turnRates(samples, 2)[1]).toBeGreaterThan(0);
  });
});

describe("disposeGroup", () => {
  it("frees instanced meshes' instance buffers", async () => {
    const THREE = await import("three");
    const { disposeGroup } = await import("./raceScene");
    const group = new THREE.Group();
    const inst = new THREE.InstancedMesh(new THREE.BoxGeometry(), new THREE.MeshBasicMaterial(), 3);
    group.add(inst);
    let freed = false;
    inst.addEventListener("dispose", () => (freed = true));
    disposeGroup(group);
    expect(freed).toBe(true);
  });
});
