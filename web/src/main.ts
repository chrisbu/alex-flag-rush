import * as THREE from "three";
import init, { version } from "./wasm/game.js";

await init();

const renderer = new THREE.WebGLRenderer({ antialias: true });
renderer.setSize(innerWidth, innerHeight);
document.body.appendChild(renderer.domElement);
const scene = new THREE.Scene();
const camera = new THREE.PerspectiveCamera(70, innerWidth / innerHeight, 0.1, 100);
camera.position.z = 3;
const cube = new THREE.Mesh(new THREE.BoxGeometry(), new THREE.MeshNormalMaterial());
scene.add(cube);

const label = document.createElement("div");
label.textContent = version();
label.style.cssText = "position:fixed;left:8px;bottom:8px;color:#fff;font-family:sans-serif";
document.body.appendChild(label);

renderer.setAnimationLoop((t) => {
  cube.rotation.set(t / 1000, t / 1500, 0);
  renderer.render(scene, camera);
});
