<script setup lang="ts">
// DesignsDialog lists every template, and shows the document in the one
// picked. Done keeps it (one undo step); Cancel goes back to the one it had.
import { computed, onUnmounted, shallowRef, watch } from "vue";
import { FolderOpen, Trash2 } from "lucide-vue-next";
import Modal from "@/components/ui/Modal.vue";
import { useTemplatePreviews } from "@/composables/useTemplatePreviews";
import { deleteTemplate, editTemplate, setTemplate } from "@/lib/actions";
import { docTemplates, state } from "@/lib/store";

const emit = defineEmits<{ close: [] }>();

let before = state.template;
const preview = useTemplatePreviews(() => docTemplates.value);

// "custom" is the document's own template: not in the templates folder.
const groups = computed(() => [
  { label: "Built-in", list: docTemplates.value.filter((t) => t.builtin && t.id !== "custom") },
  { label: "Custom", list: docTemplates.value.filter((t) => !t.builtin || t.id === "custom") },
]);

// Trying one is no edit of its own: undo skips it.
const pick = (id: string) => id !== state.template && setTemplate(id, false);

async function remove(id: string) {
  // Classic replaces it untracked; Done records whatever's left picked.
  if (!(await deleteTemplate(id, false))) return;
  if (before === id) before = "classic";
}

function cancel() {
  if (state.template !== before) setTemplate(before, false);
  emit("close");
}

function done() {
  const picked = state.template;
  if (picked !== before) {
    setTemplate(before, false);
    setTemplate(picked);
  }
  emit("close");
}

// The document's pages, as images (see PreviewPane).
const pages = shallowRef<{ key: string; url: string; ratio: string }[]>([]);
watch(
  () => state.pages,
  (next) => {
    const old = pages.value;
    pages.value = next.map((p) => ({
      key: p.key,
      url: URL.createObjectURL(new Blob([p.svg], { type: "image/svg+xml" })),
      ratio: `${p.width} / ${p.height}`,
    }));
    old.forEach((p) => URL.revokeObjectURL(p.url));
  },
  { immediate: true },
);
onUnmounted(() => pages.value.forEach((p) => URL.revokeObjectURL(p.url)));
</script>

<template>
  <Modal title="Designs" wide @close="cancel" @submit="done">
    <div class="split">
      <div class="list">
        <template v-for="g in groups" :key="g.label">
          <h4 v-if="g.list.length">{{ g.label }}</h4>
          <ul>
            <li v-for="t in g.list" :key="t.id">
              <button
                type="button"
                class="pick"
                :class="{ active: state.template === t.id }"
                :title="t.description || t.name"
                @click="pick(t.id)"
              >
                <div class="thumb">
                  <img v-if="preview(t)" :src="preview(t)" alt="" />
                </div>
                <span class="about">
                  <b>{{ t.name }}</b>
                  <small>{{ t.description }}</small>
                </span>
              </button>
              <span v-if="!t.builtin && t.id !== 'custom'" class="actions">
                <button
                  type="button"
                  class="btn icon"
                  title="Show in Finder"
                  aria-label="Show in Finder"
                  @click="editTemplate(t.id)"
                >
                  <FolderOpen :size="14" />
                </button>
                <button
                  type="button"
                  class="btn icon danger"
                  title="Delete"
                  aria-label="Delete"
                  @click="remove(t.id)"
                >
                  <Trash2 :size="14" />
                </button>
              </span>
            </li>
          </ul>
        </template>
      </div>
      <div class="pages" :class="{ busy: state.rendering }">
        <p v-if="state.renderError" class="error">{{ state.renderError }}</p>
        <img
          v-for="p in pages"
          :key="p.key"
          :src="p.url"
          :style="{ aspectRatio: p.ratio }"
          alt=""
        />
      </div>
    </div>
    <template #footer>
      <button type="button" class="btn" @click="cancel">Cancel</button>
      <button type="submit" class="btn primary">Done</button>
    </template>
  </Modal>
</template>

<style scoped>
.split {
  display: grid;
  grid-template-columns: 280px 1fr;
  gap: 14px;
  height: min(560px, calc(100vh - 200px));
}
.list {
  overflow: auto;
}
h4 {
  margin: 10px 8px 4px;
  color: var(--muted);
  font-size: 11px;
  font-weight: 600;
  letter-spacing: 0.04em;
  text-transform: uppercase;
}
h4:first-child {
  margin-top: 0;
}
ul {
  display: flex;
  flex-direction: column;
  gap: 2px;
  margin: 0;
  padding: 0;
  list-style: none;
}
li {
  position: relative;
}
.pick {
  display: flex;
  align-items: center;
  gap: 10px;
  width: 100%;
  padding: 6px 8px;
  border: 1px solid transparent;
  border-radius: 10px;
  background: transparent;
  text-align: left;
}
.pick:hover {
  background: var(--hover);
}
.pick.active {
  background: var(--active);
  border-color: rgba(193, 105, 79, 0.35);
}
.actions {
  position: absolute;
  top: 50%;
  right: 6px;
  display: flex;
  gap: 2px;
  transform: translateY(-50%);
  opacity: 0;
}
li:hover .actions,
.actions:focus-within {
  opacity: 1;
}
.thumb {
  flex: none;
  width: 40px;
  height: 52px;
  overflow: hidden;
  border-radius: 3px;
  background: white;
  box-shadow: 0 1px 4px rgba(90, 50, 20, 0.22);
}
.thumb img {
  display: block;
  width: 40px;
}
.about {
  display: flex;
  flex-direction: column;
  min-width: 0;
}
b {
  color: var(--roast);
  font-weight: 600;
}
small {
  overflow: hidden;
  color: var(--muted);
  font-size: 12px;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.pages {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 12px;
  padding: 14px;
  overflow: auto;
  border-radius: 10px;
  background: var(--panel);
  transition: opacity 0.15s;
}
.pages.busy {
  opacity: 0.6;
}
.pages img {
  width: 100%;
  max-width: 420px;
  background: white;
  box-shadow: 0 1px 6px rgba(90, 50, 20, 0.22);
}
.error {
  margin: 0;
  color: var(--quote);
}
</style>
