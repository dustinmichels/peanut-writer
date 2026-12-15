<script setup lang="ts">
// The ribbon: its tabs, on the wooden ledge Peanut walks along, and the panel
// of the open tab, which a second click on the tab collapses.
import { defineAsyncComponent, onMounted, onUnmounted, ref } from "vue";
import RibbonCleanup from "./RibbonCleanup.vue";
import RibbonDesign from "./RibbonDesign.vue";
import RibbonFile from "./RibbonFile.vue";
import RibbonHome from "./RibbonHome.vue";
import RibbonFigures from "./RibbonFigures.vue";
import RibbonInsert from "./RibbonInsert.vue";
import RibbonNotes from "./RibbonNotes.vue";
import RibbonVersions from "./RibbonVersions.vue";
import RibbonView from "./RibbonView.vue";
import { versionDraft } from "./versionDraft";
import { refreshVersions, state } from "@/lib/store";

const tabs = [
  { id: "file", label: "File" },
  { id: "home", label: "Home" },
  { id: "insert", label: "Insert" },
  { id: "figures", label: "Figures & Tables" },
  { id: "notes", label: "Citations & Footnotes" },
  { id: "design", label: "Design" },
  { id: "versions", label: "Versions" },
  { id: "cleanup", label: "Cleanup" },
  { id: "view", label: "View" },
] as const;
type Tab = (typeof tabs)[number]["id"];

const tab = ref<Tab>("home");
const collapsed = ref(false);

function selectTab(id: Tab) {
  collapsed.value = tab.value === id ? !collapsed.value : false;
  tab.value = id;
  versionDraft.naming = false;
  // Backups are made in the background; list the latest ones.
  if (id === "versions" && !collapsed.value) refreshVersions();
}

// ⌃Tab and ⌃⇧Tab open the next and previous tab, wherever the focus is.
function cycle(e: KeyboardEvent) {
  if (e.key !== "Tab" || !e.ctrlKey || e.metaKey || e.altKey) return;
  e.preventDefault();
  e.stopPropagation();
  const i = tabs.findIndex((t) => t.id === tab.value);
  selectTab(tabs[(i + (e.shiftKey ? -1 : 1) + tabs.length) % tabs.length].id);
}
onMounted(() => window.addEventListener("keydown", cycle, true));
onUnmounted(() => window.removeEventListener("keydown", cycle, true));

// three.js is big; load Peanut in his own chunk so the editor opens first.
const PeanutBuddy = defineAsyncComponent(() => import("@/peanut/PeanutBuddy.vue"));
</script>

<template>
  <nav class="ribbon">
    <div class="tabs">
      <button
        v-for="t in tabs"
        :key="t.id"
        class="tab folder-tab"
        :class="{ on: !collapsed && tab === t.id, file: t.id === 'file' }"
        :aria-expanded="tab === t.id && !collapsed"
        @click="selectTab(t.id)"
      >
        {{ t.label }}
      </button>
      <PeanutBuddy v-if="state.showPeanut" />
    </div>

    <div v-show="!collapsed" class="panel">
      <RibbonFile v-if="tab === 'file'" />
      <RibbonHome v-if="tab === 'home'" />
      <RibbonInsert v-if="tab === 'insert'" />
      <RibbonFigures v-if="tab === 'figures'" />
      <RibbonNotes v-if="tab === 'notes'" />
      <RibbonDesign v-if="tab === 'design'" />
      <RibbonVersions v-if="tab === 'versions'" />
      <RibbonCleanup v-if="tab === 'cleanup'" />
      <RibbonView v-if="tab === 'view'" />
    </div>
  </nav>
</template>

<style scoped>
/* As wide as the window (the app's column), however wide the open tab: the panel scrolls. */
.ribbon {
  background: var(--grain), var(--bg);
}
/* A row of folder tabs. The bottom edge is the top of the front folder (the
   panel), shown whether or not the panel is collapsed; Peanut walks along it. */
.tabs {
  display: flex;
  gap: 10px;
  padding: 6px 18px 0;
  border-bottom: 1px solid var(--border-strong);
}
/* Closed tabs are folders filed behind, their tabs standing on its edge. */
.tab {
  --tab-card: #e2d3bb;
  --tab-edge: #d3bfa2;
  height: 27px;
  padding: 0 14px;
  border: 0;
  background: transparent;
  font-weight: 500;
  color: var(--quote);
}
.tab::before {
  bottom: 0;
}
.tab:hover {
  --tab-card: #e9dcc7;
  color: var(--ink);
}
/* The open tab is the front folder: cream, and running on into the panel. */
.tab.on {
  --tab-card: var(--surface);
  --tab-edge: var(--border-strong);
  z-index: 1;
  color: var(--roast);
  font-weight: 650;
}
.tab.on::before {
  bottom: -1px;
}
.tab.file {
  color: var(--accent);
  font-weight: 650;
}
.panel {
  display: flex;
  align-items: stretch;
  height: 92px;
  padding: 6px 8px 0;
  background: var(--surface);
  overflow-x: auto;
  overflow-y: visible;
}
</style>
