<script setup lang="ts">
import { computed, ref, toRaw } from "vue";
import {
  AlertTriangle,
  LoaderCircle,
  Minus,
  PanelRight,
  Plus,
  Settings,
  TableOfContents,
} from "lucide-vue-next";
import { menu, toggleOutline, togglePreview } from "@/lib/actions";
import { wordCount } from "@/lib/markdown";
import { docTemplates, state } from "@/lib/store";

const showWarnings = ref(false);
const showFormatError = ref(false);
const templateName = computed(
  () => docTemplates.value.find((t) => t.id === state.template)?.name ?? state.template,
);
const zoomPct = computed(() => Math.round((state.zoom || state.fitZoom) * 100));
const pages = computed(() => state.pages.length);
// Words in the section of the heading picked in the outline, its subsections'
// included: from its line to the next heading of its level or above.
// Counted again with the document's words, once typing pauses: read on every
// key, the text (raw, untracked here) was split whole each time.
const picked = computed(() => {
  void state.words;
  const i = state.outline.findIndex((h) => h.line === state.pickedHeading);
  if (i < 0) return null;
  const h = state.outline[i];
  const end = state.outline.find((o, j) => j > i && o.level <= h.level)?.line;
  const lines = toRaw(state)
    .content.split("\n")
    .slice(h.line - 1, end && end - 1);
  return { title: h.text, words: wordCount(lines.join("\n")) };
});
// What auto format does to headings, e.g. "Title Case, ## top level".
const headings = computed(() =>
  [
    ({ title: "Title Case", sentence: "Sentence case" } as Record<string, string>)[
      state.headingCase
    ],
    state.topLevelH2 && "## top level",
  ]
    .filter(Boolean)
    .join(", "),
);
</script>

<template>
  <footer class="status">
    <span>{{ pages }} {{ pages === 1 ? "page" : "pages" }}</span>
    <span v-if="state.selectedWords !== null">
      {{ state.selectedWords.toLocaleString() }} of {{ state.words.toLocaleString() }} words
    </span>
    <span v-else-if="picked" :title="`Words in “${picked.title}” and its subsections`">
      {{ picked.words.toLocaleString() }} of {{ state.words.toLocaleString() }} words in section
    </span>
    <span v-else
      >{{ state.words.toLocaleString() }} {{ state.words === 1 ? "word" : "words" }}</span
    >
    <button
      class="template"
      title="See All Templates: choose a template"
      @click="state.dialog = { kind: 'designs' }"
    >
      Template: <b>{{ templateName }}</b>
    </button>
    <button
      v-if="state.autoFormat && headings"
      class="template headings"
      :aria-label="`Headings: ${headings}`"
      @click="state.dialog = { kind: 'settings', query: 'heading' }"
    >
      <Settings :size="12" />
      <span class="more">Headings: <b>{{ headings }}</b></span>
    </button>
    <span
      v-if="state.autoFormat"
      class="format"
      :class="{ warn: state.formatError && !state.formatting }"
      :title="
        state.formatting
          ? 'Auto formatting…'
          : state.formatError
            ? 'Auto format failed: show why'
            : 'Auto format on save is on (Settings)'
      "
      @click="showFormatError = !!state.formatError && !showFormatError"
    >
      <AlertTriangle v-if="state.formatError && !state.formatting" :size="13" />
      Format on save
      <LoaderCircle v-if="state.formatting" :size="12" class="spin" />
      <div v-if="showFormatError && state.formatError" class="popover" @click.stop>
        {{ state.formatError }}
      </div>
    </span>
    <span
      v-if="state.warnings.length"
      class="warn"
      title="Notes: show problems found while typesetting"
      @click="showWarnings = !showWarnings"
    >
      <AlertTriangle :size="13" /> {{ state.warnings.length }}
      {{ state.warnings.length === 1 ? "note" : "notes" }}
      <div v-if="showWarnings" class="popover" @click.stop>
        <div v-for="(w, i) in state.warnings" :key="i">{{ w }}</div>
      </div>
    </span>
    <span class="spacer" />
    <span class="typesetting" :class="{ on: state.rendering }">
      <img src="/peanut.svg" alt="" />
      {{
        state.rendering
          ? "Typesetting…"
          : state.renderError
            ? "Preview is out of date"
            : "Up to date"
      }}
    </span>
    <span class="zoom">
      <button
        :class="{ on: state.outlineOpen }"
        :title="state.outlineOpen ? 'Hide Outline (⇧⌘B)' : 'Show Outline (⇧⌘B)'"
        @click="toggleOutline"
      >
        <TableOfContents :size="12" />
      </button>
      <button
        :class="{ on: state.previewOpen }"
        :title="state.previewOpen ? 'Hide Preview (⌘R)' : 'Show Preview (⌘R)'"
        @click="togglePreview"
      >
        <PanelRight :size="12" />
      </button>
      <button title="Zoom Out (⌘-)" @click="menu('zoomOut')">
        <Minus :size="12" />
      </button>
      <button
        class="pct"
        title="Fit to Width: reset the preview zoom (⌘0)"
        @click="menu('zoomReset')"
      >
        {{ state.zoom ? `${zoomPct}%` : "Fit" }}
      </button>
      <button title="Zoom In (⌘=)" @click="menu('zoomIn')">
        <Plus :size="12" />
      </button>
    </span>
  </footer>
</template>

<style scoped>
.status {
  display: flex;
  align-items: center;
  gap: 18px;
  height: 26px;
  padding: 0 12px;
  font-size: 11.5px;
  color: var(--quote);
  background: var(--grain), var(--bg);
  border-top: 1px solid var(--border-strong);
}
b {
  color: var(--roast);
  font-weight: 600;
}
.spacer {
  flex: 1;
}
.template {
  padding: 0;
  border: 0;
  background: none;
  color: inherit;
  font: inherit;
  cursor: pointer;
}
.template:hover b {
  text-decoration: underline;
}
/* Just the icon until hovered, so the bar stays quiet. */
.headings {
  display: inline-flex;
  align-items: center;
  gap: 4px;
}
.headings .more {
  max-width: 0;
  overflow: hidden;
  white-space: nowrap;
  transition: max-width 0.2s ease;
}
.headings:hover .more,
.headings:focus-visible .more {
  max-width: 320px;
}
.warn {
  position: relative;
  display: inline-flex;
  align-items: center;
  gap: 4px;
  color: var(--warn);
  cursor: pointer;
}
.popover {
  position: absolute;
  bottom: 22px;
  left: 0;
  z-index: 40;
  width: 380px;
  max-height: 240px;
  overflow: auto;
  padding: 8px 12px;
  border-radius: 10px;
  background: var(--surface);
  border: 1px solid var(--border);
  box-shadow: var(--shadow);
  color: var(--ink);
  line-height: 1.6;
  user-select: text;
}
.format {
  position: relative;
  display: inline-flex;
  align-items: center;
  gap: 4px;
}
.format .popover {
  white-space: pre-wrap;
}
.spin {
  animation: spin 0.8s linear infinite;
}
@keyframes spin {
  to {
    transform: rotate(360deg);
  }
}
.typesetting {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  color: var(--muted);
}
.typesetting img {
  width: 10px;
}
.typesetting.on img {
  animation: hop 0.45s ease-in-out infinite alternate;
}
@keyframes hop {
  to {
    transform: translateY(-3px) rotate(10deg);
  }
}
.zoom {
  display: inline-flex;
  align-items: center;
  gap: 2px;
}
.zoom button {
  display: grid;
  place-items: center;
  height: 20px;
  min-width: 22px;
  border: 0;
  border-radius: 5px;
  background: transparent;
  color: var(--quote);
  font-size: 11px;
}
.zoom button:hover {
  background: var(--hover);
}
.zoom button.on {
  background: var(--active);
}
.zoom .pct {
  min-width: 42px;
}
</style>
