<script setup lang="ts">
// CleanupDialog lists what nothing uses (pictures, references), all picked,
// and removes the picked ones.
import { ref } from "vue";
import Modal from "@/components/ui/Modal.vue";
import type { Cleanup } from "@/lib/store/state";

const props = defineProps<Cleanup>();
const emit = defineEmits<{ close: [] }>();

const picked = ref(props.items.map((x) => x.id));
const busy = ref(false);

async function remove() {
  if (!picked.value.length || busy.value) return;
  busy.value = true;
  await props.remove(picked.value);
  emit("close");
}
</script>

<template>
  <Modal :title="title" @close="emit('close')" @submit="remove">
    <p class="lead">{{ lead }}</p>
    <ul class="items">
      <li v-for="x in items" :key="x.id">
        <label>
          <input v-model="picked" type="checkbox" :value="x.id" />
          <img v-if="x.thumb" :src="x.thumb" alt="" />
          <span>
            <b>{{ x.label }}</b>
            <small v-if="x.detail">{{ x.detail }}</small>
          </span>
        </label>
      </li>
    </ul>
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
      <button
        type="submit"
        class="btn danger"
        title="Delete the checked items (⌘↩)"
        :disabled="!picked.length || busy"
      >
        {{ confirm }} ({{ picked.length }})
      </button>
    </template>
  </Modal>
</template>

<style scoped>
.lead {
  margin: 0 0 10px;
  font-size: 13px;
  line-height: 1.45;
}
.items {
  display: flex;
  flex-direction: column;
  gap: 4px;
  max-height: 340px;
  margin: 0;
  padding: 0;
  overflow: auto;
  list-style: none;
}
label {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 6px 10px;
  border: 1px solid var(--border);
  border-radius: 10px;
  background: var(--field);
  font-size: 13px;
}
img {
  width: 48px;
  height: 36px;
  object-fit: contain;
}
span {
  display: flex;
  flex-direction: column;
  min-width: 0;
}
b {
  font-weight: 600;
  overflow-wrap: anywhere;
}
small {
  color: var(--muted);
}
</style>
