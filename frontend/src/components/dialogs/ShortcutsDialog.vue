<script setup lang="ts">
// ShortcutsDialog lists every keyboard shortcut: the commands' own, in
// sections, with the ones that belong to no command, on two tabs.
import { onMounted, onUnmounted, ref } from "vue";
import Modal from "@/components/ui/Modal.vue";
import { commands } from "@/lib/commands";

const emit = defineEmits<{ close: [] }>();

type Row = [keys: string, what: string];

// The palette's groups, except where a section reads better: Format splits in
// two, and the app-wide keys gather under General.
const sectionOf: Record<string, string> = {
  settings: "General",
  shortcuts: "General",
  ...Object.fromEntries(
    ["normal", "h1", "h2", "h3", "h4", "quote", "bullets", "numbering", "indent", "outdent"].map(
      (id) => [id, "Paragraph"],
    ),
  ),
  outline: "Outline",
  outlineFocus: "Outline",
  focusSection: "Outline",
  outlineFewer: "Outline",
  outlineMore: "Outline",
  goto: "Outline",
  headingPrevious: "Outline",
  headingNext: "Outline",
};
const rename: Record<string, string> = { Format: "Text" };

const sections = new Map<string, Row[]>(
  ["General", "File", "Edit", "Selection", "Text", "Paragraph", "Insert", "View", "Outline"].map(
    (s) => [s, []],
  ),
);
sections
  .get("General")!
  .push(
    ["⇧⌘P", "Command Palette"],
    ["⌃⇥  ⌃⇧⇥", "Next / Previous Ribbon Tab"],
    ["Esc", "Close a Dialog"],
  );
sections.get("Edit")!.push(["⌘⌫", "Delete Code Block, Quote or Callout"]);
for (const c of commands()) {
  if (!c.shortcut) continue;
  const s = sectionOf[c.id] ?? rename[c.group] ?? c.group;
  if (!sections.has(s)) sections.set(s, []);
  sections.get(s)!.push([c.shortcut, c.label]);
}
sections
  .get("Outline")!
  .push(
    ["J  K", "Next / Previous Section (in the Outline)"],
    ["←  →", "Fewer / More Heading Levels (in the Outline)"],
    ["Esc", "Leave the Outline"],
  );

const writing = new Set(["Edit", "Selection", "Text", "Paragraph", "Insert"]);
const tabs = [
  ["writing", "Writing"],
  ["navigation", "Navigation"],
] as const;
const tab = ref<(typeof tabs)[number][0]>("writing");
// A group the palette adds later lands on Navigation.
const onTab = (title: string, id: string) => writing.has(title) === (id === "writing");

// Tab and ⌃Tab (either with ⇧) switch tabs; with two, both ways land on the other.
function switchTab(e: KeyboardEvent) {
  if (e.key !== "Tab" || e.metaKey || e.altKey) return;
  e.preventDefault();
  tab.value = tab.value === "writing" ? "navigation" : "writing";
}
onMounted(() => window.addEventListener("keydown", switchTab));
onUnmounted(() => window.removeEventListener("keydown", switchTab));
</script>

<template>
  <Modal title="Keyboard Shortcuts" wide @close="emit('close')" @submit="emit('close')">
    <div class="tabs" role="tablist">
      <button
        v-for="[id, label] in tabs"
        :key="id"
        type="button"
        role="tab"
        :aria-selected="tab === id"
        :class="{ on: tab === id }"
        @click="tab = id"
      >
        {{ label }}
      </button>
    </div>
    <!-- Both tabs share one cell, the other one hidden, so switching keeps the size. -->
    <div class="pages">
      <div
        v-for="[id] in tabs"
        :key="id"
        class="groups"
        :class="{ off: tab !== id }"
        role="tabpanel"
        :aria-hidden="tab !== id"
      >
        <template v-for="[title, rows] in sections" :key="title">
          <section v-if="onTab(title, id)">
            <h3>{{ title }}</h3>
            <table>
              <tr v-for="[keys, what] in rows" :key="what">
                <td>{{ what }}</td>
                <td>
                  <kbd>{{ keys }}</kbd>
                </td>
              </tr>
            </table>
          </section>
        </template>
      </div>
    </div>
    <template #footer>
      <button type="submit" class="btn primary">Got it</button>
    </template>
  </Modal>
</template>

<style scoped>
.tabs {
  display: flex;
  gap: 4px;
  width: fit-content;
  margin-bottom: 14px;
  padding: 3px;
  border-radius: 10px;
  background: var(--panel);
}
.tabs button {
  padding: 5px 14px;
  border: 0;
  border-radius: 8px;
  background: transparent;
  color: var(--muted);
  font: inherit;
}
.tabs button.on {
  background: var(--surface);
  color: var(--roast);
  font-weight: 600;
  box-shadow: 0 1px 3px rgba(80, 40, 10, 0.15);
}
.pages {
  display: grid;
}
.pages > .groups {
  grid-area: 1 / 1;
}
.groups.off {
  visibility: hidden;
}
.groups {
  columns: 3;
  column-gap: 28px;
}
section {
  break-inside: avoid;
  margin-bottom: 14px;
}
h3 {
  margin: 0 0 4px;
  font-size: 12px;
  text-transform: uppercase;
  letter-spacing: 0.05em;
  color: var(--quote);
}
table {
  width: 100%;
  border-collapse: collapse;
}
td {
  padding: 4px 6px;
  border-bottom: 1px solid var(--border);
}
td:last-child {
  text-align: right;
  white-space: nowrap;
}
kbd {
  font-family: var(--mono);
  font-size: 12px;
  color: var(--roast);
  background: var(--panel);
  padding: 2px 6px;
  border-radius: 5px;
}
</style>
