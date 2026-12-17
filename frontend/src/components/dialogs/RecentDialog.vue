<script setup lang="ts">
import { ref } from "vue";
import type { RecentFile } from "@bindings/peanut-writer/models";
import Modal from "@/components/ui/Modal.vue";
import RecentList from "@/components/ui/RecentList.vue";
import { browseRecent, fewRecent, newDoc, openDoc, openRecent } from "@/lib/actions";

const props = defineProps<{ files: RecentFile[] }>();
const emit = defineEmits<{ close: [] }>();
const files = ref(props.files);

function then(action: () => unknown) {
  emit("close");
  action();
}
</script>

<template>
  <Modal title="Open Recent" @close="emit('close')" @submit="then(newDoc)">
    <RecentList
      v-if="files.length"
      v-model="files"
      :limit="fewRecent"
      @open="(p) => then(() => openRecent(p))"
    />
    <p v-else class="empty">No recent documents yet. Documents you open or save show up here.</p>
    <template #footer>
      <button
        v-if="files.length > fewRecent"
        type="button"
        class="btn"
        title="Browse Recent Documents: all of them, with when they changed"
        @click="then(browseRecent)"
      >
        Browse All ({{ files.length }})…
      </button>
      <button type="button" class="btn" title="Open Other: choose a file" @click="then(openDoc)">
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
