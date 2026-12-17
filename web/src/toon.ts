import * as THREE from "three";

let gradient: THREE.DataTexture | null = null;

/** Shared three-step toon ramp. */
export function gradientMap(): THREE.DataTexture {
  if (!gradient) {
    gradient = new THREE.DataTexture(new Uint8Array([140, 205, 255]), 3, 1, THREE.RedFormat);
    gradient.minFilter = gradient.magFilter = THREE.NearestFilter;
    gradient.needsUpdate = true;
  }
  return gradient;
}

/** A toon material on the shared ramp. */
export function toon(color: THREE.ColorRepresentation, extra: THREE.MeshToonMaterialParameters = {}): THREE.MeshToonMaterial {
  return new THREE.MeshToonMaterial({ color, gradientMap: gradientMap(), ...extra });
}

const outlineMat = new THREE.MeshBasicMaterial({ color: 0x111111, side: THREE.BackSide });

/** Black back-face copy of a box-like mesh, grown by `thickness` metres per side. */
export function boxOutline(mesh: THREE.Mesh, thickness: number): THREE.Mesh {
  const o = new THREE.Mesh(mesh.geometry, outlineMat);
  o.position.copy(mesh.position);
  o.quaternion.copy(mesh.quaternion);
  const s = mesh.scale;
  o.scale.set(s.x + thickness * 2, s.y + thickness * 2, s.z + thickness * 2);
  return o;
}
