<script setup lang="ts">
import { computed } from "vue";
import { LayoutGrid } from "lucide-vue-next";
import { useTemplatePreviews } from "@/composables/useTemplatePreviews";
import { setTemplate } from "@/lib/actions";
import { docTemplates, state } from "@/lib/store";

// The ribbon has room for a few; the rest are under See More.
const ROOM = 6;
const shown = computed(() => {
  const all = docTemplates.value;
  const few = all.slice(0, ROOM);
  // The one in use is always shown, in place of the last.
  const used = all.find((t) => t.id === state.template);
  if (used && !few.includes(used)) few[ROOM - 1] = used;
  return few;
});
const preview = useTemplatePreviews(() => shown.value);
</script>

<template>
  <div class="gallery">
    <template v-for="t in shown" :key="t.id">
      <button
        class="card"
        :class="{ active: state.template === t.id }"
        :title="t.description ? `${t.name}: ${t.description}` : t.name"
        @mousedown.prevent
        @click="setTemplate(t.id)"
      >
        <div class="thumb">
          <img v-if="preview(t)" :src="preview(t)" alt="" />
          <div v-else class="loading" />
        </div>
        <span>{{ t.name }}</span>
      </button>
      <!-- The document's own template, set apart from the rest. -->
      <div v-if="t.id === 'custom'" class="separator" />
    </template>
    <button
      class="card"
      title="See All Designs: every design, with your document in it"
      @mousedown.prevent
      @click="state.dialog = { kind: 'designs' }"
    >
      <div class="thumb more"><LayoutGrid :size="20" /></div>
      <span>See More</span>
    </button>
  </div>
</template>

<style scoped>
.gallery {
  display: flex;
  gap: 8px;
  flex: 1;
  align-items: center;
}
.card {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 2px;
  padding: 2px 6px 1px;
  border: 1px solid transparent;
  border-radius: 9px;
  background: transparent;
  font-size: 11px;
}
.card:hover {
  background: var(--hover);
}
.card.active {
  background: var(--active);
  border-color: rgba(193, 105, 79, 0.35);
}
/* A long name is cut short (pointing at it shows it, if it has no description). */
.card span {
  max-width: 90px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.separator {
  align-self: stretch;
  flex: none;
  width: 1px;
  margin: 6px 2px;
  background: var(--border);
}
.thumb {
  width: 36px;
  height: 46px;
  overflow: hidden;
  border-radius: 3px;
  background: white;
  box-shadow: 0 1px 4px rgba(90, 50, 20, 0.22);
}
.thumb img {
  display: block;
  width: 36px;
  height: auto;
}
.thumb.more {
  display: grid;
  place-items: center;
  background: var(--panel);
  box-shadow: none;
  border: 1px dashed var(--border);
  color: var(--muted);
}
.loading {
  height: 100%;
  background: linear-gradient(90deg, var(--surface), var(--cream), var(--surface));
  background-size: 200% 100%;
  animation: shimmer 1.2s infinite linear;
}
@keyframes shimmer {
  to {
    background-position: -200% 0;
  }
}
</style>
