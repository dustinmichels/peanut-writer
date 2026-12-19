<script setup lang="ts">
import { onBeforeUnmount, onMounted, useTemplateRef } from "vue";
import { Events } from "@wailsio/runtime";
import { DocService } from "@bindings/peanut-writer";
import { X } from "lucide-vue-next";
import { Prec } from "@codemirror/state";
import { keymap } from "@codemirror/view";
import {
  contentChanged,
  equationURL,
  insertImageFiles,
  insertImages,
  openRecent,
  selectionChanged,
  toggleMarkdown,
  toggleOutlineFocus,
} from "@/lib/actions";
import { citationEditor, openCitations } from "@/features/citations";
import { commands } from "@/lib/commands";
import {
  activeMarks,
  blockStyleAt,
  createEditor,
  focusedLines,
  type SlashItem,
  slashCompletions,
  textOf,
} from "@/lib/editor";
import { editor, state } from "@/lib/store";

const host = useTemplateRef("host");

// Documents (packages or Markdown files) are opened, like File → Open.
const documentFile = /\.(peanut|md|markdown|txt)[\\/]?$/i;

// Files dropped on the pane (its data-file-drop-target) come from Wails with
// window coordinates; the picture goes where it was dropped. A dropped
// document is opened instead.
function filesDropped(e: { data: { paths: string[]; x?: number; y?: number; target?: string } }) {
  const v = editor.value;
  if (!v || !e.data.paths?.length || e.data.target === "figure-drop") return;
  const doc = e.data.paths.find((p) => documentFile.test(p));
  if (doc) {
    openRecent(doc);
    return;
  }
  const { x, y } = e.data;
  const pos =
    (x !== undefined && y !== undefined ? v.posAtCoords({ x, y }) : null) ??
    v.state.selection.main.head;
  insertImageFiles(e.data.paths, pos);
}
let offDrop: (() => void) | undefined;

// The `/` menu: the palette's Insert commands, Quote (on or off), the
// callouts, and a citation.
const slashItems = (): SlashItem[] => [
  ...commands().filter(
    (c) =>
      (c.group === "Insert" || c.id === "quote" || c.id.startsWith("callout-")) &&
      (c.enabled?.() ?? true),
  ),
  { label: "Citation…", run: () => openCitations() },
];

onMounted(() => {
  editor.value = createEditor(
    host.value!,
    state.content,
    {
      editFigure: (item) => (state.dialog = { kind: "figure", item }),
      editTable: (item) => (state.dialog = { kind: "table", item }),
      deleteBlock: (block) => (state.dialog = { kind: "deleteBlock", block }),
      editEquation: (eq) => (state.dialog = { kind: "equation", eq }),
      editProperties: () => (state.dialog = { kind: "properties" }),
      editRef: (at) => (state.dialog = { kind: "crossref", at }),
      editLink: (at) => (state.dialog = { kind: "link", at }),
      editNote: (label) => (state.dialog = { kind: "footnote", label }),
      newNote: () => (state.dialog = { kind: "footnote" }),
      pasteImages: insertImages,
      imageURL: (src) => DocService.ImageURL(src),
      equationURL,
      changed(s, docChanged) {
        if (docChanged) contentChanged(textOf(s.doc));
        selectionChanged(s);
        // A new Set every time would redraw the ribbon's buttons on each keystroke.
        const marks = activeMarks(s);
        if (marks.size !== state.marks.size || [...marks].some((m) => !state.marks.has(m)))
          state.marks = marks;
        state.block = blockStyleAt(s);
        state.focusedHeading = focusedLines(s)?.first ?? 0;
      },
    },
    state.showMarkdown,
    state.lineNumbers,
    {
      completions: [...citationEditor.completions, slashCompletions(slashItems)],
      extensions: [
        ...citationEditor.extensions,
        // Lowest, so Esc first closes completions and search and collapses a selection.
        Prec.lowest(keymap.of([{ key: "Escape", run: () => (toggleOutlineFocus(), true) }])),
      ],
    },
  );
  editor.value.focus();
  offDrop = Events.On("filesDropped", filesDropped);
});

onBeforeUnmount(() => {
  offDrop?.();
  editor.value?.destroy();
  editor.value = null;
});
</script>

<template>
  <!-- Wails adds file-drop-target-active while files are dragged over the pane. -->
  <section class="pane" data-file-drop-target>
    <div ref="host" class="host" />
    <button
      v-if="state.showMarkdown"
      type="button"
      class="exit-markdown"
      title="Hide Markdown (⌘/)"
      @mousedown.prevent
      @click="toggleMarkdown"
    >
      <X :size="13" :stroke-width="2.5" />
      Exit Markdown mode
    </button>
    <div class="drop">
      <img src="/peanut.svg" alt="" />
      <span>Drop a picture to add a figure, or a document to open it</span>
    </div>
  </section>
</template>

<style scoped>
.pane {
  position: relative;
  min-width: 0;
  min-height: 0;
  background: var(--surface);
}
.host {
  height: 100%;
  user-select: text;
  -webkit-user-select: text;
}
.exit-markdown {
  position: absolute;
  top: 10px;
  right: 20px;
  z-index: 5;
  display: flex;
  align-items: center;
  gap: 4px;
  padding: 5px 10px;
  border: none;
  border-radius: 999px;
  background: var(--danger);
  color: #fff;
  font-family: var(--ui);
  font-size: 12px;
  font-weight: 600;
  box-shadow: 0 1px 4px rgba(0, 0, 0, 0.2);
  cursor: pointer;
}
.exit-markdown:hover {
  filter: brightness(1.1);
}
.drop {
  position: absolute;
  inset: 12px;
  display: none;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 10px;
  border: 2.5px dashed var(--shell);
  border-radius: 18px;
  background: color-mix(in srgb, var(--surface) 82%, transparent);
  font-family: var(--rounded);
  font-size: 16px;
  font-weight: 600;
  color: var(--roast);
  pointer-events: none;
}
.pane.file-drop-target-active .drop {
  display: flex;
}
.drop img {
  width: 44px;
  animation: bounce 0.9s ease-in-out infinite alternate;
}
@keyframes bounce {
  to {
    transform: translateY(-8px) rotate(6deg);
  }
}
</style>
