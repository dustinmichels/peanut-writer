<script setup lang="ts">
// DesignsDialog lists every template, and shows the document in the one
// picked. Done keeps it (one undo step); Cancel goes back to the one it had.
import { onUnmounted, shallowRef, watch } from "vue";
import Modal from "@/components/ui/Modal.vue";
import { useTemplatePreviews } from "@/composables/useTemplatePreviews";
import { setTemplate } from "@/lib/actions";
import { docTemplates, state } from "@/lib/store";

const emit = defineEmits<{ close: [] }>();

const before = state.template;
const preview = useTemplatePreviews(() => docTemplates.value);

// Trying one is no edit of its own: undo skips it.
const pick = (id: string) => id !== state.template && setTemplate(id, false);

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
      <ul>
        <li v-for="t in docTemplates" :key="t.id">
          <button
            type="button"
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
        </li>
      </ul>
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
ul {
  display: flex;
  flex-direction: column;
  gap: 2px;
  margin: 0;
  padding: 0;
  overflow: auto;
  list-style: none;
}
li button {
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
li button:hover {
  background: var(--hover);
}
li button.active {
  background: var(--active);
  border-color: rgba(193, 105, 79, 0.35);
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
