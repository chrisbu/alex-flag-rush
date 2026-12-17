import * as THREE from "three";

const BACK = 9;
const UP = 4;
const BASE_FOV = 70;
const FOV_BOOST = 18;
const SHAKE_FROM = 0.85;
const SHAKE_AMP = 0.15;
const FOLLOW_RATE = 6;

/** Third-person chase camera that widens and shakes at speed. */
export function createChaseCam(cam: THREE.PerspectiveCamera) {
  const target = new THREE.Vector3();
  const fwd = new THREE.Vector3();
  const q = new THREE.Quaternion();
  const look = new THREE.Vector3();
  let first = true;

  return {
    update(x: number, y: number, z: number, qx: number, qy: number, qz: number, qw: number, speed: number, topSpeed: number, dt: number) {
      q.set(qx, qy, qz, qw);
      fwd.set(0, 0, 1).applyQuaternion(q);
      fwd.y = 0;
      fwd.normalize();
      target.set(x - fwd.x * BACK, y + UP, z - fwd.z * BACK);
      if (first) {
        cam.position.copy(target);
        first = false;
      } else {
        cam.position.lerp(target, 1 - Math.exp(-FOLLOW_RATE * dt));
      }
      const frac = Math.min(Math.max(Math.abs(speed) / topSpeed, 0), 1);
      if (frac > SHAKE_FROM) {
        const a = SHAKE_AMP * (frac - SHAKE_FROM) / (1 - SHAKE_FROM);
        cam.position.x += (Math.random() - 0.5) * 2 * a;
        cam.position.y += (Math.random() - 0.5) * 2 * a;
      }
      cam.fov = BASE_FOV + FOV_BOOST * frac;
      cam.updateProjectionMatrix();
      look.set(x + fwd.x * 4, y + 1, z + fwd.z * 4);
      cam.lookAt(look);
    },
  };
}
