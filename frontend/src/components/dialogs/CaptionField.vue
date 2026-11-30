<script setup lang="ts">
// CaptionField is a figure's or table's caption, with a footnote and a
// citation to add at its cursor, as in the text: the dialog it's in is
// applied (apply gets where the cursor is in the trimmed caption, and puts
// the editor's there), then the footnote or citation dialog opens.
import { useTemplateRef } from "vue";
import { Footprints, Quote } from "lucide-vue-next";
import { openCitations } from "@/features/citations";
import { state } from "@/lib/store";

const caption = defineModel<string>({ required: true });
const props = defineProps<{ placeholder: string; apply: (caret: number) => void }>();
const input = useTemplateRef("input");
defineExpose({ focus: () => input.value?.focus() });

function add(kind: "footnote" | "citation") {
  const c = caption.value;
  const lead = c.length - c.trimStart().length;
  const at = (input.value?.selectionStart ?? c.length) - lead;
  props.apply(Math.min(Math.max(at, 0), c.trim().length));
  if (kind === "footnote") state.dialog = { kind: "footnote" };
  else openCitations();
}
</script>

<template>
  <div class="field">
    <label for="caption">Caption</label>
    <div class="row">
      <input id="caption" ref="input" v-model="caption" :placeholder="placeholder" />
      <button
        type="button"
        class="btn"
        :disabled="!caption.trim()"
        title="Add a footnote to the caption, at the cursor"
        @click="add('footnote')"
      >
        <Footprints :size="14" /> Footnote…
      </button>
      <button
        type="button"
        class="btn"
        :disabled="!caption.trim()"
        title="Cite a source in the caption, at the cursor"
        @click="add('citation')"
      >
        <Quote :size="14" /> Citation…
      </button>
    </div>
    <span class="hint"><slot /></span>
  </div>
</template>

<style scoped>
.row {
  display: flex;
  gap: 6px;
}
.row input {
  flex: 1;
  min-width: 0;
}
</style>
