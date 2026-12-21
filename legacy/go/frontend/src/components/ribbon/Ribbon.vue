<script setup lang="ts">
// The ribbon: its tabs, on the wooden ledge Peanut walks along, and the panel
// of the open tab, which a second click on the tab collapses.
import { defineAsyncComponent, onMounted, onUnmounted, ref, useTemplateRef, watch } from "vue";
import { ChevronDown } from "lucide-vue-next";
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
import { modalOpen } from "@/components/ui/Modal.vue";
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

// ⌃Tab and ⌃⇧Tab open the next and previous tab, wherever the focus is,
// unless a dialog is over the ribbon.
function cycle(e: KeyboardEvent) {
  if (e.key !== "Tab" || !e.ctrlKey || e.metaKey || e.altKey || modalOpen()) return;
  e.preventDefault();
  e.stopPropagation();
  const i = tabs.findIndex((t) => t.id === tab.value);
  selectTab(tabs[(i + (e.shiftKey ? -1 : 1) + tabs.length) % tabs.length].id);
}

// The tabs that fit before Peanut's stretch, left of the title bar buttons;
// the rest go under More.
const PEANUT_ROOM = 92; // his stage and the gaps either side, as TitleBar.vue leaves him
const MORE_W = 84; // shortcut: the More tab's width, guessed; measure it if its label changes
const TAB_GAP = 10; // .tabs gap
const tabsEl = useTemplateRef("tabsEl");
const fit = ref<number>(tabs.length);
const moreOpen = ref(false);
let widths: number[] = [];

function layout() {
  const row = tabsEl.value!;
  const box = row.getBoundingClientRect();
  const pad = parseFloat(getComputedStyle(row).paddingLeft);
  const buttons = document
    .querySelector(".titlebar .right > :first-child")
    ?.getBoundingClientRect();
  const end = state.showPeanut && buttons ? buttons.left - PEANUT_ROOM : box.right - pad;
  let x = box.left + pad;
  let n = 0;
  while (n < tabs.length && x + widths[n] <= end) x += widths[n++] + TAB_GAP;
  if (n < tabs.length) while (n > 0 && x + MORE_W > end) x -= widths[--n] + TAB_GAP;
  fit.value = n;
}

onMounted(async () => {
  window.addEventListener("keydown", cycle, true);
  await document.fonts.ready;
  // Every tab is shown until now; +4 for the bold of the open one.
  widths = [...tabsEl.value!.querySelectorAll<HTMLElement>(":scope > .tab")].map(
    (b) => b.offsetWidth + 4,
  );
  layout();
  window.addEventListener("resize", layout);
});
onUnmounted(() => {
  window.removeEventListener("keydown", cycle, true);
  window.removeEventListener("resize", layout);
});
watch(() => state.showPeanut, layout);

// three.js is big; load Peanut in his own chunk so the editor opens first.
const PeanutBuddy = defineAsyncComponent(() => import("@/peanut/PeanutBuddy.vue"));
</script>

<template>
  <nav class="ribbon">
    <div ref="tabsEl" class="tabs">
      <button
        v-for="(t, i) in tabs"
        v-show="i < fit"
        :key="t.id"
        class="tab folder-tab"
        :class="{ on: !collapsed && tab === t.id, file: t.id === 'file' }"
        :aria-expanded="tab === t.id && !collapsed"
        :title="`${t.label} tab: click again to collapse the ribbon; ⌃⇥ moves to the next tab`"
        @click="selectTab(t.id)"
      >
        {{ t.label }}
      </button>
      <div v-if="fit < tabs.length" class="more" @mouseleave="moreOpen = false">
        <button
          class="tab folder-tab"
          :class="{
            on: !collapsed && tabs.findIndex((t) => t.id === tab) >= fit,
          }"
          :aria-expanded="moreOpen"
          title="More tabs: the ones that don't fit here"
          @click="moreOpen = !moreOpen"
        >
          More <ChevronDown :size="13" />
        </button>
        <div v-if="moreOpen" class="menu">
          <button
            v-for="t in tabs.slice(fit)"
            :key="t.id"
            :class="{ on: tab === t.id && !collapsed }"
            :title="`${t.label} tab`"
            @click="
              moreOpen = false;
              selectTab(t.id);
            "
          >
            {{ t.label }}
          </button>
        </div>
      </div>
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
  position: relative;
  display: flex;
  gap: 10px;
  padding: 6px 18px 0;
  border-bottom: 1px solid var(--border-strong);
}
/* Closed tabs are folders filed behind, their tabs standing on its edge. */
.tab {
  --tab-card: var(--tab-back);
  --tab-edge: var(--tab-back-edge);
  height: 27px;
  padding: 0 14px;
  border: 0;
  background: transparent;
  font-weight: 500;
  color: var(--quote);
  white-space: nowrap;
}
.tab::before {
  bottom: 0;
}
.tab:hover {
  --tab-card: var(--tab-back-hover);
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
.more {
  position: relative;
  display: flex;
}
.more .tab {
  display: flex;
  align-items: center;
  gap: 4px;
}
.menu {
  position: absolute;
  top: 100%;
  left: 0;
  z-index: 60;
  min-width: 190px;
  margin-top: 1px;
  padding: 6px;
  border: 1px solid var(--border);
  border-radius: 12px;
  background: var(--surface);
  box-shadow: var(--shadow);
}
.menu button {
  display: block;
  width: 100%;
  padding: 7px 10px;
  border: 0;
  border-radius: 8px;
  background: transparent;
  text-align: left;
  color: var(--ink);
  white-space: nowrap;
}
.menu button:hover {
  background: var(--hover);
}
.menu button.on {
  color: var(--roast);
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
