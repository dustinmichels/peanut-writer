<script setup lang="ts">
// A little handheld for bossing Peanut around: pick a trick on the screen and
// press the action key (↑ ↓ and Enter work too). It floats over the window and
// can be dragged by its case; Esc or × puts it away.
import { nextTick, onMounted, ref, useTemplateRef } from "vue";
import { ChevronDown, ChevronUp, CornerDownLeft } from "lucide-vue-next";

export interface Trick {
  label: string;
  run: () => unknown;
}

const props = defineProps<{
  tricks: Trick[];
  doing: string;
  next: string;
  // When the trick under way started (performance.now()) and how long it takes.
  span: { at: number; ms: number } | null;
}>();
const emit = defineEmits<{ order: [Trick]; close: [] }>();
const now = () => performance.now();

const root = useTemplateRef("root");
const list = useTemplateRef("list");
const selected = ref(0);
onMounted(() => {
  root.value?.focus();
  edges();
});

// Whether the list runs on past its top or bottom, for the arrows hinting so.
const more = ref({ up: false, down: false });
function edges() {
  const l = list.value!;
  more.value = { up: l.scrollTop > 0, down: l.scrollTop + l.clientHeight < l.scrollHeight - 1 };
}

// The wheel moves the selection a line per notch; a trackpad's small deltas
// add up to one.
let wheeled = 0;
function wheel(e: WheelEvent) {
  wheeled += e.deltaY;
  if (Math.abs(wheeled) < 30) return;
  move(Math.sign(wheeled));
  wheeled = 0;
}

function move(by: number) {
  const n = props.tricks.length;
  selected.value = (selected.value + by + n) % n;
  nextTick(() => list.value?.children[selected.value]?.scrollIntoView({ block: "nearest" }));
}

function a() {
  emit("order", props.tricks[selected.value]);
  // Blink the chosen line white twice.
  list.value?.children[selected.value]?.animate(
    [{ background: "#fff", color: "var(--lcd-ink)" }, {}],
    { duration: 140, iterations: 2, easing: "steps(1, end)" },
  );
}

// The key held on the keyboard, so its button on the case looks pressed too.
const KEYS: Record<string, string> = { ArrowUp: "up", ArrowDown: "down", Enter: "go" };
const pressed = ref<string | null>(null);

function key(e: KeyboardEvent) {
  if (e.metaKey || e.ctrlKey || e.altKey) return;
  pressed.value = KEYS[e.key] ?? null;
  switch (e.key) {
    case "ArrowUp":
      move(-1);
      break;
    case "ArrowDown":
      move(1);
      break;
    case "Enter":
      a();
      break;
    case "Escape":
      emit("close");
      break;
    default:
      return;
  }
  e.preventDefault();
  e.stopPropagation();
}

// Where its top left corner is, once dragged; until then it sits bottom right.
const pos = ref<{ x: number; y: number } | null>(null);

// Mousedown is prevented so buttons never take the focus (keys go to the case
// itself); a press anywhere focuses the case, and one on the case itself drags.
function press(e: PointerEvent) {
  root.value!.focus();
  if ((e.target as HTMLElement).closest("button, li")) return;
  const el = root.value!;
  const r = el.getBoundingClientRect();
  const dx = e.clientX - r.left;
  const dy = e.clientY - r.top;
  el.setPointerCapture(e.pointerId);
  const drag = (m: PointerEvent) => {
    pos.value = {
      x: Math.min(window.innerWidth - r.width, Math.max(0, m.clientX - dx)),
      y: Math.min(window.innerHeight - r.height, Math.max(0, m.clientY - dy)),
    };
  };
  el.addEventListener("pointermove", drag);
  el.addEventListener("pointerup", () => el.removeEventListener("pointermove", drag), {
    once: true,
  });
}
</script>

<template>
  <Teleport to="body">
    <div
      ref="root"
      class="pad"
      role="dialog"
      aria-label="Peanut controller"
      tabindex="-1"
      :style="pos ? { left: `${pos.x}px`, top: `${pos.y}px`, right: 'auto', bottom: 'auto' } : {}"
      @keydown="key"
      @keyup="pressed = null"
      @blur="pressed = null"
      @pointerdown="press"
      @mousedown.prevent
    >
      <header>
        <span class="grip" aria-hidden="true" />
        <span class="name">Peanut</span>
        <button class="close" title="Put away (Esc)" aria-label="Close" @click="emit('close')">
          ×
        </button>
      </header>
      <div class="screen" aria-live="polite">
        <div class="status">
          <span class="dot" :class="{ on: doing }" />
          <span class="doing">{{ doing || "Ready" }}</span>
          <span v-if="next" class="next">then {{ next }}</span>
        </div>
        <div class="time">
          <!-- Opened mid-trick, it starts part way down. -->
          <div
            v-if="span"
            :key="span.at"
            class="left"
            :style="{
              animationDuration: `${span.ms}ms`,
              animationDelay: `${span.at - now()}ms`,
            }"
          />
        </div>
        <div class="list">
          <span v-if="more.up" class="more up" aria-hidden="true">▲</span>
          <ul ref="list" role="listbox" aria-label="Tricks" @scroll="edges" @wheel.prevent="wheel">
            <li
              v-for="(t, i) in tricks"
              :key="t.label"
              role="option"
              :aria-selected="i === selected"
              :class="{ on: i === selected }"
              @click="
                selected = i;
                a();
              "
            >
              {{ t.label }}
            </li>
          </ul>
          <span v-if="more.down" class="more down" aria-hidden="true">▼</span>
        </div>
      </div>
      <div class="controls">
        <div class="arrows">
          <button
            title="Previous trick (↑)"
            aria-label="Previous trick"
            :class="{ pressed: pressed === 'up' }"
            @click="move(-1)"
          >
            <ChevronUp :size="14" />
          </button>
          <button
            title="Next trick (↓)"
            aria-label="Next trick"
            :class="{ pressed: pressed === 'down' }"
            @click="move(1)"
          >
            <ChevronDown :size="14" />
          </button>
        </div>
        <button
          class="go"
          :class="{ pressed: pressed === 'go' }"
          title="Do the trick (Enter)"
          aria-label="Do the trick"
          @click="a"
        >
          <CornerDownLeft :size="18" :stroke-width="2.5" />
        </button>
      </div>
    </div>
  </Teleport>
</template>

<style scoped>
/* A handheld with a nod to the Game Boy: green screen over a few chunky keys,
   and the rounder bottom-right corner. The case follows the
   app's theme; the screen stays green. */
.pad {
  --lcd: #c2d19a;
  --lcd-ink: #2a3d1c;
  --lcd-dim: #5f7a43;
  position: fixed;
  right: 28px;
  bottom: 44px;
  z-index: 75; /* over Peanut (70), under modal scrims (80) */
  width: 184px;
  padding: 6px 12px 14px;
  background: var(--surface);
  border: 1px solid var(--border-strong);
  border-radius: 14px 14px 34px 14px;
  box-shadow: 0 18px 40px -16px rgba(60, 35, 15, 0.45);
  color: var(--muted);
  user-select: none;
  cursor: grab;
  outline: none;
  animation: pop 0.2s cubic-bezier(0.34, 1.56, 0.64, 1);
}
.pad:active {
  cursor: grabbing;
}
button {
  all: unset;
  cursor: pointer;
}
header {
  display: flex;
  align-items: center;
  gap: 6px;
  height: 20px;
  margin-bottom: 4px;
}
.grip {
  width: 10px;
  height: 6px;
  background: radial-gradient(circle, var(--marks) 1px, transparent 1.2px) 0 0 / 3.33px 3px;
}
.name {
  flex: 1;
  font-family: var(--rounded);
  font-size: 11px;
  font-weight: 700;
  letter-spacing: 0.04em;
}
.close {
  width: 16px;
  text-align: center;
  font-size: 15px;
  line-height: 1;
  border-radius: 4px;
}
.close:hover {
  color: var(--ink);
  background: var(--hover);
}
.screen {
  height: 104px;
  display: flex;
  flex-direction: column;
  padding: 6px 4px 4px;
  background: var(--lcd);
  border-radius: 6px 6px 16px 6px;
  box-shadow: inset 0 1px 3px rgba(0, 0, 0, 0.18);
  font-family: ui-monospace, Menlo, monospace;
  font-size: 11px;
  line-height: 1.55;
  color: var(--lcd-ink);
  cursor: default;
}
.status {
  display: flex;
  align-items: center;
  gap: 5px;
  padding: 0 4px 3px;
  font-size: 10px;
  white-space: nowrap;
  overflow: hidden;
}
.dot {
  flex: none;
  width: 5px;
  height: 5px;
  border-radius: 50%;
  background: var(--lcd-dim);
  opacity: 0.4;
}
.dot.on {
  opacity: 1;
  animation: blink 1s steps(2) infinite;
}
.doing {
  font-weight: 700;
}
/* The countdown runs out along the rule under the status line. */
.time {
  height: 2px;
  margin: 0 4px 2px;
  background: rgba(42, 61, 28, 0.25);
}
.left {
  height: 100%;
  background: var(--lcd-ink);
  transform-origin: left;
  animation: drain linear forwards;
}
@keyframes drain {
  from {
    transform: scaleX(1);
  }
  to {
    transform: scaleX(0);
  }
}
.next {
  overflow: hidden;
  text-overflow: ellipsis;
  color: var(--lcd-dim);
}
.list {
  position: relative;
  flex: 1;
  min-height: 0;
  display: flex;
}
.more {
  position: absolute;
  right: 3px;
  font-size: 7px;
  line-height: 1;
  color: var(--lcd-dim);
  pointer-events: none;
  animation: blink 1s steps(2) infinite;
}
.more.up {
  top: 1px;
}
.more.down {
  bottom: 1px;
}
ul {
  flex: 1;
  margin: 0;
  padding: 0;
  list-style: none;
  overflow-y: auto;
  scrollbar-width: none;
}
li {
  padding: 0 4px;
  border-radius: 3px;
  cursor: pointer;
}
li.on {
  background: var(--lcd-ink);
  color: var(--lcd);
}
.controls {
  display: flex;
  gap: 8px;
  margin-top: 12px;
}
.arrows {
  display: flex;
  flex-direction: column;
  gap: 4px;
}
.controls button {
  display: grid;
  place-items: center;
  border-radius: 8px;
  transition: transform 0.06s;
}
.arrows button {
  width: 34px;
  height: 24px;
  background: var(--panel);
  border: 1px solid var(--border-strong);
  box-shadow: inset 0 -2px 0 var(--border-strong);
  color: var(--ink);
}
.arrows button:hover {
  background: var(--hover);
}
.go {
  flex: 1;
  height: 52px;
  border-radius: 8px 8px 22px 8px;
  background: var(--accent);
  box-shadow: inset 0 -3px 0 rgba(0, 0, 0, 0.18);
  color: var(--surface);
}
.go:hover {
  filter: brightness(1.08);
}
.controls button:active,
.controls button.pressed {
  transform: translateY(2px);
  box-shadow: none;
  filter: brightness(0.92);
}
@keyframes pop {
  from {
    transform: scale(0.9) translateY(8px);
    opacity: 0;
  }
}
@keyframes blink {
  to {
    visibility: hidden;
  }
}
@media (prefers-reduced-motion: reduce) {
  .pad,
  .dot.on,
  .more {
    animation: none;
  }
}
</style>
