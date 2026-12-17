import * as THREE from "three";
import type { RaceHandle } from "./wasm/game.js";
import type { CarModels } from "./cars";
import { createStage } from "./render";

/** The Harbour Ring circuit plus cars, synced each frame. */
export function createRaceWorld(scene: THREE.Scene, race: RaceHandle, models: CarModels) {
  const stage = createStage(scene, race.body_kinds(), models);
  const s = race.track_samples();
  const pos: number[] = [];
  for (let i = 0; i < s.length / 6; i++) {
    const [x, z, dx, dz, hw] = [s[i * 6], s[i * 6 + 1], s[i * 6 + 2], s[i * 6 + 3], s[i * 6 + 4]];
    pos.push(x + dz * hw, 0.02, z - dx * hw, x - dz * hw, 0.02, z + dx * hw);
  }
  const n = pos.length / 6;
  const idx: number[] = [];
  for (let i = 0; i < n; i++) {
    const a = i * 2, b = ((i + 1) % n) * 2;
    idx.push(a, a + 1, b, a + 1, b + 1, b);
  }
  const geo = new THREE.BufferGeometry();
  geo.setAttribute("position", new THREE.Float32BufferAttribute(pos, 3));
  geo.setIndex(idx);
  const mat = new THREE.MeshBasicMaterial({ color: 0x555a66, side: THREE.DoubleSide });
  const road = new THREE.Mesh(geo, mat);
  scene.add(road);
  return {
    cars: stage.cars,
    blink: stage.blink,
    dispose() {
      scene.remove(road);
      geo.dispose();
      mat.dispose();
      stage.dispose();
    },
    update(t: number, dt: number) {
      stage.update(race.transforms(), t, dt);
    },
  };
}
