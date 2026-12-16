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
  Captions,
  Heading,
  Heading2,
  Link2,
  List,
  PanelsTopLeft,
  Quote,
  RectangleVertical,
  SquareCode,
  Table,
  Type,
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
  setTemplateTheme,
  updateTemplateTheme,
} from "@/lib/actions";
import { errorText, state, toast } from "@/lib/store";
import FontSelect from "@/components/ui/FontSelect.vue";
import Segmented from "./studio/Segmented.vue";
import Slider from "./studio/Slider.vue";
import ColorField from "./studio/ColorField.vue";

// Theme Studio: every part of the document's own theme, shown in place of the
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

let timer: ReturnType<typeof setTimeout> | undefined;
// The document the waiting change was made in.
let changedIn = "";
function save() {
  clearTimeout(timer);
  timer = undefined;
  // Not if another document has opened since (which closes this pane): the
  // change would go to its template.
  if (state.path === changedIn) setTemplateTheme(structuredClone(toRaw(theme)));
}
function changed() {
  clearTimeout(timer);
  changedIn = state.path;
  timer = setTimeout(save, 150);
}
function flush() {
  if (timer !== undefined) save();
}
watch(theme, changed);
// Leaving with a change still waiting saves it.
onBeforeUnmount(flush);

const fonts = ref<string[]>([]);
DocService.Fonts()
  .then((f) => (fonts.value = f ?? []))
  .catch((e) => toast(`Fonts: ${errorText(e)}`, "error"));

const base = computed(() => state.templates.find((t) => t.id === state.custom?.base));
// A template made in Theme Studio can take this theme back.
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
    toast(`Started over from ${t.name}.`, "success");
  } catch (e) {
    toast(`Start from ${t.name}: ${errorText(e)}`, "error");
  }
}

// Sections.
const sections = [
  { id: "page", label: "Page", icon: RectangleVertical },
  { id: "header", label: "Header & footer", icon: PanelsTopLeft },
  { id: "text", label: "Text", icon: Type },
  { id: "title", label: "Title block", icon: Heading },
  { id: "headings", label: "Headings", icon: Heading2 },
  { id: "lists", label: "Lists", icon: List },
  { id: "links", label: "Links & quotes", icon: Quote },
  { id: "code", label: "Code", icon: SquareCode },
  { id: "tables", label: "Tables", icon: Table },
  { id: "captions", label: "Captions & footnotes", icon: Captions },
] as const;
type Section = (typeof sections)[number]["id"];
const section = ref<Section>("page");
const current = computed(() => sections.find((s) => s.id === section.value)!);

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
const linked = ref(
  new Set([theme.marginTop, theme.marginBottom, theme.marginLeft, theme.marginRight]).size === 1,
);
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

// The hints: small samples of what a section changes.
function family(name: string, fallback = "var(--writing)") {
  return `"${name.replace(/["\\]/g, "\\$&")}", ${fallback}`;
}
const hex = (c: string) => (c ? `#${c}` : undefined);
const caseStyle = (c: string) =>
  c === "upper"
    ? { textTransform: "uppercase" as const }
    : c === "smallcaps"
      ? { fontVariant: "small-caps" }
      : {};
const weightOf: Record<string, number> = {
  regular: 400,
  medium: 500,
  bold: 700,
};

const pageBox = computed(() => {
  const [w, h] = theme.paper === "a4" ? [8.27, 11.69] : [8.5, 11];
  const inner = w - theme.marginLeft - theme.marginRight;
  return {
    page: { aspectRatio: `${w} / ${h}` },
    text: {
      top: `${(100 * theme.marginTop) / h}%`,
      bottom: `${(100 * theme.marginBottom) / h}%`,
      left: `${(100 * theme.marginLeft) / w}%`,
      right: `${(100 * theme.marginRight) / w}%`,
      columnGap: `${Math.max(0, (100 * theme.columnGap) / Math.max(inner, 0.1))}%`,
    },
  };
});

const bodySample = computed(() => ({
  fontFamily: family(theme.bodyFont),
  fontSize: `${Math.min(theme.fontSize, 16)}pt`,
  color: hex(theme.textColor),
  lineHeight: theme.lineSpacing * 1.2,
  textIndent: `${theme.firstLineIndent}em`,
  textAlign: theme.justify ? ("justify" as const) : ("left" as const),
  hyphens: theme.hyphenate ? ("auto" as const) : ("manual" as const),
}));

// The title block keeps its sizes to each other, made small enough to fit.
const titleScale = computed(() => Math.min(1, 28 / theme.titleSize));
const titleSample = computed(() => {
  const k = titleScale.value;
  return {
    block: {
      textAlign: theme.titleAlign as "left",
      borderBottom: theme.titleRule ? `1.5px solid ${hex(theme.accentColor)}` : undefined,
      fontFamily: family(theme.headingFont),
    },
    title: {
      fontSize: `${theme.titleSize * k}pt`,
      color: hex(theme.titleColor),
      fontWeight: theme.titleBold ? 700 : 400,
      ...caseStyle(theme.titleCase),
    },
    subtitle: {
      fontSize: `${theme.subtitleSize * k}pt`,
      color: hex(theme.subtitleColor),
      fontStyle: theme.subtitleItalic ? "italic" : "normal",
    },
    byline: {
      fontSize: `${theme.bylineSize * k}pt`,
      color: hex(theme.bylineColor),
      ...caseStyle(theme.bylineCase),
    },
  };
});

function numberFor(scheme: string, l: number) {
  if (scheme === "none") return "";
  const parts = scheme.split(".");
  return Array.from({ length: l + 1 }, (_, i) => parts[Math.min(i, parts.length - 1)]).join(".");
}
const headingSample = computed(() => {
  const h = heading.value;
  const rule = `1.5px solid ${hex(theme.accentColor)}`;
  return {
    prefix: [
      theme.headingIcon === "none" ? "" : theme.headingIcon === "peanut" ? "🥜" : theme.headingIcon,
      numberFor(theme.headingNumbers, level.value),
    ]
      .filter(Boolean)
      .join(" "),
    style: {
      fontFamily: family(theme.headingFont, "var(--ui)"),
      fontSize: `${Math.min(h.size, 28)}pt`,
      fontWeight: weightOf[h.weight] ?? 700,
      fontStyle: h.italic ? "italic" : "normal",
      color: hex(h.color),
      textAlign: h.align as "left",
      borderBottom: h.rule === "below" ? rule : undefined,
      borderTop: h.rule === "above" ? rule : undefined,
      ...caseStyle(h.case),
    },
  };
});

function addBullet() {
  theme.bullets.push(theme.bullets[theme.bullets.length - 1]);
}
</script>

<template>
  <section class="studio" aria-labelledby="studio-title">
    <header>
      <button
        class="close"
        title="Close Theme Studio"
        aria-label="Close Theme Studio"
        @click="openThemeStudio"
      >
        <X :size="18" :stroke-width="2.5" />
      </button>
      <h2 id="studio-title">Theme Studio</h2>
      <p class="hint">
        Started from {{ base?.name ?? state.custom?.base }}. Changes are for this document only;
        save them as a template to use them in others.
      </p>
    </header>

    <div class="main">
      <nav class="rail" aria-label="Theme sections">
        <button
          v-for="s in sections"
          :key="s.id"
          type="button"
          :aria-current="s.id === section ? 'true' : undefined"
          :title="s.label"
          @click="section = s.id"
        >
          <component :is="s.icon" :size="17" :stroke-width="2" />
          <span class="name">{{ s.label }}</span>
        </button>
      </nav>

      <div :key="section" class="panel" role="region" :aria-label="current.label">
        <h3>{{ current.label }}</h3>

        <!-- Page -->
        <template v-if="section === 'page'">
          <div class="board" aria-hidden="true">
            <div class="page" :style="pageBox.page">
              <div class="text" :style="pageBox.text">
                <i v-for="c in theme.columns" :key="c" />
              </div>
            </div>
          </div>
          <div class="group">
            <Segmented v-model="theme.paper" label="Paper" :options="papers" />
          </div>
          <div class="group">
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
          <div class="group">
            <h4>Columns</h4>
            <p class="note">Below the title block.</p>
            <Segmented v-model="theme.columns" label="Columns" :options="columnCounts" />
            <Slider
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
          <div class="group">
            <h4>Header</h4>
            <p class="note">Shows the document's header property at the top of each page.</p>
            <Segmented v-model="theme.headerAlign" label="Align" :options="aligns" />
            <Slider
              v-model="theme.headerSize"
              label="Size"
              :min="6"
              :max="24"
              :step="0.5"
              unit="pt"
            />
            <ColorField v-model="theme.headerColor" label="Color" />
            <label class="row"
              ><span>Italic</span
              ><input v-model="theme.headerItalic" type="checkbox" class="switch"
            /></label>
            <label class="row"
              ><span>Rule below</span
              ><input v-model="theme.headerRule" type="checkbox" class="switch"
            /></label>
          </div>
          <div class="group">
            <h4>Page numbers</h4>
            <p class="note">In the footer, in the header's size and color.</p>
            <Segmented v-model="theme.pageNumbers" label="Style" :options="pageNumberStyles" />
            <Segmented v-model="theme.pageNumberAlign" label="Align" :options="aligns" />
          </div>
        </template>

        <!-- Text -->
        <template v-else-if="section === 'text'">
          <div class="board" aria-hidden="true">
            <div class="sheet">
              <p :style="bodySample">
                Peanuts are legumes, not nuts: the pods ripen underground after the flowers bend
                down into the soil, which is why farmers call them groundnuts.
              </p>
              <p :style="[bodySample, { marginTop: `${theme.paragraphSpacing}pt` }]">
                A second paragraph shows the spacing and indent, and
                <span :style="{ color: hex(theme.accentColor), fontWeight: 600 }">the accent</span>.
              </p>
            </div>
          </div>
          <div class="group">
            <h4>Fonts</h4>
            <div class="row">
              <span>Body</span>
              <FontSelect
                :value="theme.bodyFont"
                :fonts="fonts"
                :inherited="theme.bodyFont"
                label="Body font"
                @change="$event && (theme.bodyFont = $event)"
              />
            </div>
            <div class="row">
              <span>Headings and title</span>
              <FontSelect
                :value="theme.headingFont"
                :fonts="fonts"
                :inherited="theme.headingFont"
                label="Heading font"
                @change="$event && (theme.headingFont = $event)"
              />
            </div>
            <div class="row">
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
              v-model="theme.fontSize"
              label="Size"
              :min="6"
              :max="72"
              :step="0.5"
              unit="pt"
              :soft="[8, 16]"
            />
          </div>
          <div class="group">
            <h4>Color</h4>
            <ColorField v-model="theme.textColor" label="Text" />
            <ColorField v-model="theme.accentColor" label="Accent" />
            <p class="note">The accent draws rules, quote bars and heading rules.</p>
          </div>
          <div class="group">
            <h4>Paragraphs</h4>
            <Slider
              v-model="theme.lineSpacing"
              label="Line spacing"
              :min="0.8"
              :max="3"
              :step="0.05"
              unit="×"
            />
            <Slider
              v-model="theme.paragraphSpacing"
              label="Space between"
              :min="0"
              :max="48"
              :step="1"
              unit="pt"
              :soft="[0, 24]"
            />
            <Slider
              v-model="theme.firstLineIndent"
              label="First-line indent"
              :min="0"
              :max="6"
              :step="0.25"
              unit="em"
              :soft="[0, 4]"
            />
            <label class="row"
              ><span>Justify</span><input v-model="theme.justify" type="checkbox" class="switch"
            /></label>
            <label class="row"
              ><span>Hyphenate</span
              ><input v-model="theme.hyphenate" type="checkbox" class="switch"
            /></label>
          </div>
        </template>

        <!-- Title block -->
        <template v-else-if="section === 'title'">
          <div class="board" aria-hidden="true">
            <div class="sheet title-sample" :style="titleSample.block">
              <div :style="titleSample.title">The Groundnut Almanac</div>
              <div :style="titleSample.subtitle">A season in the field</div>
              <div :style="titleSample.byline">Ada Pemberton, December 2026</div>
            </div>
          </div>
          <div class="group">
            <h4>Title</h4>
            <Slider
              v-model="theme.titleSize"
              label="Size"
              :min="8"
              :max="96"
              :step="0.5"
              unit="pt"
              :soft="[14, 48]"
            />
            <ColorField v-model="theme.titleColor" label="Color" />
            <label class="row"
              ><span>Bold</span><input v-model="theme.titleBold" type="checkbox" class="switch"
            /></label>
            <Segmented v-model="theme.titleCase" label="Case" :options="cases" />
            <Segmented v-model="theme.titleAlign" label="Align" :options="aligns" />
            <label class="row"
              ><span>Rule below the block</span
              ><input v-model="theme.titleRule" type="checkbox" class="switch"
            /></label>
          </div>
          <div class="group">
            <h4>Subtitle</h4>
            <Slider
              v-model="theme.subtitleSize"
              label="Size"
              :min="6"
              :max="72"
              :step="0.5"
              unit="pt"
              :soft="[8, 28]"
            />
            <ColorField v-model="theme.subtitleColor" label="Color" />
            <label class="row"
              ><span>Italic</span
              ><input v-model="theme.subtitleItalic" type="checkbox" class="switch"
            /></label>
          </div>
          <div class="group">
            <h4>Byline</h4>
            <p class="note">Author, topic and date.</p>
            <Slider
              v-model="theme.bylineSize"
              label="Size"
              :min="6"
              :max="36"
              :step="0.5"
              unit="pt"
              :soft="[6, 18]"
            />
            <ColorField v-model="theme.bylineColor" label="Color" />
            <Segmented v-model="theme.bylineCase" label="Case" :options="cases" />
          </div>
          <div class="group">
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
          <div class="board" aria-hidden="true">
            <div class="sheet">
              <div class="heading-sample" :style="headingSample.style">
                <span v-if="headingSample.prefix" class="prefix">{{ headingSample.prefix }}</span>
                Harvest and drying
              </div>
              <p
                class="after"
                :style="{
                  fontFamily: family(theme.bodyFont),
                  color: hex(theme.textColor),
                }"
              >
                Pods are lifted, turned and left to dry in windrows.
              </p>
            </div>
          </div>
          <div class="group">
            <Segmented v-model="level" label="Level" :options="levels" />
            <p v-if="level === theme.headings.length - 1" class="note">
              Deeper levels look like this one.
            </p>
          </div>
          <div class="group">
            <h4>Level {{ level + 1 }}</h4>
            <Slider
              v-model="heading.size"
              label="Size"
              :min="6"
              :max="96"
              :step="0.5"
              unit="pt"
              :soft="[8, 36]"
            />
            <Segmented v-model="heading.weight" label="Weight" :options="weights" />
            <label class="row"
              ><span>Italic</span><input v-model="heading.italic" type="checkbox" class="switch"
            /></label>
            <ColorField v-model="heading.color" label="Color" />
            <Segmented v-model="heading.case" label="Case" :options="cases" />
            <Segmented v-model="heading.align" label="Align" :options="aligns" />
            <Slider
              v-model="heading.spaceAbove"
              label="Space above"
              :min="0"
              :max="96"
              :step="1"
              unit="pt"
              :soft="[0, 48]"
            />
            <Slider
              v-model="heading.spaceBelow"
              label="Space below"
              :min="0"
              :max="96"
              :step="1"
              unit="pt"
              :soft="[0, 48]"
            />
            <Segmented v-model="heading.rule" label="Rule" :options="rules" />
          </div>
          <div class="group">
            <h4>Every level</h4>
            <Segmented v-model="theme.headingNumbers" label="Numbers" :options="numberings" />
            <Segmented v-model="theme.headingIcon" label="Icon" :options="icons" />
            <label class="row"
              ><span>Level 1 starts a page</span
              ><input v-model="theme.chapterBreak" type="checkbox" class="switch"
            /></label>
          </div>
        </template>

        <!-- Lists -->
        <template v-else-if="section === 'lists'">
          <div class="board" aria-hidden="true">
            <div
              class="sheet list-sample"
              :style="{
                fontFamily: family(theme.bodyFont),
                color: hex(theme.textColor),
              }"
            >
              <div
                v-for="(_, i) in Math.max(3, theme.bullets.length)"
                :key="i"
                :style="{ paddingLeft: `${i * theme.listIndent}em` }"
              >
                <span class="mark" :style="{ color: hex(theme.bulletColor || theme.textColor) }">{{
                  theme.bullets[i % theme.bullets.length]
                }}</span>
                Level {{ i + 1 }} item
              </div>
            </div>
          </div>
          <div class="group">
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
          <div class="group">
            <ColorField v-model="theme.bulletColor" label="Bullet color" none="Text's" />
            <Slider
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
          <div class="group">
            <h4>Links</h4>
            <ColorField v-model="theme.linkColor" label="Color" none="Text's" />
            <label class="row"
              ><span>Underline</span
              ><input v-model="theme.linkUnderline" type="checkbox" class="switch"
            /></label>
          </div>
          <div class="group">
            <h4>Block quotes</h4>
            <Segmented v-model="theme.quoteStyle" label="Style" :options="quoteStyles" />
            <ColorField v-model="theme.quoteColor" label="Text color" />
            <label class="row"
              ><span>Italic</span><input v-model="theme.quoteItalic" type="checkbox" class="switch"
            /></label>
          </div>
        </template>

        <!-- Code -->
        <template v-else-if="section === 'code'">
          <div class="group">
            <p class="note">The font is set under Text.</p>
            <ColorField v-model="theme.codeFill" label="Background" none="None" />
            <Slider
              v-model="theme.codeSize"
              label="Size"
              :min="0.5"
              :max="1.5"
              :step="0.01"
              unit="em"
            />
            <Slider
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
          <div class="group">
            <Segmented v-model="theme.tableStyle" label="Style" :options="tableStyles" />
            <ColorField v-model="theme.tableRuleColor" label="Rules" />
            <Slider
              v-model="theme.tableSize"
              label="Text size"
              :min="0.5"
              :max="1.5"
              :step="0.01"
              unit="em"
            />
          </div>
          <div class="group">
            <h4>Header row</h4>
            <ColorField v-model="theme.tableHeaderFill" label="Background" none="None" />
            <ColorField v-model="theme.tableHeaderColor" label="Text" none="Text's" />
            <label class="row"
              ><span>Bold</span
              ><input v-model="theme.tableHeaderBold" type="checkbox" class="switch"
            /></label>
          </div>
          <div class="group">
            <h4>Rows</h4>
            <ColorField v-model="theme.tableStripeFill" label="Stripes" none="None" />
          </div>
        </template>

        <!-- Captions & footnotes -->
        <template v-else-if="section === 'captions'">
          <div class="group">
            <h4>Captions</h4>
            <Slider
              v-model="theme.captionSize"
              label="Size"
              :min="6"
              :max="36"
              :step="0.5"
              unit="pt"
              :soft="[6, 16]"
            />
            <ColorField v-model="theme.captionColor" label="Color" />
            <label class="row"
              ><span>Italic</span
              ><input v-model="theme.captionItalic" type="checkbox" class="switch"
            /></label>
            <Segmented v-model="theme.captionLabel" label="“Figure 1”" :options="captionLabels" />
            <Segmented v-model="theme.captionAlign" label="Align" :options="aligns" />
            <label class="row"
              ><span>Table captions above</span
              ><input v-model="theme.tableCaptionTop" type="checkbox" class="switch"
            /></label>
          </div>
          <div class="group">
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
        title="Remove Theme: go back to the template's look"
        @click="remove"
      >
        Remove Theme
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
  padding: 18px 48px 12px 22px;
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

.main {
  flex: 1;
  display: flex;
  min-height: 0;
}

/* The section rail. */
.rail {
  flex: none;
  display: flex;
  flex-direction: column;
  gap: 2px;
  width: 168px;
  padding: 10px 8px;
  border-right: 1px solid var(--border);
  background: var(--panel);
  overflow: auto;
}
.rail button {
  display: flex;
  align-items: center;
  gap: 9px;
  height: 32px;
  padding: 0 10px;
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
@container (max-width: 560px) {
  .rail {
    width: auto;
  }
  .rail button {
    justify-content: center;
    padding: 0 8px;
  }
  .rail .name {
    display: none;
  }
}

/* The section's controls. */
.panel {
  flex: 1;
  min-width: 0;
  overflow: auto;
  padding: 0 22px 24px;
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
  grid-template-columns: 130px minmax(0, 1fr);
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

/* The hints: a specimen on a board, kept in view while its controls scroll. */
.board {
  position: sticky;
  top: 0;
  z-index: 1;
  display: flex;
  justify-content: center;
  margin: 8px -22px 4px;
  padding: 14px 22px;
  background: var(--canvas);
  border-block: 1px solid var(--border-strong);
}
.sheet {
  width: 100%;
  max-width: 420px;
  padding: 14px 18px;
  border-radius: 3px;
  background: white;
  box-shadow: 0 6px 18px -10px rgba(80, 40, 10, 0.45);
  overflow: hidden;
}
.sheet p {
  margin: 0;
}
.page {
  position: relative;
  width: 110px;
  background: white;
  border-radius: 2px;
  box-shadow: 0 6px 18px -10px rgba(80, 40, 10, 0.45);
  transition: aspect-ratio 0.2s;
}
.page .text {
  position: absolute;
  display: flex;
  outline: 1px dashed var(--shell);
}
.page .text i {
  flex: 1;
  background: repeating-linear-gradient(to bottom, var(--marks) 0 2px, transparent 2px 6px);
  opacity: 0.7;
}
.title-sample > div {
  line-height: 1.2;
}
.title-sample {
  padding-bottom: 12px;
}
.heading-sample {
  padding: 2px 0;
  line-height: 1.2;
}
.heading-sample .prefix {
  margin-right: 0.3em;
}
.sheet .after {
  margin-top: 6px;
  font-size: 10pt;
  color: var(--muted);
}
.list-sample {
  font-size: 10.5pt;
  line-height: 1.6;
}
.list-sample .mark {
  display: inline-block;
  width: 1.2em;
}

/* Footer and the Start from… menu. */
footer {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
  padding: 12px 22px;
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
  .switch::after,
  .page {
    transition: none;
  }
}
</style>
