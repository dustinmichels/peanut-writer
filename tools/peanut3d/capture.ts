// Runs in the browser (bundled by render.ts): Peanut's three.js model from the Go app (legacy/go),
// on the same stage, scripted through each clip the app plays and read back as sprite sheets.
// The body and each hat are separate layers; a hat is drawn with the body as a depth-only
// occluder, so the app can put any hat on any frame.

import * as THREE from "three";
import { createPeanutModel, type PeanutModelHandle } from "peanut/model";

// The original's stage (PeanutBuddy.vue, stage.ts), in CSS px.
const W = 52;
const ABOVE = 65;
const DROP = 20;
const H = ABOVE + DROP;
const SCALE = 2;
const CAMERA_YAW = 0.37;
const WALK_HEADING = Math.PI / 2 - 0.35;
type Kind = "cowboy" | "birthday" | "headphones";
const ALL: Kind[] = ["cowboy", "birthday", "headphones"];
const NO_PHONES: Kind[] = ["cowboy", "birthday"];

// Deterministic noise textures, and the party hat's usual navy (it's dyed when < 0.25).
let seed = 7;
Math.random = () => {
  seed = (seed * 16807) % 2147483647;
  return 0.25 + 0.75 * ((seed - 1) / 2147483646);
};

const renderer = new THREE.WebGLRenderer({
  antialias: true,
  alpha: true,
  preserveDrawingBuffer: true,
});
renderer.setClearColor(0x000000, 0);
renderer.setPixelRatio(SCALE);
renderer.setSize(W, H);
renderer.toneMapping = THREE.ACESFilmicToneMapping;
document.body.appendChild(renderer.domElement);

const scene = new THREE.Scene();
const full = ABOVE + 2 * DROP;
const fov = THREE.MathUtils.radToDeg(
  2 * Math.atan(Math.tan(THREE.MathUtils.degToRad(15)) * (full / ABOVE)),
);
const camera = new THREE.PerspectiveCamera(fov, W / full, 0.1, 50);
camera.position.set(3.0, 2.4, 7.6);
camera.lookAt(0, 1.75, 0);
camera.setViewOffset(W, full, 0, DROP, W, H);
camera.updateMatrixWorld();
const ledgeRow = ((1 - new THREE.Vector3(0, 0, 0).project(camera).y) / 2) * H;
camera.setViewOffset(W, full, 0, DROP + ledgeRow - ABOVE, W, H);
camera.updateMatrixWorld();

const key = new THREE.DirectionalLight(0xfff6ee, 2.2);
key.position.set(3.5, 5.0, 3.5);
const fill = new THREE.DirectionalLight(0xe5edfa, 1.1);
fill.position.set(-4.0, 3.0, 2.5);
const rim = new THREE.DirectionalLight(0xffdfba, 2.6);
rim.position.set(1.0, 4.5, -3.5);
const bounceLight = new THREE.DirectionalLight(0xfff1e5, 0.85);
bounceLight.position.set(0.0, -1.0, 3.5);
const hemi = new THREE.HemisphereLight(0xfff7ed, 0xdfd8ce, 0.85);
scene.add(key, fill, rim, bounceLight, hemi);

const raycaster = new THREE.Raycaster();
raycaster.setFromCamera(new THREE.Vector2(0, 1), camera);
const { origin, direction } = raycaster.ray;
const ceiling = origin.y - (origin.z / direction.z) * direction.y;

// render.ts patches model.ts to hand out its hats.
type Model = PeanutModelHandle & {
  hats: Record<Kind, { group: THREE.Group; setVisible: (v: boolean) => void }>;
};
let peanut: Model;
let time = 0;

// A fresh Peanut, standing or perched, every hat on at rest (each pass picks which shows).
function fresh(sit: boolean, wear = true) {
  if (peanut) {
    scene.remove(peanut.group);
    peanut.dispose();
  }
  peanut = createPeanutModel(ceiling) as Model;
  scene.add(peanut.group);
  peanut.setSitting(sit);
  if (wear) for (const k of ALL) peanut.hats[k].setVisible(true);
  time = 0;
  for (let i = 0; i < 4; i++) peanut.animate(0, 0, 0, 1);
}

function step(dt: number, bounce = 0, blink = 0) {
  time += dt;
  peanut.animate(time, bounce, blink, dt);
}

const grab = document.createElement("canvas");
grab.width = W * SCALE;
grab.height = H * SCALE;
const grabCtx = grab.getContext("2d", { willReadFrequently: true })!;

function read(): ImageData {
  renderer.render(scene, camera);
  grabCtx.clearRect(0, 0, grab.width, grab.height);
  grabCtx.drawImage(renderer.domElement, 0, 0);
  return grabCtx.getImageData(0, 0, grab.width, grab.height);
}

function isHat(o: THREE.Object3D): boolean {
  for (let p: THREE.Object3D | null = o; p; p = p.parent)
    if (Object.values(peanut.hats).some((h) => h.group === p)) return true;
  return false;
}

type Layer = ImageData[];
interface Clip {
  fps: number;
  /// Frames from here on repeat.
  loop?: number;
  hats: Kind[];
  /// The hat layers follow the model (a hat pulled out from behind his back).
  natural?: boolean;
  body: Layer;
  hat: Partial<Record<Kind, Layer>>;
  mouth: [number, number][];
}

let clip: Clip;
function begin(fps: number, hats: Kind[], natural = false) {
  clip = { fps, hats, natural, body: [], hat: {}, mouth: [] };
}

const mouthAt = new THREE.Vector3();
// Record the pose as it stands: the body, then each hat over a depth-only body.
function snap() {
  const groups = ALL.map((k) => peanut.hats[k].group);
  const shown = groups.map((g) => g.visible);
  for (const g of groups) g.visible = false;
  clip.body.push(read());
  peanut.mouth.getWorldPosition(mouthAt).project(camera);
  clip.mouth.push([((mouthAt.x + 1) / 2) * W, ((1 - mouthAt.y) / 2) * H]);

  const others: THREE.Mesh[] = [];
  peanut.group.traverse((o) => {
    if (o instanceof THREE.Mesh && !isHat(o)) others.push(o);
  });
  for (const m of others) {
    m.renderOrder = -1;
    (m.material as THREE.Material).colorWrite = false;
    if (m.userData.isShadow) m.visible = false;
  }
  for (const k of clip.hats) {
    const i = ALL.indexOf(k);
    groups[i].visible = clip.natural ? shown[i] : true;
    (clip.hat[k] ??= []).push(read());
    groups[i].visible = false;
  }
  for (const m of others) {
    m.renderOrder = 0;
    (m.material as THREE.Material).colorWrite = true;
    if (m.userData.isShadow) m.visible = true;
  }
  groups.forEach((g, i) => (g.visible = shown[i]));
}

function smoothstepInverse(y: number): number {
  let lo = 0;
  let hi = 1;
  for (let i = 0; i < 40; i++) {
    const m = (lo + hi) / 2;
    if (m * m * (3 - 2 * m) < y) lo = m;
    else hi = m;
  }
  return (lo + hi) / 2;
}

// Idle loops repeat every 2π/0.9 s: the sway's period (render.ts makes the kick's fit too).
const IDLE_S = (2 * Math.PI) / 0.9;
const IDLE_N = 70;
const BLINK_N = 10;

const clips: Record<string, () => void> = {};
for (const [suffix, sit] of [
  ["s", false],
  ["p", true],
] as const) {
  clips[`idle_${suffix}`] = () => {
    fresh(sit);
    begin(10, ALL);
    clip.loop = 0;
    for (let k = 0; k < IDLE_N; k++) {
      time = (k * IDLE_S) / IDLE_N;
      peanut.animate(time, 0, 0, 0);
      snap();
    }
  };
  // Eyes shut at every IDLE_N / BLINK_N-th idle frame.
  clips[`blink_${suffix}`] = () => {
    fresh(sit);
    begin(10, ALL);
    for (let k = 0; k < BLINK_N; k++) {
      time = (k * IDLE_S) / BLINK_N;
      peanut.animate(time, 0, 0.5, 0);
      snap();
    }
  };
  clips[`bounce_${suffix}`] = () => {
    fresh(sit);
    begin(30, ALL);
    for (let k = 0; k * (1000 / 30) < 750; k++) {
      time = k / 30;
      peanut.animate(time, time / 0.75, 0, 1 / 30);
      snap();
    }
  };
  // On with the headphones and into the groove, a beat that loops, and (jam_out_) out of it.
  clips[`jam_${suffix}`] = () => {
    fresh(sit);
    begin(30, ["headphones"]);
    peanut.setJamming(true);
    for (let k = 0; k < 12; k++) {
      step(1 / 30);
      snap();
    }
    clip.loop = 12;
    for (let k = 0; k < 30; k++) {
      step(1 / 30);
      snap();
    }
  };
  clips[`jam_out_${suffix}`] = () => {
    fresh(sit);
    peanut.setJamming(true);
    for (let k = 0; k < 42; k++) step(1 / 30);
    begin(30, ["headphones"]);
    peanut.setJamming(false);
    for (let k = 0; k < 30; k++) {
      step(1 / 30);
      snap();
    }
  };
  // Reach behind his back for the cowboy hat and put it on.
  clips[`pull_${suffix}`] = () => {
    fresh(sit, false);
    begin(30, ["cowboy"], true);
    peanut.pullOutHat("cowboy");
    for (let k = 0; k < 72; k++) {
      step(1 / 30);
      snap();
    }
  };
}

// Standing to perched, by how far down he is (0..1 eased, as the app's tween runs).
clips.sit = () => {
  fresh(false);
  begin(30, ALL);
  peanut.setSitting(true);
  let at = 0;
  for (let k = 0; k <= 15; k++) {
    const to = smoothstepInverse(k / 15);
    peanut.animate(0, 0, 0, (to - at) / 2);
    at = to;
    snap();
  }
};

// Standing, turned from walking left round to his back to the room, by heading.
const TURN_FROM = CAMERA_YAW - WALK_HEADING;
const TURN_TO = Math.PI + CAMERA_YAW;
const TURN_N = 41;
clips.turn = () => {
  fresh(false);
  begin(30, ALL);
  for (let k = 0; k < TURN_N; k++) {
    peanut.animate(0, 0, 0, 0);
    peanut.group.rotation.y = TURN_FROM + ((TURN_TO - TURN_FROM) * k) / (TURN_N - 1);
    snap();
  }
};

// A stride (1/1.6 s), from his legs together.
for (const [name, dir] of [
  ["walk_l", -1],
  ["walk_r", 1],
] as const) {
  clips[name] = () => {
    fresh(false);
    begin(32, ALL);
    clip.loop = 0;
    peanut.walk(dir);
    step(0.25);
    step(0.375);
    for (let k = 0; k < 20; k++) {
      snap();
      step(1 / 32);
    }
  };
}

for (const [name, twirl] of [
  ["jump", false],
  ["jump_twirl", true],
] as const) {
  clips[name] = () => {
    fresh(false);
    begin(30, ALL);
    peanut.jump(twirl);
    for (let k = 0; k < 48; k++) {
      snap();
      step(1 / 30);
    }
  };
}

// The Commands button visit (mascot.rs PokeButton): look up, poke, start, poke, look away.
clips.inspect = () => {
  fresh(false);
  begin(30, ALL);
  peanut.setInspecting(true);
  const at = (s: number, k: number) => Math.abs(k / 30 - s) < 1e-6;
  for (let k = 0; k < 222; k++) {
    if (at(1.5, k) || at(4.4, k)) peanut.poke();
    if (at(6.4, k)) peanut.setInspecting(false);
    const b = k / 30 - 2.6;
    time = k / 30;
    peanut.animate(time, b > 0 && b < 0.75 ? b / 0.75 : 0, 0, 1 / 30);
    snap();
  }
};

// Back to the room, a leap up to the top of the stage, and dangling (looping)...
function turnAway() {
  fresh(false);
  peanut.setFacingAway(true);
  for (let i = 0; i < 60; i++) peanut.animate(0, 0, 0, 0.1);
}
clips.hang = () => {
  turnAway();
  peanut.setHanging(true);
  begin(30, NO_PHONES);
  for (let k = 0; k < 18; k++) {
    step(1 / 30);
    snap();
  }
  clip.loop = 18;
  for (let k = 0; k < 21; k++) {
    step(1 / 30);
    snap();
  }
};
// ...and the drop back down.
clips.fall = () => {
  turnAway();
  peanut.setHanging(true);
  for (let k = 0; k < 39; k++) step(1 / 30);
  peanut.setHanging(false);
  begin(30, NO_PHONES);
  for (let k = 0; k < 30; k++) {
    step(1 / 30);
    snap();
  }
};

interface Sheet {
  // Where the cells sit on the stage (device px) and their size.
  x: number;
  y: number;
  w: number;
  h: number;
  cols: number;
  count: number;
  webp: string;
}

// The layer's frames cropped to what any of them covers, in a grid.
function sheet(frames: Layer): Sheet | null {
  const fw = frames[0].width;
  let [x0, y0, x1, y1] = [fw, frames[0].height, -1, -1];
  for (const f of frames)
    for (let y = 0; y < f.height; y++)
      for (let x = 0; x < fw; x++)
        if (f.data[(y * fw + x) * 4 + 3] > 0) {
          x0 = Math.min(x0, x);
          x1 = Math.max(x1, x);
          y0 = Math.min(y0, y);
          y1 = Math.max(y1, y);
        }
  if (x1 < 0) return null;
  const w = x1 - x0 + 1;
  const h = y1 - y0 + 1;
  const cols = Math.min(frames.length, Math.floor(8000 / w));
  const rows = Math.ceil(frames.length / cols);
  const out = document.createElement("canvas");
  out.width = cols * w;
  out.height = rows * h;
  const ctx = out.getContext("2d")!;
  frames.forEach((f, i) => {
    ctx.putImageData(f, (i % cols) * w - x0, Math.floor(i / cols) * h - y0, x0, y0, w, h);
  });
  const webp = out.toDataURL("image/webp", 0.9).split(",")[1];
  return { x: x0, y: y0, w, h, cols, count: frames.length, webp };
}

const page = window as unknown as Record<string, unknown>;
page.clipNames = Object.keys(clips);
page.captureClip = (name: string) => {
  clips[name]();
  const hats: Record<string, Sheet> = {};
  for (const [k, frames] of Object.entries(clip.hat)) {
    const s = sheet(frames!);
    if (s) hats[k] = s;
  }
  return {
    fps: clip.fps,
    loop: clip.loop ?? null,
    scale: SCALE,
    body: sheet(clip.body),
    hats,
    mouth: clip.mouth.map(([x, y]) => [Math.round(x * 10) / 10, Math.round(y * 10) / 10]),
  };
};
page.turnRange = [TURN_FROM, TURN_TO];
