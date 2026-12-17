import * as THREE from "three";
import { makeCarRig, type BodyKind, type CarModels, type CarRig } from "./cars";
import { CAR_COLORS } from "./render";
import { toon } from "./toon";

const W = 260;
const H = 160;
export const BODY_NAMES = ["WEDGE", "HOT-ROD", "CHUNKY"];

/** Small turntable render of the player's car for the start screen. */
export function createPreview(container: HTMLElement, models: CarModels) {
  const renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true });
  renderer.setPixelRatio(devicePixelRatio);
  renderer.setSize(W, H);
  container.prepend(renderer.domElement);
  const label = container.querySelector(".body-name")!;
  const scene = new THREE.Scene();
  scene.add(new THREE.HemisphereLight(0xffffff, 0x886644, 1.6));
  const sun = new THREE.DirectionalLight(0xffffff, 2);
  sun.position.set(3, 6, 4);
  scene.add(sun);
  const disc = new THREE.Mesh(new THREE.CylinderGeometry(2.8, 2.8, 0.12, 40), toon(0x2b2b3a));
  disc.position.y = -0.56;
  scene.add(disc);
  const camera = new THREE.PerspectiveCamera(32, W / H, 0.1, 50);
  camera.position.set(0, 2.4, 7.4);
  camera.lookAt(0, 0, 0);
  const turntable = new THREE.Group();
  scene.add(turntable);
  let rig: CarRig | null = null;
  let kind = -1;
  let prev = performance.now();
  renderer.setAnimationLoop((now) => {
    turntable.rotation.y += ((now - prev) / 1000) * 0.8;
    prev = now;
    renderer.render(scene, camera);
  });

  return {
    /** Shows body `k` in the player's colour. */
    setKind(k: BodyKind) {
      if (k === kind) return;
      kind = k;
      if (rig) {
        turntable.remove(rig.root);
        rig.paint.dispose();
      }
      rig = makeCarRig(models, k, CAR_COLORS[0]);
      turntable.add(rig.root);
      label.textContent = BODY_NAMES[k];
    },
    dispose() {
      renderer.setAnimationLoop(null);
      rig?.paint.dispose();
      disc.geometry.dispose();
      (disc.material as THREE.Material).dispose();
      renderer.dispose();
      renderer.forceContextLoss();
      renderer.domElement.remove();
    },
  };
}
