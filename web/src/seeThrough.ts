import * as THREE from "three";

const RADIUS_IN = 2;
const RADIUS_OUT = 3;
const STOP_BEFORE = 1.5;
const MAX_HIDE = 0.75;
const BOX_MARGIN = 0.5;

/** The point the camera must keep in view (the player's car); main updates it each frame. */
export const seeTarget = new THREE.Vector3();
const targetUniform = { value: seeTarget };
const boxUniform = { value: new THREE.Vector4() };
const boxFrameUniform = { value: new THREE.Vector4() };

/**
 * Index of the box (stride 6: cx, cz, hx, hz, yaw, height) that `p` is inside, counting
 * BOX_MARGIN round the sides and top for outlines, or -1.
 */
export function boxContaining(boxes: ArrayLike<number>, p: THREE.Vector3): number {
  for (let i = 0; i < boxes.length; i += 6) {
    const dx = p.x - boxes[i], dz = p.z - boxes[i + 1];
    const c = Math.cos(boxes[i + 4]), s = Math.sin(boxes[i + 4]);
    const lx = dx * c - dz * s, lz = dx * s + dz * c;
    if (Math.abs(lx) < boxes[i + 2] + BOX_MARGIN && Math.abs(lz) < boxes[i + 3] + BOX_MARGIN && p.y < boxes[i + 5] + BOX_MARGIN) return i / 6;
  }
  return -1;
}

/** Cuts away the whole box the camera at `cam` is inside, if any, so the view out is clear. */
export function seeOutOf(boxes: ArrayLike<number>, cam: THREE.Vector3) {
  const k = boxContaining(boxes, cam) * 6;
  if (k < 0) {
    boxFrameUniform.value.w = 0;
    return;
  }
  boxUniform.value.set(boxes[k], boxes[k + 1], boxes[k + 2] + BOX_MARGIN, boxes[k + 3] + BOX_MARGIN);
  boxFrameUniform.value.set(Math.cos(boxes[k + 4]), Math.sin(boxes[k + 4]), boxes[k + 5] + BOX_MARGIN, 1);
}

const seg = new THREE.Vector3();
const rel = new THREE.Vector3();

/**
 * How far (0..1) a world point is cut away for standing between the camera and the target:
 * full inside a RADIUS_IN tube along the sight line, none past RADIUS_OUT or within
 * STOP_BEFORE of the target. Mirrors the GLSL in `seeThrough`.
 */
export function seeThroughFade(p: THREE.Vector3, cam: THREE.Vector3, target: THREE.Vector3): number {
  seg.subVectors(target, cam);
  const len = seg.length();
  rel.subVectors(p, cam);
  const along = rel.dot(seg) / len;
  if (along < 0 || along > len - STOP_BEFORE) return 0;
  const off = Math.sqrt(Math.max(rel.lengthSq() - along * along, 0));
  return 1 - THREE.MathUtils.smoothstep(off, RADIUS_IN, RADIUS_OUT);
}

const FRAGMENT_CUT = `
varying vec3 vSeeWorld;
uniform vec3 uSeeTarget;
uniform vec4 uSeeBox;
uniform vec4 uSeeBoxFrame;
void seeThroughCut() {
  if (uSeeBoxFrame.w > 0.5) {
    vec2 d = vSeeWorld.xz - uSeeBox.xy;
    vec2 l = vec2(d.x * uSeeBoxFrame.x - d.y * uSeeBoxFrame.y, d.x * uSeeBoxFrame.y + d.y * uSeeBoxFrame.x);
    if (abs(l.x) < uSeeBox.z && abs(l.y) < uSeeBox.w && vSeeWorld.y < uSeeBoxFrame.z) discard;
  }
  vec3 seg = uSeeTarget - cameraPosition;
  float len = length(seg);
  vec3 rel = vSeeWorld - cameraPosition;
  float along = dot(rel, seg) / len;
  if (along < 0.0 || along > len - ${STOP_BEFORE.toFixed(1)}) return;
  float off = sqrt(max(dot(rel, rel) - along * along, 0.0));
  float fade = 1.0 - smoothstep(${RADIUS_IN.toFixed(1)}, ${RADIUS_OUT.toFixed(1)}, off);
  float dither = mod(floor(gl_FragCoord.x), 2.0) * 0.5 + mod(floor(gl_FragCoord.y), 2.0) * 0.25;
  if (dither < fade * ${MAX_HIDE.toFixed(2)}) discard;
}
`;

const VERTEX_WORLD = `#include <project_vertex>
vec4 seeLocal = vec4(transformed, 1.0);
#ifdef USE_INSTANCING
seeLocal = instanceMatrix * seeLocal;
#endif
vSeeWorld = (modelMatrix * seeLocal).xyz;`;

/** Makes `mat` dither away where it blocks the camera's view of `seeTarget`. */
export function seeThrough<M extends THREE.Material>(mat: M): M {
  mat.onBeforeCompile = (shader) => {
    shader.uniforms.uSeeTarget = targetUniform;
    shader.uniforms.uSeeBox = boxUniform;
    shader.uniforms.uSeeBoxFrame = boxFrameUniform;
    shader.vertexShader = "varying vec3 vSeeWorld;\n" + shader.vertexShader.replace("#include <project_vertex>", VERTEX_WORLD);
    shader.fragmentShader = shader.fragmentShader.replace("void main() {", FRAGMENT_CUT + "void main() {\n  seeThroughCut();");
  };
  mat.customProgramCacheKey = () => "seeThrough";
  return mat;
}
