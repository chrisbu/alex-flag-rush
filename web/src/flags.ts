import * as THREE from "three";
import { toon } from "./toon";

const POLE_H = 5;
const CLOTH_W = 2.2;
const CLOTH_H = 1.4;
const STAR_CAP = 120;
const STARS_PER_PICKUP = 24;
const STAR_LIFE = 0.8;
const PLUS_CAP = 8;
const PLUS_LIFE = 1;

/** Black-and-white chequer for the flag cloth. */
function chequer(): THREE.CanvasTexture {
  const c = document.createElement("canvas");
  c.width = 64;
  c.height = 40;
  const g = c.getContext("2d")!;
  for (let y = 0; y < 5; y++) for (let x = 0; x < 8; x++) {
    g.fillStyle = (x + y) % 2 ? "#111111" : "#ffffff";
    g.fillRect(x * 8, y * 8, 8, 8);
  }
  const t = new THREE.CanvasTexture(c);
  t.magFilter = THREE.NearestFilter;
  t.colorSpace = THREE.SRGBColorSpace;
  return t;
}

/** Canvas texture of a single glyph or short text, white with a dark rim, for tinting. */
function glyph(text: string, size: number): THREE.CanvasTexture {
  const c = document.createElement("canvas");
  c.width = c.height = size;
  const g = c.getContext("2d")!;
  g.font = `900 ${size * 0.6}px system-ui, sans-serif`;
  g.textAlign = "center";
  g.textBaseline = "middle";
  g.lineWidth = size * 0.08;
  g.strokeStyle = "#222222";
  g.strokeText(text, size / 2, size / 2);
  g.fillStyle = "#ffffff";
  g.fillText(text, size / 2, size / 2);
  const t = new THREE.CanvasTexture(c);
  t.colorSpace = THREE.SRGBColorSpace;
  return t;
}

type Particle = { sprite: THREE.Sprite; vel: THREE.Vector3; age: number; life: number; anchor: THREE.Object3D; offset: THREE.Vector3 };

/** Chequered waving flags with beams, plus sparkle and "+1" pickup effects. */
export function createFlags(scene: THREE.Scene, count: number) {
  const group = new THREE.Group();
  scene.add(group);
  const clothTex = chequer();
  const poleMat = toon(0xf2f2f2);
  const ballMat = toon(0xffcc00, { emissive: 0x553300 });
  const clothMat = toon(0xffffff, { map: clothTex, side: THREE.DoubleSide });
  const beamMat = new THREE.MeshBasicMaterial({ color: 0xffd60a, transparent: true, opacity: 0.22, blending: THREE.AdditiveBlending, depthWrite: false, side: THREE.DoubleSide });
  const poleGeo = new THREE.CylinderGeometry(0.12, 0.12, POLE_H, 8);
  const ballGeo = new THREE.SphereGeometry(0.3, 12, 8);
  const beamGeo = new THREE.CylinderGeometry(1.5, 1.5, 80, 16, 1, true);

  const flags = Array.from({ length: count }, () => {
    const g = new THREE.Group();
    const pole = new THREE.Mesh(poleGeo, poleMat);
    pole.position.y = POLE_H / 2;
    pole.castShadow = true;
    const ball = new THREE.Mesh(ballGeo, ballMat);
    ball.position.y = POLE_H + 0.2;
    const clothGeo = new THREE.PlaneGeometry(CLOTH_W, CLOTH_H, 10, 6).translate(CLOTH_W / 2, 0, 0);
    const cloth = new THREE.Mesh(clothGeo, clothMat);
    cloth.position.y = POLE_H - CLOTH_H / 2 - 0.1;
    const beam = new THREE.Mesh(beamGeo, beamMat);
    beam.position.y = 40;
    g.add(pole, ball, cloth, beam);
    group.add(g);
    const rest = Float32Array.from(clothGeo.getAttribute("position").array);
    return { g, cloth, rest };
  });

  const starTex = glyph("★", 64);
  const stars: Particle[] = [];
  const freeStars: THREE.Sprite[] = Array.from({ length: STAR_CAP }, () => {
    const s = new THREE.Sprite(new THREE.SpriteMaterial({ map: starTex, transparent: true, depthWrite: false }));
    s.visible = false;
    group.add(s);
    return s;
  });
  const plusTex = glyph("+1", 128);
  const pluses: Particle[] = [];
  const freePlus: THREE.Sprite[] = Array.from({ length: PLUS_CAP }, () => {
    const s = new THREE.Sprite(new THREE.SpriteMaterial({ map: plusTex, transparent: true, depthWrite: false, depthTest: false }));
    s.visible = false;
    s.renderOrder = 10;
    group.add(s);
    return s;
  });

  /** Ages a particle list, returning finished sprites to their free pool. */
  function tick(list: Particle[], free: THREE.Sprite[], dt: number, gravity: number, grow: number) {
    for (let i = list.length - 1; i >= 0; i--) {
      const p = list[i];
      p.age += dt;
      if (p.age >= p.life) {
        p.sprite.visible = false;
        free.push(p.sprite);
        list.splice(i, 1);
        continue;
      }
      p.vel.y -= gravity * dt;
      p.offset.addScaledVector(p.vel, dt);
      p.sprite.position.copy(p.anchor.position).add(p.offset);
      (p.sprite.material as THREE.SpriteMaterial).opacity = 1 - p.age / p.life;
      p.sprite.scale.multiplyScalar(1 + grow * dt);
    }
  }

  let lastT = 0;
  return {
    /** Positions, shows and waves flags from the sim's [x, z, active] triples; ages pickup effects. */
    update(fl: Float32Array, t: number) {
      const dt = lastT ? Math.min(t - lastT, 0.1) : 0;
      lastT = t;
      flags.forEach((f, i) => {
        f.g.visible = fl[i * 3 + 2] === 1;
        f.g.position.set(fl[i * 3], 0, fl[i * 3 + 1]);
        f.g.rotation.y = Math.sin(t * 0.4 + i) * 0.6;
        if (!f.g.visible) return;
        const pos = f.cloth.geometry.getAttribute("position") as THREE.BufferAttribute;
        for (let v = 0; v < pos.count; v++) {
          const x = f.rest[v * 3];
          pos.setZ(v, Math.sin(x * 2.2 - t * 6 + i) * 0.18 * (x / CLOTH_W));
        }
        pos.needsUpdate = true;
        f.cloth.geometry.computeVertexNormals();
      });
      tick(stars, freeStars, dt, 6, 0);
      tick(pluses, freePlus, dt, 0, 0.4);
    },
    /** Sparkle burst and a "+1" tinted `color` that travel with the collecting car. */
    pickup(anchor: THREE.Object3D, color: number) {
      for (let i = 0; i < STARS_PER_PICKUP; i++) {
        const s = freeStars.pop();
        if (!s) break;
        const a = (i / STARS_PER_PICKUP) * Math.PI * 2;
        s.position.copy(anchor.position);
        s.scale.setScalar(0.8);
        (s.material as THREE.SpriteMaterial).color.setHex(i % 2 ? 0xffe14d : color);
        s.visible = true;
        stars.push({ sprite: s, vel: new THREE.Vector3(Math.cos(a) * 5, 4 + (i % 3) * 2, Math.sin(a) * 5), age: 0, life: STAR_LIFE, anchor, offset: new THREE.Vector3(0, 1.5, 0) });
      }
      const p = freePlus.pop();
      if (!p) return;
      p.position.copy(anchor.position);
      p.scale.setScalar(2.5);
      (p.material as THREE.SpriteMaterial).color.setHex(color);
      p.visible = true;
      pluses.push({ sprite: p, vel: new THREE.Vector3(0, 3, 0), age: 0, life: PLUS_LIFE, anchor, offset: new THREE.Vector3(0, 3, 0) });
    },
    dispose() {
      scene.remove(group);
      group.traverse((o) => {
        const m = o as THREE.Mesh;
        if (m.geometry && !(o as THREE.Sprite).isSprite) m.geometry.dispose();
        if (m.material) (m.material as THREE.Material).dispose();
      });
      [clothTex, starTex, plusTex].forEach((t) => t.dispose());
    },
  };
}
