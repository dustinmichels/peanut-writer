<script setup lang="ts">
// DeleteBlockDialog asks before deleting a block widget (from its × in the
// editor), listing the cross-references that would be left pointing nowhere.
import { computed } from "vue";
import { ensureSyntaxTree } from "@codemirror/language";
import Modal from "@/components/ui/Modal.vue";
import Excerpt from "@/components/ui/Excerpt.vue";
import { deleteBlock } from "@/lib/actions";
import { type BlockToDelete, crossRefs, goToFlash } from "@/lib/editor";
import { sentenceAround } from "@/lib/markdown";
import { editor, state } from "@/lib/store";

const props = defineProps<{ block: BlockToDelete }>();
const emit = defineEmits<{ close: [] }>();

const name = computed(() => props.block.name);
const lead = computed(() => name.value[0].toUpperCase() + name.value.slice(1));

const mentions = computed(() => {
  const v = editor.value;
  if (!v || !props.block.label) return [];
  const s = v.state;
  return crossRefs(s, ensureSyntaxTree(s, s.doc.length, 200) ?? undefined)
    .filter((r) => r.label === props.block.label)
    .map((r) => ({ from: r.from, ...sentenceAround(state.content, r.from, r.to) }));
});

// jump leaves the item as it is and goes to a reference to it, flashing its
// sentence.
function jump(m: { from: number; start: number; end: number }) {
  emit("close");
  if (editor.value) goToFlash(editor.value, m.from, m.start, m.end);
}

function remove() {
  deleteBlock(props.block.from, props.block.to);
  emit("close");
}
</script>

<template>
  <Modal :title="`Delete ${name}?`" @close="emit('close')" @submit="remove">
    <p class="lead">{{ lead }} will be removed from the document.</p>
    <template v-if="mentions.length">
      <p class="warn">
        The text refers to it {{ mentions.length === 1 ? "once" : `${mentions.length} times` }}.
        {{ mentions.length === 1 ? "That reference" : "Those references" }} will point to nothing:
      </p>
      <ul class="mentions">
        <li v-for="m in mentions" :key="m.from">
          <button type="button" class="mention" title="Go to this reference" @click="jump(m)">
            <Excerpt :before="m.before" :after="m.after">{{ name }}</Excerpt>
          </button>
        </li>
      </ul>
    </template>
    <p v-else-if="block.label" class="none">Nothing in the text refers to it.</p>
    <template #footer>
      <button
        type="button"
        class="btn"
        style="margin-left: auto"
        title="Cancel (Esc)"
        @click="emit('close')"
      >
        Cancel
      </button>
      <button type="submit" class="btn danger" title="Delete (⌘↩)">Delete</button>
    </template>
  </Modal>
</template>

<style scoped>
p {
  margin: 0 0 10px;
  font-size: 13px;
  line-height: 1.45;
}
.warn {
  color: var(--danger);
}
.none {
  color: var(--muted);
}
.mentions {
  display: flex;
  flex-direction: column;
  gap: 6px;
  max-height: 280px;
  margin: 0;
  padding: 0;
  overflow: auto;
  list-style: none;
}
.mention {
  width: 100%;
  padding: 8px 10px;
  border: 1px solid var(--border);
  border-radius: 10px;
  background: var(--field);
  text-align: left;
}
.mention:hover {
  border-color: var(--shell);
}
</style>
