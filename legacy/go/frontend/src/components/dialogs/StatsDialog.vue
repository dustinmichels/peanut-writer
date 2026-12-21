<script setup lang="ts">
// StatsDialog shows the document's words: a few totals, then by section
// (now, with how each has changed over the backups), over time (the whole
// document at each backup), and as a word cloud.
import { computed, onMounted, onUnmounted, reactive, ref, shallowRef } from "vue";
import { ChevronRight } from "lucide-vue-next";
import { DocService } from "@bindings/peanut-writer";
import Modal from "@/components/ui/Modal.vue";
import { WordCloud } from "@/features/wordcloud";
import { sectionWords } from "@/lib/markdown";
import { state } from "@/lib/store";

const emit = defineEmits<{ close: [] }>();

const tabs = [
  ["sections", "Sections"],
  ["history", "History"],
  ["cloud", "Word Cloud"],
] as const;
const tab = ref<(typeof tabs)[number][0]>("sections");
// Whether block quotes' words count, in every count here.
const quotes = ref(true);

// ⌃Tab / ⌃⇧Tab cycle the tabs; plain Tab stays for moving between controls.
function switchTab(e: KeyboardEvent) {
  if (e.key !== "Tab" || !e.ctrlKey || e.metaKey || e.altKey) return;
  e.preventDefault();
  const i = tabs.findIndex(([id]) => id === tab.value);
  tab.value = tabs[(i + (e.shiftKey ? tabs.length - 1 : 1)) % tabs.length][0];
}
onMounted(() => window.addEventListener("keydown", switchTab));
onUnmounted(() => window.removeEventListener("keydown", switchTab));

// The backups, oldest first, read once the dialog opens.
const backups = shallowRef<{ saved: number; text: string }[] | null>(null);
onMounted(async () => {
  backups.value = ((await DocService.BackupTexts()) ?? []).reverse();
});
const hasBackups = computed(() => !!backups.value?.length);

const when = (ms: number) =>
  new Date(ms).toLocaleString(undefined, {
    month: "short",
    day: "numeric",
    hour: "numeric",
    minute: "2-digit",
  });

type Row = {
  key: string;
  level: number;
  title: string;
  counts: (number | null)[];
  own: (number | null)[];
  gone: boolean;
};

// One row per section, matched across copies (the backups, then now) by its
// title (and which one of that title it is); sections only in backups come
// last, as removed. A section's count includes its subsections'; `own` is
// its words alone, which the totals add up.
const table = computed(() => {
  const copies = [...(backups.value ?? []).map((b) => b.text), state.content];
  const rows = new Map<string, Row>();
  // Now first, so rows follow the document as it is.
  for (let col = copies.length - 1; col >= 0; col--) {
    const seen = new Map<string, number>();
    const secs = sectionWords(copies[col], quotes.value);
    for (const [i, s] of secs.entries()) {
      let sum = s.words;
      for (let j = i + 1; s.level && j < secs.length && secs[j].level > s.level; j++)
        sum += secs[j].words;
      const n = seen.get(s.title) ?? 0;
      seen.set(s.title, n + 1);
      const key = `${s.title}\u0000${n}`;
      let row = rows.get(key);
      if (!row) {
        const gone = col < copies.length - 1;
        const counts = copies.map(() => null);
        row = { key, level: s.level, title: s.title, counts, own: [...counts], gone };
        rows.set(key, row);
      }
      row.counts[col] = sum;
      row.own[col] = s.words;
    }
  }
  const list = [...rows.values()];
  const totals = copies.map((_, i) => list.reduce((t, r) => t + (r.own[i] ?? 0), 0));
  return { rows: list, totals };
});

// Folded sections hide their subsections, as in the outline. Removed rows
// sit apart at the end, so they nest only among themselves.
const folded = reactive(new Set<string>());
const toggle = (key: string) => (folded.has(key) ? folded.delete(key) : folded.add(key));
const shown = computed(() => {
  const rows = table.value.rows;
  const out: { row: Row; parent: boolean }[] = [];
  let hide = Infinity;
  for (const [i, r] of rows.entries()) {
    if (i && r.gone !== rows[i - 1].gone) hide = Infinity;
    if (r.level > hide) continue;
    hide = folded.has(r.key) ? r.level : Infinity;
    const next = rows[i + 1];
    out.push({ row: r, parent: !!r.level && next?.gone === r.gone && next.level > r.level });
  }
  return out;
});

const top = computed(() =>
  Math.min(...table.value.rows.filter((r) => r.level > 0).map((r) => r.level)),
);
const indent = (r: Row) => `${Math.max(0, r.level - top.value) * 16}px`;
const now = (r: Row) => r.counts.at(-1) ?? 0;
const most = computed(() => Math.max(1, ...table.value.rows.map(now)));

// Now against the oldest backup.
function delta(counts: (number | null)[]): number {
  return (counts.at(-1) ?? 0) - (counts[0] ?? 0);
}
const signed = (d: number) => (d > 0 ? `+${d}` : d < 0 ? `−${-d}` : "0");

const words = computed(() => table.value.totals.at(-1) ?? 0);
const tiles = computed(() => [
  { value: words.value.toLocaleString(), label: "words", trend: 0 },
  { value: table.value.rows.filter((r) => r.level && !r.gone).length, label: "sections", trend: 0 },
  { value: `${Math.max(1, Math.round(words.value / 230))} min`, label: "reading time", trend: 0 },
  hasBackups.value
    ? {
        value: signed(delta(table.value.totals)),
        label: `since ${when(backups.value![0].saved)}`,
        trend: Math.sign(delta(table.value.totals)),
      }
    : { value: "—", label: state.path ? "no backups yet" : "backups start once saved", trend: 0 },
]);

// A section's sparkline: its words at each backup and now, as points in a
// 100 × 24 box (missing counts as none).
function spark(counts: (number | null)[]): string {
  const vs = counts.map((c) => c ?? 0);
  const hi = Math.max(1, ...vs);
  return vs.map((v, i) => `${(100 * i) / (vs.length - 1)},${22 - (20 * v) / hi}`).join(" ");
}

// The history chart: the document's words at each backup and now, in a
// W × H box with room for labels; the scale starts near the lowest count so
// small changes show, its gridlines labelled.
const W = 820;
const H = 240;
const pad = { l: 48, r: 24, t: 24, b: 34 };
const chart = computed(() => {
  const ts = table.value.totals;
  const labels = [...(backups.value ?? []).map((b) => when(b.saved)), "Now"];
  const lo0 = Math.min(...ts);
  const hi0 = Math.max(...ts);
  const span = Math.max(10, hi0 - lo0);
  const lo = Math.max(0, Math.floor((lo0 - span * 0.3) / 10) * 10);
  const hi = Math.ceil((hi0 + span * 0.3) / 10) * 10;
  const x = (i: number) => pad.l + ((W - pad.l - pad.r) * i) / Math.max(1, ts.length - 1);
  const y = (v: number) => pad.t + ((H - pad.t - pad.b) * (hi - v)) / (hi - lo);
  const points = ts.map((v, i) => ({ x: x(i), y: y(v), v, label: labels[i] }));
  const line = points.map((p) => `${p.x},${p.y}`).join(" ");
  const base = H - pad.b;
  return {
    points,
    line,
    area: `${pad.l},${base} ${line} ${points.at(-1)!.x},${base}`,
    grid: [0, 1, 2, 3].map((i) => {
      const v = Math.round(lo + ((hi - lo) * i) / 3);
      return { y: y(v), v };
    }),
  };
});
</script>

<template>
  <Modal class="stats" title="Word Stats" @close="emit('close')" @submit="emit('close')">
    <div class="tiles">
      <div v-for="t in tiles" :key="t.label" class="tile">
        <span class="value" :class="{ up: t.trend === 1, down: t.trend === -1 }">{{
          t.value
        }}</span>
        <span class="label">{{ t.label }}</span>
      </div>
    </div>

    <div class="stats-controls">
      <div class="tabs" role="tablist">
        <button
          v-for="[id, label] in tabs"
          :key="id"
          type="button"
          role="tab"
          :aria-selected="tab === id"
          :class="{ on: tab === id }"
          @click="tab = id"
        >
          {{ label }}
        </button>
      </div>
      <label v-if="tab !== 'cloud'" class="quotes">
        <input v-model="quotes" type="checkbox" :true-value="false" :false-value="true" />
        Exclude block quotes
      </label>
    </div>

    <div class="panel">
      <p v-if="!backups && tab !== 'cloud'" class="note">Reading backups…</p>

      <div v-else-if="tab === 'sections'" class="sections">
        <div class="row head">
          <span>Section</span>
          <span />
          <span v-if="hasBackups" class="num">Trend</span>
          <span class="num">Words</span>
          <span v-if="hasBackups" class="num" title="Now against the oldest backup">Change</span>
        </div>
        <div
          v-for="{ row: r, parent } in shown"
          :key="r.key"
          class="row"
          :class="{ gone: r.gone, minor: r.level > top }"
        >
          <span class="title" :style="{ paddingLeft: indent(r) }">
            <button
              v-if="parent"
              type="button"
              class="fold"
              :class="{ open: !folded.has(r.key) }"
              :aria-expanded="!folded.has(r.key)"
              :title="folded.has(r.key) ? 'Show subsections' : 'Hide subsections'"
              @click="toggle(r.key)"
            >
              <ChevronRight :size="14" />
            </button>
            <span v-else class="fold" />
            <em v-if="!r.level">Before the first heading</em>
            <template v-else>{{ r.title || "Untitled heading" }}</template>
            <span v-if="r.gone" class="tag">removed</span>
          </span>
          <span class="track"
            ><span class="bar" :style="{ width: `${(100 * now(r)) / most}%` }"
          /></span>
          <svg v-if="hasBackups" class="spark" viewBox="0 0 100 24" preserveAspectRatio="none">
            <polyline :points="spark(r.counts)" />
          </svg>
          <span class="num">{{ r.gone ? "—" : now(r) }}</span>
          <span
            v-if="hasBackups"
            class="num delta"
            :class="{ up: delta(r.counts) > 0, down: delta(r.counts) < 0 }"
          >
            {{ signed(delta(r.counts)) }}
          </span>
        </div>
      </div>

      <div v-else-if="tab === 'history'" class="history">
        <p v-if="!hasBackups" class="note">
          {{
            state.path
              ? "No backups yet: once the document has been backed up, its growth shows here."
              : "Backups start once the document is saved."
          }}
        </p>
        <template v-else>
          <svg class="chart" :viewBox="`0 0 ${W} ${H}`" aria-label="Words over time">
            <defs>
              <linearGradient id="stats-fill" x1="0" x2="0" y1="0" y2="1">
                <stop offset="0" stop-color="var(--accent)" stop-opacity="0.35" />
                <stop offset="1" stop-color="var(--accent)" stop-opacity="0" />
              </linearGradient>
            </defs>
            <g v-for="g in chart.grid" :key="g.v" class="grid">
              <line :x1="pad.l" :x2="W - pad.r" :y1="g.y" :y2="g.y" />
              <text :x="pad.l - 8" :y="g.y + 4">{{ g.v }}</text>
            </g>
            <polygon :points="chart.area" fill="url(#stats-fill)" />
            <polyline :points="chart.line" class="line" />
            <g v-for="(p, i) in chart.points" :key="i" class="point">
              <circle :cx="p.x" :cy="p.y" r="4.5" />
              <text class="v" :x="p.x" :y="p.y - 11">{{ p.v }}</text>
              <text class="x" :x="p.x" :y="H - 10">{{ p.label }}</text>
            </g>
          </svg>
          <div class="scroll">
            <table>
              <thead>
                <tr>
                  <th>Section</th>
                  <th v-for="b in backups" :key="b.saved" class="num">{{ when(b.saved) }}</th>
                  <th class="num">Now</th>
                </tr>
              </thead>
              <tbody>
                <tr v-for="{ row: r } in shown" :key="r.key" :class="{ gone: r.gone }">
                  <td class="title" :style="{ paddingLeft: `calc(6px + ${indent(r)})` }">
                    <em v-if="!r.level">Before the first heading</em>
                    <template v-else>{{ r.title || "Untitled heading" }}</template>
                  </td>
                  <td v-for="(c, i) in r.counts" :key="i" class="num">{{ c ?? "—" }}</td>
                </tr>
              </tbody>
              <tfoot>
                <tr>
                  <td>Total</td>
                  <td v-for="(t, i) in table.totals" :key="i" class="num">{{ t }}</td>
                </tr>
              </tfoot>
            </table>
          </div>
        </template>
      </div>

      <WordCloud v-else />
    </div>

    <template #footer>
      <button type="submit" class="btn primary">Done</button>
    </template>
  </Modal>
</template>

<style scoped>
.stats :deep(.modal) {
  width: min(1180px, calc(100vw - 40px));
  height: calc(100vh - 60px);
}
.stats :deep(.body) {
  flex: 1;
  min-height: 0;
}
.note {
  margin: 0;
  color: var(--muted);
}

/* Totals */
.tiles {
  display: grid;
  grid-template-columns: repeat(4, 1fr);
  gap: 12px;
}
.tile {
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding: 14px 16px;
  border: 1px solid var(--border);
  border-radius: 14px;
  background: linear-gradient(160deg, var(--panel), var(--surface));
}
.tile .value {
  font-family: var(--rounded);
  font-size: 26px;
  font-weight: 700;
  color: var(--roast);
  font-variant-numeric: tabular-nums;
}
.tile .label {
  font-size: 12px;
  color: var(--muted);
}
.up {
  color: var(--accent) !important;
}
.down {
  color: var(--danger) !important;
}

/* Tabs */
.tabs {
  display: flex;
  gap: 4px;
  align-self: flex-start;
  padding: 3px;
  border-radius: 10px;
  background: var(--panel);
}
.tabs button {
  padding: 5px 14px;
  border: 0;
  border-radius: 8px;
  background: transparent;
  color: var(--muted);
  font: inherit;
}
.tabs button.on {
  background: var(--surface);
  color: var(--roast);
  font-weight: 600;
  box-shadow: 0 1px 3px rgba(80, 40, 10, 0.15);
}
.stats-controls {
  display: flex;
  align-items: center;
  justify-content: space-between;
}
.quotes {
  display: flex;
  align-items: center;
  gap: 6px;
  color: var(--muted);
}
.panel {
  flex: 1;
  min-height: 0;
  overflow: auto;
}

/* Sections */
.row {
  display: grid;
  grid-template-columns: minmax(160px, 1.2fr) 2fr 100px 64px 64px;
  align-items: center;
  gap: 14px;
  padding: 6px 8px;
  border-radius: 8px;
}
.sections:not(:has(.spark)) .row {
  grid-template-columns: minmax(160px, 1.2fr) 2fr 64px;
}
.row:not(.head):hover {
  background: var(--hover);
}
.row.head {
  position: sticky;
  top: 0;
  background: var(--surface);
  font-size: 12px;
  font-weight: 600;
  color: var(--quote);
}
.row .title {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-weight: 600;
}
.row.minor .title {
  font-weight: normal;
}
.fold {
  display: inline-flex;
  vertical-align: -2px;
  width: 18px;
  padding: 0;
  border: 0;
  background: none;
  color: var(--muted);
  cursor: pointer;
}
.fold svg {
  transition: transform 0.15s;
}
.fold.open svg {
  transform: rotate(90deg);
}
.row.gone {
  color: var(--muted);
}
.track {
  height: 10px;
  border-radius: 5px;
  background: var(--panel);
  overflow: hidden;
}
.bar {
  display: block;
  height: 100%;
  border-radius: 5px;
  background: linear-gradient(90deg, var(--roast), var(--accent));
  transition: width 0.4s ease;
}
.spark {
  width: 100%;
  height: 24px;
  overflow: visible;
}
.spark polyline {
  fill: none;
  stroke: var(--accent);
  stroke-width: 1.8;
  vector-effect: non-scaling-stroke;
  stroke-linejoin: round;
}
.num {
  text-align: right;
  font-variant-numeric: tabular-nums;
}
.delta {
  font-weight: 600;
}
.tag {
  margin-left: 6px;
  font-size: 11px;
  font-weight: normal;
}

/* History */
.history {
  display: flex;
  flex-direction: column;
  gap: 16px;
}
.chart {
  width: 100%;
  max-height: 300px;
}
.chart .grid line {
  stroke: var(--border);
  stroke-dasharray: 3 4;
}
.chart text {
  font-size: 11px;
  fill: var(--muted);
}
.chart .grid text {
  text-anchor: end;
}
.chart .line {
  fill: none;
  stroke: var(--accent);
  stroke-width: 2.5;
  stroke-linejoin: round;
}
.chart circle {
  fill: var(--surface);
  stroke: var(--roast);
  stroke-width: 2.5;
}
.chart .v {
  text-anchor: middle;
  font-weight: 700;
  fill: var(--roast);
}
.chart .x {
  text-anchor: middle;
}
.scroll {
  overflow: auto;
}
table {
  width: 100%;
  border-collapse: collapse;
  font-variant-numeric: tabular-nums;
}
th,
td {
  padding: 4px 6px;
  border-bottom: 1px solid var(--border);
  white-space: nowrap;
}
th {
  font-size: 12px;
  font-weight: 600;
  text-align: left;
  color: var(--quote);
}
td.title {
  white-space: normal;
  min-width: 180px;
}
tr.gone {
  color: var(--muted);
}
tfoot td {
  font-weight: 600;
  border-bottom: none;
}
</style>
