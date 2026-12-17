<script setup lang="ts">
import { computed, onMounted, useTemplateRef } from "vue";
import { FileText, X } from "lucide-vue-next";
import type { RecentFile } from "@bindings/peanut-writer/models";
import { forgetRecent } from "@/lib/actions";

// The recent documents, the first one focused; × takes one off the list.
// Shows those whose name or folder contains filter, the first limit of them.
const files = defineModel<RecentFile[]>({ required: true });
const props = defineProps<{ limit?: number; filter?: string }>();
const emit = defineEmits<{ open: [path: string] }>();
const list = useTemplateRef("list");

const shown = computed(() => {
  const q = props.filter?.trim().toLowerCase();
  const fs = q
    ? files.value.filter((f) => `${f.name} ${f.folder}`.toLowerCase().includes(q))
    : files.value;
  return fs.slice(0, props.limit);
});
defineExpose({ shown, focus: () => list.value?.querySelector("button")?.focus() });

onMounted(() => list.value?.querySelector("button")?.focus());

function forget(path: string) {
  files.value = files.value.filter((f) => f.path !== path);
  forgetRecent(path);
}

// move focuses the next or previous document with ↓ / ↑, wrapping around.
function move(e: KeyboardEvent) {
  const by = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0;
  if (!by || !list.value) return;
  e.preventDefault();
  const items = [...list.value.querySelectorAll<HTMLButtonElement>(".open")];
  const at = items.findIndex((b) => b.parentElement?.contains(document.activeElement));
  const next = at < 0 ? (by > 0 ? 0 : items.length - 1) : (at + by + items.length) % items.length;
  items[next]?.focus();
}

// hover moves focus to the row under the pointer, so mouse and keys share one selection.
// pointermove, not mouseenter: rows scrolling under a still pointer must not steal focus.
function hover(e: PointerEvent) {
  const li = e.currentTarget as HTMLElement;
  if (!li.contains(document.activeElement))
    li.querySelector<HTMLElement>(".open")?.focus({ preventScroll: true });
}
</script>

<template>
  <!-- No title on the rows: the full path showed as one long bold line spilling out of the tooltip. -->
  <ul ref="list" @keydown="move">
    <li v-for="f in shown" :key="f.path" @pointermove="hover">
      <button type="button" class="open" @click="emit('open', f.path)">
        <FileText :size="18" />
        <span>
          <b>{{ f.name }}</b>
          <small>{{ f.folder }}</small>
        </span>
      </button>
      <button
        type="button"
        class="forget"
        :title="`Remove: take ${f.name} off this list`"
        :aria-label="`Remove ${f.name} from this list`"
        @click="forget(f.path)"
      >
        <X :size="16" />
      </button>
    </li>
  </ul>
</template>

<style scoped>
ul {
  display: flex;
  flex-direction: column;
  gap: 2px;
  margin: 0;
  padding: 0;
  list-style: none;
}
li {
  position: relative;
}
.open {
  display: flex;
  align-items: center;
  gap: 12px;
  width: 100%;
  padding: 8px 40px 8px 10px;
  border: 0;
  border-radius: 10px;
  background: transparent;
  color: var(--muted);
  text-align: left;
}
.open:focus,
li:has(.forget:focus) .open {
  background: var(--hover);
  outline: none;
}
.forget {
  position: absolute;
  top: 50%;
  right: 8px;
  display: grid;
  place-items: center;
  width: 26px;
  height: 26px;
  padding: 0;
  border: 0;
  border-radius: 6px;
  background: transparent;
  color: var(--muted);
  opacity: 0;
  transform: translateY(-50%);
}
li:focus-within .forget {
  opacity: 1;
}
.forget:hover,
.forget:focus-visible {
  background: var(--hover);
  color: var(--roast);
  outline: none;
}
li span {
  display: flex;
  flex-direction: column;
  min-width: 0;
}
b {
  color: var(--roast);
  font-weight: 600;
}
small,
b {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
small {
  color: var(--muted);
  font-size: 12px;
}
</style>
