<script setup lang="ts">
import { computed, onBeforeUnmount, reactive, ref } from "vue";
import { RotateCcw, X } from "lucide-vue-next";
import { DocService } from "@bindings/peanut-writer";
import type { DocxStyle, Style } from "@bindings/peanut-writer/internal/templates/models";
import {
  customizeTemplate,
  openThemeStudio,
  removeCustomTemplate,
  setTemplateBase,
  setTemplateStyle,
} from "@/lib/actions";
import { errorText, state, toast } from "@/lib/store";
import FontSelect from "@/components/ui/FontSelect.vue";

// Shown in place of the editor while the document's own template is being
// customized; the preview beside it shows each change.

type FontKey = "bodyFont" | "headingFont" | "monoFont";
type ColorKey =
  | "textColor"
  | "headingColor"
  | "titleColor"
  | "captionColor"
  | "accentColor"
  | "tableHeaderFill";

const fontFields: { key: FontKey; label: string }[] = [
  { key: "bodyFont", label: "Body" },
  { key: "headingFont", label: "Headings and title" },
  { key: "monoFont", label: "Code" },
];
const colorFields: { key: ColorKey; label: string }[] = [
  { key: "textColor", label: "Text" },
  { key: "headingColor", label: "Headings" },
  { key: "titleColor", label: "Title" },
  { key: "captionColor", label: "Captions" },
  { key: "accentColor", label: "Accent (rules and borders)" },
  { key: "tableHeaderFill", label: "Table header" },
];
const sizes = [9, 9.5, 10, 10.5, 11, 11.5, 12, 13, 14, 16];
// As templates.LineSpacings, Bullets, HeadingIcons, HeadingNumbers and Footers, which the backend checks.
const spacings = [
  { value: 1, label: "Single" },
  { value: 1.5, label: "1.5" },
  { value: 2, label: "Double" },
];
const bullets = ["•", "◦", "▪", "■", "●", "–", "➤", "✓", "★"];
const icons = [
  { value: "none", label: "None" },
  { value: "peanut", label: "🥜 Peanut" },
  ...["§", "❧", "◆", "▸", "★", "✦"].map((i) => ({ value: i, label: i })),
];
const numberings = [
  { value: "none", label: "None" },
  { value: "1.1", label: "1, 1.1, 1.1.1" },
  { value: "I.1", label: "I, I.1, I.1.1" },
  { value: "I.A.1", label: "I, I.A, I.A.1" },
  { value: "A.1", label: "A, A.1, A.1.1" },
];
const footers = [
  { value: "page", label: "Page number" },
  { value: "none", label: "None" },
];

// The changes, edited here; saved (and the preview redrawn) shortly after each.
const style = reactive<Style>({ ...state.custom?.style });

const base = computed(() => state.templates.find((t) => t.id === state.custom?.base));
// The base template's look, which every unchanged value keeps.
const baseStyle = computed<DocxStyle | undefined>(() => base.value?.docx ?? state.custom?.docx);

const fonts = ref<string[]>([]);
DocService.Fonts()
  .then((f) => (fonts.value = f ?? []))
  .catch((e) => toast(`Fonts: ${errorText(e)}`, "error"));

let timer: ReturnType<typeof setTimeout> | undefined;
// The document the waiting change was made in.
let changedIn = "";
function save() {
  clearTimeout(timer);
  timer = undefined;
  // Not if another document has opened since (which closes this pane):
  // the change would go to its template.
  if (state.path === changedIn) setTemplateStyle({ ...style });
}
function changed() {
  clearTimeout(timer);
  changedIn = state.path;
  timer = setTimeout(save, 150);
}
function flush() {
  if (timer !== undefined) save();
}
// Leaving with a change still waiting saves it.
onBeforeUnmount(flush);

function remove() {
  clearTimeout(timer);
  timer = undefined;
  removeCustomTemplate();
}

function changeBase(id: string) {
  flush();
  setTemplateBase(id);
}

// A change still waiting is saved first, so the new template has it.
function saveAsTemplate() {
  flush();
  state.dialog = { kind: "saveTemplate" };
}

function set<K extends keyof Style>(k: K, v: Style[K] | undefined) {
  if (v === undefined || v === "" || v === 0) delete style[k];
  else style[k] = v;
  changed();
}

// The base's bullet and heading icon, shown as the unchanged choice ("" in
// DocxStyle is Word's • ◦ ▪, and no icon).
const baseBullet = computed(() => baseStyle.value?.bullet ?? "");
const baseIcon = computed(() => baseStyle.value?.headingIcon || "none");
const bulletLabel = computed(() => `Template's (${baseBullet.value || "• ◦ ▪"})`);
const iconLabel = computed(
  () => `Template's (${icons.find((i) => i.value === baseIcon.value)?.label ?? baseIcon.value})`,
);
// A change back to the base's own value keeps the base's.
function setLook(k: "bullet" | "headingIcon", v: string, base: string) {
  set(k, v === base ? undefined : v);
}

// <input type=color> wants #rrggbb; the template keeps RRGGBB.
function colorValue(k: ColorKey): string {
  const v = style[k] || baseStyle.value?.[k] || "";
  return v ? `#${v.toLowerCase()}` : "#ffffff";
}

const fileHint = computed(() =>
  state.path
    ? `Kept beside the document, in ${state.name}.template.json.`
    : "Kept with the document once it's saved.",
);
</script>

<template>
  <section class="customize">
    <header>
      <button class="close" title="Close Customize" aria-label="Close" @click="customizeTemplate">
        <X :size="18" :stroke-width="2.5" />
      </button>
      <h2>Customize {{ base?.name ?? "template" }}</h2>
      <p class="hint">Changes are for this document only. {{ fileHint }}</p>
    </header>

    <div class="body">
      <fieldset>
        <legend>Template</legend>
        <label class="row">
          <span>Based on</span>
          <select
            :value="state.custom?.base"
            @change="changeBase(($event.target as HTMLSelectElement).value)"
          >
            <!-- A theme's template is changed in Template Studio. -->
            <template v-for="t in state.templates" :key="t.id">
              <option v-if="!t.theme" :value="t.id">{{ t.name }}</option>
            </template>
          </select>
        </label>
      </fieldset>

      <fieldset>
        <legend>Fonts</legend>
        <div v-for="f in fontFields" :key="f.key" class="row">
          <span>{{ f.label }}</span>
          <FontSelect
            :value="style[f.key] ?? ''"
            :fonts="fonts"
            :inherited="baseStyle?.[f.key]"
            :label="f.label"
            @change="set(f.key, $event)"
          />
        </div>
        <label class="row">
          <span>Body size</span>
          <select
            :value="style.fontSize ?? 0"
            @change="set('fontSize', Number(($event.target as HTMLSelectElement).value))"
          >
            <option :value="0">Template's ({{ baseStyle?.fontSize }} pt)</option>
            <option v-for="s in sizes" :key="s" :value="s">{{ s }} pt</option>
          </select>
        </label>
      </fieldset>

      <fieldset>
        <legend>Layout</legend>
        <label class="row">
          <span>Line spacing</span>
          <select
            :value="style.lineSpacing ?? 0"
            @change="set('lineSpacing', Number(($event.target as HTMLSelectElement).value))"
          >
            <option :value="0">Template's ({{ baseStyle?.lineSpacing || 1 }})</option>
            <option v-for="s in spacings" :key="s.value" :value="s.value">
              {{ s.label }}
            </option>
          </select>
        </label>
        <label class="row">
          <span>Bullets</span>
          <select
            :value="style.bullet === baseBullet ? '' : (style.bullet ?? '')"
            @change="setLook('bullet', ($event.target as HTMLSelectElement).value, baseBullet)"
          >
            <option value="">{{ bulletLabel }}</option>
            <template v-for="b in bullets" :key="b">
              <option v-if="b !== baseBullet" :value="b">{{ b }}</option>
            </template>
          </select>
        </label>
        <label class="row">
          <span>Heading icon</span>
          <select
            :value="style.headingIcon === baseIcon ? '' : (style.headingIcon ?? '')"
            @change="setLook('headingIcon', ($event.target as HTMLSelectElement).value, baseIcon)"
          >
            <option value="">{{ iconLabel }}</option>
            <template v-for="i in icons" :key="i.value">
              <option v-if="i.value !== baseIcon" :value="i.value">
                {{ i.label }}
              </option>
            </template>
          </select>
        </label>
        <label class="row">
          <span>Heading numbers</span>
          <select
            :value="style.headingNumbers ?? ''"
            @change="set('headingNumbers', ($event.target as HTMLSelectElement).value)"
          >
            <option value="">
              Template's ({{ baseStyle?.numberedHeadings ? "1, 1.1, 1.1.1" : "none" }})
            </option>
            <option v-for="n in numberings" :key="n.value" :value="n.value">
              {{ n.label }}
            </option>
          </select>
        </label>
        <label class="row">
          <span>Footer</span>
          <select
            :value="style.footer ?? ''"
            @change="set('footer', ($event.target as HTMLSelectElement).value)"
          >
            <option value="">
              Template's ({{ baseStyle?.pageNumbers ? "page number" : "none" }})
            </option>
            <option v-for="f in footers" :key="f.value" :value="f.value">
              {{ f.label }}
            </option>
          </select>
        </label>
      </fieldset>

      <fieldset>
        <legend>Colors</legend>
        <div v-for="f in colorFields" :key="f.key" class="row">
          <label :for="`color-${f.key}`">{{ f.label }}</label>
          <div class="color">
            <input
              :id="`color-${f.key}`"
              type="color"
              :value="colorValue(f.key)"
              @input="set(f.key, ($event.target as HTMLInputElement).value.slice(1).toUpperCase())"
            />
            <span v-if="style[f.key]" class="changed">Changed</span>
            <span v-else class="hint">{{
              baseStyle?.[f.key] ? "Template's" : "Template's (none)"
            }}</span>
            <button
              type="button"
              class="btn icon"
              title="Reset: go back to the template's value"
              :disabled="!style[f.key]"
              @click="set(f.key, undefined)"
            >
              <RotateCcw :size="14" />
            </button>
          </div>
        </div>
      </fieldset>
    </div>

    <footer>
      <button
        type="button"
        class="btn danger"
        title="Remove Customization: go back to the template's look"
        @click="remove"
      >
        Remove Customization
      </button>
      <span class="spacer" />
      <button
        type="button"
        class="btn"
        title="Template Studio: set every part of the look, starting from these changes"
        @click="(flush(), openThemeStudio())"
      >
        More in Template Studio…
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
.customize {
  display: flex;
  flex-direction: column;
  min-width: 0;
  min-height: 0;
  background: var(--surface);
}
header {
  position: relative;
  padding: 18px 48px 10px 22px;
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
.body {
  flex: 1;
  overflow: auto;
  padding: 8px 22px 16px;
}
fieldset {
  margin: 12px 0 0;
  padding: 0;
  border: 0;
}
legend {
  margin-bottom: 6px;
  font-weight: 650;
  color: var(--ink);
}
.row {
  display: grid;
  grid-template-columns: 150px 1fr;
  align-items: center;
  gap: 10px;
  padding: 5px 0;
}
select,
input[type="text"] {
  min-width: 0;
  height: 28px;
  padding: 0 8px;
  border: 1px solid var(--border-strong);
  border-radius: 7px;
  background: var(--field);
  color: var(--ink);
}
.color {
  display: flex;
  align-items: center;
  gap: 8px;
}
input[type="color"] {
  width: 44px;
  height: 26px;
  padding: 1px;
  border: 1px solid var(--border-strong);
  border-radius: 6px;
  background: var(--field);
}
.color .hint,
.changed {
  flex: 1;
  font-size: 12px;
}
.changed {
  color: var(--accent);
  font-weight: 600;
}
.spacer {
  flex: 1;
}
footer {
  display: flex;
  justify-content: space-between;
  gap: 8px;
  padding: 12px 22px;
  border-top: 1px solid var(--border);
}
</style>
