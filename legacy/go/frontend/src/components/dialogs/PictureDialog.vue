<script setup lang="ts">
// PictureDialog asks for the pictures of a new figure, dropped or chosen; two
// or more make a grid. The figure is then opened for its caption.
import { onBeforeUnmount } from "vue";
import { Events } from "@wailsio/runtime";
import { ImagePlus } from "lucide-vue-next";
import Modal from "@/components/ui/Modal.vue";
import { addFigure, addPictureFiles, addPictures } from "@/lib/actions";

const emit = defineEmits<{ close: [] }>();

function insert(srcs: string[]) {
  if (srcs.length) addFigure(srcs);
}

async function choose() {
  insert(await addPictures());
}

// "figure-drop" is the target the editor leaves to dialogs.
const offDrop = Events.On(
  "filesDropped",
  async (e: { data: { paths: string[]; target?: string } }) => {
    if (e.data.target === "figure-drop" && e.data.paths?.length)
      insert(await addPictureFiles(e.data.paths));
  },
);
onBeforeUnmount(offDrop);
</script>

<template>
  <Modal title="Insert Picture" @close="emit('close')" @submit="choose">
    <!-- Wails adds file-drop-target-active while files are dragged over it. -->
    <div id="figure-drop" class="drop" data-file-drop-target>
      <ImagePlus :size="32" :stroke-width="1.5" />
      <p>Drag pictures here, or choose them from a folder.</p>
      <p class="hint">Two or more make a grid.</p>
    </div>
    <template #footer>
      <button type="button" class="btn" title="Cancel (Esc)" @click="emit('close')">Cancel</button>
      <button type="submit" class="btn primary" title="Choose pictures (↩)">Choose…</button>
    </template>
  </Modal>
</template>

<style scoped>
.drop {
  display: grid;
  justify-items: center;
  gap: 6px;
  padding: 36px 20px;
  border: 1px dashed var(--border);
  border-radius: 12px;
  color: var(--muted);
  text-align: center;
}
.drop.file-drop-target-active {
  border-color: var(--accent);
  color: var(--accent);
}
.drop p {
  margin: 0;
}
.hint {
  font-size: 11.5px;
}
</style>
