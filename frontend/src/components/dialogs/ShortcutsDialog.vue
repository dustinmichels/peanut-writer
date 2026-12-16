<script setup lang="ts">
// ShortcutsDialog lists every keyboard shortcut: the commands' own, by group,
// then the ones that belong to no command.
import Modal from "@/components/ui/Modal.vue";
import { commands } from "@/lib/commands";

const emit = defineEmits<{ close: [] }>();

const other: [string, string][] = [
  ["⇧⌘P", "Command Palette"],
  ["⌃⇥  ⌃⇧⇥", "Next / previous ribbon tab"],
  ["J  K", "Next / previous section, in the focused outline"],
  ["Esc", "Leave the outline, or close a dialog"],
];

const groups = new Map<string, [string, string][]>();
for (const c of commands()) {
  if (!c.shortcut) continue;
  if (!groups.has(c.group)) groups.set(c.group, []);
  groups.get(c.group)!.push([c.shortcut, c.label]);
}
groups.set("Other", other);
</script>

<template>
  <Modal title="Keyboard Shortcuts" wide @close="emit('close')" @submit="emit('close')">
    <div class="groups">
      <section v-for="[group, rows] in groups" :key="group">
        <h3>{{ group }}</h3>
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
  columns: 2;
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
