<script setup lang="ts">
// The app's tooltip: any element with a title shows it here instead of the
// system's. A title reads "Name (⇧⌘X)" or "Name: what it does (⇧⌘X)"; the name
// is set bold, the rest below it, and the shortcut as keys.
import { computed, nextTick, onBeforeUnmount, onMounted, ref, useTemplateRef } from "vue";

const box = useTemplateRef("box");
const text = ref("");
const shown = ref(false);
const below = ref(true);
const pos = ref({ x: 0, y: 0, arrow: 0 });

const parts = computed(() => {
  let t = text.value.trim();
  let keys: string[] = [];
  // A trailing "(⌘B)", "(⇧⌘O)" or "(Esc)" is the shortcut; "(...)" with words stays text.
  const m = /\s*\(([⌃⌥⇧⌘]*)(Esc|Space|[↩⇥⌫←→↑↓]|[^\s()]{1,2})\)$/u.exec(t);
  if (m && (m[1] || /^(Esc|Space|[↩⇥⌫←→↑↓])$/u.test(m[2]))) {
    keys = [...m[1], m[2]];
    t = t.slice(0, m.index);
  }
  const i = t.indexOf(": ");
  return i > 0 && i < 40
    ? { name: t.slice(0, i), more: t.slice(i + 2), keys }
    : { name: t, more: "", keys };
});

let target: HTMLElement | null = null;
let timer = 0;
let warmUntil = 0; // moving straight from one tooltip to the next shows it at once

// take moves an element's title to data-tip, so the system shows no tooltip of
// its own; Vue setting the title again is picked up on the next hover.
function take(el: HTMLElement) {
  const t = el.getAttribute("title");
  if (t !== null) {
    el.dataset.tip = t;
    el.removeAttribute("title");
  }
  return el.dataset.tip ?? "";
}

function over(e: MouseEvent) {
  const el = (e.target as Element | null)?.closest<HTMLElement>("[title], [data-tip]");
  if (el === target) return;
  hide();
  if (!el) return;
  const t = take(el);
  if (!t) return;
  target = el;
  timer = window.setTimeout(() => show(el, t), performance.now() < warmUntil ? 0 : 450);
}

async function show(el: HTMLElement, t: string) {
  if (!el.isConnected) return;
  text.value = t;
  shown.value = true;
  await nextTick();
  const b = box.value;
  if (!b || target !== el) return;
  const r = el.getBoundingClientRect();
  const w = b.offsetWidth;
  const h = b.offsetHeight;
  const gap = 8;
  below.value = r.bottom + gap + h <= innerHeight - 4 || r.top - gap - h < 4;
  const cx = r.left + r.width / 2;
  const x = Math.min(Math.max(cx - w / 2, 6), innerWidth - w - 6);
  const y = below.value ? r.bottom + gap : r.top - gap - h;
  pos.value = { x, y, arrow: Math.min(Math.max(cx - x, 10), w - 10) };
}

function hide() {
  clearTimeout(timer);
  if (shown.value) warmUntil = performance.now() + 400;
  shown.value = false;
  target = null;
}

function out(e: MouseEvent) {
  if (!e.relatedTarget) hide(); // left the window
}

onMounted(() => {
  document.addEventListener("mouseover", over);
  document.addEventListener("mouseout", out);
  document.addEventListener("mousedown", hide, true);
  document.addEventListener("keydown", hide, true);
  document.addEventListener("wheel", hide, { capture: true, passive: true });
  window.addEventListener("blur", hide);
});
onBeforeUnmount(() => {
  document.removeEventListener("mouseover", over);
  document.removeEventListener("mouseout", out);
  document.removeEventListener("mousedown", hide, true);
  document.removeEventListener("keydown", hide, true);
  document.removeEventListener("wheel", hide, true);
  window.removeEventListener("blur", hide);
});
</script>

<template>
  <Teleport to="body">
    <Transition name="tip">
      <div
        v-if="shown"
        ref="box"
        class="tip"
        :class="below ? 'below' : 'above'"
        role="tooltip"
        :style="{
          left: `${pos.x}px`,
          top: `${pos.y}px`,
          '--arrow': `${pos.arrow}px`,
        }"
      >
        <div class="head">
          <span class="name">{{ parts.name }}</span>
          <span v-if="parts.keys.length" class="keys">
            <kbd v-for="(k, i) in parts.keys" :key="i">{{ k }}</kbd>
          </span>
        </div>
        <div v-if="parts.more" class="more">{{ parts.more }}</div>
      </div>
    </Transition>
  </Teleport>
</template>

<style scoped>
.tip {
  position: fixed;
  z-index: 10000;
  max-width: 280px;
  padding: 6px 9px 7px;
  border-radius: 8px;
  background: linear-gradient(180deg, #3a2c20, #2b2118);
  color: #f6e9d2;
  box-shadow:
    0 8px 24px -6px rgba(43, 33, 24, 0.45),
    0 1px 0 rgba(255, 255, 255, 0.06) inset;
  font: 12px/1.35 var(--ui);
  pointer-events: none;
  transform-origin: var(--arrow) top;
}
.tip.above {
  transform-origin: var(--arrow) bottom;
}
/* The arrow: a small rotated square at the edge facing the element. */
.tip::before {
  content: "";
  position: absolute;
  left: calc(var(--arrow) - 4px);
  width: 8px;
  height: 8px;
  background: #3a2c20;
  transform: rotate(45deg);
  border-radius: 1.5px;
}
.tip.below::before {
  top: -3.5px;
}
.tip.above::before {
  bottom: -3.5px;
  background: #2b2118;
}
.head {
  display: flex;
  align-items: center;
  gap: 10px;
  justify-content: space-between;
}
.name {
  font-weight: 600;
  letter-spacing: 0.01em;
}
.keys {
  display: inline-flex;
  gap: 2px;
  flex: none;
}
kbd {
  min-width: 17px;
  height: 17px;
  padding: 0 4px;
  border-radius: 4px;
  background: rgba(246, 233, 210, 0.12);
  box-shadow:
    0 1px 0 rgba(0, 0, 0, 0.35),
    0 0 0 0.5px rgba(246, 233, 210, 0.18) inset;
  color: var(--shell);
  font: 600 11px/17px var(--ui);
  text-align: center;
}
.more {
  margin-top: 2px;
  color: rgba(246, 233, 210, 0.72);
}
.tip-enter-active {
  transition:
    opacity 0.12s ease-out,
    transform 0.14s cubic-bezier(0.2, 0.9, 0.3, 1.2);
}
.tip-leave-active {
  transition: opacity 0.08s ease-in;
}
.tip-enter-from {
  opacity: 0;
  transform: translateY(-3px) scale(0.96);
}
.tip.above.tip-enter-from {
  transform: translateY(3px) scale(0.96);
}
.tip-leave-to {
  opacity: 0;
}
@media (prefers-reduced-motion: reduce) {
  .tip-enter-active {
    transition: opacity 0.1s;
  }
  .tip-enter-from,
  .tip.above.tip-enter-from {
    transform: none;
  }
}
</style>
