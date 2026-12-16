<script setup lang="ts">
import { computed, ref, useTemplateRef } from "vue";

// CropView picks a rectangle of a picture (a data URL) and hands back that
// part of it, drawn anew.
const props = defineProps<{ url: string }>();
const emit = defineEmits<{ done: [blob: Blob]; cancel: [] }>();

type Pt = { x: number; y: number };
// The crop, as fractions of the picture's width and height.
const rect = ref({ x: 0, y: 0, w: 1, h: 1 });
const stage = useTemplateRef("stage");
const img = useTemplateRef("img");
let drag: { anchor: Pt } | { offset: Pt } | null = null;

const clamp = (v: number) => Math.min(Math.max(v, 0), 1);

function point(e: PointerEvent): Pt {
  const r = stage.value!.getBoundingClientRect();
  return { x: clamp((e.clientX - r.left) / r.width), y: clamp((e.clientY - r.top) / r.height) };
}

function start(e: PointerEvent, d: typeof drag) {
  drag = d;
  stage.value!.setPointerCapture(e.pointerId);
}

// Dragging inside the crop moves it; anywhere else draws a new one.
function down(e: PointerEvent) {
  if (e.button !== 0) return;
  const p = point(e);
  const { x, y, w, h } = rect.value;
  const inside = p.x > x && p.x < x + w && p.y > y && p.y < y + h;
  if (inside && (w < 1 || h < 1)) start(e, { offset: { x: p.x - x, y: p.y - y } });
  else {
    rect.value = { x: p.x, y: p.y, w: 0, h: 0 };
    start(e, { anchor: p });
  }
}

// A corner's handle resizes the crop from the opposite corner.
function corner(e: PointerEvent, right: boolean, bottom: boolean) {
  if (e.button !== 0) return;
  const { x, y, w, h } = rect.value;
  start(e, { anchor: { x: right ? x : x + w, y: bottom ? y : y + h } });
}

function move(e: PointerEvent) {
  if (!drag) return;
  const p = point(e);
  const r = rect.value;
  if ("anchor" in drag) {
    const a = drag.anchor;
    rect.value = {
      x: Math.min(a.x, p.x),
      y: Math.min(a.y, p.y),
      w: Math.abs(p.x - a.x),
      h: Math.abs(p.y - a.y),
    };
  } else {
    rect.value = {
      ...r,
      x: Math.min(Math.max(p.x - drag.offset.x, 0), 1 - r.w),
      y: Math.min(Math.max(p.y - drag.offset.y, 0), 1 - r.h),
    };
  }
}

const loaded = ref(false);
// A click without a drag keeps the whole picture.
function up() {
  drag = null;
  if (!rect.value.w || !rect.value.h) rect.value = { x: 0, y: 0, w: 1, h: 1 };
}

// The crop in the picture's own pixels.
const pixels = computed(() => {
  const i = img.value;
  const { x, y, w, h } = rect.value;
  if (!loaded.value || !i) return { x: 0, y: 0, w: 0, h: 0 };
  const sx = Math.round(x * i.naturalWidth);
  const sy = Math.round(y * i.naturalHeight);
  return {
    x: sx,
    y: sy,
    w: Math.round((x + w) * i.naturalWidth) - sx,
    h: Math.round((y + h) * i.naturalHeight) - sy,
  };
});
const whole = computed(() => rect.value.w === 1 && rect.value.h === 1);
// Set once Crop is clicked: the parent closes this when the file is saved.
const busy = ref(false);

function crop() {
  const i = img.value!;
  const { x, y, w, h } = pixels.value;
  busy.value = true;
  const c = document.createElement("canvas");
  c.width = w;
  c.height = h;
  c.getContext("2d")!.drawImage(i, x, y, w, h, 0, 0, w, h);
  // JPEG and WebP stay so (if the browser can write WebP); the rest become PNG.
  const type = /^data:image\/(jpeg|webp)/.exec(props.url)?.[0].slice(5) ?? "image/png";
  c.toBlob((b) => (b ? emit("done", b) : (busy.value = false)), type, 0.92);
}
</script>

<template>
  <div class="crop">
    <div
      ref="stage"
      class="stage"
      @pointerdown="down"
      @pointermove="move"
      @pointerup="up"
      @pointercancel="up"
    >
      <img ref="img" :src="url" alt="" draggable="false" @load="loaded = true" />
      <div
        class="sel"
        :class="{ whole }"
        :style="{
          left: `${rect.x * 100}%`,
          top: `${rect.y * 100}%`,
          width: `${rect.w * 100}%`,
          height: `${rect.h * 100}%`,
        }"
      >
        <template v-if="!whole">
          <span
            v-for="[r, b] in [
              [false, false],
              [true, false],
              [false, true],
              [true, true],
            ]"
            :key="`${r}${b}`"
            class="handle"
            :class="[r ? 'r' : 'l', b ? 'b' : 't']"
            @pointerdown.stop="corner($event, r, b)"
          />
        </template>
      </div>
    </div>
    <div class="bar">
      <span class="info">
        {{
          whole
            ? "Drag over the picture to choose the part to keep."
            : loaded
              ? `${pixels.w} × ${pixels.h} px`
              : ""
        }}
      </span>
      <button
        type="button"
        class="btn"
        :disabled="whole || busy"
        title="Reset: select the whole picture again"
        @click="rect = { x: 0, y: 0, w: 1, h: 1 }"
      >
        Reset
      </button>
      <button
        type="button"
        class="btn"
        :disabled="busy"
        title="Cancel: leave the picture as it is"
        @click="emit('cancel')"
      >
        Cancel
      </button>
      <button
        type="button"
        class="btn primary"
        :disabled="whole || busy || pixels.w < 1 || pixels.h < 1"
        title="Crop: keep only the selected area"
        @click="crop"
      >
        Crop
      </button>
    </div>
  </div>
</template>

<style scoped>
.crop {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 10px;
  align-self: stretch;
}
.stage {
  position: relative;
  overflow: hidden;
  cursor: crosshair;
  touch-action: none;
  user-select: none;
}
.stage img {
  display: block;
  max-width: 100%;
  max-height: 300px;
}
.sel {
  position: absolute;
  box-shadow: 0 0 0 9999px rgb(0 0 0 / 0.45);
  outline: 1px solid white;
  cursor: move;
}
.sel.whole {
  box-shadow: none;
  outline: 0;
  cursor: crosshair;
}
.handle {
  position: absolute;
  width: 10px;
  height: 10px;
  background: white;
  border: 1px solid var(--accent);
}
.handle.l {
  left: -5px;
}
.handle.r {
  right: -5px;
}
.handle.t {
  top: -5px;
}
.handle.b {
  bottom: -5px;
}
.handle.l.t,
.handle.r.b {
  cursor: nwse-resize;
}
.handle.r.t,
.handle.l.b {
  cursor: nesw-resize;
}
.bar {
  display: flex;
  align-items: center;
  gap: 8px;
  align-self: stretch;
}
.info {
  margin-right: auto;
  font-size: 12px;
  color: var(--muted);
}
</style>
