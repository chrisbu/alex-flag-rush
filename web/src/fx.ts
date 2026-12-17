import * as THREE from "three";

/** Matches the sim's wreck time before a bot respawns. */
const WRECK_TIME = 2.0;

type Particle = { obj: THREE.Object3D; vel: THREE.Vector3; spin: THREE.Vector3; life: number; max: number; kind: "debris" | "ball" | "text" | "star" | "wreck"; car?: number; phase?: number };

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
  return new THREE.CanvasTexture(c);
}

/** Placeholder explosion and spin-out effects driven by sim events. */
export function createFx(scene: THREE.Scene, cars: THREE.Object3D[]) {
  const parts: Particle[] = [];
  const boom = boomTexture();
  const debrisGeo = new THREE.BoxGeometry(0.6, 0.6, 0.6);
  const starGeo = new THREE.OctahedronGeometry(0.35);
  const starMat = new THREE.MeshBasicMaterial({ color: 0xffee55 });
  const wreckGeo = new THREE.BoxGeometry(2, 0.7, 4);
  const wreckMat = new THREE.MeshStandardMaterial({ color: 0x222222, roughness: 1 });

  const add = (p: Particle) => {
    scene.add(p.obj);
    parts.push(p);
  };

  return {
    explode(x: number, z: number) {
      const wreck = new THREE.Mesh(wreckGeo, wreckMat);
      wreck.position.set(x, 0.35, z);
      wreck.rotation.set(0.15, Math.random() * Math.PI * 2, 0.4);
      add({ obj: wreck, vel: new THREE.Vector3(), spin: new THREE.Vector3(), life: 0, max: WRECK_TIME, kind: "wreck" });
      const ball = new THREE.Mesh(new THREE.SphereGeometry(1, 20, 12), new THREE.MeshBasicMaterial({ color: 0xff8c1a, transparent: true }));
      ball.position.set(x, 1.5, z);
      add({ obj: ball, vel: new THREE.Vector3(), spin: new THREE.Vector3(), life: 0, max: 0.7, kind: "ball" });
      for (let i = 0; i < 12; i++) {
        const m = new THREE.Mesh(debrisGeo, new THREE.MeshStandardMaterial({ color: i % 3 ? 0x333333 : 0xff5533 }));
        m.position.set(x, 1, z);
        const a = Math.random() * Math.PI * 2;
        const s = 6 + Math.random() * 10;
        add({ obj: m, vel: new THREE.Vector3(Math.cos(a) * s, 10 + Math.random() * 12, Math.sin(a) * s), spin: new THREE.Vector3(Math.random() * 10, Math.random() * 10, 0), life: 0, max: 2.2, kind: "debris" });
      }
      const text = new THREE.Sprite(new THREE.SpriteMaterial({ map: boom, transparent: true, depthTest: false }));
      text.scale.set(10, 5, 1);
      text.position.set(x, 6, z);
      add({ obj: text, vel: new THREE.Vector3(0, 4, 0), spin: new THREE.Vector3(), life: 0, max: 1.2, kind: "text" });
    },
    spin(car: number) {
      for (let i = 0; i < 3; i++) {
        add({ obj: new THREE.Mesh(starGeo, starMat), vel: new THREE.Vector3(), spin: new THREE.Vector3(), life: 0, max: 1, kind: "star", car, phase: (i * Math.PI * 2) / 3 });
      }
    },
    update(dt: number) {
      for (let i = parts.length - 1; i >= 0; i--) {
        const p = parts[i];
        p.life += dt;
        const t = p.life / p.max;
        if (t >= 1) {
          scene.remove(p.obj);
          parts.splice(i, 1);
          continue;
        }
        if (p.kind === "ball") {
          p.obj.scale.setScalar(1 + t * 8);
          ((p.obj as THREE.Mesh).material as THREE.MeshBasicMaterial).opacity = 1 - t;
        } else if (p.kind === "debris") {
          p.vel.y -= 25 * dt;
          p.obj.position.addScaledVector(p.vel, dt);
          if (p.obj.position.y < 0.3) {
            p.obj.position.y = 0.3;
            p.vel.multiplyScalar(0.5).setY(Math.abs(p.vel.y) * 0.4);
          }
          p.obj.rotation.x += p.spin.x * dt;
          p.obj.rotation.y += p.spin.y * dt;
        } else if (p.kind === "text") {
          p.obj.position.addScaledVector(p.vel, dt);
          (p.obj as THREE.Sprite).material.opacity = 1 - t * t;
        } else if (p.kind === "star") {
          const c = cars[p.car!].position;
          const a = p.phase! + p.life * 12;
          p.obj.position.set(c.x + Math.cos(a) * 2, c.y + 2, c.z + Math.sin(a) * 2);
        }
      }
    },
  };
}
