<script setup lang="ts">
import { nextTick, onMounted, ref, useTemplateRef } from "vue";
import type { RecentFile } from "@bindings/peanut-writer/models";
import Modal from "@/components/ui/Modal.vue";
import RecentList from "@/components/ui/RecentList.vue";
import { fewRecent, newDoc, openDoc, openRecent } from "@/lib/actions";

// The newest few recent documents, or (find) all of them with a filter.
const props = defineProps<{ files: RecentFile[]; find?: boolean }>();
const emit = defineEmits<{ close: [] }>();
const files = ref(props.files);
const find = ref(props.find);
const query = ref("");
const input = useTemplateRef("input");
const list = useTemplateRef("list");

// After the list focuses its first document.
onMounted(() => {
  if (find.value) input.value?.focus();
});

async function showAll() {
  find.value = true;
  await nextTick();
  input.value?.focus();
}

// ↓ goes from the filter to the list; ↩ opens the first match (never the
// form's New Document).
function key(e: KeyboardEvent) {
  if (e.key === "ArrowDown") list.value?.focus();
  else if (e.key === "Enter") {
    const first = list.value?.shown[0];
    if (first) open(first.path);
  } else return;
  e.preventDefault();
}

function open(path: string) {
  emit("close");
  openRecent(path);
}

function browse() {
  emit("close");
  openDoc();
}

function blank() {
  emit("close");
  newDoc();
}
</script>

<template>
  <Modal
    :title="find ? 'Find Recent Documents' : 'Open Recent'"
    @close="emit('close')"
    @submit="blank"
  >
    <input
      v-if="find && files.length"
      ref="input"
      v-model="query"
      type="search"
      placeholder="Filter by name or folder"
      aria-label="Filter recent documents"
      spellcheck="false"
      @keydown="key"
    />
    <RecentList
      v-if="files.length"
      ref="list"
      v-model="files"
      :limit="find ? undefined : fewRecent"
      :filter="find ? query : undefined"
      @open="open"
    />
    <p v-if="!files.length" class="empty">
      No recent documents yet. Documents you open or save show up here.
    </p>
    <p v-else-if="find && !list?.shown.length" class="empty">No matching documents.</p>
    <template #footer>
      <button
        v-if="!find && files.length > fewRecent"
        type="button"
        class="btn"
        title="Find Recent Documents: all of them, with a filter"
        @click="showAll"
      >
        Show All ({{ files.length }})
      </button>
      <button type="button" class="btn" title="Open Other: choose a file" @click="browse">
        Open Other…
      </button>
      <button type="submit" class="btn primary" title="New Document (⌘↩)">New Document</button>
    </template>
  </Modal>
</template>

<style scoped>
.empty {
  margin: 0;
  color: var(--quote);
}
</style>
