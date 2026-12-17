import * as THREE from "three";
import "./style.css";
import init, { GameHandle, body_for_stats } from "./wasm/game.js";
import { createInput } from "./input";
import { CAR_COLORS, createWorld } from "./render";
import { createChaseCam } from "./camera";
import { createHud } from "./hud";
import { createFx } from "./fx";
import { showEnd, showStart, type StatValues } from "./menu";
import { loadCarModels, type BodyKind } from "./cars";
import { createPreview } from "./preview";
import { createSkids, skidIntensity } from "./skids";
import { createAudio, type MatchSound } from "./audio";
import { createSpeedLines, speedLineIntensity } from "./speedlines";

type SimEvent =
  | { type: "FlagCollected"; flag: number; car: number }
  | { type: "CarHit"; car: number }
  | { type: "PlayerBump"; impact: number }
  | { type: "BotExploded"; car: number; x: number; z: number }
  | { type: "BotRespawned"; car: number }
  | { type: "GameOver"; winners: number[] };

const NAMES = ["YOU", "BOT 1", "BOT 2", "BOT 3", "BOT 4", "BOT 5"];

await init();
const models = await loadCarModels(`${import.meta.env.BASE_URL}models/cars.glb`);

const renderer = new THREE.WebGLRenderer({ antialias: true });
renderer.setPixelRatio(devicePixelRatio);
renderer.setSize(innerWidth, innerHeight);
renderer.shadowMap.enabled = true;
renderer.shadowMap.type = THREE.PCFShadowMap;
document.body.appendChild(renderer.domElement);
const camera = new THREE.PerspectiveCamera(70, innerWidth / innerHeight, 0.5, 1500);
addEventListener("resize", () => {
  renderer.setSize(innerWidth, innerHeight);
  camera.aspect = innerWidth / innerHeight;
  camera.updateProjectionMatrix();
});
const input = createInput(window);
const audio = createAudio();
addEventListener("keydown", (e) => {
  if (e.code === "KeyM" && !e.repeat) match?.hud.setMuted(audio.toggleMute());
});

type Match = {
  game: GameHandle;
  scene: THREE.Scene;
  world: ReturnType<typeof createWorld>;
  chase: ReturnType<typeof createChaseCam>;
  hud: ReturnType<typeof createHud>;
  fx: ReturnType<typeof createFx>;
  skids: ReturnType<typeof createSkids>;
  lines: ReturnType<typeof createSpeedLines>;
  sound: MatchSound;
  topSpeed: number;
  running: boolean;
};
let match: Match | null = null;
let last = { seed: 0, stats: { speed: 5, cornering: 5, grip: 5 } as StatValues };

/** Tears down a finished match's scene, effects, overlay and sim. */
function disposeMatch(m: Match) {
  m.world.dispose();
  m.fx.dispose();
  m.skids.dispose();
  m.lines.dispose();
  m.sound.stop();
  if (m.running) m.hud.remove();
  m.game.free();
  renderer.renderLists.dispose();
}

function start(seed: number, stats: StatValues) {
  last = { seed, stats };
  if (match) disposeMatch(match);
  const game = new GameHandle(seed, stats.speed, stats.cornering, stats.grip);
  const scene = new THREE.Scene();
  const world = createWorld(scene, game, models);
  match = {
    game,
    scene,
    world,
    chase: createChaseCam(camera),
    hud: createHud(NAMES, audio.muted),
    fx: createFx(scene, world.cars, models, game.body_kinds()),
    skids: createSkids(scene, world.cars),
    lines: createSpeedLines(),
    sound: audio.startMatch(),
    topSpeed: game.top_speeds()[0],
    running: true,
  };
}

function finish(m: Match, winners: number[]) {
  m.running = false;
  m.hud.remove();
  m.sound.stop();
  showEnd(Array.from(m.game.scores()), winners, NAMES, () => openStart(last));
}

const dir = new THREE.Vector3();
let prev = performance.now();
renderer.setAnimationLoop((now) => {
  const dt = (now - prev) / 1000;
  prev = now;
  const m = match;
  if (!m) return;
  if (m.running) {
    m.game.step(dt, input.bits());
    for (const e of JSON.parse(m.game.drain_events()) as SimEvent[]) {
      if (e.type === "FlagCollected") {
        m.world.flags.pickup(m.world.cars[e.car].root, CAR_COLORS[e.car]);
        if (e.car === 0) m.sound.ding();
      } else if (e.type === "BotExploded") {
        m.fx.explode(e.x, e.z, e.car);
        const p = m.world.cars[0].root.position;
        m.sound.boom(Math.hypot(e.x - p.x, e.z - p.z));
      } else if (e.type === "PlayerBump") m.sound.bash(e.impact);
      else if (e.type === "CarHit") m.fx.spin(e.car);
      else if (e.type === "BotRespawned") {
        m.fx.respawned(e.car);
        m.world.blink(e.car, now / 1000);
      }
      else if (e.type === "GameOver") finish(m, e.winners);
    }
  }
  m.world.update(m.game, now / 1000, dt);
  m.fx.update(dt);
  const tr = m.game.transforms();
  m.skids.update(tr, now / 1000, dt);
  m.lines.update(m.running ? speedLineIntensity(tr[7], m.topSpeed) : 0);
  if (m.running) m.sound.update(tr[7], m.topSpeed, tr[11], tr[8] === 1 ? skidIntensity(tr[9], tr[11], tr[7]) : 0);
  m.chase.update(tr[0], tr[1], tr[2], tr[3], tr[4], tr[5], tr[6], tr[7], m.topSpeed, dt);
  if (m.running) {
    camera.getWorldDirection(dir);
    m.hud.update(m.game.time_left(), m.game.scores(), m.game.nearest_flags(), { x: tr[0], z: tr[2] }, Math.atan2(dir.x, dir.z));
  }
  renderer.render(m.scene, camera);
});

/** Shows the start screen with a live preview of the car the sliders pick. */
function openStart(initial?: { seed: number; stats: StatValues }) {
  let preview: ReturnType<typeof createPreview> | null = null;
  showStart(
    (seed, stats) => {
      audio.unlock();
      preview?.dispose();
      start(seed, stats);
    },
    initial,
    (s) => {
      preview ??= createPreview(document.querySelector<HTMLElement>(".screen .preview")!, models);
      preview.setKind(body_for_stats(s.speed, s.cornering, s.grip) as BodyKind);
    },
  );
}

openStart();
