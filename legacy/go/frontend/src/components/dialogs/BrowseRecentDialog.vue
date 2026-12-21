<script setup lang="ts">
import { computed, nextTick, onMounted, ref, useTemplateRef, watch } from "vue";
import { ArrowDown, ArrowUp, FileText, Package, Search, X } from "lucide-vue-next";
import type { RecentFile } from "@bindings/peanut-writer/models";
import Modal from "@/components/ui/Modal.vue";
import { forgetRecent, openDoc, openRecent } from "@/lib/actions";

// Every recent document as a table: filter by name or folder, sort by a
// column (else most recently opened first), ↑ / ↓ and ↩ to open one.
const props = defineProps<{ files: RecentFile[] }>();
const emit = defineEmits<{ close: [] }>();
const files = ref(props.files);
const query = ref("");
const sort = ref<{ by: "name" | "folder" | "modified" | "size"; up: boolean } | null>(null);
const selected = ref(0);
const input = useTemplateRef("input");
const body = useTemplateRef("body");
onMounted(() => input.value?.focus());

const shown = computed(() => {
  const q = query.value.trim().toLowerCase();
  const fs = files.value.filter((f) => `${f.name} ${f.folder}`.toLowerCase().includes(q));
  const s = sort.value;
  if (!s) return fs;
  const dir = s.up ? 1 : -1;
  return fs.sort((a, b) => {
    const x = a[s.by];
    const y = b[s.by];
    return dir * (typeof x === "string" ? x.localeCompare(y as string) : x - (y as number));
  });
});
watch([query, sort], () => (selected.value = 0));

// A header click sorts by its column; again reverses; a third time goes back to opened order.
// Dates and sizes start newest/biggest first, names A–Z.
function sortBy(by: "name" | "folder" | "modified" | "size") {
  const first = by === "name" || by === "folder";
  const s = sort.value;
  if (s?.by !== by) sort.value = { by, up: first };
  else if (s.up === first) sort.value = { by, up: !first };
  else sort.value = null;
}

function move(by: number) {
  const n = shown.value.length;
  if (!n) return;
  selected.value = (selected.value + by + n) % n;
  nextTick(() => body.value?.children[selected.value]?.scrollIntoView({ block: "nearest" }));
}

function key(e: KeyboardEvent) {
  if (e.key === "ArrowDown") move(1);
  else if (e.key === "ArrowUp") move(-1);
  // Never the form's submit: ↩ opens the selected document.
  else if (e.key === "Enter") {
    const f = shown.value[selected.value];
    if (f) open(f.path);
  } else return;
  e.preventDefault();
}

function open(path: string) {
  emit("close");
  openRecent(path);
}

function forget(path: string) {
  files.value = files.value.filter((f) => f.path !== path);
  selected.value = Math.min(selected.value, Math.max(shown.value.length - 1, 0));
  forgetRecent(path);
  input.value?.focus();
}

function browse() {
  emit("close");
  openDoc();
}

const time = new Intl.DateTimeFormat(undefined, { hour: "numeric", minute: "2-digit" });
const day = new Intl.DateTimeFormat(undefined, { month: "short", day: "numeric" });
const date = new Intl.DateTimeFormat(undefined, { dateStyle: "medium" });
const full = new Intl.DateTimeFormat(undefined, { dateStyle: "full", timeStyle: "short" });

// "Today, 3:42 PM", "Yesterday, 9:05 AM", "Mar 4" this year, else "Mar 4, 2025".
function when(ms: number) {
  const d = new Date(ms);
  const today = new Date();
  today.setHours(0, 0, 0, 0);
  const days = Math.floor((today.getTime() - d.getTime()) / 86_400_000) + 1;
  if (days <= 0) return `Today, ${time.format(d)}`;
  if (days === 1) return `Yesterday, ${time.format(d)}`;
  return d.getFullYear() === today.getFullYear() ? day.format(d) : date.format(d);
}

function size(bytes: number) {
  if (bytes < 1000) return `${bytes} B`;
  if (bytes < 1_000_000) return `${Math.round(bytes / 1000)} KB`;
  return `${(bytes / 1_000_000).toFixed(1)} MB`;
}

const columns = [
  { by: "name", label: "Name" },
  { by: "folder", label: "Folder" },
  { by: "modified", label: "Modified" },
  { by: "size", label: "Size" },
] as const;
</script>

<template>
  <Modal title="Browse Recent Documents" wide @close="emit('close')" @submit="browse">
    <label class="search">
      <Search :size="15" />
      <input
        ref="input"
        v-model="query"
        type="text"
        placeholder="Filter by name or folder"
        aria-label="Filter recent documents"
        spellcheck="false"
        @keydown="key"
      />
      <span class="count">{{ shown.length }} of {{ files.length }}</span>
    </label>
    <div class="scroll">
      <table>
        <thead>
          <tr>
            <th v-for="c in columns" :key="c.by" :class="c.by">
              <button
                type="button"
                tabindex="-1"
                :title="`Sort by ${c.label.toLowerCase()}`"
                @mousedown.prevent
                @click="sortBy(c.by)"
              >
                {{ c.label }}
                <component
                  :is="sort?.up ? ArrowUp : ArrowDown"
                  v-if="sort?.by === c.by"
                  :size="12"
                />
              </button>
            </th>
            <th class="x"></th>
          </tr>
        </thead>
        <tbody ref="body">
          <tr
            v-for="(f, i) in shown"
            :key="f.path"
            :class="{ on: i === selected }"
            @mousemove="selected = i"
            @mousedown.prevent
            @click="open(f.path)"
          >
            <td>
              <div class="name">
                <component :is="f.package ? Package : FileText" :size="16" />
                <span>
                  <b>{{ f.name }}</b>
                  <small>{{ f.package ? "Peanut document" : "Markdown file" }}</small>
                </span>
              </div>
            </td>
            <td class="folder">{{ f.folder }}</td>
            <td class="modified" :title="full.format(f.modified)">{{ when(f.modified) }}</td>
            <td class="size">{{ size(f.size) }}</td>
            <td class="x">
              <button
                type="button"
                tabindex="-1"
                :title="`Remove: take ${f.name} off this list`"
                :aria-label="`Remove ${f.name} from this list`"
                @click.stop="forget(f.path)"
              >
                <X :size="14" />
              </button>
            </td>
          </tr>
        </tbody>
      </table>
      <p v-if="!files.length" class="empty">
        No recent documents yet. Documents you open or save show up here.
      </p>
      <p v-else-if="!shown.length" class="empty">No matching documents.</p>
    </div>
    <template #footer>
      <span class="hint">↑ ↓ to choose, ↩ to open</span>
      <button type="submit" class="btn" title="Open Other: choose a file">Open Other…</button>
    </template>
  </Modal>
</template>

<style scoped>
.search {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 0 12px;
  border: 1px solid var(--border);
  border-radius: 10px;
  color: var(--muted);
}
.search:focus-within {
  border-color: var(--accent);
}
.search input {
  flex: 1;
  height: 36px;
  border: 0;
  outline: 0;
  background: transparent;
  font-size: 14px;
  color: var(--ink);
}
.count {
  font-size: 12px;
  font-variant-numeric: tabular-nums;
}
.scroll {
  max-height: 55vh;
  overflow: auto;
  border: 1px solid var(--border);
  border-radius: 10px;
}
table {
  width: 100%;
  border-collapse: collapse;
  font-size: 13px;
}
th {
  position: sticky;
  top: 0;
  z-index: 1;
  padding: 0;
  background: var(--surface);
  border-bottom: 1px solid var(--border);
  text-align: left;
}
th button {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  width: 100%;
  padding: 8px 10px;
  border: 0;
  background: transparent;
  color: var(--quote);
  font-size: 11px;
  font-weight: 600;
  text-transform: uppercase;
  letter-spacing: 0.04em;
}
th button:hover {
  color: var(--roast);
}
td {
  padding: 6px 10px;
  border-bottom: 1px solid var(--border);
  color: var(--muted);
  white-space: nowrap;
}
tbody tr:last-child td {
  border-bottom: 0;
}
tbody tr {
  cursor: default;
}
tbody tr.on td {
  background: var(--hover);
}
.name {
  display: flex;
  align-items: center;
  gap: 10px;
  max-width: 300px;
  color: var(--accent);
}
.name span {
  display: flex;
  flex-direction: column;
  min-width: 0;
}
.name b {
  overflow: hidden;
  text-overflow: ellipsis;
  color: var(--roast);
  font-weight: 600;
}
.name small {
  font-size: 11px;
}
td.folder {
  max-width: 260px;
  overflow: hidden;
  text-overflow: ellipsis;
}
td.modified,
td.size {
  font-variant-numeric: tabular-nums;
}
.size {
  text-align: right;
}
th.size button {
  justify-content: flex-end;
}
.x {
  width: 36px;
}
td.x button {
  display: grid;
  place-items: center;
  width: 24px;
  height: 24px;
  padding: 0;
  border: 0;
  border-radius: 6px;
  background: transparent;
  color: var(--muted);
  opacity: 0;
}
tr.on td.x button {
  opacity: 1;
}
td.x button:hover {
  background: var(--surface);
  color: var(--roast);
}
.empty {
  margin: 0;
  padding: 14px;
  color: var(--quote);
}
.hint {
  margin-right: auto;
  align-self: center;
  color: var(--muted);
  font-size: 12px;
}
</style>
