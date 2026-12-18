import * as THREE from "three";
import "./style.css";
import init, { GameHandle, RaceHandle, body_for_stats } from "./wasm/game.js";
import { createInput } from "./input";
import { CAR_COLORS, createWorld } from "./render";
import { createRaceWorld } from "./raceScene";
import { createChaseCam } from "./camera";
import { seeOutOf, seeTarget } from "./seeThrough";
import { createHud } from "./hud";
import { createRaceHud } from "./raceHud";
import { createFx } from "./fx";
import { randomSeed, showEnd, showRaceEnd, showStart, type Mode, type StatValues } from "./menu";
import { loadCarModels, type BodyKind, type CarRig } from "./cars";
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
  | { type: "GameOver"; winners: number[] }
  | { type: "Countdown"; n: number }
  | { type: "LapCompleted"; car: number; lap: number; time: number }
  | { type: "RaceFinished"; order: number[]; player_time: number; best_lap: number };

const NAMES = ["YOU", "BOT 1", "BOT 2", "BOT 3", "BOT 4", "BOT 5"];
const LAPS = 3;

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

type World = { cars: CarRig[]; blink(car: number, now: number): void; update(t: number, dt: number): void; dispose(): void };

/** What differs between flag mode and the Grand Prix. */
type ModeParts = {
  sim: GameHandle | RaceHandle;
  world: World;
  /** Buildings and walls the camera can end up inside (stride 6: cx, cz, hx, hz, yaw, height). */
  boxes: Float32Array;
  hud: { setMuted(on: boolean): void; remove(): void };
  /** Refreshes the HUD; `camYaw` is the camera's heading. */
  updateHud(tr: ArrayLike<number>, camYaw: number): void;
  /** Handles mode-only events. */
  onEvent(e: SimEvent, m: Match): void;
};

type Match = ModeParts & {
  scene: THREE.Scene;
  chase: ReturnType<typeof createChaseCam>;
  fx: ReturnType<typeof createFx>;
  skids: ReturnType<typeof createSkids>;
  lines: ReturnType<typeof createSpeedLines>;
  sound: MatchSound;
  topSpeed: number;
  running: boolean;
};
let match: Match | null = null;
let last = { seed: 0, stats: { speed: 5, cornering: 5, grip: 5 } as StatValues, mode: "flags" as Mode };

/** Angle from the camera's heading to the point (x, z), seen from the player at (px, pz). */
function bearing(x: number, z: number, px: number, pz: number, camYaw: number): number {
  const fx = Math.sin(camYaw), fz = Math.cos(camYaw);
  const dx = x - px, dz = z - pz;
  return Math.atan2(dx * -fz + dz * fx, dx * fx + dz * fz);
}

/** Widens flag mode's stride-5 boxes (cx, cz, hx, hz, height) to stride 6 with zero yaw. */
function flatBoxes(raw: Float32Array): Float32Array {
  const out = new Float32Array((raw.length / 5) * 6);
  for (let i = 0, j = 0; i < raw.length; i += 5, j += 6) {
    out.set(raw.subarray(i, i + 4), j);
    out[j + 5] = raw[i + 4];
  }
  return out;
}

function flagMode(seed: number, stats: StatValues, scene: THREE.Scene): ModeParts {
  const game = new GameHandle(seed, stats.speed, stats.cornering, stats.grip);
  const world = createWorld(scene, game, models);
  const hud = createHud(NAMES, audio.muted);
  return {
    sim: game,
    world,
    boxes: flatBoxes(game.buildings()),
    hud,
    updateHud(tr, camYaw) {
      hud.update(game.time_left(), game.scores(), game.nearest_flags(), { x: tr[0], z: tr[2] }, camYaw);
    },
    onEvent(e, m) {
      if (e.type === "FlagCollected") {
        world.flags.pickup(world.cars[e.car].root, CAR_COLORS[e.car]);
        if (e.car === 0) m.sound.ding();
      } else if (e.type === "GameOver") {
        end(m, () => showEnd(Array.from(game.scores()), e.winners, NAMES, () => openStart(last)));
      }
    },
  };
}

function raceMode(stats: StatValues, scene: THREE.Scene): ModeParts {
  const race = new RaceHandle(randomSeed(), stats.speed, stats.cornering, stats.grip);
  const world = createRaceWorld(scene, race, models);
  const hud = createRaceHud(audio.muted);
  return {
    sim: race,
    world,
    boxes: race.buildings(),
    hud,
    updateHud(tr, camYaw) {
      const order = race.positions();
      const corner = race.next_corner();
      hud.update(race.countdown(), race.laps()[0], LAPS, race.lap_time(), race.best_lap(), order.indexOf(0), order.length, bearing(corner[0], corner[1], tr[0], tr[2], camYaw));
    },
    onEvent(e, m) {
      if (e.type === "Countdown") m.sound.beep(e.n === 0);
      else if (e.type === "LapCompleted" && e.car === 0) m.sound.ding();
      else if (e.type === "RaceFinished") end(m, () => showRaceEnd(e.order, NAMES, e.player_time, e.best_lap, () => openStart(last)));
    },
  };
}

/** Tears down a finished match's scene, effects, overlay and sim. */
function disposeMatch(m: Match) {
  m.world.dispose();
  m.fx.dispose();
  m.skids.dispose();
  m.lines.dispose();
  m.sound.stop();
  if (m.running) m.hud.remove();
  m.sim.free();
  renderer.renderLists.dispose();
}

function start(seed: number, stats: StatValues, mode: Mode) {
  last = { seed, stats, mode };
  if (match) disposeMatch(match);
  const scene = new THREE.Scene();
  const parts = mode === "race" ? raceMode(stats, scene) : flagMode(seed, stats, scene);
  match = {
    ...parts,
    scene,
    chase: createChaseCam(camera),
    fx: createFx(scene, parts.world.cars, models, parts.sim.body_kinds()),
    skids: createSkids(scene, parts.world.cars),
    lines: createSpeedLines(),
    sound: audio.startMatch(),
    topSpeed: parts.sim.top_speeds()[0],
    running: true,
  };
}

/** Stops play, then shows the end screen. */
function end(m: Match, show: () => void) {
  m.running = false;
  m.hud.remove();
  m.sound.stop();
  show();
}

const dir = new THREE.Vector3();
let prev = performance.now();
renderer.setAnimationLoop((now) => {
  const dt = (now - prev) / 1000;
  prev = now;
  const m = match;
  if (!m) return;
  if (m.running) {
    m.sim.step(dt, input.bits());
    for (const e of JSON.parse(m.sim.drain_events()) as SimEvent[]) {
      if (e.type === "BotExploded") {
        m.fx.explode(e.x, e.z, e.car);
        const p = m.world.cars[0].root.position;
        m.sound.boom(Math.hypot(e.x - p.x, e.z - p.z));
      } else if (e.type === "PlayerBump") m.sound.bash(e.impact);
      else if (e.type === "CarHit") m.fx.spin(e.car);
      else if (e.type === "BotRespawned") {
        m.fx.respawned(e.car);
        m.world.blink(e.car, now / 1000);
      } else m.onEvent(e, m);
    }
  }
  m.world.update(now / 1000, dt);
  m.fx.update(dt);
  const tr = m.sim.transforms();
  m.skids.update(tr, now / 1000, dt);
  m.lines.update(m.running ? speedLineIntensity(tr[7], m.topSpeed) : 0);
  if (m.running) m.sound.update(tr[7], m.topSpeed, tr[11], tr[8] === 1 ? skidIntensity(tr[9], tr[11], tr[7]) : 0);
  seeTarget.set(tr[0], tr[1] + 1, tr[2]);
  m.chase.update(tr[0], tr[1], tr[2], tr[3], tr[4], tr[5], tr[6], tr[7], m.topSpeed, dt);
  seeOutOf(m.boxes, camera.position);
  if (m.running) {
    camera.getWorldDirection(dir);
    m.updateHud(tr, Math.atan2(dir.x, dir.z));
  }
  renderer.render(m.scene, camera);
});

/** Shows the start screen with a live preview of the car the sliders pick. */
function openStart(initial?: { seed: number; stats: StatValues; mode: Mode }) {
  let preview: ReturnType<typeof createPreview> | null = null;
  showStart(
    (seed, stats, mode) => {
      audio.unlock();
      preview?.dispose();
      start(seed, stats, mode);
    },
    initial,
    (s) => {
      preview ??= createPreview(document.querySelector<HTMLElement>(".screen .preview")!, models);
      preview.setKind(body_for_stats(s.speed, s.cornering, s.grip) as BodyKind);
    },
  );
}

openStart();
