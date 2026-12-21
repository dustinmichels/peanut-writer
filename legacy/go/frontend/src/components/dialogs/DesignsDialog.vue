<script setup lang="ts">
// DesignsDialog lists every template, and shows the document in the one
// picked. Done keeps it (one undo step); Cancel goes back to the one it had.
import { computed, nextTick, shallowRef, useTemplateRef } from "vue";
import { FolderOpen, Palette, SwatchBook, Trash2 } from "lucide-vue-next";
import Modal from "@/components/ui/Modal.vue";
import { useTemplatePreviews } from "@/composables/useTemplatePreviews";
import {
  customizeTemplate,
  deleteTemplate,
  editTemplate,
  openThemeStudio,
  setTemplate,
} from "@/lib/actions";
import { docTemplates, pageURL, state } from "@/lib/store";

const emit = defineEmits<{ close: [] }>();

let before = state.template;
const preview = useTemplatePreviews(() => docTemplates.value);

const tag = shallowRef("");
const filters = computed(() => {
  const counts = new Map<string, number>();
  for (const t of docTemplates.value) {
    for (const name of new Set(t.tags)) {
      if (name) counts.set(name, (counts.get(name) ?? 0) + 1);
    }
  }
  const tags = [...counts].sort(([a], [b]) => a.localeCompare(b));
  tags.unshift(["", docTemplates.value.length]);
  return tags;
});
// Deleting the last design with a tag returns the list to All.
const activeTag = computed(() =>
  filters.value.some(([name]) => name === tag.value) ? tag.value : "",
);
// Every word typed must appear in the name, description or tags. Typing
// searches All: a tag picked earlier would hide matches.
const query = shallowRef("");
const matches = (t: (typeof docTemplates.value)[number]) => {
  const text = [t.name, t.description, ...(t.tags ?? [])].join(" ").toLowerCase();
  return query.value
    .toLowerCase()
    .split(/\s+/)
    .every((w) => text.includes(w));
};
const groups = computed(() => {
  const list = docTemplates.value.filter(
    (t) => (!activeTag.value || t.tags?.includes(activeTag.value)) && matches(t),
  );
  // "custom" is the document's own template: not in the templates folder.
  return [
    { label: "Built-in", list: list.filter((t) => t.builtin && t.id !== "custom") },
    { label: "Custom", list: list.filter((t) => !t.builtin || t.id === "custom") },
  ];
});

// Trying one is no edit of its own: undo skips it.
const pick = (id: string) => id !== state.template && setTemplate(id, false);

// ←→ or h/l pick the pane (tags or templates); ↑↓ or j/k move in it.
const pane = shallowRef<"tags" | "list">("list");
// Set by a key, cleared by moving the mouse: only the latest shows a highlight.
const keyed = shallowRef(false);
const split = useTemplateRef("split");
const steps: Record<string, number> = { ArrowDown: 1, j: 1, ArrowUp: -1, k: -1 };
const panes: Record<string, "tags" | "list"> = {
  ArrowLeft: "tags",
  h: "tags",
  ArrowRight: "list",
  l: "list",
};
const near = <T>(list: T[], at: number, step: number) =>
  list[at < 0 ? 0 : Math.min(Math.max(at + step, 0), list.length - 1)];
function nav(e: KeyboardEvent) {
  if (e.metaKey || e.ctrlKey || e.altKey) return;
  const step = steps[e.key];
  // In the search box only ↑↓ navigate, and they move through the templates.
  if (e.target instanceof HTMLInputElement) {
    if (e.key !== "ArrowUp" && e.key !== "ArrowDown") return;
    pane.value = "list";
  }
  if (panes[e.key]) pane.value = panes[e.key];
  else if (step && pane.value === "tags") {
    const names = filters.value.map(([name]) => name);
    tag.value = near(names, names.indexOf(activeTag.value), step);
  } else if (step) {
    const list = groups.value.flatMap((g) => g.list);
    if (!list.length) return;
    pick(
      near(
        list,
        list.findIndex((t) => t.id === state.template),
        step,
      ).id,
    );
  } else return;
  e.preventDefault();
  keyed.value = true;
  nextTick(() =>
    split.value
      ?.querySelectorAll(".pick.active, .tag[aria-pressed='true']")
      .forEach((el) => el.scrollIntoView({ block: "nearest" })),
  );
}

async function remove(id: string) {
  // Classic replaces it untracked; Done records whatever's left picked.
  if (!(await deleteTemplate(id, false))) return;
  if (before === id) before = "classic";
}

function cancel() {
  if (state.template !== before) setTemplate(before, false);
  emit("close");
}

function done() {
  const picked = state.template;
  if (picked !== before) {
    setTemplate(before, false);
    setTemplate(picked);
  }
  emit("close");
}

// Keeps the design picked, then opens Customize or Template Studio on it. Both
// toggle, so an open pane is closed first.
function customize(open: () => Promise<void>) {
  done();
  state.customizing = false;
  open();
}

// The document's pages, as images (see PreviewPane).
const pages = computed(() =>
  state.pages.map((p) => ({
    key: p.key,
    url: pageURL(p.key),
    ratio: `${p.width} / ${p.height}`,
  })),
);
</script>

<template>
  <Modal title="Templates" wide @close="cancel" @submit="done" @keydown="nav">
    <!-- A scroll can send a mousemove that didn't move: that one doesn't count. -->
    <div
      ref="split"
      class="split"
      :class="{ keyed }"
      @mousemove="(e) => (e.movementX || e.movementY) && (keyed = false)"
    >
      <div
        class="tags"
        :class="{ focused: pane === 'tags' }"
        role="group"
        aria-label="Filter templates by tag"
        @mousedown="pane = 'tags'"
      >
        <input
          v-model="query"
          type="search"
          placeholder="Search"
          aria-label="Search templates"
          @input="tag = ''"
        />
        <h4>Tags</h4>
        <button
          v-for="[name, count] in filters"
          :key="name"
          type="button"
          class="tag"
          :aria-pressed="activeTag === name"
          @click="tag = name"
        >
          <span>{{ name || "All" }}</span>
          <small>{{ count }}</small>
        </button>
      </div>
      <div
        :key="activeTag"
        class="list"
        :class="{ focused: pane === 'list' }"
        @mousedown="pane = 'list'"
      >
        <p v-if="!groups.some((g) => g.list.length)" class="none">
          No templates match “{{ query.trim() }}”.
        </p>
        <template v-for="g in groups" :key="g.label">
          <h4 v-if="g.list.length">{{ g.label }}</h4>
          <ul>
            <li v-for="t in g.list" :key="t.id">
              <button
                type="button"
                class="pick"
                :class="{ active: state.template === t.id }"
                :title="t.description || t.name"
                @click="pick(t.id)"
              >
                <div class="thumb">
                  <img v-if="preview(t)" :src="preview(t)" alt="" />
                </div>
                <span class="about">
                  <b>{{ t.name }}</b>
                  <small>{{ t.description }}</small>
                </span>
              </button>
              <span v-if="!t.builtin && t.id !== 'custom'" class="actions">
                <button
                  type="button"
                  class="btn icon"
                  title="Show in Finder: open the template's files"
                  aria-label="Show in Finder"
                  @click="editTemplate(t.id)"
                >
                  <FolderOpen :size="14" />
                </button>
                <button
                  type="button"
                  class="btn icon danger"
                  title="Delete template"
                  aria-label="Delete"
                  @click="remove(t.id)"
                >
                  <Trash2 :size="14" />
                </button>
              </span>
            </li>
          </ul>
        </template>
      </div>
      <div class="pages" :class="{ busy: state.rendering }">
        <p v-if="state.renderError" class="error">{{ state.renderError }}</p>
        <img
          v-for="p in pages"
          :key="p.key"
          :src="p.url"
          :style="{ aspectRatio: p.ratio }"
          alt=""
        />
      </div>
    </div>
    <template #footer>
      <button
        type="button"
        class="btn"
        title="Customize: keep the picked template and change its fonts, colors and spacing for this document"
        @click="customize(customizeTemplate)"
      >
        <Palette :size="14" /> Customize
      </button>
      <button
        type="button"
        class="btn new"
        title="Create New: keep the picked template and build your own from it in Template Studio"
        @click="customize(openThemeStudio)"
      >
        <SwatchBook :size="14" /> Create New
      </button>
      <button
        type="button"
        class="btn"
        title="Cancel: undo the template changes (Esc)"
        @click="cancel"
      >
        Cancel
      </button>
      <button type="submit" class="btn primary" title="Done (⌘↩)">Done</button>
    </template>
  </Modal>
</template>

<style scoped>
.split {
  display: grid;
  grid-template-columns: 136px minmax(0, 32%) minmax(0, 1fr);
  gap: 12px;
  height: min(560px, calc(100vh - 200px));
}
.list,
.tags {
  overflow: auto;
}
.tags {
  padding-right: 10px;
  border-right: 1px solid var(--border);
}
.tags input {
  width: 100%;
  margin-bottom: 12px;
}
.tag {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
  width: 100%;
  padding: 7px 8px;
  border: 0;
  border-radius: 7px;
  background: transparent;
  font-size: 13px;
  font-variant-numeric: tabular-nums;
}
.tag span {
  overflow-wrap: anywhere;
  text-align: left;
}
.split:not(.keyed) .tag:hover {
  background: var(--hover);
}
.tag[aria-pressed="true"] {
  background: var(--active);
  color: var(--roast);
  font-weight: 600;
}
@media (max-width: 720px) {
  .split {
    grid-template-columns: 42% 1fr;
    grid-template-rows: auto minmax(0, 1fr);
  }
  .tags {
    display: flex;
    grid-column: 1 / -1;
    padding: 0;
    border: 0;
  }
  .tag {
    flex: none;
    width: auto;
    white-space: nowrap;
  }
  .tags h4 {
    display: none;
  }
  .tags input {
    flex: none;
    width: 140px;
    margin: 0 6px 0 0;
  }
}
.none {
  margin: 8px;
  color: var(--muted);
  font-size: 13px;
}
h4 {
  margin: 10px 8px 4px;
  color: var(--muted);
  font-size: 11px;
  font-weight: 600;
  letter-spacing: 0.04em;
  text-transform: uppercase;
}
h4:first-child {
  margin-top: 0;
}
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
.pick {
  display: flex;
  align-items: center;
  gap: 10px;
  width: 100%;
  padding: 6px 8px;
  border: 1px solid transparent;
  border-radius: 10px;
  background: transparent;
  text-align: left;
}
.split:not(.keyed) .pick:hover {
  background: var(--hover);
}
/* The pane the keys move in rings its current item. Inset: the scrolling
   pane would clip an outer ring. */
.focused .tag[aria-pressed="true"],
.focused .pick.active {
  box-shadow: inset 0 0 0 2px rgba(193, 105, 79, 0.55);
}
.pick.active {
  background: var(--active);
  border-color: rgba(193, 105, 79, 0.35);
}
.actions {
  position: absolute;
  top: 50%;
  right: 6px;
  display: flex;
  gap: 2px;
  transform: translateY(-50%);
  opacity: 0;
}
.split:not(.keyed) li:hover .actions,
.actions:focus-within {
  opacity: 1;
}
.thumb {
  flex: none;
  width: 40px;
  height: 52px;
  overflow: hidden;
  border-radius: 3px;
  background: white;
  box-shadow: 0 1px 4px rgba(90, 50, 20, 0.22);
}
.thumb img {
  display: block;
  width: 40px;
}
.about {
  display: flex;
  flex-direction: column;
  min-width: 0;
}
b {
  color: var(--roast);
  font-weight: 600;
}
small {
  overflow: hidden;
  color: var(--muted);
  font-size: 12px;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.pages {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 12px;
  padding: 14px;
  overflow: auto;
  border-radius: 10px;
  background: var(--panel);
  transition: opacity 0.15s;
}
.pages.busy {
  opacity: 0.6;
}
.pages img {
  width: 100%;
  max-width: 420px;
  background: white;
  box-shadow: 0 1px 6px rgba(90, 50, 20, 0.22);
}
.error {
  margin: 0;
  color: var(--quote);
}
.new {
  margin-right: auto;
}
</style>
