<script setup lang="ts">
import {
  computed,
  nextTick,
  onBeforeUnmount,
  reactive,
  ref,
  toRaw,
  useTemplateRef,
  watch,
} from "vue";
import {
  AlignCenter,
  AlignLeft,
  AlignRight,
  Link2,
  Undo2,
  Redo2,
  MousePointer2,
  Unlink2,
  X,
} from "lucide-vue-next";
import { DocService } from "@bindings/peanut-writer";
import type {
  HeadingStyle,
  Template,
  Theme,
} from "@bindings/peanut-writer/internal/templates/models";
import {
  openThemeStudio,
  removeCustomTemplate,
  setTemplateBase,
  setTemplateTheme,
  updateTemplateTheme,
} from "@/lib/actions";
import { errorText, state, toast } from "@/lib/store";
import FontSelect from "@/components/ui/FontSelect.vue";
import Segmented from "./studio/Segmented.vue";
import Slider from "./studio/Slider.vue";
import ColorField from "./studio/ColorField.vue";
import {
  regionLabel,
  sectionForRegion,
  studioReads,
  type ThemeAdjustment,
  type ThemeSelection,
} from "@/lib/theme-inspector";

const props = defineProps<{
  selection?: ThemeSelection | null;
  adjustment?: ThemeAdjustment | null;
}>();
const emit = defineEmits<{
  draftTheme: [theme: Theme];
  clearSelection: [];
}>();

// Template Studio: every part of the document's own theme, shown in place of the
// editor; the preview beside it shows each change.

type Full = Theme & { headings: HeadingStyle[]; bullets: string[] };

// Three heading levels to edit (deeper ones are drawn as the last, so a copy
// of it changes nothing), and a bullet.
function filled(t: Theme): Full {
  const headings = t.headings?.length ? t.headings : [];
  while (headings.length && headings.length < 3)
    headings.push({ ...headings[headings.length - 1] });
  return { ...t, headings, bullets: t.bullets?.length ? t.bullets : ["•"] };
}

// The theme, edited here; saved whole (and the preview redrawn) shortly after
// each change.
const theme = reactive<Full>(filled(structuredClone(toRaw(state.custom!.theme!))));
emit("draftTheme", theme);

const undoStack = ref<Theme[]>([]);
const redoStack = ref<Theme[]>([]);
let checkpoint: Theme = structuredClone(toRaw(theme));
let gesture: Theme | undefined;
let gestureLinked = false;
const pending = ref(false);
let restoring = false;
let timer: ReturnType<typeof setTimeout> | undefined;
// The document the waiting change was made in.
let changedIn = "";
function save() {
  clearTimeout(timer);
  timer = undefined;
  pending.value = false;
  // Not if another document has opened since (which closes this pane): the
  // change would go to its template.
  if (state.path === changedIn) {
    const next = structuredClone(toRaw(theme));
    if (!gesture) remember(next);
    setTemplateTheme(next);
  }
}
function remember(next: Theme) {
  if (JSON.stringify(checkpoint) === JSON.stringify(next)) return;
  undoStack.value.push(checkpoint);
  if (undoStack.value.length > 50) undoStack.value.shift();
  redoStack.value = [];
  checkpoint = next;
}
function changed() {
  emit("draftTheme", theme);
  if (restoring) return;
  clearTimeout(timer);
  changedIn = state.path;
  pending.value = true;
  timer = setTimeout(save, 150);
}
function flush() {
  if (timer !== undefined) save();
}
watch(theme, changed, { flush: "sync" });
function travel(back: boolean) {
  flush();
  const from = back ? undoStack : redoStack;
  const to = back ? redoStack : undoStack;
  const target = from.value.pop();
  if (!target) return;
  to.value.push(checkpoint);
  checkpoint = structuredClone(toRaw(target));
  restoring = true;
  Object.assign(theme, filled(structuredClone(toRaw(target))));
  restoring = false;
  setTemplateTheme(structuredClone(toRaw(theme)));
}
// Leaving with a change still waiting saves it.
onBeforeUnmount(flush);

const fonts = ref<string[]>([]);
DocService.Fonts()
  .then((f) => (fonts.value = f ?? []))
  .catch((e) => toast(`Fonts: ${errorText(e)}`, "error"));

const base = computed(() => state.templates.find((t) => t.id === state.custom?.base));
// A template made in Template Studio can take this theme back.
const updatable = computed(() =>
  base.value && !base.value.builtin && base.value.theme ? base.value : undefined,
);

function remove() {
  clearTimeout(timer);
  timer = undefined;
  removeCustomTemplate();
}
function update(id: string) {
  flush();
  updateTemplateTheme(id);
}
// A change still waiting is saved first, so the new template has it.
function saveAsTemplate() {
  flush();
  state.dialog = { kind: "saveTemplate" };
}

// Start from…: another template's whole look, once confirmed.
const picking = ref(false);
const replacing = ref<Template>();
const starts = computed(() => state.templates.filter((t) => t.id !== "custom"));
const picker = useTemplateRef("picker");
const replace = useTemplateRef("replace");
function closePicker() {
  picking.value = false;
  replacing.value = undefined;
}
// A click or focus outside the menu closes it.
function outside(e: Event) {
  if (!picker.value?.contains(e.target as Node)) closePicker();
}
function pickerFocusOut(e: FocusEvent) {
  const to = e.relatedTarget as Node | null;
  if (to && !picker.value?.contains(to)) closePicker();
}
watch(picking, (open) =>
  open
    ? addEventListener("pointerdown", outside, true)
    : removeEventListener("pointerdown", outside, true),
);
onBeforeUnmount(() => removeEventListener("pointerdown", outside, true));
watch(replacing, (t) => t && nextTick(() => replace.value?.focus()));
async function startFrom(t: Template) {
  closePicker();
  try {
    Object.assign(theme, filled(await DocService.TemplateTheme(t.id)));
    level.value = Math.min(level.value, theme.headings.length - 1);
    linked.value = sameMargins();
    // A template that draws itself is drawn by its own Typst: based on it,
    // or no longer on one. Undo can't cross the change of drawing.
    if (t.studio || state.custom?.studio) {
      flush();
      setTemplateBase(t.id);
      undoStack.value = [];
      redoStack.value = [];
      checkpoint = structuredClone(toRaw(theme));
    }
    toast(`Started over from ${t.name}.`, "success");
  } catch (e) {
    toast(`Start from ${t.name}: ${errorText(e)}`, "error");
  }
}

// A template that draws itself reads only some settings (its template.json's
// "studio"), so only those are offered; a theme Studio draws reads them all.
const reads = computed(() => studioReads(state.custom?.studio));
const has = (...keys: string[]) => !reads.value || keys.some((k) => reads.value!.has(k));

// Sections, with the settings in each.
const sections = [
  {
    id: "page",
    label: "Page",
    keys: [
      "paper",
      "marginTop",
      "marginBottom",
      "marginLeft",
      "marginRight",
      "columns",
      "columnGap",
    ],
  },
  {
    id: "header",
    label: "Header & footer",
    keys: [
      "headerAlign",
      "headerSize",
      "headerColor",
      "headerItalic",
      "headerRule",
      "pageNumbers",
      "pageNumberAlign",
    ],
  },
  {
    id: "text",
    label: "Text",
    keys: [
      "bodyFont",
      "headingFont",
      "monoFont",
      "fontSize",
      "textColor",
      "accentColor",
      "lineSpacing",
      "paragraphSpacing",
      "firstLineIndent",
      "justify",
      "hyphenate",
    ],
  },
  {
    id: "title",
    label: "Title block",
    keys: [
      "titleSize",
      "titleColor",
      "titleBold",
      "titleCase",
      "titleAlign",
      "titleRule",
      "subtitleSize",
      "subtitleColor",
      "subtitleItalic",
      "bylineSize",
      "bylineColor",
      "bylineCase",
      "titleSpaceBelow",
    ],
  },
  {
    id: "headings",
    label: "Headings",
    keys: ["headings", "headingNumbers", "headingIcon", "chapterBreak"],
  },
  { id: "lists", label: "Lists", keys: ["bullets", "bulletColor", "listIndent"] },
  {
    id: "links",
    label: "Links & quotes",
    keys: ["linkColor", "linkUnderline", "quoteStyle", "quoteColor", "quoteItalic"],
  },
  { id: "code", label: "Code", keys: ["codeFill", "codeSize", "codeRadius"] },
  {
    id: "tables",
    label: "Tables",
    keys: [
      "tableStyle",
      "tableRuleColor",
      "tableSize",
      "tableHeaderFill",
      "tableHeaderColor",
      "tableHeaderBold",
      "tableStripeFill",
    ],
  },
  {
    id: "captions",
    label: "Captions & footnotes",
    keys: [
      "captionSize",
      "captionColor",
      "captionItalic",
      "captionLabel",
      "captionAlign",
      "tableCaptionTop",
      "footnoteSize",
    ],
  },
] as const;
type Section = (typeof sections)[number]["id"];
const shown = computed(() => sections.filter((s) => has(...s.keys)));
const section = ref<Section>("page");
// A section the template doesn't read (picked on the page) shows the first.
watch(
  [section, shown],
  () => {
    if (!shown.value.some((s) => s.id === section.value) && shown.value.length)
      section.value = shown.value[0].id;
  },
  { immediate: true },
);
const current = computed(() => sections.find((s) => s.id === section.value)!);
const selectedLabel = computed(() =>
  props.selection ? regionLabel(props.selection.region) : "Whole document",
);
function browse(id: Section) {
  emit("clearSelection");
  section.value = id;
}

// The choices, as the backend's (internal/templates: Aligns, Cases, Weights,
// HeadingRules, PageNumberStyles, QuoteStyles, TableStyles, CaptionLabels,
// Bullets, HeadingIcons, HeadingNumbers).
const aligns = [
  { value: "left", label: "Left", icon: AlignLeft },
  { value: "center", label: "Center", icon: AlignCenter },
  { value: "right", label: "Right", icon: AlignRight },
];
const cases = [
  { value: "none", label: "As typed", text: "Aa" },
  { value: "upper", label: "All caps", text: "AA" },
  { value: "smallcaps", label: "Small caps", text: "Aᴀ" },
];
const weights = [
  { value: "regular", label: "Regular" },
  { value: "medium", label: "Medium" },
  { value: "bold", label: "Bold" },
];
const rules = [
  { value: "none", label: "None" },
  { value: "below", label: "Below" },
  { value: "above", label: "Above" },
];
const pageNumberStyles = [
  { value: "none", label: "None" },
  { value: "1", label: "1" },
  { value: "page", label: "Page 1" },
  { value: "of", label: "1 of 9" },
  { value: "dash", label: "– 1 –" },
];
const quoteStyles = [
  { value: "bar", label: "Bar" },
  { value: "indent", label: "Indent" },
  { value: "box", label: "Box" },
];
const tableStyles = [
  { value: "ruled", label: "Ruled" },
  { value: "grid", label: "Grid" },
  { value: "lines", label: "Lines" },
  { value: "minimal", label: "Minimal" },
];
const captionLabels = [
  { value: "plain", label: "Plain" },
  { value: "bold", label: "Bold" },
  { value: "smallcaps", label: "Small caps" },
  { value: "accent", label: "Accent" },
];
const bulletChoices = ["•", "◦", "▪", "■", "●", "–", "➤", "✓", "★"].map((b) => ({
  value: b,
  label: b,
}));
const icons = [
  { value: "none", label: "None" },
  { value: "peanut", label: "Peanut", text: "🥜" },
  ...["§", "❧", "◆", "▸", "★", "✦"].map((i) => ({ value: i, label: i })),
];
const numberings = [
  { value: "none", label: "None" },
  { value: "1.1", label: "1, 1.1, 1.1.1", text: "1.1" },
  { value: "I.1", label: "I, I.1, I.1.1", text: "I.1" },
  { value: "I.A.1", label: "I, I.A, I.A.1", text: "I.A.1" },
  { value: "A.1", label: "A, A.1, A.1.1", text: "A.1" },
];
const papers = [
  { value: "letter", label: "Letter" },
  { value: "a4", label: "A4" },
];
const columnCounts = [1, 2, 3].map((n) => ({ value: n, label: String(n) }));

// Margins, one value for all four while linked.
const sameMargins = () =>
  new Set([theme.marginTop, theme.marginBottom, theme.marginLeft, theme.marginRight]).size === 1;
const linked = ref(sameMargins());
const allMargins = computed({
  get: () => theme.marginTop,
  set: (v: number) => {
    theme.marginTop = theme.marginBottom = theme.marginLeft = theme.marginRight = v;
  },
});
function toggleLinked() {
  linked.value = !linked.value;
  if (linked.value) allMargins.value = theme.marginTop;
}

// Heading levels.
const level = ref(0);
const levels = computed(() =>
  theme.headings.map((_, i) => ({
    value: i,
    label: `Level ${i + 1}`,
    text: `H${i + 1}`,
  })),
);
const heading = computed(() => theme.headings[level.value]);

const panel = useTemplateRef("panel");
watch(
  () => {
    const r = props.selection?.region;
    return r ? `${r.kind}:${r.level}:${r.line}` : "";
  },
  async () => {
    const picked = props.selection;
    if (!picked) return;
    section.value = sectionForRegion(picked.region);
    if (picked.region.kind === "heading")
      level.value = Math.max(0, Math.min(picked.region.level - 1, theme.headings.length - 1));
    await nextTick();
    const group = panel.value?.querySelector<HTMLElement>(
      `[data-inspector="${picked.region.kind}"]`,
    );
    if (group && panel.value) panel.value.scrollTop = group.offsetTop - panel.value.offsetTop;
    else panel.value?.scrollTo({ top: 0 });
  },
);
watch(
  () => props.adjustment,
  (change) => {
    if (!change) return;
    if (change.phase === "start") {
      flush();
      gesture = structuredClone(toRaw(theme));
      gestureLinked = linked.value;
      return;
    }
    if (change.phase === "cancel" && gesture) {
      clearTimeout(timer);
      timer = undefined;
      pending.value = false;
      restoring = true;
      Object.assign(theme, filled(gesture));
      linked.value = gestureLinked;
      restoring = false;
      gesture = undefined;
      setTemplateTheme(structuredClone(toRaw(theme)));
      return;
    }
    if (change.key === "spaceAbove" || change.key === "spaceBelow") {
      const index = Math.max(0, Math.min((change.level ?? 1) - 1, theme.headings.length - 1));
      theme.headings[index][change.key] = change.value;
      level.value = index;
      section.value = "headings";
    } else {
      theme[change.key] = change.value;
      if (change.key.startsWith("margin")) {
        linked.value = false;
        section.value = "page";
      }
    }
    if (change.phase === "end") {
      flush();
      gesture = undefined;
      remember(structuredClone(toRaw(theme)));
    }
  },
  { flush: "sync" },
);

function addBullet() {
  theme.bullets.push(theme.bullets[theme.bullets.length - 1]);
}
</script>

<template>
  <section class="studio" aria-labelledby="studio-title">
    <header>
      <button
        class="close"
        title="Close Template Studio"
        aria-label="Close Template Studio"
        @click="openThemeStudio"
      >
        <X :size="18" :stroke-width="2.5" />
      </button>
      <h2 id="studio-title">Template Studio</h2>
      <p class="hint">Designing this document · {{ base?.name ?? state.custom?.base }}</p>
      <p v-if="reads" class="hint">
        {{ base?.name ?? "This template" }} draws its own artwork; here are the settings it reads.
      </p>
      <div class="history">
        <button
          type="button"
          class="btn"
          :disabled="!undoStack.length && !pending"
          title="Undo the last change"
          @click="travel(true)"
        >
          <Undo2 :size="14" /> Undo
        </button>
        <button
          type="button"
          class="btn"
          :disabled="!redoStack.length || pending"
          title="Redo the change"
          @click="travel(false)"
        >
          <Redo2 :size="14" /> Redo
        </button>
        <span role="status">{{
          pending || state.rendering ? "Updating preview…" : "Live preview"
        }}</span>
      </div>
    </header>

    <div class="selection" aria-live="polite">
      <MousePointer2 :size="17" />
      <div>
        <strong>{{ selectedLabel }}</strong>
        <p v-if="selection">
          {{
            selection.region.kind === "heading"
              ? selection.region.level >= theme.headings.length
                ? `Level ${theme.headings.length} and deeper headings`
                : `Every level ${selection.region.level} heading`
              : selection.region.kind === "figure"
                ? "Caption styles; image layout is set in the figure editor"
                : selection.region.kind === "equation"
                  ? "Inherited text style; edit the formula in the editor"
                  : "Shared style, not just this element"
          }}
          <span> · Page {{ selection.page + 1 }}</span>
        </p>
        <p v-else>Click the page to inspect a style, or choose one below.</p>
      </div>
      <button
        v-if="selection"
        type="button"
        class="mini"
        aria-label="Clear inspected element"
        @click="emit('clearSelection')"
      >
        <X :size="14" />
      </button>
    </div>

    <div class="main">
      <nav class="rail" aria-label="Template Studio sections">
        <button
          v-for="s in shown"
          :key="s.id"
          type="button"
          :aria-current="s.id === section ? 'true' : undefined"
          :title="s.label"
          @click="browse(s.id)"
        >
          <span class="name">{{ s.label }}</span>
        </button>
      </nav>

      <div :key="section" ref="panel" class="panel" role="region" :aria-label="current.label">
        <h3>{{ current.label }}</h3>

        <!-- Page -->
        <template v-if="section === 'page'">
          <div v-if="has('paper')" class="group">
            <Segmented v-model="theme.paper" label="Paper" :options="papers" />
          </div>
          <div v-if="has('marginTop')" class="group">
            <div class="group-head">
              <h4>Margins</h4>
              <button
                type="button"
                class="link"
                :aria-pressed="linked"
                :title="
                  linked
                    ? 'Unlink Margins: set each margin on its own'
                    : 'Link Margins: use one margin for all four sides'
                "
                @click="toggleLinked"
              >
                <component :is="linked ? Link2 : Unlink2" :size="14" />
                {{ linked ? "All sides" : "Each side" }}
              </button>
            </div>
            <Slider
              v-if="linked"
              v-model="allMargins"
              label="All sides"
              :min="0.25"
              :max="3"
              :step="0.05"
              unit="in"
            />
            <template v-else>
              <Slider
                v-model="theme.marginTop"
                label="Top"
                :min="0.25"
                :max="3"
                :step="0.05"
                unit="in"
              />
              <Slider
                v-model="theme.marginBottom"
                label="Bottom"
                :min="0.25"
                :max="3"
                :step="0.05"
                unit="in"
              />
              <Slider
                v-model="theme.marginLeft"
                label="Left"
                :min="0.25"
                :max="3"
                :step="0.05"
                unit="in"
              />
              <Slider
                v-model="theme.marginRight"
                label="Right"
                :min="0.25"
                :max="3"
                :step="0.05"
                unit="in"
              />
            </template>
          </div>
          <div v-if="has('columns', 'columnGap')" class="group">
            <h4>Columns</h4>
            <p class="note">Below the title block.</p>
            <Segmented
              v-if="has('columns')"
              v-model="theme.columns"
              label="Columns"
              :options="columnCounts"
            />
            <Slider
              v-if="has('columnGap')"
              v-model="theme.columnGap"
              label="Gap"
              :min="0"
              :max="1.5"
              :step="0.05"
              unit="in"
            />
          </div>
        </template>

        <!-- Header & footer -->
        <template v-else-if="section === 'header'">
          <div
            v-if="has('headerAlign', 'headerSize', 'headerColor', 'headerItalic', 'headerRule')"
            class="group"
          >
            <h4>Header</h4>
            <p class="note">Shows the document's header property at the top of each page.</p>
            <Segmented
              v-if="has('headerAlign')"
              v-model="theme.headerAlign"
              label="Align"
              :options="aligns"
            />
            <Slider
              v-if="has('headerSize')"
              v-model="theme.headerSize"
              label="Size"
              :min="6"
              :max="24"
              :step="0.5"
              unit="pt"
            />
            <ColorField v-if="has('headerColor')" v-model="theme.headerColor" label="Color" />
            <label v-if="has('headerItalic')" class="row"
              ><span>Italic</span
              ><input v-model="theme.headerItalic" type="checkbox" class="switch"
            /></label>
            <label v-if="has('headerRule')" class="row"
              ><span>Rule below</span
              ><input v-model="theme.headerRule" type="checkbox" class="switch"
            /></label>
          </div>
          <div v-if="has('pageNumbers')" class="group" data-inspector="footer">
            <h4>Page numbers</h4>
            <p v-if="!reads" class="note">In the footer, in the header's size and color.</p>
            <Segmented v-model="theme.pageNumbers" label="Style" :options="pageNumberStyles" />
            <Segmented
              v-if="has('pageNumberAlign')"
              v-model="theme.pageNumberAlign"
              label="Align"
              :options="aligns"
            />
          </div>
        </template>

        <!-- Text -->
        <template v-else-if="section === 'text'">
          <div v-if="has('bodyFont', 'headingFont', 'monoFont', 'fontSize')" class="group">
            <h4>Fonts</h4>
            <div v-if="has('bodyFont')" class="row">
              <span>Body</span>
              <FontSelect
                :value="theme.bodyFont"
                :fonts="fonts"
                :inherited="theme.bodyFont"
                label="Body font"
                @change="$event && (theme.bodyFont = $event)"
              />
            </div>
            <div v-if="has('headingFont')" class="row">
              <span>Headings and title</span>
              <FontSelect
                :value="theme.headingFont"
                :fonts="fonts"
                :inherited="theme.headingFont"
                label="Heading font"
                @change="$event && (theme.headingFont = $event)"
              />
            </div>
            <div v-if="has('monoFont')" class="row">
              <span>Code</span>
              <FontSelect
                :value="theme.monoFont"
                :fonts="fonts"
                :inherited="theme.monoFont"
                label="Code font"
                @change="$event && (theme.monoFont = $event)"
              />
            </div>
            <Slider
              v-if="has('fontSize')"
              v-model="theme.fontSize"
              label="Size"
              :min="6"
              :max="72"
              :step="0.5"
              unit="pt"
              :soft="[8, 16]"
            />
          </div>
          <div v-if="has('textColor', 'accentColor')" class="group">
            <h4>Color</h4>
            <ColorField v-if="has('textColor')" v-model="theme.textColor" label="Text" />
            <ColorField v-if="has('accentColor')" v-model="theme.accentColor" label="Accent" />
            <p v-if="!reads" class="note">The accent draws rules, quote bars and heading rules.</p>
          </div>
          <div
            v-if="has('lineSpacing', 'paragraphSpacing', 'firstLineIndent', 'justify', 'hyphenate')"
            class="group"
          >
            <h4>Paragraphs</h4>
            <Slider
              v-if="has('lineSpacing')"
              v-model="theme.lineSpacing"
              label="Line spacing"
              :min="0.8"
              :max="3"
              :step="0.05"
              unit="×"
            />
            <Slider
              v-if="has('paragraphSpacing')"
              v-model="theme.paragraphSpacing"
              label="Space between"
              :min="0"
              :max="48"
              :step="1"
              unit="pt"
              :soft="[0, 24]"
            />
            <Slider
              v-if="has('firstLineIndent')"
              v-model="theme.firstLineIndent"
              label="First-line indent"
              :min="0"
              :max="6"
              :step="0.25"
              unit="em"
              :soft="[0, 4]"
            />
            <label v-if="has('justify')" class="row"
              ><span>Justify</span><input v-model="theme.justify" type="checkbox" class="switch"
            /></label>
            <label v-if="has('hyphenate')" class="row"
              ><span>Hyphenate</span
              ><input v-model="theme.hyphenate" type="checkbox" class="switch"
            /></label>
          </div>
        </template>

        <!-- Title block -->
        <template v-else-if="section === 'title'">
          <div
            v-if="
              has('titleSize', 'titleColor', 'titleBold', 'titleCase', 'titleAlign', 'titleRule')
            "
            class="group"
          >
            <h4>Title</h4>
            <Slider
              v-if="has('titleSize')"
              v-model="theme.titleSize"
              label="Size"
              :min="8"
              :max="96"
              :step="0.5"
              unit="pt"
              :soft="[14, 48]"
            />
            <ColorField v-if="has('titleColor')" v-model="theme.titleColor" label="Color" />
            <label v-if="has('titleBold')" class="row"
              ><span>Bold</span><input v-model="theme.titleBold" type="checkbox" class="switch"
            /></label>
            <Segmented
              v-if="has('titleCase')"
              v-model="theme.titleCase"
              label="Case"
              :options="cases"
            />
            <Segmented
              v-if="has('titleAlign')"
              v-model="theme.titleAlign"
              label="Align"
              :options="aligns"
            />
            <label v-if="has('titleRule')" class="row"
              ><span>Rule below the block</span
              ><input v-model="theme.titleRule" type="checkbox" class="switch"
            /></label>
          </div>
          <div
            v-if="has('subtitleSize', 'subtitleColor', 'subtitleItalic')"
            class="group"
            data-inspector="subtitle"
          >
            <h4>Subtitle</h4>
            <Slider
              v-if="has('subtitleSize')"
              v-model="theme.subtitleSize"
              label="Size"
              :min="6"
              :max="72"
              :step="0.5"
              unit="pt"
              :soft="[8, 28]"
            />
            <ColorField v-if="has('subtitleColor')" v-model="theme.subtitleColor" label="Color" />
            <label v-if="has('subtitleItalic')" class="row"
              ><span>Italic</span
              ><input v-model="theme.subtitleItalic" type="checkbox" class="switch"
            /></label>
          </div>
          <div
            v-if="has('bylineSize', 'bylineColor', 'bylineCase')"
            class="group"
            data-inspector="byline"
          >
            <h4>Byline</h4>
            <p class="note">Author, topic and date.</p>
            <Slider
              v-if="has('bylineSize')"
              v-model="theme.bylineSize"
              label="Size"
              :min="6"
              :max="36"
              :step="0.5"
              unit="pt"
              :soft="[6, 18]"
            />
            <ColorField v-if="has('bylineColor')" v-model="theme.bylineColor" label="Color" />
            <Segmented
              v-if="has('bylineCase')"
              v-model="theme.bylineCase"
              label="Case"
              :options="cases"
            />
          </div>
          <div v-if="has('titleSpaceBelow')" class="group">
            <h4>Spacing</h4>
            <Slider
              v-model="theme.titleSpaceBelow"
              label="Space below"
              :min="0"
              :max="144"
              :step="1"
              unit="pt"
              :soft="[0, 72]"
            />
          </div>
        </template>

        <!-- Headings -->
        <template v-else-if="section === 'headings'">
          <div v-if="has('headings')" class="group">
            <Segmented v-model="level" label="Level" :options="levels" />
            <p v-if="level === theme.headings.length - 1" class="note">
              Deeper levels look like this one.
            </p>
          </div>
          <div v-if="has('headings')" class="group">
            <h4>Level {{ level + 1 }}</h4>
            <Slider
              v-if="has('headings.size')"
              v-model="heading.size"
              label="Size"
              :min="6"
              :max="96"
              :step="0.5"
              unit="pt"
              :soft="[8, 36]"
            />
            <Segmented
              v-if="has('headings.weight')"
              v-model="heading.weight"
              label="Weight"
              :options="weights"
            />
            <label v-if="has('headings.italic')" class="row"
              ><span>Italic</span><input v-model="heading.italic" type="checkbox" class="switch"
            /></label>
            <ColorField v-if="has('headings.color')" v-model="heading.color" label="Color" />
            <Segmented
              v-if="has('headings.case')"
              v-model="heading.case"
              label="Case"
              :options="cases"
            />
            <Segmented
              v-if="has('headings.align')"
              v-model="heading.align"
              label="Align"
              :options="aligns"
            />
            <Slider
              v-if="has('headings.spaceAbove')"
              v-model="heading.spaceAbove"
              label="Space above"
              :min="0"
              :max="96"
              :step="1"
              unit="pt"
              :soft="[0, 48]"
            />
            <Slider
              v-if="has('headings.spaceBelow')"
              v-model="heading.spaceBelow"
              label="Space below"
              :min="0"
              :max="96"
              :step="1"
              unit="pt"
              :soft="[0, 48]"
            />
            <Segmented
              v-if="has('headings.rule')"
              v-model="heading.rule"
              label="Rule"
              :options="rules"
            />
          </div>
          <div v-if="has('headingNumbers', 'headingIcon', 'chapterBreak')" class="group">
            <h4>Every level</h4>
            <Segmented
              v-if="has('headingNumbers')"
              v-model="theme.headingNumbers"
              label="Numbers"
              :options="numberings"
            />
            <Segmented
              v-if="has('headingIcon')"
              v-model="theme.headingIcon"
              label="Icon"
              :options="icons"
            />
            <label v-if="has('chapterBreak')" class="row"
              ><span>Level 1 starts a page</span
              ><input v-model="theme.chapterBreak" type="checkbox" class="switch"
            /></label>
          </div>
        </template>

        <!-- Lists -->
        <template v-else-if="section === 'lists'">
          <div v-if="has('bullets')" class="group">
            <h4>Bullets</h4>
            <p class="note">Deeper levels cycle back to the first.</p>
            <div v-for="(_, i) in theme.bullets" :key="i" class="bullet">
              <Segmented
                v-model="theme.bullets[i]"
                :label="`Level ${i + 1}`"
                :options="bulletChoices"
              />
              <button
                v-if="theme.bullets.length > 1"
                type="button"
                class="mini"
                :aria-label="`Remove level ${i + 1}'s bullet`"
                title="Remove Level"
                @click="theme.bullets.splice(i, 1)"
              >
                <X :size="14" />
              </button>
            </div>
            <button
              v-if="theme.bullets.length < 6"
              type="button"
              class="btn add"
              title="Add Level: set the bullet for one more nesting level"
              @click="addBullet"
            >
              Add a level
            </button>
          </div>
          <div v-if="has('bulletColor', 'listIndent')" class="group">
            <ColorField
              v-if="has('bulletColor')"
              v-model="theme.bulletColor"
              label="Bullet color"
              none="Text's"
            />
            <Slider
              v-if="has('listIndent')"
              v-model="theme.listIndent"
              label="Indent"
              :min="0"
              :max="6"
              :step="0.1"
              unit="em"
              :soft="[0, 3]"
            />
          </div>
        </template>

        <!-- Links & quotes -->
        <template v-else-if="section === 'links'">
          <div v-if="has('linkColor', 'linkUnderline')" class="group">
            <h4>Links</h4>
            <ColorField
              v-if="has('linkColor')"
              v-model="theme.linkColor"
              label="Color"
              none="Text's"
            />
            <label v-if="has('linkUnderline')" class="row"
              ><span>Underline</span
              ><input v-model="theme.linkUnderline" type="checkbox" class="switch"
            /></label>
          </div>
          <div
            v-if="has('quoteStyle', 'quoteColor', 'quoteItalic')"
            class="group"
            data-inspector="quote"
          >
            <h4>Block quotes</h4>
            <Segmented
              v-if="has('quoteStyle')"
              v-model="theme.quoteStyle"
              label="Style"
              :options="quoteStyles"
            />
            <ColorField v-if="has('quoteColor')" v-model="theme.quoteColor" label="Text color" />
            <label v-if="has('quoteItalic')" class="row"
              ><span>Italic</span><input v-model="theme.quoteItalic" type="checkbox" class="switch"
            /></label>
          </div>
        </template>

        <!-- Code -->
        <template v-else-if="section === 'code'">
          <div class="group">
            <p class="note">The font is set under Text.</p>
            <ColorField
              v-if="has('codeFill')"
              v-model="theme.codeFill"
              label="Background"
              none="None"
            />
            <Slider
              v-if="has('codeSize')"
              v-model="theme.codeSize"
              label="Size"
              :min="0.5"
              :max="1.5"
              :step="0.01"
              unit="em"
            />
            <Slider
              v-if="has('codeRadius')"
              v-model="theme.codeRadius"
              label="Block corners"
              :min="0"
              :max="12"
              :step="0.5"
              unit="pt"
            />
          </div>
        </template>

        <!-- Tables -->
        <template v-else-if="section === 'tables'">
          <div v-if="has('tableStyle', 'tableRuleColor', 'tableSize')" class="group">
            <Segmented
              v-if="has('tableStyle')"
              v-model="theme.tableStyle"
              label="Style"
              :options="tableStyles"
            />
            <ColorField v-if="has('tableRuleColor')" v-model="theme.tableRuleColor" label="Rules" />
            <Slider
              v-if="has('tableSize')"
              v-model="theme.tableSize"
              label="Text size"
              :min="0.5"
              :max="1.5"
              :step="0.01"
              unit="em"
            />
          </div>
          <div v-if="has('tableHeaderFill', 'tableHeaderColor', 'tableHeaderBold')" class="group">
            <h4>Header row</h4>
            <ColorField
              v-if="has('tableHeaderFill')"
              v-model="theme.tableHeaderFill"
              label="Background"
              none="None"
            />
            <ColorField
              v-if="has('tableHeaderColor')"
              v-model="theme.tableHeaderColor"
              label="Text"
              none="Text's"
            />
            <label v-if="has('tableHeaderBold')" class="row"
              ><span>Bold</span
              ><input v-model="theme.tableHeaderBold" type="checkbox" class="switch"
            /></label>
          </div>
          <div v-if="has('tableStripeFill')" class="group">
            <h4>Rows</h4>
            <ColorField v-model="theme.tableStripeFill" label="Stripes" none="None" />
          </div>
        </template>

        <!-- Captions & footnotes -->
        <template v-else-if="section === 'captions'">
          <div
            v-if="
              has(
                'captionSize',
                'captionColor',
                'captionItalic',
                'captionLabel',
                'captionAlign',
                'tableCaptionTop',
              )
            "
            class="group"
          >
            <h4>Captions</h4>
            <Slider
              v-if="has('captionSize')"
              v-model="theme.captionSize"
              label="Size"
              :min="6"
              :max="36"
              :step="0.5"
              unit="pt"
              :soft="[6, 16]"
            />
            <ColorField v-if="has('captionColor')" v-model="theme.captionColor" label="Color" />
            <label v-if="has('captionItalic')" class="row"
              ><span>Italic</span
              ><input v-model="theme.captionItalic" type="checkbox" class="switch"
            /></label>
            <Segmented
              v-if="has('captionLabel')"
              v-model="theme.captionLabel"
              label="“Figure 1”"
              :options="captionLabels"
            />
            <Segmented
              v-if="has('captionAlign')"
              v-model="theme.captionAlign"
              label="Align"
              :options="aligns"
            />
            <label v-if="has('tableCaptionTop')" class="row"
              ><span>Table captions above</span
              ><input v-model="theme.tableCaptionTop" type="checkbox" class="switch"
            /></label>
          </div>
          <div v-if="has('footnoteSize')" class="group" data-inspector="footnote">
            <h4>Footnotes</h4>
            <Slider
              v-model="theme.footnoteSize"
              label="Size"
              :min="5"
              :max="24"
              :step="0.5"
              unit="pt"
              :soft="[5, 14]"
            />
          </div>
        </template>
      </div>
    </div>

    <footer>
      <button
        type="button"
        class="btn danger"
        title="Reset to Template: drop these changes and go back to the template's look"
        @click="remove"
      >
        Reset to Template
      </button>
      <div ref="picker" class="picker" @focusout="pickerFocusOut" @keydown.esc="closePicker">
        <button
          type="button"
          class="btn"
          aria-haspopup="true"
          :aria-expanded="picking"
          title="Start from: replace every setting with another template's look"
          @click="picking ? closePicker() : (picking = true)"
        >
          Start from…
        </button>
        <div v-if="picking" class="menu" role="dialog" aria-label="Start from a template">
          <template v-if="replacing">
            <p>Replace every setting with {{ replacing.name }}'s look?</p>
            <div class="confirm">
              <button type="button" class="btn" @click="replacing = undefined">Cancel</button>
              <button ref="replace" type="button" class="btn primary" @click="startFrom(replacing)">
                Replace
              </button>
            </div>
          </template>
          <template v-else>
            <p>Start over from another template's look.</p>
            <ul>
              <li v-for="t in starts" :key="t.id">
                <button type="button" :title="`Start from ${t.name}`" @click="replacing = t">
                  {{ t.name }}
                  <span v-if="!t.builtin" class="mine">Yours</span>
                </button>
              </li>
            </ul>
          </template>
        </div>
      </div>
      <span class="spacer" />
      <button
        v-if="updatable"
        type="button"
        class="btn"
        :title="`Update Template: save this look into “${updatable.name}”`"
        @click="update(updatable.id)"
      >
        Update “{{ updatable.name }}”
      </button>
      <button
        type="button"
        class="btn"
        title="Save as Template: reuse this look in other documents"
        @click="saveAsTemplate"
      >
        Save as Template
      </button>
      <button
        type="button"
        class="btn primary"
        title="Done: keep the changes and return to the editor"
        @click="state.customizing = false"
      >
        Done
      </button>
    </footer>
  </section>
</template>

<style scoped>
.studio {
  container-type: inline-size;
  display: flex;
  flex-direction: column;
  min-width: 0;
  min-height: 0;
  background: var(--surface);
}
header {
  position: relative;
  padding: 16px 44px 12px 16px;
  border-bottom: 1px solid var(--border);
}
.close {
  position: absolute;
  top: 10px;
  right: 10px;
  display: grid;
  place-items: center;
  width: 28px;
  height: 28px;
  padding: 0;
  border: 0;
  border-radius: 7px;
  background: transparent;
  color: var(--danger);
  cursor: pointer;
}
.close:hover {
  background: var(--danger-soft);
}
h2 {
  margin: 0 0 4px;
  font-family: var(--rounded);
  font-size: 17px;
  color: var(--roast);
}
.hint {
  margin: 0;
  font-size: 12px;
  color: var(--muted);
}

.history {
  display: flex;
  align-items: center;
  gap: 6px;
  margin-top: 12px;
}
.history .btn {
  display: inline-flex;
  align-items: center;
  gap: 5px;
}
.history > span {
  margin-left: auto;
  font-size: 11px;
  color: var(--muted);
}
.selection {
  display: flex;
  align-items: flex-start;
  gap: 10px;
  padding: 14px 16px;
  border-bottom: 1px solid var(--border);
}
.selection > svg {
  color: var(--focus);
  flex: none;
  margin-top: 2px;
}
.selection > div {
  flex: 1;
}
.selection p {
  margin: 4px 0 0;
  font-size: 12px;
  line-height: 1.45;
  color: var(--quote);
}
.main {
  flex: 1;
  display: flex;
  flex-direction: column;
  min-height: 0;
}

/* The section rail. */
.rail {
  flex: none;
  display: flex;
  flex-direction: row;
  flex-wrap: wrap;
  gap: 4px;
  padding: 10px 12px;
  border-bottom: 1px solid var(--border);
  background: var(--panel);
  overflow: auto;
}
.rail button {
  display: flex;
  align-items: center;
  gap: 9px;
  height: 30px;
  padding: 0 8px;
  border: 0;
  border-radius: 8px;
  background: transparent;
  color: var(--muted);
  font: inherit;
  font-size: 13px;
  text-align: left;
  white-space: nowrap;
  cursor: default;
}
.rail button:hover {
  background: var(--hover);
  color: var(--ink);
}
.rail button[aria-current="true"] {
  background: var(--surface);
  color: var(--roast);
  font-weight: 600;
  box-shadow: 0 0 0 1px var(--border-strong);
}
.rail button:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: -2px;
}
.rail .name {
  overflow: hidden;
  text-overflow: ellipsis;
}

/* The section's controls. */
.panel {
  flex: 1;
  min-width: 0;
  overflow: auto;
  position: relative;
  padding: 0 16px 24px;
}
h3 {
  margin: 16px 0 4px;
  font-family: var(--rounded);
  font-size: 15px;
  color: var(--ink);
}
.group {
  padding: 8px 0 10px;
  border-bottom: 1px solid var(--border);
}
.group:last-child {
  border-bottom: 0;
}
.group-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
}
h4 {
  margin: 4px 0 4px;
  font-size: 13px;
  font-weight: 650;
  color: var(--ink);
}
.note {
  margin: 0 0 4px;
  font-size: 12px;
  color: var(--muted);
}
.row {
  display: grid;
  grid-template-columns: 110px minmax(0, 1fr);
  align-items: center;
  gap: 12px;
  min-height: 36px;
  font-size: 13px;
}
.link {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  height: 24px;
  padding: 0 8px;
  border: 1px solid var(--border-strong);
  border-radius: 999px;
  background: var(--surface);
  color: var(--muted);
  font: inherit;
  font-size: 12px;
}
.link[aria-pressed="true"] {
  color: var(--roast);
  border-color: var(--shell);
  background: var(--cream);
}
.link:focus-visible,
.mini:focus-visible {
  outline: 2px solid var(--focus);
}

/* A switch, from a checkbox. */
.switch {
  justify-self: start;
  position: relative;
  width: 32px;
  height: 18px;
  margin: 0;
  appearance: none;
  border-radius: 999px;
  background: var(--border-strong);
  transition: background 0.15s;
}
.switch::after {
  content: "";
  position: absolute;
  top: 2px;
  left: 2px;
  width: 14px;
  height: 14px;
  border-radius: 50%;
  background: white;
  box-shadow: 0 1px 2px rgba(80, 40, 10, 0.3);
  transition: transform 0.15s;
}
.switch:checked {
  background: var(--accent);
}
.switch:checked::after {
  transform: translateX(14px);
}
.switch:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 2px;
}

.bullet {
  display: flex;
  align-items: center;
  gap: 6px;
}
.bullet > .row {
  flex: 1;
}
.mini {
  display: grid;
  place-items: center;
  width: 24px;
  height: 24px;
  padding: 0;
  border: 0;
  border-radius: 6px;
  background: transparent;
  color: var(--muted);
}
.mini:hover {
  background: var(--hover);
  color: var(--danger);
}
.add {
  height: 26px;
  margin: 6px 0 0 142px;
  font-size: 12px;
}

/* Footer and the Start from… menu. */
footer {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
  padding: 12px 16px;
  border-top: 1px solid var(--border);
}
.spacer {
  flex: 1;
}
.picker {
  position: relative;
}
.menu {
  position: absolute;
  bottom: calc(100% + 6px);
  left: 0;
  z-index: 20;
  width: 260px;
  padding: 10px;
  border: 1px solid var(--border);
  border-radius: 10px;
  background: var(--surface);
  box-shadow: 0 14px 34px -12px rgba(80, 40, 10, 0.4);
}
.menu p {
  margin: 0 0 8px;
  font-size: 12px;
  color: var(--muted);
}
.menu ul {
  max-height: 260px;
  margin: 0;
  padding: 0;
  list-style: none;
  overflow: auto;
}
.menu li button {
  display: flex;
  align-items: center;
  justify-content: space-between;
  width: 100%;
  height: 30px;
  padding: 0 8px;
  border: 0;
  border-radius: 6px;
  background: transparent;
  color: var(--ink);
  font: inherit;
  text-align: left;
}
.menu li button:hover,
.menu li button:focus-visible {
  background: var(--active);
  outline: 0;
}
.mine {
  font-size: 11px;
  color: var(--muted);
}
.confirm {
  display: flex;
  justify-content: flex-end;
  gap: 6px;
}

@media (prefers-reduced-motion: reduce) {
  .switch,
  .switch::after {
    transition: none;
  }
}
</style>
