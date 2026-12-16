<script setup lang="ts">
// WordCloud draws the document's most frequent words, or a section's (with
// the sections under it), sized by how often they occur, beside a chart of
// the top ones. Pointing at a word in either picks it out in both.
import { computed, onMounted, onUnmounted, ref, useTemplateRef } from "vue";
import { ImageDown, Shuffle } from "lucide-vue-next";
import { DocService } from "@bindings/peanut-writer";
import { run } from "@/lib/actions/run";
import { sectionWords } from "@/lib/markdown";
import { state, toast } from "@/lib/store";
import { layoutCloud } from "./layout";
import { wordFrequencies } from "./words";

const sections = computed(() => {
  const all = sectionWords(state.content);
  return all.map((s, i) => {
    const next = s.level ? all.findIndex((n, j) => j > i && n.level <= s.level) : i + 1;
    const to = next < 0 || next >= all.length ? state.content.length : all[next].from;
    const name = s.level ? s.title || "Untitled heading" : "Before the first heading";
    return { label: `${"\u2003".repeat(Math.max(0, s.level - 1))}${name}`, from: s.from, to };
  });
});

const section = ref(-1); // an index into sections; -1 for the whole document
const count = ref(60);
const phrases = ref(true);
const seed = ref(1);
const hovered = ref<string | null>(null);

const frequencies = computed(() => {
  const s = sections.value[section.value];
  return wordFrequencies(s ? state.content.slice(s.from, s.to) : state.content, phrases.value);
});
const top = computed(() => frequencies.value.slice(0, 15));

// The cloud fills its box, so it's laid out again when the box resizes.
const box = useTemplateRef("box");
const width = ref(0);
const height = ref(0);
const resize = new ResizeObserver(([e]) => {
  width.value = Math.floor(e.contentRect.width);
  height.value = Math.floor(e.contentRect.height);
});
onMounted(() => box.value && resize.observe(box.value));
onUnmounted(() => resize.disconnect());

const font =
  getComputedStyle(document.documentElement).getPropertyValue("--ui").trim() || "sans-serif";
const ctx = document.createElement("canvas").getContext("2d")!;
const placed = computed(() =>
  layoutCloud(
    frequencies.value.slice(0, count.value),
    width.value,
    height.value,
    seed.value,
    font,
    ctx,
  ),
);
const colors = ["--roast", "--accent", "--ink", "--quote"];

// savePNG draws the cloud as it is, at twice its size, on the dialog's
// background, and asks where to save it.
async function savePNG() {
  const css = getComputedStyle(document.documentElement);
  const c = document.createElement("canvas");
  c.width = width.value * 2;
  c.height = height.value * 2;
  const g = c.getContext("2d")!;
  g.scale(2, 2);
  g.fillStyle = css.getPropertyValue("--surface");
  g.fillRect(0, 0, width.value, height.value);
  g.translate(width.value / 2, height.value / 2);
  g.textAlign = "center";
  placed.value.forEach((w, i) => {
    g.font = `bold ${w.size}px ${font}`;
    g.fillStyle = css.getPropertyValue(colors[i % colors.length]);
    g.fillText(w.text, w.x, w.y);
  });
  const data = c.toDataURL("image/png").split(",", 2)[1];
  const p = await run("Save word cloud", () =>
    DocService.SavePNG(`${state.name} word cloud`, data),
  );
  if (p)
    toast("Saved the word cloud.", "success", {
      label: "Show in Finder",
      run: () => DocService.Reveal(p),
    });
}
</script>

<template>
  <div class="wordcloud">
    <div class="controls">
      <select v-model="section" aria-label="Section">
        <option :value="-1">Whole document</option>
        <option v-for="(s, i) in sections" :key="s.from" :value="i">{{ s.label }}</option>
      </select>
      <label>
        Words
        <input v-model.number="count" type="range" min="10" max="100" step="5" />
        <span class="n">{{ count }}</span>
      </label>
      <label><input v-model="phrases" type="checkbox" /> Phrases</label>
      <button type="button" class="btn" title="Shuffle: lay the words out again" @click="seed++">
        <Shuffle :size="14" /> Shuffle
      </button>
      <button
        type="button"
        class="btn"
        title="Save as PNG: save the cloud as a picture"
        :disabled="!placed.length"
        @click="savePNG"
      >
        <ImageDown :size="14" /> Save PNG
      </button>
    </div>
    <div class="panes">
      <div ref="box" class="cloud">
        <p v-if="!frequencies.length" class="none">No words to show.</p>
        <svg v-else :width="width" :height="height" aria-label="Word cloud">
          <g :transform="`translate(${width / 2} ${height / 2})`">
            <text
              v-for="(w, i) in placed"
              :key="w.text"
              :class="{ dim: hovered && hovered !== w.text }"
              :style="{
                transform: `translate(${w.x}px, ${w.y}px)`,
                fontSize: `${w.size}px`,
                fill: `var(${colors[i % colors.length]})`,
              }"
              :font-family="font"
              @mouseenter="hovered = w.text"
              @mouseleave="hovered = null"
            >
              <title>{{ w.text }} ({{ w.value }}×)</title>
              {{ w.text }}
            </text>
          </g>
        </svg>
      </div>
      <aside class="top">
        <h3>Most frequent</h3>
        <ol>
          <li
            v-for="(w, i) in top"
            :key="w.text"
            :class="{ on: hovered === w.text }"
            @mouseenter="hovered = w.text"
            @mouseleave="hovered = null"
          >
            <span class="word">{{ w.text }}</span>
            <span class="n">{{ w.value }}</span>
            <span
              class="bar"
              :style="{
                width: `${(100 * w.value) / top[0].value}%`,
                background: `var(${colors[i % colors.length]})`,
              }"
            />
          </li>
        </ol>
      </aside>
    </div>
  </div>
</template>

<style scoped>
.wordcloud {
  display: flex;
  flex-direction: column;
  gap: 12px;
  height: 100%;
  min-height: 0;
}
.controls {
  display: flex;
  align-items: center;
  gap: 16px;
}
.controls select {
  max-width: 280px;
}
.controls label {
  display: flex;
  align-items: center;
  gap: 6px;
}
.controls .btn {
  display: flex;
  align-items: center;
  gap: 4px;
}
.controls label + .btn {
  margin-left: auto;
}
.n {
  font-variant-numeric: tabular-nums;
  color: var(--muted);
}
.panes {
  flex: 1;
  min-height: 0;
  display: grid;
  grid-template-columns: 1fr 240px;
  gap: 14px;
}
.cloud {
  min-height: 300px;
  border: 1px solid var(--border);
  border-radius: 14px;
  background: radial-gradient(ellipse at center, var(--surface), var(--panel));
  overflow: hidden;
}
svg {
  display: block;
}
text {
  font-weight: bold;
  text-anchor: middle;
  user-select: none;
  cursor: default;
  transition:
    transform 0.5s cubic-bezier(0.34, 1.3, 0.64, 1),
    font-size 0.5s ease,
    opacity 0.2s;
}
text.dim {
  opacity: 0.7;
}
.none {
  margin: 0;
  padding: 20px;
  color: var(--muted);
}
.top {
  overflow: auto;
}
h3 {
  margin: 0 0 8px;
  font-size: 12px;
  text-transform: uppercase;
  letter-spacing: 0.05em;
  color: var(--quote);
}
ol {
  margin: 0;
  padding: 0;
  list-style: none;
}
li {
  display: grid;
  grid-template-columns: 1fr auto;
  gap: 2px 8px;
  padding: 4px 6px;
  border-radius: 6px;
}
li.on {
  background: var(--hover);
}
.word {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.bar {
  grid-column: 1 / -1;
  height: 4px;
  border-radius: 2px;
  opacity: 0.8;
  transition: width 0.4s ease;
}
</style>
