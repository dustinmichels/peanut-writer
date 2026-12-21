<script setup lang="ts">
import { computed } from "vue";
import { LayoutGrid, X } from "lucide-vue-next";
import { useTemplatePreviews } from "@/composables/useTemplatePreviews";
import { deleteTemplate, removeCustomTemplate, setTemplate } from "@/lib/actions";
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
      <div class="slot">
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
        <!-- Only the user's templates can go: a saved one (deleteTemplate asks
             first) or the document's own (removeCustomTemplate offers Undo). -->
        <button
          v-if="!t.builtin || t.id === 'custom'"
          class="del"
          :title="t.id === 'custom' ? 'Reset to Template' : `Delete template “${t.name}”`"
          :aria-label="t.id === 'custom' ? 'Reset to Template' : `Delete template ${t.name}`"
          @mousedown.prevent
          @click="t.id === 'custom' ? removeCustomTemplate() : deleteTemplate(t.id)"
        >
          <X :size="10" :stroke-width="3" />
        </button>
      </div>
      <!-- The document's own template, set apart from the rest. -->
      <div v-if="t.id === 'custom'" class="separator" />
    </template>
    <button
      class="card"
      title="See All Templates: every template, with your document in it"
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
.slot {
  position: relative;
}
.del {
  position: absolute;
  top: -2px;
  right: -4px;
  display: none;
  place-items: center;
  width: 16px;
  height: 16px;
  padding: 0;
  border: none;
  border-radius: 50%;
  background: var(--danger);
  color: #fff;
  box-shadow: 0 1px 3px rgba(0, 0, 0, 0.25);
  cursor: pointer;
}
.slot:hover .del,
.del:focus-visible {
  display: grid;
}
.del:hover {
  filter: brightness(1.1);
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
