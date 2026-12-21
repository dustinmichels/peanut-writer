<script setup lang="ts">
import { computed, onMounted, onUpdated, useTemplateRef, watch } from "vue";
import { Focus, PanelLeftClose } from "lucide-vue-next";
import {
  outlineDepth,
  outlineLevels,
  sectionOf,
  setOutlineDepth,
  toggleFocusSection,
  toggleOutline,
} from "@/lib/actions";
import { headingMenu } from "@/lib/editor/widgets/marks";
import { editor, state } from "@/lib/store";

const emit = defineEmits<{ jump: [line: number] }>();

// Indent relative to the document's top heading level.
const top = computed(() => Math.min(...state.outline.map((h) => h.level)));

// The outline indices of the headings within the levels shown.
const levels = computed(outlineLevels);
const depth = computed(() => Math.min(state.outlineDepth, levels.value));
const shown = computed(() =>
  state.outline.flatMap((h, i) => (h.level - top.value < depth.value ? [i] : [])),
);
// How many hidden headings each shown one folds away, by outline index.
const folded = computed(() => {
  const n: number[] = [];
  let last = -1;
  state.outline.forEach((h, i) => {
    if (h.level - top.value < depth.value) last = i;
    else if (last >= 0) n[last] = (n[last] ?? 0) + 1;
  });
  return n;
});

// Focused on a section, its headings (the focused one and those under it, up
// to the next of its level or above) are boxed, as outline indices [from, to).
const section = computed(() => {
  if (!state.focusSection) return null;
  const from = state.outline.findIndex((h) => h.line === state.focusedHeading);
  if (from < 0) return null;
  const level = state.outline[from].level;
  const next = state.outline.findIndex((h, i) => i > from && h.level <= level);
  return { from, to: next < 0 ? state.outline.length : next };
});
const inSection = (i: number) => !!section.value && i >= section.value.from && i < section.value.to;
// The section's first and last shown headings, where its box opens and closes.
const boxEnds = computed(() => {
  const s = shown.value.filter(inSection);
  return { first: s[0], last: s[s.length - 1] };
});

// state.pickedHeading is the heading last picked in the outline while it has
// focus (the status bar counts its section); the editor may not scroll to it
// (a short document, the end of one), so it isn't tracked.

// The highlighted heading is the picked one, else the one the editor is
// scrolled to; focused on a section, the section's own heading until the
// editor reaches one inside it.
const current = computed(() => {
  if (state.pickedHeading !== null) return state.pickedHeading;
  const s = section.value;
  if (!s) return state.currentHeading;
  const i = state.outline.findIndex((h) => h.line === state.currentHeading);
  return inSection(i) ? state.currentHeading : state.outline[s.from].line;
});
// With deeper levels hidden, a hidden current heading lights the shown one
// whose section holds it.
const currentShown = computed(() => {
  const i = state.outline.findIndex((h) => h.line === current.value);
  const j = shown.value.findLast((k) => k <= i);
  return j === undefined ? current.value : state.outline[j].line;
});

// The current heading is lit here, not in the template: the highlight moves
// with every heading scrolled past, and drawing the list again for it (its
// memo checked row by row) took a fifth of a fast scroll's time with a long
// document's thousands of headings.
const list = useTemplateRef("list");
let lit: Element | undefined;
function light() {
  const i = state.outline.findIndex((h) => h.line === currentShown.value);
  const el = list.value?.children[i]?.firstElementChild ?? undefined;
  nav.value?.classList.toggle("lost", !el);
  if (el === lit && el?.classList.contains("current")) return;
  lit?.classList.remove("current");
  lit?.removeAttribute("aria-current");
  lit = el;
  el?.classList.add("current");
  el?.setAttribute("aria-current", "location");
}
// A row drawn again gets its classes from the template, without the light.
onMounted(light);
onUpdated(light);
// Keep the current heading in view in a long outline.
watch(
  currentShown,
  () => {
    light();
    lit?.scrollIntoView({ block: "nearest" });
  },
  { flush: "post" },
);

// Clicking the outline focuses it (jumping focuses the editor, so take it
// back); then j/k or ↓/↑ step through the headings and Enter edits below the
// highlighted heading (like Jupyter's edit mode). Esc only enters the outline.
const nav = useTemplateRef("nav");
function show(line: number) {
  emit("jump", line);
  // After the jump: its focusing the editor clears picked.
  state.pickedHeading = line;
  nav.value?.focus({ preventScroll: true });
}
// Right-clicking a heading pops out the levels it can take.
function levelMenu(e: MouseEvent, line: number, level: number) {
  const v = editor.value;
  if (!v) return;
  e.preventDefault();
  headingMenu(v, e.clientX, e.clientY, level, () => v.state.doc.line(line));
}
function key(e: KeyboardEvent) {
  // ← and → (or ⌘← and ⌘→, as in Zed) show a level fewer or more.
  const l = { ArrowLeft: -1, ArrowRight: 1 }[e.key] as -1 | 1 | undefined;
  if (l && !e.ctrlKey && !e.altKey && !e.shiftKey) {
    e.preventDefault();
    return outlineDepth(l);
  }
  // ⇧⌘] and ⇧⌘[ step to the next or previous top-level section (e.code: Shift makes e.key a brace).
  const step = { BracketRight: 1, BracketLeft: -1 }[e.code];
  if (step && e.metaKey && e.shiftKey && !e.ctrlKey && !e.altKey) {
    e.preventDefault();
    const tops = state.outline.filter((h) => h.level === top.value);
    const at = sectionOf(current.value ?? 0) ?? 0;
    const to =
      step > 0
        ? tops.find((h) => h.line > (current.value ?? 0))
        : tops.findLast((h) => h.line < at);
    if (to) show(to.line);
    return;
  }
  if (e.metaKey || e.ctrlKey || e.altKey) return;
  // The header's and focus toggle's buttons keep Enter.
  if (e.key === "Enter" && !(e.target as Element).closest("header, .focus")) {
    e.preventDefault();
    const v = editor.value;
    const l = current.value;
    if (v && l && l < v.state.doc.lines)
      v.dispatch({ selection: { anchor: v.state.doc.line(l + 1).from } });
    return v?.focus();
  }
  const d = { j: 1, ArrowDown: 1, k: -1, ArrowUp: -1 }[e.key] ?? 0;
  const s = shown.value;
  if (!d || !s.length) return;
  e.preventDefault();
  const i = s.findIndex((k) => state.outline[k].line === currentShown.value);
  show(state.outline[s[Math.max(0, Math.min(s.length - 1, i + d))]].line);
}
</script>

<template>
  <nav
    id="outline"
    ref="nav"
    class="outline"
    aria-label="Outline"
    tabindex="-1"
    @keydown="key"
    @focusout="(e) => nav?.contains(e.relatedTarget as Node) || (state.pickedHeading = null)"
  >
    <header>
      <span>Outline</span>
      <div class="tools">
        <div
          v-if="levels > 1"
          class="levels"
          role="group"
          aria-label="Heading levels shown"
          title="Heading levels shown: ⌘← fewer, ⌘→ more (⌥⌘[ / ⌥⌘])"
        >
          <button
            v-for="k in levels"
            :key="k"
            :class="{ on: k <= depth }"
            :aria-pressed="k === depth"
            :title="`Show headings down to H${top + k - 1}`"
            @click="setOutlineDepth(k)"
          >
            H{{ top + k - 1 }}
          </button>
        </div>
        <button title="Hide Outline (⇧⌘B)" @click="toggleOutline">
          <PanelLeftClose :size="14" />
        </button>
      </div>
    </header>
    <button
      v-if="state.outline.length"
      class="focus"
      :aria-pressed="state.focusSection"
      title="Focus on Section: dim everything but the section you're in (⇧⌘F)"
      @click="toggleFocusSection"
    >
      <Focus :size="14" />
      <span>Focus on section</span>
      <kbd>⇧⌘F</kbd>
    </button>
    <ul v-if="state.outline.length" ref="list">
      <li
        v-for="(h, i) in state.outline"
        v-show="h.level - top < depth"
        :key="i"
        v-memo="[
          h.line,
          h.level,
          h.text,
          top,
          depth,
          folded[i],
          inSection(i),
          !!section,
          i === boxEnds.first,
          i === boxEnds.last,
        ]"
        :class="{
          sect: inSection(i),
          dim: section && !inSection(i),
          first: i === boxEnds.first,
          last: i === boxEnds.last,
        }"
      >
        <button
          :class="{ top: h.level === top }"
          :style="{ paddingLeft: `${10 + (h.level - top) * 12}px` }"
          :title="h.text"
          @click="show(h.line)"
          @contextmenu="levelMenu($event, h.line, h.level)"
        >
          <span class="text">{{ h.text }}</span>
          <span
            v-if="folded[i]"
            class="folded"
            :title="`${folded[i]} heading${folded[i] > 1 ? 's' : ''} folded inside`"
            >{{ folded[i] }}</span
          >
        </button>
      </li>
    </ul>
    <p v-else class="empty">Headings show up here. Start a line with <code>#</code> to add one.</p>
    <footer class="keys" aria-hidden="true">
      <kbd>↑</kbd> <kbd>↓</kbd> move · <kbd>⇧⌘[</kbd> <kbd>⇧⌘]</kbd> section · <kbd>⌘←</kbd>
      <kbd>⌘→</kbd> levels · <kbd>⏎</kbd> edit
    </footer>
  </nav>
</template>

<style scoped>
.outline {
  display: flex;
  flex-direction: column;
  min-height: 0;
  background: var(--grain), var(--panel);
  border-right: 1px solid var(--border);
  outline: none;
}
/* Shown while the outline has focus: the keys it takes. */
.keys {
  display: none;
  padding: 4px 12px;
  font-size: 11px;
  color: var(--muted);
  border-top: 1px solid var(--border);
}
.outline:focus-within .keys {
  display: block;
}
/* Focused with no heading highlighted (above the first one), so the focus
   still shows. Inset so the layout doesn't shift. */
.outline.lost:focus-within {
  box-shadow: inset 0 0 0 2px var(--danger);
}
/* Focused, the current heading is filled like a selected row in a macOS
   sidebar: the keys act on it. */
.outline:focus-within li button.current {
  background: var(--accent);
  color: #fff;
  box-shadow: none;
}
kbd {
  padding: 0 3px;
  margin-right: 2px;
  border: 1px solid var(--border-strong);
  border-radius: 3px;
  font-family: var(--mono);
  font-size: 10px;
}
header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  height: 30px;
  padding: 0 6px 0 12px;
  font-family: var(--rounded);
  font-weight: 650;
  color: var(--roast);
  border-bottom: 1px solid var(--border);
}
header button {
  display: grid;
  place-items: center;
  width: 22px;
  height: 22px;
  border: 0;
  border-radius: 5px;
  background: transparent;
  color: var(--quote);
}
header button:hover:not(:disabled) {
  background: var(--hover);
}
header button:disabled {
  opacity: 0.35;
}
.tools {
  display: flex;
  align-items: center;
  gap: 4px;
}
/* The levels shown, as a segmented bar filled up to the depth. */
.levels {
  display: flex;
  border: 1px solid var(--border);
  border-radius: 5px;
  overflow: hidden;
}
header .levels button {
  width: auto;
  height: 18px;
  padding: 0 4px;
  border-radius: 0;
  font-family: var(--mono);
  font-size: 9.5px;
  font-weight: 500;
  color: var(--muted);
}
header .levels button + button {
  border-left: 1px solid var(--border);
}
header .levels button.on {
  background: color-mix(in srgb, var(--accent) 14%, transparent);
  color: var(--roast);
}
header .levels button[aria-pressed="true"] {
  font-weight: 700;
}
/* A soft pill that takes the section box's blue while on. */
.focus {
  display: flex;
  align-items: center;
  gap: 7px;
  margin: 6px 6px 0;
  padding: 5px 8px;
  border: 1px solid var(--border);
  border-radius: 7px;
  background: transparent;
  color: var(--quote);
  font: inherit;
  text-align: left;
  transition:
    background 0.15s,
    border-color 0.15s,
    color 0.15s;
}
.focus span {
  flex: 1;
}
.focus kbd {
  margin: 0;
  border-color: var(--border);
  color: var(--muted);
}
.focus:hover {
  background: var(--hover);
}
.focus[aria-pressed="true"] {
  border-color: color-mix(in srgb, var(--focus) 45%, transparent);
  background: color-mix(in srgb, var(--focus) 12%, transparent);
  color: var(--focus);
}
.focus[aria-pressed="true"] kbd {
  border-color: color-mix(in srgb, var(--focus) 35%, transparent);
  color: inherit;
}
/* Focused on a section, the headings outside it recede. */
li.dim button {
  opacity: 0.45;
  transition: opacity 0.15s;
}
li.dim button:hover {
  opacity: 0.8;
}
ul {
  flex: 1;
  margin: 0;
  padding: 6px 0;
  overflow: auto;
  list-style: none;
}
/* The box around the focused section's headings, drawn over them so the
   current heading's highlight doesn't hide it. */
li.sect {
  position: relative;
}
li.sect::after {
  content: "";
  position: absolute;
  inset: 0 4px;
  border: 1.5px solid var(--focus);
  border-block-width: 0;
  pointer-events: none;
}
li.sect.first::after {
  border-top-width: 1.5px;
  border-top-left-radius: 6px;
  border-top-right-radius: 6px;
}
li.sect.last::after {
  border-bottom-width: 1.5px;
  border-bottom-left-radius: 6px;
  border-bottom-right-radius: 6px;
}
/* Inside the box, hover and the current highlight stay within it. */
li.sect button {
  clip-path: inset(0 5.5px);
}
li button {
  display: flex;
  align-items: center;
  gap: 6px;
  width: 100%;
  padding: 4px 10px;
  border: 0;
  background: transparent;
  color: var(--ink);
  font: inherit;
  text-align: left;
  white-space: nowrap;
}
li button .text {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
}
/* A heading with deeper ones folded away shows how many, faintly. */
.folded {
  flex: none;
  min-width: 16px;
  padding: 0 4px;
  border-radius: 8px;
  background: var(--hover);
  color: var(--muted);
  font-size: 10px;
  font-weight: 500;
  line-height: 15px;
  text-align: center;
  font-variant-numeric: tabular-nums;
}
li button.current .folded {
  background: color-mix(in srgb, currentColor 14%, transparent);
  color: inherit;
  opacity: 0.75;
}
li button.top {
  font-weight: 600;
}
li button:hover {
  background: var(--hover);
}
li button.current {
  background: var(--active);
  color: var(--roast);
  box-shadow: inset 2px 0 var(--accent);
}
.empty {
  margin: 12px;
  color: var(--muted);
  line-height: 1.5;
}
.empty code {
  font-family: var(--mono);
}
</style>
