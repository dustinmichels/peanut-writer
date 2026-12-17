<script setup lang="ts">
import { computed, onBeforeUnmount, shallowRef, useTemplateRef, watch } from "vue";
import type { Theme } from "@bindings/peanut-writer/internal/templates/models";
import {
  adjustmentLimits,
  clampAdjustment,
  dragAdjustment,
  readsAdjustment,
  regionAt,
  regionLabel,
  studioReads,
  type ThemeAdjustment,
  type ThemeRegion,
  type ThemeSelection,
} from "@/lib/theme-inspector";
import { state } from "@/lib/store";

const props = defineProps<{
  page: number;
  width: number;
  height: number;
  scale: number;
  regions: readonly ThemeRegion[];
  theme: Theme;
  selection?: ThemeSelection | null;
  guides: boolean;
}>();
const emit = defineEmits<{
  inspect: [selection: ThemeSelection | null];
  adjustTheme: [adjustment: ThemeAdjustment];
}>();
const overlay = useTemplateRef("overlay");
const hovered = shallowRef<ThemeRegion | null>(null);
const selected = computed(() =>
  props.selection?.page === props.page ? props.selection.region : null,
);
const highlighted = computed(() => hovered.value ?? selected.value);

// An element is drawn as several fragments (a paragraph's lines, split again
// at bold text and footnote marks): all of them on this page are it.
function fragments(region: ThemeRegion | null) {
  if (!region) return [];
  if (!region.line) return [region];
  return props.regions.filter(
    (r) => r.kind === region.kind && r.line === region.line && r.level === region.level,
  );
}
function union(parts: ThemeRegion[]): ThemeRegion {
  const x = Math.min(...parts.map((p) => p.x));
  const y = Math.min(...parts.map((p) => p.y));
  return {
    ...parts[0],
    x,
    y,
    w: Math.max(...parts.map((p) => p.x + p.w)) - x,
    h: Math.max(...parts.map((p) => p.y + p.h)) - y,
  };
}
// Each element once, by its first fragment: what the arrow keys step through.
const elements = computed(() => props.regions.filter((r) => fragments(r)[0] === r));
const selectedParts = computed(() => fragments(selected.value));
const selectedBox = computed(() =>
  selectedParts.value.length ? union(selectedParts.value) : null,
);
const highlightedBox = computed(() =>
  highlighted.value ? union(fragments(highlighted.value)) : null,
);
// The other elements the selected one shares its style with, on this page
// (the selection may be on another): a change shows on them all. Heading
// levels past the theme's last are drawn as it.
const peers = computed(() => {
  const picked = props.selection?.region;
  if (!picked) return [];
  const last = props.theme.headings?.length || Infinity;
  const level = (r: ThemeRegion) => (r.kind === "heading" ? Math.min(r.level, last) : 0);
  return elements.value
    .filter(
      (r) =>
        r.kind === picked.kind && level(r) === level(picked) && !selectedParts.value.includes(r),
    )
    .map((r) => union(fragments(r)));
});
function boxStyle(r: ThemeRegion) {
  return {
    left: `${r.x * props.scale}px`,
    top: `${r.y * props.scale}px`,
    width: `${r.w * props.scale}px`,
    height: `${r.h * props.scale}px`,
  };
}

interface Handle {
  key: ThemeAdjustment["key"];
  label: string;
  value: number;
  level?: number;
  axis: "x" | "y";
  direction: 1 | -1;
  x: number;
  y: number;
  length: number;
  gap?: number;
}
interface Drag {
  handle: Handle;
  initial: number;
  value: number;
  origin: number;
  scale: number;
  pointer: number;
  target: HTMLElement;
  region: ThemeRegion | null;
}
const drag = shallowRef<Drag | null>(null);
// A template that draws itself gets guides only for what it reads.
const reads = computed(() => studioReads(state.custom?.studio));
let moved = false;
function valueFor(key: ThemeAdjustment["key"], value: number) {
  return drag.value?.handle.key === key ? drag.value.value : value;
}
const handles = computed<Handle[]>(() => {
  const result: Handle[] = [];
  const { width, height, theme } = props;
  if (props.guides) {
    const top = valueFor("marginTop", theme.marginTop);
    const bottom = valueFor("marginBottom", theme.marginBottom);
    const left = valueFor("marginLeft", theme.marginLeft);
    const right = valueFor("marginRight", theme.marginRight);
    result.push(
      {
        key: "marginTop",
        label: "Top margin",
        value: top,
        axis: "y",
        direction: 1,
        x: 0,
        y: top * 72,
        length: width,
      },
      {
        key: "marginBottom",
        label: "Bottom margin",
        value: bottom,
        axis: "y",
        direction: -1,
        x: 0,
        y: height - bottom * 72,
        length: width,
      },
      {
        key: "marginLeft",
        label: "Left margin",
        value: left,
        axis: "x",
        direction: 1,
        x: left * 72,
        y: 0,
        length: height,
      },
      {
        key: "marginRight",
        label: "Right margin",
        value: right,
        axis: "x",
        direction: -1,
        x: width - right * 72,
        y: 0,
        length: height,
      },
    );
  }
  const picked = drag.value?.region ?? selected.value;
  if (!picked) return result;
  const region = union(fragments(picked));
  const addSpace = (
    key: ThemeAdjustment["key"],
    label: string,
    value: number,
    above = false,
    level?: number,
  ) => {
    if (!readsAdjustment(reads.value, key)) return;
    value = valueFor(key, value);
    result.push({
      key,
      label,
      value,
      level,
      axis: "y",
      direction: above ? -1 : 1,
      x: region.x,
      y: above ? region.y - value : region.y + region.h + value,
      length: region.w,
      gap: value,
    });
  };
  if (region.kind === "heading" && theme.headings?.length) {
    const level = Math.min(Math.max(region.level, 1), theme.headings.length);
    const heading = theme.headings[level - 1];
    addSpace("spaceAbove", `Heading ${level} space above`, heading.spaceAbove, true, level);
    addSpace("spaceBelow", `Heading ${level} space below`, heading.spaceBelow, false, level);
  } else if (["title", "subtitle", "byline"].includes(region.kind)) {
    // This is the space after the whole title block, not between its lines.
    let bottom = region.y + region.h;
    for (const part of props.regions) {
      if (["title", "subtitle", "byline"].includes(part.kind))
        bottom = Math.max(bottom, part.y + part.h);
    }
    if (readsAdjustment(reads.value, "titleSpaceBelow")) {
      addSpace("titleSpaceBelow", "Title block space below", theme.titleSpaceBelow);
      result[result.length - 1].y = bottom + valueFor("titleSpaceBelow", theme.titleSpaceBelow);
    }
  } else if (region.kind === "text") {
    addSpace("paragraphSpacing", "Paragraph space below", theme.paragraphSpacing);
  }
  return result;
});

function pointRegion(event: MouseEvent) {
  const box = overlay.value!.getBoundingClientRect();
  return regionAt(
    props.regions,
    ((event.clientX - box.left) * props.width) / box.width,
    ((event.clientY - box.top) * props.height) / box.height,
  );
}
function hover(event: PointerEvent) {
  if (!drag.value && event.target === overlay.value) hovered.value = pointRegion(event);
}
function inspect(event: MouseEvent) {
  if (event.target !== overlay.value) return;
  const region = pointRegion(event);
  emit("inspect", region ? { page: props.page, region } : null);
  overlay.value?.focus({ preventScroll: true });
}
function browse(event: KeyboardEvent) {
  if (event.target !== overlay.value) return;
  if (event.key === "Escape") {
    event.preventDefault();
    hovered.value = null;
    emit("inspect", null);
    return;
  }
  const keys = ["ArrowDown", "ArrowRight", "ArrowUp", "ArrowLeft", "Home", "End", "Enter", " "];
  const count = elements.value.length;
  if (!keys.includes(event.key) || !count) return;
  event.preventDefault();
  const current = elements.value.indexOf(selectedParts.value[0]);
  let index = current;
  if (event.key === "Home") index = 0;
  else if (event.key === "End") index = count - 1;
  else if (event.key.startsWith("Arrow")) {
    const step = event.key === "ArrowUp" || event.key === "ArrowLeft" ? -1 : 1;
    index = current < 0 ? (step < 0 ? count - 1 : 0) : (current + step + count) % count;
  } else if (index < 0) index = 0;
  hovered.value = null;
  emit("inspect", { page: props.page, region: elements.value[index] });
}
function start(event: PointerEvent, handle: Handle) {
  if (event.button !== 0 || drag.value) return;
  const target = event.currentTarget as HTMLElement;
  target.focus({ preventScroll: true });
  target.setPointerCapture(event.pointerId);
  hovered.value = null;
  moved = false;
  drag.value = {
    handle: { ...handle },
    initial: handle.value,
    value: handle.value,
    origin: handle.axis === "x" ? event.clientX : event.clientY,
    scale: overlay.value!.getBoundingClientRect().width / props.width,
    pointer: event.pointerId,
    target,
    region: selected.value,
  };
  emit("adjustTheme", {
    key: handle.key,
    level: handle.level,
    value: handle.value,
    phase: "start",
  });
}
function move(event: PointerEvent) {
  const active = drag.value;
  if (!active || active.pointer !== event.pointerId) return;
  const position = active.handle.axis === "x" ? event.clientX : event.clientY;
  const value = dragAdjustment(
    active.handle.key,
    active.initial,
    (position - active.origin) * active.handle.direction,
    active.scale,
  );
  if (value === active.value) return;
  moved = true;
  drag.value = { ...active, value };
  emit("adjustTheme", { key: active.handle.key, level: active.handle.level, value, phase: "move" });
}
function finish(cancelled: boolean) {
  const active = drag.value;
  if (!active) return;
  drag.value = null;
  emit("adjustTheme", {
    key: active.handle.key,
    level: active.handle.level,
    value: cancelled ? active.initial : active.value,
    phase: cancelled ? "cancel" : "end",
  });
  if (active.target.hasPointerCapture(active.pointer))
    active.target.releasePointerCapture(active.pointer);
}
// A guide's grab area overlaps the text beside it: a click that didn't drag
// it inspects what's under it (event.detail is 0 for a keyboard click).
function clickThrough(event: MouseEvent) {
  if (moved || event.detail === 0) return;
  const region = pointRegion(event);
  if (region) emit("inspect", { page: props.page, region });
}
function handleKey(event: KeyboardEvent, handle: Handle) {
  if (event.key === "Escape") {
    event.preventDefault();
    if (drag.value) finish(true);
    else emit("inspect", null);
    return;
  }
  if (drag.value) return;
  const { min, max, step } = adjustmentLimits(handle.key);
  let value: number;
  if (event.key === "Home") value = min;
  else if (event.key === "End") value = max;
  else if (["ArrowUp", "ArrowRight", "ArrowDown", "ArrowLeft"].includes(event.key)) {
    value = handle.value + (event.key === "ArrowUp" || event.key === "ArrowRight" ? step : -step);
  } else return;
  event.preventDefault();
  value = clampAdjustment(handle.key, value);
  if (value !== handle.value) emit("adjustTheme", { key: handle.key, level: handle.level, value });
}
function measure(handle: Handle) {
  return `${handle.value}${adjustmentLimits(handle.key).unit === "in" ? "″" : " pt"}`;
}
function handleStyle(handle: Handle) {
  return {
    left: `${handle.x * props.scale}px`,
    top: `${handle.y * props.scale}px`,
    [handle.axis === "x" ? "height" : "width"]: `${handle.length * props.scale}px`,
  };
}
watch(
  () => props.regions,
  () => {
    hovered.value = null;
  },
);
watch(
  () => props.guides,
  () => {
    if (drag.value?.handle.key.startsWith("margin")) finish(true);
  },
);
onBeforeUnmount(() => finish(true));
</script>

<template>
  <div
    ref="overlay"
    class="theme-overlay"
    role="group"
    tabindex="0"
    :aria-label="`Inspect page ${page + 1}. Arrow keys select elements; Tab moves to spacing controls. Escape clears selection.`"
    @pointermove="hover"
    @pointerleave="hovered = null"
    @click.stop="inspect"
    @keydown="browse"
  >
    <div v-for="(peer, i) in peers" :key="i" class="region peer" :style="boxStyle(peer)" />
    <div v-if="selectedBox" class="region selected" :style="boxStyle(selectedBox)" />
    <div
      v-if="highlightedBox"
      class="region"
      :class="{ hovering: hovered && !selectedParts.includes(hovered) }"
      :style="boxStyle(highlightedBox)"
    >
      <span class="region-label" :class="{ inside: highlightedBox.y * scale < 25 }">{{
        regionLabel(highlightedBox)
      }}</span>
    </div>
    <template v-for="handle in handles" :key="handle.key">
      <div
        v-if="handle.gap"
        class="space-guide"
        :style="{
          left: `${handle.x * scale}px`,
          width: `${handle.length * scale}px`,
          top: `${(handle.direction === -1 ? handle.y : handle.y - handle.gap) * scale}px`,
          height: `${handle.gap * scale}px`,
        }"
      />
      <button
        type="button"
        class="handle"
        :class="{
          vertical: handle.axis === 'x',
          horizontal: handle.axis === 'y',
          spacing: handle.gap !== undefined,
          trailing: handle.key === 'marginRight' || handle.key === 'marginBottom',
          dragging: drag?.handle.key === handle.key,
        }"
        :style="handleStyle(handle)"
        role="slider"
        :aria-label="handle.label"
        aria-description="Applies throughout the document. Drag or use arrow keys. Escape cancels a drag."
        :aria-valuemin="adjustmentLimits(handle.key).min"
        :aria-valuemax="adjustmentLimits(handle.key).max"
        :aria-valuenow="handle.value"
        :aria-valuetext="`${handle.value} ${adjustmentLimits(handle.key).unit === 'in' ? 'inches' : 'points'}`"
        :aria-orientation="handle.axis === 'x' ? 'horizontal' : 'vertical'"
        :title="`${handle.label}: ${measure(handle)}. Drag or use arrow keys; Escape cancels a drag.`"
        @pointerdown.stop.prevent="start($event, handle)"
        @pointermove.stop="move"
        @pointerup.stop="finish(false)"
        @pointercancel.stop="finish(true)"
        @lostpointercapture="finish(true)"
        @click.stop="clickThrough"
        @keydown.stop="handleKey($event, handle)"
      >
        <span class="grip" />
        <span class="measurement">{{ handle.label }} {{ measure(handle) }}</span>
      </button>
    </template>
    <span class="keyboard-hint">Arrow keys: select · Tab: adjust spacing</span>
  </div>
</template>

<style scoped>
.theme-overlay {
  position: absolute;
  inset: 0;
  cursor: crosshair;
  outline: none;
  color: var(--focus);
}
.theme-overlay:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 4px;
}
.region,
.space-guide {
  position: absolute;
  pointer-events: none;
}
.region {
  outline: 1px solid var(--focus);
}
.region.peer {
  outline-color: color-mix(in srgb, var(--focus) 35%, transparent);
  background: color-mix(in srgb, var(--focus) 4%, transparent);
}
.region.selected {
  outline-width: 2px;
  background: color-mix(in srgb, var(--focus) 5%, transparent);
}
.region.hovering {
  outline-style: dashed;
  background: color-mix(in srgb, var(--focus) 8%, transparent);
}
.region-label,
.measurement,
.keyboard-hint {
  position: absolute;
  padding: 3px 6px;
  border-radius: 3px;
  background: var(--surface);
  color: var(--ink);
  border: 1px solid var(--focus);
  font: 11px / 1.3 var(--ui);
  white-space: nowrap;
  pointer-events: none;
}
.region-label {
  bottom: 100%;
  left: -1px;
  margin-bottom: 3px;
}
.region-label.inside {
  bottom: auto;
  top: 0;
}
.space-guide {
  background: color-mix(in srgb, var(--focus) 10%, transparent);
  border-inline: 1px dashed var(--focus);
}
.handle {
  position: absolute;
  display: block;
  padding: 0;
  margin: 0;
  border: 0;
  border-radius: 0;
  background: transparent;
  color: var(--focus);
  touch-action: none;
  z-index: 2;
}
.handle::before {
  content: "";
  position: absolute;
  opacity: 0.55;
}
.handle.horizontal {
  height: 16px;
  transform: translateY(-50%);
  cursor: ns-resize;
}
.handle.horizontal::before {
  left: 0;
  right: 0;
  top: 50%;
  border-top: 1px dashed currentColor;
}
.handle.vertical {
  width: 16px;
  transform: translateX(-50%);
  cursor: ew-resize;
}
.handle.vertical::before {
  top: 0;
  bottom: 0;
  left: 50%;
  border-left: 1px dashed currentColor;
}
.grip {
  position: absolute;
  border: 1px solid var(--focus);
  border-radius: 2px;
  background: var(--surface);
}
.horizontal .grip {
  width: 26px;
  height: 6px;
  left: 50%;
  top: 50%;
  transform: translate(-50%, -50%);
}
.vertical .grip {
  width: 6px;
  height: 26px;
  left: 50%;
  top: 50%;
  transform: translate(-50%, -50%);
}
.spacing .grip {
  left: auto;
  right: 0;
  transform: translateY(-50%);
}
.handle:hover .grip,
.handle:focus-visible .grip,
.handle.dragging .grip {
  background: var(--focus);
}
.handle:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 2px;
}
.handle:hover::before,
.handle:focus-visible::before,
.handle.dragging::before {
  opacity: 1;
  border-style: solid;
}
.measurement {
  display: none;
  left: 50%;
  top: 50%;
  transform: translate(8px, 10px);
}
.vertical .measurement {
  transform: translate(12px, -50%);
}
.vertical.trailing .measurement {
  left: auto;
  right: 50%;
  transform: translate(-12px, -50%);
}
.horizontal.trailing .measurement {
  transform: translate(8px, calc(-100% - 10px));
}
.spacing .measurement {
  left: auto;
  right: 0;
  transform: translateY(10px);
}
.handle:hover,
.handle:focus-visible,
.handle.dragging {
  z-index: 3;
}
.handle:hover .measurement,
.handle:focus-visible .measurement,
.handle.dragging .measurement {
  display: block;
}
.keyboard-hint {
  display: none;
  bottom: 4px;
  left: 50%;
  transform: translateX(-50%);
}
.theme-overlay:focus-visible .keyboard-hint {
  display: block;
}
</style>
