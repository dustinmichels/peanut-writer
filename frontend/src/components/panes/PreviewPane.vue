<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, shallowRef, useTemplateRef, watch } from "vue";
import { AlertTriangle, PanelRightClose } from "lucide-vue-next";
import { togglePreview } from "@/lib/actions";
import { inOrder } from "@/lib/bisect";
import type { PreviewBlocks } from "@/lib/scrollsync";
import { addedNear, nearPages, pageURL, scheduleRender, state } from "@/lib/store";
import type { Theme } from "@bindings/peanut-writer/internal/templates/models";
import {
  refreshSelection,
  type ThemeAdjustment,
  type ThemeRegion,
  type ThemeSelection,
} from "@/lib/theme-inspector";
import ThemePreviewOverlay from "./ThemePreviewOverlay.vue";

const props = defineProps<{
  inspectorTheme?: Theme;
  selection?: ThemeSelection | null;
}>();
const guides = shallowRef(true);
// showSample shows Template Studio's sample text, or the document again, from the top.
function showSample(sample: boolean) {
  if (state.sampleDoc === sample) return;
  state.sampleDoc = sample;
  emit("inspect", null);
  scheduleRender(0);
  scroller.value?.scrollTo({ top: 0 });
}
const noRegions: ThemeRegion[] = [];
const regions = computed(() =>
  props.inspectorTheme
    ? state.pages.map(
        (page) => (page as typeof page & { regions?: ThemeRegion[] }).regions ?? noRegions,
      )
    : [],
);
watch(
  () => state.pages,
  (next, previous) => {
    if (!props.inspectorTheme || !props.selection) return;
    emit(
      "inspect",
      refreshSelection(
        props.selection,
        previous as ((typeof previous)[number] & { regions?: ThemeRegion[] })[],
        next as ((typeof next)[number] & { regions?: ThemeRegion[] })[],
      ),
    );
  },
);

// A page as shown: its SVG, drawn as an image.
interface Page {
  key: string;
  url: string;
  width: number; // points
  height: number;
}

const emit = defineEmits<{
  // pick: a click on a page, at source line `line`, a fraction t of the way
  // to line `next` (0 when there's no next).
  pick: [line: number, next: number, t: number];
  // jump: a click on a table of contents entry, of the heading at `line`.
  jump: [line: number];
  inspect: [selection: ThemeSelection | null];
  adjustTheme: [adjustment: ThemeAdjustment];
}>();

const scroller = useTemplateRef("scroller");
const pages = shallowRef<Page[]>([]);
const paneWidth = ref(600);

// Where each marked block is in the preview, by source line: its page, and
// the top left of its first line in points from the page's top left.
interface Mark {
  page: number;
  x: number;
  y: number;
}
let marks = new Map<number, Mark>();
// Each page's heading links, by line, for the rows' memo: worked out there,
// every row's on every redraw (a page scrolled near), it was most of
// redrawing a 2,600-page list.
let linkLines: string[] = [];
// The marked lines, ascending, whose blocks go down the pages in that order.
let ordered: number[] = [];

// Pages are shown as images: each page's SVG keeps its ids to itself, and
// swapping a whole set at once doesn't flicker. A page whose SVG hasn't
// changed (typing mostly changes one) keeps its image.
watch(
  () => state.pages,
  (next) => {
    const prev = pages.value;
    const old = new Map(prev.map((p) => [p.key, p]));
    addedNear(next.length, prev.length);
    if (prev.length && !next.some((p) => old.has(p.key))) crossfade();
    pages.value = next.map(
      (p) =>
        old.get(p.key) ?? {
          key: p.key,
          url: pageURL(p.key),
          width: p.width,
          height: p.height,
        },
    );
    linkLines = next.map((p) => p.links?.map((l) => l.line).join() ?? "");
    marks = new Map();
    next.forEach((p, page) => {
      for (const { line, x, y } of p.marks ?? [])
        if (!marks.has(line)) marks.set(line, { page, x, y });
    });
    ordered = inOrder(
      [...marks.keys()].sort((a, b) => a - b),
      (a, b) => {
        const [m, n] = [marks.get(a)!, marks.get(b)!];
        return m.page < n.page || (m.page === n.page && m.y < n.y);
      },
    );
  },
);

// crossfade lays a copy of the preview as it is over it and fades the copy
// out, for a whole new set of pages (another focused section): cut over,
// they flashed. Runs before the DOM is updated, so the copy is of the old.
function crossfade() {
  const sc = scroller.value;
  if (!sc || !sc.clientHeight) return;
  const ghost = sc.cloneNode(true) as HTMLElement;
  ghost.removeAttribute("aria-label");
  ghost.setAttribute("aria-hidden", "true");
  Object.assign(ghost.style, {
    position: "absolute",
    top: `${sc.offsetTop}px`,
    left: `${sc.offsetLeft}px`,
    width: `${sc.clientWidth}px`,
    height: `${sc.clientHeight}px`,
    overflow: "hidden",
    pointerEvents: "none",
  });
  sc.after(ghost);
  ghost.scrollTop = sc.scrollTop;
  ghost.scrollLeft = sc.scrollLeft;
  ghost
    .animate([{ opacity: 1 }, { opacity: 0 }], { duration: 160, easing: "ease-in" })
    .finished.finally(() => ghost.remove());
}

const PX = 96 / 72;
const fit = computed(() => {
  const w = pages.value[0]?.width ?? 612;
  return Math.max(0.3, Math.min(2, (paneWidth.value - 56) / (w * PX)));
});
watch(fit, (f) => (state.fitZoom = f), { immediate: true });
const zoom = computed(() => state.zoom || fit.value);

// The pages within a screen of the visible part (nearPages): only they have
// their image. Each page's SVG is a document of its own, and with a long
// document's hundred-odd loaded WebKit stalled for a second or more at a time
// while typing. Scrolled back to, a page's image comes from the cache.
let io: IntersectionObserver | undefined;
function observePage(el: unknown) {
  if (el instanceof Element) io?.observe(el);
}

let ro: ResizeObserver | undefined;
onMounted(() => {
  // Collapsed, the pane has no width; keep fitting to the last one.
  ro = new ResizeObserver(([e]) => {
    if (e.contentRect.width) paneWidth.value = e.contentRect.width;
  });
  ro.observe(scroller.value!);
  io = new IntersectionObserver(
    (entries) => {
      const s = new Set(nearPages.value);
      for (const e of entries) {
        const i = Number((e.target as HTMLElement).dataset.page);
        if (e.isIntersecting) s.add(i);
        else s.delete(i);
      }
      nearPages.value = s;
    },
    { root: scroller.value, rootMargin: "100% 0px" },
  );
  for (const el of scroller.value!.querySelectorAll(".page")) io.observe(el);
});
onBeforeUnmount(() => {
  ro?.disconnect();
  io?.disconnect();
});

// blocks is where the pages show the marked blocks, for scroll sync.
function blocks(): PreviewBlocks {
  const els = scroller.value?.querySelectorAll<HTMLElement>(".page");
  const scale = PX * zoom.value;
  return {
    lines: ordered,
    y(line) {
      const at = marks.get(line);
      const page = at && els?.[at.page];
      return page ? page.offsetTop + at.y * scale : undefined;
    },
  };
}

// clicked finds where in the source a click on page i is, when the panes
// aren't scrolling together (linked, the editor is already there). The block it's in
// is the last one (in source order) starting before it: on an earlier page,
// or above and left of it (in an earlier column, a block lower down is still
// before it, but in the same column one to its right is a nested item or in
// the next column). The click is then as far between that block's line and
// the next block's as it is down the page between them.
function clicked(e: MouseEvent, i: number) {
  if (!pickable.value) return;
  const els = scroller.value?.querySelectorAll<HTMLElement>(".page");
  const el = els?.[i];
  if (!el) return;
  const box = el.getBoundingClientRect();
  const scale = PX * zoom.value;
  const x = (e.clientX - box.left) / scale;
  const y = (e.clientY - box.top) / scale;
  let line = 0;
  for (const [l, m] of marks) {
    if (l > line && (m.page < i || (m.page === i && m.y <= y && m.x <= x))) line = l;
  }
  if (!line) return emit("pick", 1, 0, 0);
  let next = 0;
  for (const l of marks.keys()) if (l > line && (!next || l < next)) next = l;
  // Positions down the whole column of pages, in px.
  const down = (m: Mark) => els[m.page].offsetTop + m.y * scale;
  const from = down(marks.get(line)!);
  const span = next ? down(marks.get(next)!) - from : 0;
  const t = span > 0 ? Math.min(1, Math.max(0, (el.offsetTop + y * scale - from) / span)) : 0;
  emit("pick", line, next, t);
}
// pickable: a click on a page shows that spot in the editor.
const pickable = computed(() => !state.scrollLinked && !state.customizing && !props.inspectorTheme);
defineExpose({ scroller, blocks });
</script>

<template>
  <section class="pane" aria-label="Preview">
    <header>
      <span>{{ inspectorTheme ? "Style preview" : "Preview" }}</span>
      <!-- Customizing needs the preview, so it can't be hidden then. -->
      <button v-if="!state.customizing" title="Hide Preview (⌘R)" @click="togglePreview">
        <PanelRightClose :size="14" />
      </button>
    </header>
    <div v-if="inspectorTheme" class="inspector-toolbar" aria-label="Preview inspector">
      <div class="inspector-tools">
        <span class="inspector-guidance"
          >Click anything on the page to inspect its style. Drag a guide to change spacing; Escape
          cancels.</span
        >
        <span class="inspector-doc" role="group" aria-label="Preview shows">
          <button
            type="button"
            :aria-pressed="!state.sampleDoc"
            title="Your Document: preview the template on this document"
            @click="showSample(false)"
          >
            Your document
          </button>
          <button
            type="button"
            :aria-pressed="state.sampleDoc"
            title="Sample Text: preview the template on placeholder text with one of everything"
            @click="showSample(true)"
          >
            Sample text
          </button>
        </span>
        <button type="button" :aria-pressed="guides" @click="guides = !guides">
          Margin guides
        </button>
        <button type="button" :disabled="!selection" @click="emit('inspect', null)">
          Clear selection
        </button>
      </div>
    </div>
    <div ref="scroller" class="preview">
      <div v-if="state.typstError" class="banner error">
        <AlertTriangle :size="16" />
        <div>
          <b>The preview needs Typst.</b>
          <div>{{ state.typstError }}</div>
        </div>
      </div>
      <div v-else-if="state.renderError" class="banner">
        <AlertTriangle :size="16" />
        <div>
          <b>Peanut couldn't typeset the latest changes.</b>
          <pre>{{ state.renderError }}</pre>
        </div>
      </div>
      <div class="pages" :class="{ pickable }">
        <!-- Memoized: scrolling changes nearPages, a render a page or two;
             redrawing all of a long document's rows each time stalled frames. -->
        <div
          v-for="(p, i) in pages"
          :key="i"
          v-memo="[
            p,
            zoom,
            nearPages.has(i),
            linkLines[i],
            inspectorTheme,
            selection,
            guides,
            regions[i],
          ]"
          :ref="observePage"
          :data-page="i"
          class="page"
          :style="{
            width: `${p.width * PX * zoom}px`,
            height: `${p.height * PX * zoom}px`,
          }"
          @click="clicked($event, i)"
        >
          <img v-if="nearPages.has(i)" :src="p.url" :alt="`Page ${i + 1}`" draggable="false" />
          <!-- From state.pages: a page kept for its looks may have moved lines. -->
          <button
            v-for="(l, j) in inspectorTheme ? [] : (state.pages[i]?.links ?? [])"
            :key="j"
            class="goto"
            title="Go to Heading: jump to it in the document"
            :style="{
              left: `${l.x * PX * zoom}px`,
              top: `${l.y * PX * zoom}px`,
              width: `${l.w * PX * zoom}px`,
              height: `${l.h * PX * zoom}px`,
            }"
            @click.stop="emit('jump', l.line)"
          />
          <ThemePreviewOverlay
            v-if="inspectorTheme && nearPages.has(i)"
            :page="i"
            :width="p.width"
            :height="p.height"
            :scale="PX * zoom"
            :regions="regions[i] ?? noRegions"
            :theme="inspectorTheme"
            :selection="selection"
            :guides="guides"
            @inspect="emit('inspect', $event)"
            @adjust-theme="emit('adjustTheme', $event)"
          />
        </div>
        <div v-if="!pages.length && !state.renderError && !state.typstError" class="empty">
          <img src="/peanut.svg" alt="" />
          <span>Typesetting…</span>
        </div>
      </div>
    </div>
  </section>
</template>

<style scoped>
.pane {
  position: relative;
  display: flex;
  flex-direction: column;
  min-width: 0;
  min-height: 0;
}
header {
  display: flex;
  flex: none;
  align-items: center;
  justify-content: space-between;
  height: 30px;
  padding: 0 6px 0 12px;
  font-family: var(--rounded);
  font-weight: 650;
  color: var(--roast);
  background: var(--grain), var(--canvas);
  border-bottom: 1px solid var(--border-strong);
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
header button:hover {
  background: var(--hover);
}
.inspector-toolbar {
  flex: none;
  padding: 8px 12px;
  border-bottom: 1px solid var(--border-strong);
  background: var(--surface);
  font-size: 11px;
}
.inspector-tools {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px;
}
.inspector-guidance {
  flex: 1 1 200px;
  color: var(--quote);
}
.inspector-tools button {
  border: 1px solid var(--border-strong);
  border-radius: 5px;
  padding: 4px 7px;
  background: transparent;
  color: var(--quote);
  font: inherit;
  cursor: pointer;
}
.inspector-doc {
  display: inline-flex;
}
.inspector-doc button:first-child {
  border-radius: 5px 0 0 5px;
}
.inspector-doc button:last-child {
  margin-left: -1px;
  border-radius: 0 5px 5px 0;
}
.inspector-doc button[aria-pressed="true"] {
  position: relative;
}
.inspector-tools button[aria-pressed="true"] {
  color: var(--focus);
  border-color: var(--focus);
  background: color-mix(in srgb, var(--focus) 7%, transparent);
}
.inspector-tools button:disabled {
  opacity: 0.45;
  cursor: default;
}
.inspector-tools button:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 2px;
}
.preview {
  flex: 1;
  position: relative;
  min-width: 0;
  overflow: auto;
  background: var(--grain), var(--canvas);
}
.pages {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 18px;
  padding: 24px 28px 48px;
  min-width: min-content;
}
.page {
  position: relative;
  flex: none;
  background: white;
  box-shadow:
    0 1px 2px rgba(60, 35, 15, 0.12),
    0 8px 24px -6px rgba(60, 35, 15, 0.2);
}
.pickable .page {
  cursor: pointer;
}
.goto {
  position: absolute;
  padding: 0;
  border: 0;
  border-radius: 3px;
  background: transparent;
  cursor: pointer;
}
.goto:hover {
  background: var(--hover);
}
.page img {
  display: block;
  width: 100%;
  height: 100%;
}
.banner {
  position: sticky;
  top: 10px;
  z-index: 5;
  display: flex;
  gap: 10px;
  margin: 10px 16px 0;
  padding: 10px 14px;
  border-radius: 12px;
  background: var(--warn-bg);
  border: 1px solid var(--warn-border);
  color: var(--warn-ink);
  box-shadow: var(--shadow);
}
.banner.error {
  background: var(--error-bg);
  border-color: var(--error-border);
  color: var(--danger);
}
.banner svg {
  flex: none;
  margin-top: 2px;
}
.banner pre {
  margin: 4px 0 0;
  white-space: pre-wrap;
  font-family: var(--mono);
  font-size: 11.5px;
  max-height: 120px;
  overflow: auto;
  user-select: text;
}
.empty {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 10px;
  margin-top: 25vh;
  font-family: var(--rounded);
  color: var(--muted);
}
.empty img {
  width: 48px;
  animation: wobble 1s ease-in-out infinite alternate;
}
@keyframes wobble {
  from {
    transform: rotate(-8deg);
  }
  to {
    transform: rotate(8deg);
  }
}
</style>
