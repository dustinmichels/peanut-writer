<script setup lang="ts">
// ShortcutsDialog lists every keyboard shortcut: the commands' own, in
// sections, with the ones that belong to no command.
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
for (const c of commands()) {
  if (!c.shortcut) continue;
  const s = sectionOf[c.id] ?? rename[c.group] ?? c.group;
  if (!sections.has(s)) sections.set(s, []);
  sections.get(s)!.push([c.shortcut, c.label]);
}
sections
  .get("Outline")!
  .push(["J  K", "Next / Previous Section (in the Outline)"], ["Esc", "Leave the Outline"]);
</script>

<template>
  <Modal title="Keyboard Shortcuts" wide @close="emit('close')" @submit="emit('close')">
    <div class="groups">
      <section v-for="[title, rows] in sections" :key="title">
        <h3>{{ title }}</h3>
        <table>
          <tr v-for="[keys, what] in rows" :key="what">
            <td>{{ what }}</td>
            <td><kbd>{{ keys }}</kbd></td>
          </tr>
        </table>
      </section>
    </div>
    <template #footer>
      <button type="submit" class="btn primary">Got it</button>
    </template>
  </Modal>
</template>

<style scoped>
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
