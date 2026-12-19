<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, reactive, ref, useTemplateRef, watch } from "vue";
import { Events } from "@wailsio/runtime";
import { ensureSyntaxTree } from "@codemirror/language";
import {
  AlignCenter,
  AlignLeft,
  AlignRight,
  ChevronLeft,
  ChevronRight,
  Crop,
  ImagePlus,
  ImageUp,
  LocateFixed,
  Trash2,
  X,
} from "lucide-vue-next";
import Modal from "@/components/ui/Modal.vue";
import Excerpt from "@/components/ui/Excerpt.vue";
import CaptionField from "./CaptionField.vue";
import CropView from "./CropView.vue";
import { DocService } from "@bindings/peanut-writer";
import {
  addPictureFiles,
  addPictures,
  applyFigure,
  cropPicture,
  deleteBlock,
  renamePictures,
  replacePicture,
} from "@/lib/actions";
import { crossRefs, goTo } from "@/lib/editor";
import {
  borderClass,
  figureBorders,
  type Item,
  type Picture,
  type Position,
  sentenceAround,
  uniqueLabel,
} from "@/lib/markdown";
import { docTemplates, editor, state } from "@/lib/store";

const props = defineProps<{ item: Item }>();
const emit = defineEmits<{ close: [] }>();

const pictures = ref<Picture[]>((props.item.pictures ?? []).map((p) => ({ ...p })));
const grid = computed(() => pictures.value.length > 1);
const columns = ref(props.item.columns || Math.min(pictures.value.length, 3));
const caption = ref(props.item.caption);
const label = ref(props.item.label);
// 0 is the natural size for one picture, the full width for a grid.
const autoWidth = ref(!props.item.width);
const width = ref(props.item.width || 70);
const position = ref<Position>(props.item.position ?? "");
const wrap = ref(props.item.wrap ?? false);
const border = ref(props.item.border ?? "");
// The built-in borders, then the template's own, then one the figure names
// that neither has (from another template), kept as it is.
const borders = computed(() => {
  const own = docTemplates.value.find((t) => t.id === state.template)?.borders ?? [];
  const all = [...figureBorders, ...own.filter((b) => !figureBorders.some((x) => x.id === b.id))];
  const b = props.item.border;
  if (b && !all.some((x) => x.id === b)) all.push({ id: b, name: `${b} (not in this template)` });
  return all;
});
const previews = reactive(new Map<string, string>());
// Each picture file's name, split at its extension, and a new name typed for it.
const files = computed(() =>
  [...new Set(pictures.value.map((p) => p.src))].map((src) => {
    const name = src.slice(src.lastIndexOf("/") + 1);
    const dot = name.lastIndexOf(".");
    return dot > 0
      ? { src, stem: name.slice(0, dot), ext: name.slice(dot) }
      : { src, stem: name, ext: "" };
  }),
);
const newNames = reactive(new Map<string, string>());
// A new figure's label follows its caption until it's edited by hand.
const labelTouched = ref(!!props.item.label);

watch(
  pictures,
  async (ps) => {
    for (const { src } of ps)
      if (!previews.has(src)) previews.set(src, src ? await DocService.ImageURL(src) : "");
  },
  { immediate: true, deep: true },
);
watch(caption, (c) => {
  if (!labelTouched.value)
    label.value = c.trim() ? uniqueLabel("fig", c, state.items, props.item.label) : "";
});
// Columns stay within the number of pictures; a picture added to a full row
// starts a new one.
watch(
  () => pictures.value.length,
  (n, was) => {
    if (was === 1 && n > 1) columns.value = Math.min(n, 3);
    columns.value = Math.min(Math.max(columns.value, 1), n);
  },
);

// Where the text refers to the figure, each in its sentence.
const mentions = computed(() => {
  const v = editor.value;
  if (!v || !props.item.label) return [];
  const s = v.state;
  const text = state.content;
  return crossRefs(s, ensureSyntaxTree(s, s.doc.length, 200) ?? undefined)
    .filter((r) => r.label === props.item.label)
    .map((r) => ({ from: r.from, ...sentenceAround(text, r.from, r.to) }));
});

// jump leaves the figure as it was and goes to it, or a reference to it.
function jump(pos: number) {
  emit("close");
  if (editor.value) goTo(editor.value, pos);
}

const captionField = useTemplateRef("captionField");
onMounted(() => captionField.value?.focus());

async function replace(i: number) {
  const s = await replacePicture();
  if (s) pictures.value[i] = { src: s, alt: pictures.value[i].alt };
}

async function add() {
  const srcs = await addPictures();
  pictures.value.push(...srcs.map((src) => ({ src, alt: "" })));
}

// Pictures dropped on the preview (Wails' "figure-drop" target) join the figure.
const offDrop = Events.On(
  "filesDropped",
  async (e: { data: { paths: string[]; target?: string } }) => {
    if (e.data.target !== "figure-drop" || !e.data.paths?.length) return;
    const srcs = await addPictureFiles(e.data.paths);
    pictures.value.push(...srcs.map((src) => ({ src, alt: "" })));
  },
);
onBeforeUnmount(offDrop);

// The picture being cropped, by index; SVGs and missing files can't be.
const cropping = ref<number | null>(null);
const canCrop = (src: string) => !!previews.get(src) && !/\.svg$/i.test(src);

async function cropped(blob: Blob) {
  const i = cropping.value!;
  const s = await cropPicture(pictures.value[i].src, blob);
  if (s) pictures.value[i] = { ...pictures.value[i], src: s };
  cropping.value = null;
}

function move(i: number, by: number) {
  const ps = pictures.value;
  [ps[i], ps[i + by]] = [ps[i + by], ps[i]];
}

// apply renames any picture files given new names, then writes the figure;
// with caret (an offset into the caption), the editor's cursor goes there.
// false if the files couldn't be renamed.
async function apply(caret?: number): Promise<boolean> {
  const names = new Map<string, string>();
  for (const { src, stem, ext } of files.value) {
    const n = newNames.get(src)?.trim();
    if (n && n !== stem) names.set(src, n + ext);
  }
  const renamed = await renamePictures(names);
  if (!renamed) return false;
  newNames.clear();
  pictures.value = pictures.value.map((p) => ({ ...p, src: renamed.get(p.src) ?? p.src }));
  applyFigure(
    props.item,
    {
      pictures: pictures.value,
      caption: caption.value.trim(),
      label: label.value.trim(),
      width: autoWidth.value ? 0 : width.value,
      position: position.value,
      wrap: wrap.value,
      columns: columns.value,
      border: border.value,
    },
    caret,
    renamed,
  );
  return true;
}

async function submit() {
  if (await apply()) emit("close");
}

function remove() {
  deleteBlock(props.item.from, props.item.to);
  emit("close");
}
</script>

<template>
  <Modal :title="`Figure ${item.number}`" wide @close="emit('close')" @submit="submit">
    <div class="split">
      <div class="main">
        <!-- Wails adds file-drop-target-active while files are dragged over it. -->
        <div id="figure-drop" class="pic" :class="position" data-file-drop-target>
          <CropView
            v-if="cropping !== null"
            :url="previews.get(pictures[cropping].src)!"
            @done="cropped"
            @cancel="cropping = null"
          />
          <div
            v-else
            class="frame"
            :class="borderClass(border)"
            :style="{ width: autoWidth ? (grid ? '100%' : 'auto') : `${width}%` }"
          >
            <div
              v-if="grid"
              class="grid"
              :style="{ gridTemplateColumns: `repeat(${columns}, minmax(0, 1fr))` }"
            >
              <div v-for="(p, i) in pictures" :key="i" class="cell">
                <img v-if="previews.get(p.src)" :src="previews.get(p.src)" :alt="p.alt" />
                <div v-else class="missing">Not found: {{ p.src }}</div>
                <div class="cell-tools">
                  <button
                    type="button"
                    title="Move earlier"
                    :disabled="i === 0"
                    @click="move(i, -1)"
                  >
                    <ChevronLeft :size="14" />
                  </button>
                  <button
                    type="button"
                    title="Move later"
                    :disabled="i === pictures.length - 1"
                    @click="move(i, 1)"
                  >
                    <ChevronRight :size="14" />
                  </button>
                  <button type="button" title="Replace picture" @click="replace(i)">
                    <ImageUp :size="14" />
                  </button>
                  <button
                    type="button"
                    title="Crop picture"
                    :disabled="!canCrop(p.src)"
                    @click="cropping = i"
                  >
                    <Crop :size="14" />
                  </button>
                  <button type="button" title="Remove from the grid" @click="pictures.splice(i, 1)">
                    <X :size="14" />
                  </button>
                </div>
              </div>
            </div>
            <template v-else>
              <img
                v-if="previews.get(pictures[0].src)"
                :src="previews.get(pictures[0].src)"
                alt=""
              />
              <div v-else class="missing">Picture not found: {{ pictures[0].src }}</div>
            </template>
          </div>
          <p v-if="cropping === null" class="drop-hint">
            Drag pictures here to add them to the figure
          </p>
        </div>
        <CaptionField
          ref="captionField"
          v-model="caption"
          placeholder="Describe the picture"
          :apply="apply"
          >Shown under the {{ grid ? "pictures" : "picture" }} as “Figure {{ item.number }}: …”.
          *Italic* and **bold** work here.</CaptionField
        >
        <div class="field">
          {{ files.length > 1 ? "File names" : "File name" }}
          <div v-for="f in files" :key="f.src" class="file">
            <input
              :value="newNames.get(f.src) ?? f.stem"
              :disabled="previews.get(f.src) === ''"
              spellcheck="false"
              @input="newNames.set(f.src, ($event.target as HTMLInputElement).value)"
            />
            <span class="ext">{{ f.ext }}</span>
          </div>
          <span class="hint">Renames the file in the document's folder, wherever it's shown.</span>
        </div>
        <div class="cols">
          <label class="field">
            Reference name
            <input v-model="label" placeholder="fig:name" @input="labelTouched = true" />
            <span class="hint">
              {{
                mentions.length
                  ? `Referenced ${mentions.length} ${mentions.length === 1 ? "time" : "times"}; renaming updates them.`
                  : "Used by cross-references."
              }}
            </span>
          </label>
          <div class="field">
            Size
            <div class="size">
              <label class="check"
                ><input v-model="autoWidth" type="checkbox" />
                {{ grid ? "Full width" : "Natural" }}</label
              >
              <input
                v-model.number="width"
                type="range"
                min="10"
                max="100"
                step="5"
                :disabled="autoWidth"
              />
              <span class="pct">{{ autoWidth ? "" : `${width}%` }}</span>
            </div>
            <span class="hint"
              >Of the text width. You can also drag the {{ grid ? "grid's" : "picture's" }} corner
              in the editor.</span
            >
          </div>
        </div>
        <div class="cols">
          <div class="field">
            Position
            <span class="group">
              <button
                type="button"
                :class="{ on: position === 'left' }"
                title="Position: left"
                @click="position = 'left'"
              >
                <AlignLeft :size="15" />
              </button>
              <button
                type="button"
                :class="{ on: position === '' }"
                title="Position: centered"
                @click="
                  position = '';
                  wrap = false;
                "
              >
                <AlignCenter :size="15" />
              </button>
              <button
                type="button"
                :class="{ on: position === 'right' }"
                title="Position: right"
                @click="position = 'right'"
              >
                <AlignRight :size="15" />
              </button>
            </span>
            <label class="check wrap"
              ><input
                v-model="wrap"
                type="checkbox"
                @change="wrap && !position && (position = 'left')"
              />
              Wrap text around
              it</label
            >
            <span class="hint">{{
              position
                ? "The paragraphs after it flow beside it, then on below."
                : "Turning on wrap moves it to the left."
            }}</span>
          </div>
          <label class="field">
            Border
            <select v-model="border">
              <option value="">None</option>
              <option v-for="b in borders" :key="b.id" :value="b.id">{{ b.name }}</option>
            </select>
            <span class="hint">Around each picture. Some templates add their own.</span>
          </label>
          <label v-if="grid" class="field">
            Columns
            <input v-model.number="columns" type="number" min="1" :max="pictures.length" />
            <span class="hint">Pictures to a row.</span>
          </label>
        </div>
      </div>
      <aside class="mentions">
        <h3>Referenced in the text</h3>
        <button
          v-for="m in mentions"
          :key="m.from"
          type="button"
          class="mention"
          title="Go to this reference"
          @click="jump(m.from)"
        >
          <Excerpt :before="m.before" :after="m.after">Figure {{ item.number }}</Excerpt>
        </button>
        <p v-if="!mentions.length" class="none">
          {{
            item.label
              ? `Nothing in the text refers to Figure ${item.number} yet.`
              : "Give the figure a reference name, then add cross-references to it (Figures & Tables → Cross-reference)."
          }}
        </p>
      </aside>
    </div>
    <template #footer>
      <button type="button" class="btn danger icon" title="Delete figure" @click="remove">
        <Trash2 :size="14" />
      </button>
      <button
        v-if="!grid"
        type="button"
        class="btn"
        title="Replace picture"
        :disabled="cropping !== null"
        @click="replace(0)"
      >
        <ImageUp :size="14" /> Replace…
      </button>
      <button
        v-if="!grid"
        type="button"
        class="btn"
        title="Crop picture"
        :disabled="!canCrop(pictures[0].src) || cropping !== null"
        @click="cropping = 0"
      >
        <Crop :size="14" /> Crop…
      </button>
      <button
        type="button"
        class="btn"
        :title="grid ? 'Add pictures to the grid' : 'Add pictures beside this one, as a grid'"
        :disabled="cropping !== null"
        @click="add"
      >
        <ImagePlus :size="14" /> Add more…
      </button>
      <button
        type="button"
        class="btn"
        title="Go to the figure in the text"
        @click="jump(item.from)"
      >
        <LocateFixed :size="14" /> Go to
      </button>
      <button
        type="button"
        class="btn"
        style="margin-left: auto"
        title="Cancel (Esc)"
        @click="emit('close')"
      >
        Cancel
      </button>
      <button type="submit" class="btn primary" title="Done (⌘↩)">Done</button>
    </template>
  </Modal>
</template>

<style scoped>
.split {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 250px;
  gap: 18px;
}
.main {
  display: flex;
  flex-direction: column;
  gap: 14px;
  min-width: 0;
}
.mentions {
  display: flex;
  flex-direction: column;
  gap: 6px;
  max-height: 460px;
  padding-left: 18px;
  border-left: 1px solid var(--border);
  overflow: auto;
}
.mentions h3 {
  margin: 0 0 2px;
  font-size: 12px;
  font-weight: 650;
  color: var(--muted);
}
.mention {
  padding: 8px 10px;
  border: 1px solid var(--border);
  border-radius: 10px;
  background: var(--field);
  text-align: left;
}
.mention:hover {
  border-color: var(--shell);
}
.none {
  margin: 0;
  font-size: 12px;
  line-height: 1.45;
  color: var(--muted);
}
.pic {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 8px;
  padding: 12px;
  border-radius: 12px;
  background: var(--panel);
  border: 1px solid var(--border);
}
.pic.left {
  align-items: flex-start;
}
.pic.right {
  align-items: flex-end;
}
.pic.file-drop-target-active {
  border: 1px dashed var(--accent);
}
.drop-hint {
  align-self: center;
  margin: 0;
  font-size: 11.5px;
  color: var(--muted);
}
.frame {
  max-width: 100%;
  transition: width 0.15s;
}
.frame img {
  display: block;
  width: 100%;
  max-height: 220px;
  object-fit: contain;
}
.grid {
  display: grid;
  gap: 8px;
  align-items: center;
}
.cell {
  position: relative;
}
.grid img {
  max-height: 140px;
}
.cell .missing {
  padding: 16px 6px;
  font-size: 11.5px;
  text-align: center;
  word-break: break-all;
}
.cell-tools {
  position: absolute;
  top: 4px;
  left: 50%;
  display: flex;
  gap: 1px;
  padding: 2px;
  border-radius: 8px;
  background: var(--surface);
  border: 1px solid var(--border);
  transform: translateX(-50%);
  opacity: 0;
  transition: opacity 0.12s;
}
.cell:hover .cell-tools {
  opacity: 1;
}
.cell-tools button {
  display: grid;
  place-items: center;
  width: 22px;
  height: 22px;
  border: 0;
  border-radius: 6px;
  background: transparent;
  color: var(--accent-ink);
}
.cell-tools button:hover:not(:disabled) {
  background: var(--hover);
}
.cell-tools button:disabled {
  opacity: 0.35;
}
.missing {
  padding: 30px;
  color: var(--muted);
}
.cols {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 14px;
}
.size {
  display: flex;
  align-items: center;
  gap: 8px;
  height: 34px;
}
.size input[type="range"] {
  flex: 1;
  accent-color: var(--accent);
}
.check {
  display: flex;
  align-items: center;
  gap: 4px;
  white-space: nowrap;
  font-weight: 400;
  color: var(--ink);
}
.check.wrap {
  margin-top: 6px;
}
.check:has(input:disabled) {
  color: var(--muted);
}
.pct {
  width: 36px;
  text-align: right;
  font-variant-numeric: tabular-nums;
  color: var(--ink);
  font-weight: 400;
}
.group {
  display: inline-flex;
  align-self: flex-start;
  gap: 1px;
  padding: 2px 4px;
  border-radius: 9px;
  background: var(--panel);
  border: 1px solid var(--border);
}
.group button {
  display: grid;
  place-items: center;
  width: 28px;
  height: 26px;
  border: 0;
  border-radius: 6px;
  background: transparent;
  color: var(--accent-ink);
}
.group button:hover {
  background: var(--hover);
}
.group button.on {
  background: var(--active);
}
.file {
  display: flex;
  align-items: center;
  gap: 4px;
}
.file input {
  flex: 1;
}
.ext {
  color: var(--muted);
  font-weight: 400;
}
</style>
