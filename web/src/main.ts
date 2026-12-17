import * as THREE from "three";
import init, { GameHandle } from "./wasm/game.js";
import { createInput } from "./input";
import { createWorld } from "./render";
import { createChaseCam } from "./camera";

await init();

const renderer = new THREE.WebGLRenderer({ antialias: true });
renderer.setPixelRatio(devicePixelRatio);
renderer.setSize(innerWidth, innerHeight);
document.body.appendChild(renderer.domElement);
const camera = new THREE.PerspectiveCamera(70, innerWidth / innerHeight, 0.1, 1500);
addEventListener("resize", () => {
  renderer.setSize(innerWidth, innerHeight);
  camera.aspect = innerWidth / innerHeight;
  camera.updateProjectionMatrix();
});

const input = createInput(window);
const scene = new THREE.Scene();
const game = new GameHandle((Math.random() * 2 ** 32) >>> 0, 5, 5, 5);
const world = createWorld(scene, game);
const chase = createChaseCam(camera);
const topSpeed = game.top_speeds()[0];

let last = performance.now();
renderer.setAnimationLoop((now) => {
  const dt = (now - last) / 1000;
  last = now;
  game.step(dt, input.bits());
  game.drain_events();
  world.update(game, now / 1000);
  const tr = game.transforms();
  chase.update(tr[0], tr[1], tr[2], tr[3], tr[4], tr[5], tr[6], tr[7], topSpeed, dt);
  renderer.render(scene, camera);
});
