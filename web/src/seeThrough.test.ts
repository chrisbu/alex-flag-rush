import * as THREE from "three";
import { describe, expect, it } from "vitest";
import { boxContaining, seeThrough, seeThroughFade } from "./seeThrough";

const cam = new THREE.Vector3(0, 4, -9);
const car = new THREE.Vector3(0, 1, 0);

describe("seeThroughFade", () => {
  it("fades points on the line between camera and car", () => {
    expect(seeThroughFade(new THREE.Vector3(0, 2.5, -4.5), cam, car)).toBe(1);
  });
  it("keeps points well off the line", () => {
    expect(seeThroughFade(new THREE.Vector3(8, 2.5, -4.5), cam, car)).toBe(0);
  });
  it("keeps points beyond the car", () => {
    expect(seeThroughFade(new THREE.Vector3(0, 0, 6), cam, car)).toBe(0);
  });
  it("fades points right at the camera, as when it is inside a building", () => {
    expect(seeThroughFade(new THREE.Vector3(0.5, 4, -9), cam, car)).toBe(1);
  });
});

describe("seeThrough", () => {
  it("injects the cut-out into toon and basic shaders", () => {
    for (const [mat, lib] of [
      [new THREE.MeshToonMaterial(), THREE.ShaderLib.toon],
      [new THREE.MeshBasicMaterial(), THREE.ShaderLib.basic],
    ] as const) {
      seeThrough(mat);
      const shader = { uniforms: {}, vertexShader: lib.vertexShader, fragmentShader: lib.fragmentShader } as unknown as THREE.WebGLProgramParametersWithUniforms;
      mat.onBeforeCompile(shader, null as unknown as THREE.WebGLRenderer);
      expect(shader.vertexShader).toContain("vSeeWorld =");
      expect(shader.fragmentShader).toContain("discard");
      expect(shader.uniforms).toHaveProperty("uSeeTarget");
    }
  });
});

describe("boxContaining", () => {
  const boxes = new Float32Array([0, 0, 5, 5, 0, 20, 30, 0, 10, 2, Math.PI / 2, 8]);
  it("finds the box the camera is inside", () => expect(boxContaining(boxes, new THREE.Vector3(1, 4, 1))).toBe(0));
  it("respects yaw", () => {
    expect(boxContaining(boxes, new THREE.Vector3(30, 4, 8))).toBe(1);
    expect(boxContaining(boxes, new THREE.Vector3(38, 4, 0))).toBe(-1);
  });
  it("includes the outline margin", () => expect(boxContaining(boxes, new THREE.Vector3(5.2, 4, 0))).toBe(0));
  it("ignores points above the roof", () => expect(boxContaining(boxes, new THREE.Vector3(0, 25, 0))).toBe(-1));
});
