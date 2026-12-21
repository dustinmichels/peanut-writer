// A small transparent three.js stage holding Peanut: fixed camera, studio
// lights, and a render loop capped at 30 fps while he moves, 10 fps while he
// only breathes and sways, and stopped while the window is hidden, so an idle
// companion stays cheap.

import * as THREE from "three";
import type { HatKind } from "./hats";
import { createPeanutModel } from "./model";

const BOUNCE_MS = 750;
const BLINK_MS = 150;
const FRAME_MS = 1000 / 30;
const IDLE_FRAME_MS = 1000 / 10;
// Every move, and the easing out of it (a jump, a poke, a hat, a turn,
// sitting down), is over this long after the call that started it.
const SETTLE_MS = 3000;
// The bottom LEDGE_DROP_PX of the container hang below the ledge Peanut stands
// or perches on, so his dangling legs (up to ~17px below it) have room; the
// rest frames him as before.
export const LEDGE_DROP_PX = 20;

export interface PeanutStage {
  bounce: () => void;
  blink: () => void;
  setSitting: (sitting: boolean) => void;
  walk: (direction: -1 | 0 | 1) => void;
  setHat: (kind: HatKind | null) => void;
  pullOutHat: (kind: HatKind) => void;
  setJamming: (jamming: boolean) => void;
  jump: (twirl: boolean) => void;
  setInspecting: (inspecting: boolean) => void;
  poke: () => void;
  setFacingAway: (away: boolean) => void;
  setHanging: (hanging: boolean) => void;
  hits: (clientX: number, clientY: number) => boolean;
  dispose: () => void;
}

// onMouth hears where his mouth is after every rendered frame, in CSS px from
// the container's top-left corner.
export function createPeanutStage(
  container: HTMLElement,
  onMouth: (x: number, y: number) => void,
): PeanutStage {
  const width = container.clientWidth;
  const height = container.clientHeight;

  const scene = new THREE.Scene();
  // Three-quarter view from Peanut's left, so he faces into the window. The
  // camera frames the part above the ledge (height - LEDGE_DROP_PX tall); a
  // view offset into a taller virtual frame adds the strip below it.
  const above = height - LEDGE_DROP_PX;
  const full = above + 2 * LEDGE_DROP_PX;
  const fov = THREE.MathUtils.radToDeg(
    2 * Math.atan(Math.tan(THREE.MathUtils.degToRad(15)) * (full / above)),
  );
  const camera = new THREE.PerspectiveCamera(fov, width / full, 0.1, 50);
  camera.position.set(3.0, 2.4, 7.6);
  camera.lookAt(0, 1.75, 0);
  camera.setViewOffset(width, full, 0, LEDGE_DROP_PX, width, height);
  // The camera looks down on him, so the world ledge (y = 0 under his feet)
  // lands above the frame's ledge row. Slide the view so the two coincide and
  // he stands and sits exactly on the container's ledge line.
  camera.updateMatrixWorld();
  const ledgeRow = ((1 - new THREE.Vector3(0, 0, 0).project(camera).y) / 2) * height;
  camera.setViewOffset(width, full, 0, LEDGE_DROP_PX + ledgeRow - above, width, height);

  const renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true });
  renderer.setClearColor(0x000000, 0);
  renderer.setSize(width, height);
  renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));
  renderer.toneMapping = THREE.ACESFilmicToneMapping;
  container.appendChild(renderer.domElement);

  // The original's "studio" lighting preset.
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

  // His ceiling: how high, straight above him, the top edge of the stage is.
  const raycaster = new THREE.Raycaster();
  raycaster.setFromCamera(new THREE.Vector2(0, 1), camera);
  const { origin, direction } = raycaster.ray;
  const ceiling = origin.y - (origin.z / direction.z) * direction.y;
  const peanut = createPeanutModel(ceiling);
  scene.add(peanut.group);

  let bounceStart = 0;
  let blinkStart = 0;
  const start = performance.now();
  let last = start;
  let frame = 0;
  let nap: ReturnType<typeof setTimeout> | undefined;
  const mouth = new THREE.Vector3();
  // He's drawn at the full frame rate while walking, jamming, inspecting or
  // hanging, and for as long as any other move takes: a bounce or a blink,
  // or SETTLE_MS.
  const on = { walking: false, jamming: false, inspecting: false, hanging: false };
  let settledAt = start + SETTLE_MS;
  const stir = (ms = SETTLE_MS) => {
    settledAt = Math.max(settledAt, performance.now() + ms);
    if (nap !== undefined) wake();
  };
  const lively = (now: number) =>
    now < settledAt || on.walking || on.jamming || on.inspecting || on.hanging;

  // Idle, he waits out the frames between his own with a timer rather than
  // asking for every one, which would keep the page drawing them all.
  function next(now: number) {
    if (lively(now)) frame = requestAnimationFrame(loop);
    else nap = setTimeout(wake, Math.max(0, last + IDLE_FRAME_MS - now - 4));
  }
  function wake() {
    clearTimeout(nap);
    nap = undefined;
    cancelAnimationFrame(frame);
    if (!document.hidden) frame = requestAnimationFrame(loop);
  }

  function loop(now: number) {
    if (now - last < (lively(now) ? FRAME_MS : IDLE_FRAME_MS)) return next(now);
    const delta = Math.min(0.1, (now - last) / 1000);
    last = now;

    let bounceProgress = 0;
    if (bounceStart) {
      bounceProgress = (now - bounceStart) / BOUNCE_MS;
      if (bounceProgress >= 1) bounceStart = bounceProgress = 0;
    }
    let blinkProgress = 0;
    if (blinkStart) {
      blinkProgress = (now - blinkStart) / BLINK_MS;
      if (blinkProgress >= 1) blinkStart = blinkProgress = 0;
    }
    peanut.animate((now - start) / 1000, bounceProgress, blinkProgress, delta);
    renderer.render(scene, camera);
    peanut.mouth.getWorldPosition(mouth).project(camera);
    onMouth(((mouth.x + 1) / 2) * width, ((1 - mouth.y) / 2) * height);
    next(now);
  }
  // Hidden, he isn't drawn at all.
  wake();
  document.addEventListener("visibilitychange", wake);

  const pointer = new THREE.Vector2();

  return {
    bounce() {
      stir(BOUNCE_MS);
      bounceStart = performance.now();
    },
    blink() {
      stir(BLINK_MS);
      blinkStart = performance.now();
    },
    setSitting(sitting) {
      stir();
      peanut.setSitting(sitting);
    },
    walk(direction) {
      stir();
      on.walking = direction !== 0;
      peanut.walk(direction);
    },
    setHat(kind) {
      stir();
      peanut.setHat(kind);
    },
    pullOutHat(kind) {
      stir();
      peanut.pullOutHat(kind);
    },
    setJamming(jamming) {
      stir();
      on.jamming = jamming;
      peanut.setJamming(jamming);
    },
    jump(twirl) {
      stir();
      peanut.jump(twirl);
    },
    setInspecting(inspecting) {
      stir();
      on.inspecting = inspecting;
      peanut.setInspecting(inspecting);
    },
    poke() {
      stir();
      peanut.poke();
    },
    setFacingAway(away) {
      stir();
      peanut.setFacingAway(away);
    },
    setHanging(hanging) {
      stir();
      on.hanging = hanging;
      peanut.setHanging(hanging);
    },
    hits(clientX, clientY) {
      const r = renderer.domElement.getBoundingClientRect();
      if (clientX < r.left || clientX > r.right || clientY < r.top || clientY > r.bottom) {
        return false;
      }
      pointer.set(((clientX - r.left) / r.width) * 2 - 1, -((clientY - r.top) / r.height) * 2 + 1);
      raycaster.setFromCamera(pointer, camera);
      // The raycaster ignores visibility, so skip a hat that's off.
      return raycaster.intersectObject(peanut.group, true).some((hit) => {
        if (hit.object.userData.isShadow) return false;
        for (let o: THREE.Object3D | null = hit.object; o; o = o.parent)
          if (!o.visible) return false;
        return true;
      });
    },
    dispose() {
      cancelAnimationFrame(frame);
      clearTimeout(nap);
      document.removeEventListener("visibilitychange", wake);
      peanut.dispose();
      renderer.dispose();
      renderer.forceContextLoss();
      renderer.domElement.remove();
    },
  };
}
