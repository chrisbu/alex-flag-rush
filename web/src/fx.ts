import * as THREE from "three";
import type { BodyKind, CarModels, CarRig } from "./cars";
import { Pool } from "./pool";
import { toon } from "./toon";

const GRAVITY = 25;
const LAUNCH = 9;
const WRECK_REST_Y = 0.85;
const WRECK_MAX = 10;
const PUFF_CAP = 300;
const SMOKE_PUFFS = 10;

type Puff = { mesh: THREE.Mesh<THREE.IcosahedronGeometry, THREE.MeshToonMaterial> };
type Live = {
  puff: Puff;
  size: number;
  vel: THREE.Vector3;
  age: number;
  life: number;
  grow: number;
  from: THREE.Color;
  to: THREE.Color;
  gravity: number;
};
type Wreck = { obj: THREE.Object3D; vel: THREE.Vector3; tumble: THREE.Vector3; age: number; landed: boolean; settle: THREE.Quaternion };
type Flyer = { obj: THREE.Object3D; vel: THREE.Vector3; spin: number; bounces: number; age: number };
type Text = { sprite: THREE.Sprite; age: number };
type Star = { mesh: THREE.Mesh; car: number; phase: number; age: number };

/** Blob size after `age` seconds: grows linearly, so frame rate doesn't change it. */
export function puffScale(size: number, grow: number, age: number): number {
  return size * (1 + grow * age);
}

/** Tinted "BOOM!" lettering. */
function boomTexture(): THREE.CanvasTexture {
  const c = document.createElement("canvas");
  c.width = 256;
  c.height = 128;
  const g = c.getContext("2d")!;
  g.font = "bold 84px Impact, sans-serif";
  g.textAlign = "center";
  g.lineWidth = 10;
  g.strokeStyle = "#5a1800";
  g.strokeText("BOOM!", 128, 96);
  g.fillStyle = "#ffd60a";
  g.fillText("BOOM!", 128, 96);
  const t = new THREE.CanvasTexture(c);
  t.colorSpace = THREE.SRGBColorSpace;
  return t;
}

/** Cartoon explosions (flipping charred wreck, loose wheels, toon smoke) and spin-out stars. */
export function createFx(scene: THREE.Scene, cars: CarRig[], models: CarModels, kinds: ArrayLike<number>) {
  const boom = boomTexture();
  const charred = toon(0x3a3a3e);
  const blobGeo = new THREE.IcosahedronGeometry(1, 1);
  const starGeo = new THREE.OctahedronGeometry(0.35);
  const starMat = new THREE.MeshBasicMaterial({ color: 0xffee55 });
  const made: Puff[] = [];
  const pool = new Pool<Puff>(() => {
    const p = { mesh: new THREE.Mesh(blobGeo, toon(0xffffff, { transparent: true, depthWrite: false })) };
    made.push(p);
    return p;
  }, PUFF_CAP);
  const puffs: Live[] = [];
  const wrecks = new Map<number, Wreck>();
  const flyers: Flyer[] = [];
  const texts: Text[] = [];
  const stars: Star[] = [];

  /** Spawns one pooled blob; silently skipped when the pool is exhausted. */
  function puff(pos: THREE.Vector3, vel: THREE.Vector3, size: number, life: number, grow: number, from: number, to: number, gravity = 0) {
    const p = pool.take();
    if (!p) return;
    p.mesh.position.copy(pos);
    p.mesh.scale.setScalar(size);
    p.mesh.material.opacity = 1;
    p.mesh.material.color.setHex(from);
    scene.add(p.mesh);
    puffs.push({ puff: p, size, vel, age: 0, life, grow, from: new THREE.Color(from), to: new THREE.Color(to), gravity });
  }

  /** A ring of grey-to-white smoke puffs at `pos`. */
  function smokeRing(pos: THREE.Vector3, n: number) {
    for (let i = 0; i < n; i++) {
      const a = (i / n) * Math.PI * 2 + Math.random();
      const v = new THREE.Vector3(Math.cos(a) * 3, 2 + Math.random() * 2, Math.sin(a) * 3);
      puff(pos.clone().add(new THREE.Vector3(0, 1, 0)), v, 0.8 + Math.random() * 0.6, 1.5, 1.4, 0x666666, 0xf4f4f4);
    }
  }

  /** Removes a wreck object from the scene. */
  function dropWreck(car: number) {
    const w = wrecks.get(car);
    if (!w) return;
    scene.remove(w.obj);
    wrecks.delete(car);
  }

  return {
    /** Car `car` blew up at (x, z): launch its charred body, fling its wheels, fire and smoke. */
    explode(x: number, z: number, car: number) {
      dropWreck(car);
      const body = models[kinds[car] as BodyKind].clone(true);
      body.traverse((o) => {
        const m = o as THREE.Mesh;
        if (m.isMesh && !(m.material as THREE.MeshBasicMaterial).isMeshBasicMaterial) m.material = charred;
      });
      const yaw = cars[car].root.quaternion.clone();
      body.position.set(x, 0.5, z);
      body.quaternion.copy(yaw);
      for (const name of ["wheel_FL", "wheel_FR", "wheel_RL", "wheel_RR"]) {
        const w = body.getObjectByName(name)!;
        const world = w.position.clone().applyQuaternion(yaw).add(body.position);
        body.remove(w);
        w.position.copy(world);
        w.quaternion.copy(yaw);
        scene.add(w);
        const out = w.position.clone().sub(body.position).setY(0).normalize().multiplyScalar(6 + Math.random() * 4);
        flyers.push({ obj: w, vel: out.setY(7 + Math.random() * 5), spin: 10 + Math.random() * 10, bounces: 0, age: 0 });
      }
      scene.add(body);
      const settle = yaw.clone().multiply(new THREE.Quaternion().setFromAxisAngle(new THREE.Vector3(0, 0, 1), Math.random() < 0.5 ? Math.PI : Math.PI / 2));
      wrecks.set(car, { obj: body, vel: new THREE.Vector3(0, LAUNCH, 0), tumble: new THREE.Vector3(4 + Math.random() * 4, Math.random() * 3, 3 + Math.random() * 4), age: 0, landed: false, settle });
      const at = new THREE.Vector3(x, 1.2, z);
      puff(at, new THREE.Vector3(0, 1, 0), 1.2, 0.6, 6, 0xffb21a, 0xff4d00);
      puff(at, new THREE.Vector3(0, 2, 0), 0.8, 0.5, 5, 0xfff07a, 0xff8c1a);
      smokeRing(new THREE.Vector3(x, 0, z), SMOKE_PUFFS);
      const text = new THREE.Sprite(new THREE.SpriteMaterial({ map: boom, transparent: true, depthTest: false }));
      text.scale.set(10, 5, 1);
      text.position.set(x, 6, z);
      scene.add(text);
      texts.push({ sprite: text, age: 0 });
    },
    /** Car `car` respawned: its wreck vanishes in a puff. */
    respawned(car: number) {
      const w = wrecks.get(car);
      if (!w) return;
      smokeRing(w.obj.position.clone().setY(0), 6);
      dropWreck(car);
    },
    /** Stars circling a spun-out car's head. */
    spin(car: number) {
      for (let i = 0; i < 3; i++) {
        const mesh = new THREE.Mesh(starGeo, starMat);
        scene.add(mesh);
        stars.push({ mesh, car, phase: (i * Math.PI * 2) / 3, age: 0 });
      }
    },
    update(dt: number) {
      for (let i = puffs.length - 1; i >= 0; i--) {
        const p = puffs[i];
        p.age += dt;
        const t = p.age / p.life;
        if (t >= 1) {
          scene.remove(p.puff.mesh);
          pool.release(p.puff);
          puffs.splice(i, 1);
          continue;
        }
        p.vel.y -= p.gravity * dt;
        p.puff.mesh.position.addScaledVector(p.vel, dt);
        p.puff.mesh.scale.setScalar(puffScale(p.size, p.grow, p.age));
        p.puff.mesh.material.color.lerpColors(p.from, p.to, t);
        p.puff.mesh.material.opacity = 1 - t * t;
      }
      for (const [car, w] of wrecks) {
        w.age += dt;
        if (w.age > WRECK_MAX) {
          dropWreck(car);
          continue;
        }
        if (!w.landed) {
          w.vel.y -= GRAVITY * dt;
          w.obj.position.addScaledVector(w.vel, dt);
          w.obj.rotateX(w.tumble.x * dt);
          w.obj.rotateY(w.tumble.y * dt);
          w.obj.rotateZ(w.tumble.z * dt);
          if (w.obj.position.y <= WRECK_REST_Y && w.vel.y < 0) {
            w.landed = true;
            w.obj.position.y = WRECK_REST_Y;
            smokeRing(w.obj.position.clone().setY(0), 4);
          }
        } else {
          w.obj.quaternion.slerp(w.settle, Math.min(1, dt * 10));
        }
      }
      for (let i = flyers.length - 1; i >= 0; i--) {
        const f = flyers[i];
        f.age += dt;
        f.vel.y -= GRAVITY * dt;
        f.obj.position.addScaledVector(f.vel, dt);
        f.obj.rotation.x += f.spin * dt;
        if (f.obj.position.y < 0.4 && f.vel.y < 0) {
          f.obj.position.y = 0.4;
          if (f.bounces < 2) {
            f.vel.y = -f.vel.y * 0.45;
            f.vel.x *= 0.7;
            f.vel.z *= 0.7;
            f.bounces++;
          } else f.vel.set(0, 0, 0);
        }
        if (f.age > 2.2) {
          scene.remove(f.obj);
          flyers.splice(i, 1);
        }
      }
      for (let i = texts.length - 1; i >= 0; i--) {
        const t = texts[i];
        t.age += dt;
        t.sprite.position.y += 4 * dt;
        t.sprite.material.opacity = 1 - (t.age / 1.2) ** 2;
        if (t.age > 1.2) {
          scene.remove(t.sprite);
          t.sprite.material.dispose();
          texts.splice(i, 1);
        }
      }
      for (let i = stars.length - 1; i >= 0; i--) {
        const s = stars[i];
        s.age += dt;
        const c = cars[s.car].root.position;
        const a = s.phase + s.age * 12;
        s.mesh.position.set(c.x + Math.cos(a) * 2, c.y + 2, c.z + Math.sin(a) * 2);
        if (s.age > 1) {
          scene.remove(s.mesh);
          stars.splice(i, 1);
        }
      }
    },
    dispose() {
      for (const car of [...wrecks.keys()]) dropWreck(car);
      flyers.forEach((f) => scene.remove(f.obj));
      texts.forEach((t) => {
        scene.remove(t.sprite);
        t.sprite.material.dispose();
      });
      stars.forEach((s) => scene.remove(s.mesh));
      puffs.forEach((p) => scene.remove(p.puff.mesh));
      made.forEach((p) => p.mesh.material.dispose());
      [boom, charred, blobGeo, starGeo, starMat].forEach((x) => x.dispose());
    },
  };
}
