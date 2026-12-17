<script setup lang="ts">
import { computed, nextTick, onMounted, ref, useTemplateRef, watch } from "vue";
import { Search } from "lucide-vue-next";
import { type Command, commands, matches } from "@/lib/commands";
import { state } from "@/lib/store";

const props = defineProps<{ query?: string }>();
const emit = defineEmits<{ close: []; jump: [line: number] }>();

const query = ref(props.query ?? "");
const selected = ref(0);
const input = useTemplateRef("input");
const list = useTemplateRef("list");
onMounted(() => input.value?.focus());

// One "Goto" command per top-level heading; jumping needs the app's scroll sync, so it goes up as an event.
function gotos(): Command[] {
  const top = Math.min(...state.outline.map((h) => h.level));
  return state.outline
    .filter((h) => h.level === top)
    .map((h) => ({
      id: `goto:${h.line}`,
      group: "Goto",
      label: h.text,
      run: () => emit("jump", h.line),
    }));
}

const shown = computed(() =>
  [...commands(), ...gotos()].filter((c) => matches(c, query.value)),
);
watch(query, () => (selected.value = 0));

function enabled(c: Command) {
  return c.enabled?.() ?? true;
}

// run closes the palette first, so a command may open a dialog of its own.
function run(c: Command | undefined) {
  if (!c || !enabled(c)) return;
  emit("close");
  c.run();
}

function move(by: number) {
  const n = shown.value.length;
  if (!n) return;
  selected.value = (selected.value + by + n) % n;
  nextTick(() => list.value?.children[selected.value]?.scrollIntoView({ block: "nearest" }));
}

// WebKit sends a resting pointer a mouse move when the list scrolls under it:
// only a real move selects the command there.
let pointer = "";
function hover(e: MouseEvent, i: number) {
  const at = `${e.screenX},${e.screenY}`;
  if (at !== pointer) selected.value = i;
  pointer = at;
}

function key(e: KeyboardEvent) {
  switch (e.key) {
    case "ArrowDown":
      move(1);
      break;
    case "ArrowUp":
      move(-1);
      break;
    case "Enter":
      run(shown.value[selected.value]);
      break;
    case "Escape":
      emit("close");
      break;
    default:
      return;
  }
  e.preventDefault();
}
</script>

<template>
  <div class="scrim" @mousedown.self="emit('close')">
    <div class="palette" role="dialog" aria-label="Commands">
      <label class="search">
        <Search :size="15" />
        <input
          ref="input"
          v-model="query"
          placeholder="Type a command"
          spellcheck="false"
          @keydown="key"
        />
      </label>
      <ul ref="list" role="listbox">
        <li
          v-for="(c, i) in shown"
          :key="c.id"
          role="option"
          :aria-selected="i === selected"
          :class="{ on: i === selected, off: !enabled(c) }"
          @mousemove="hover($event, i)"
          @mousedown.prevent
          @click="run(c)"
        >
          <span class="group">{{ c.group }}</span>
          <span class="label">{{ c.label }}</span>
          <kbd v-if="c.shortcut">{{ c.shortcut }}</kbd>
        </li>
        <li v-if="!shown.length" class="none">No matching commands</li>
      </ul>
    </div>
  </div>
</template>

<style scoped>
.scrim {
  position: fixed;
  inset: 0;
  z-index: 80;
  display: flex;
  justify-content: center;
  align-items: flex-start;
  padding-top: 12vh;
  background: var(--overlay);
  backdrop-filter: blur(2px);
  animation: fade 0.12s ease-out;
}
.palette {
  width: min(560px, calc(100vw - 40px));
  max-height: 60vh;
  display: flex;
  flex-direction: column;
  border-radius: 14px;
  background: var(--surface);
  border: 1px solid var(--border);
  box-shadow: 0 30px 70px -20px rgba(80, 40, 10, 0.45);
  overflow: hidden;
}
.search {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 0 14px;
  color: var(--muted);
  border-bottom: 1px solid var(--border);
}
input {
  flex: 1;
  height: 44px;
  border: 0;
  outline: 0;
  background: transparent;
  font-size: 15px;
  color: var(--ink);
}
ul {
  margin: 0;
  padding: 6px;
  list-style: none;
  overflow: auto;
}
li {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 7px 10px;
  border-radius: 8px;
}
li.on {
  background: var(--active);
}
li.off {
  opacity: 0.45;
}
.group {
  width: 64px;
  flex: none;
  color: var(--muted);
  font-size: 12px;
}
.label {
  flex: 1;
}
kbd {
  font-family: var(--ui);
  font-size: 12px;
  color: var(--muted);
}
.none {
  color: var(--muted);
}
@keyframes fade {
  from {
    opacity: 0;
  }
}
</style>
