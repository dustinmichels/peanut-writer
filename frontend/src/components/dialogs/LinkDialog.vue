<script setup lang="ts">
import { onMounted, ref, useTemplateRef } from "vue";
import { Unlink } from "lucide-vue-next";
import Modal from "@/components/ui/Modal.vue";
import type { LinkAt } from "@/lib/editor";
import { linkText } from "@/lib/markdown";
import { editor } from "@/lib/store";

// at is the link to change (at.isLink), or the selection to make a link of.
const props = defineProps<{ at: LinkAt }>();
const emit = defineEmits<{ close: [] }>();
const text = ref(props.at.text);
const url = ref(props.at.url);
const urlInput = useTemplateRef("urlInput");
onMounted(() => urlInput.value?.select());

// write puts insert in place of the link (or selection), the cursor after it.
function write(insert: string) {
  const v = editor.value;
  if (v) {
    const { from, to } = props.at;
    v.dispatch({
      changes: { from, to, insert },
      selection: { anchor: from + insert.length },
      userEvent: "input",
    });
    v.focus();
  }
  emit("close");
}

function submit() {
  if (!url.value.trim()) return emit("close");
  let target = url.value.trim();
  if (!/^[a-z]+:/i.test(target))
    target = target.includes("@") ? `mailto:${target}` : `https://${target}`;
  // The text is Markdown (as selected): kept as written, but for brackets.
  const label = text.value.trim() || target;
  write(`[${linkText(label)}](<${target.replace(/[<>]/g, "\\$&")}>)`);
}
</script>

<template>
  <Modal title="Link" @close="emit('close')" @submit="submit">
    <label class="field">
      Address
      <input ref="urlInput" v-model="url" placeholder="https://example.com" />
    </label>
    <label class="field">
      Text to show
      <input v-model="text" placeholder="Leave empty to show the address" />
    </label>
    <template #footer>
      <button
        v-if="at.isLink"
        type="button"
        class="btn"
        title="Remove Link: keep the text"
        @click="write(at.text)"
      >
        <Unlink :size="14" /> Remove Link
      </button>
      <span v-if="at.isLink" style="flex: 1" />
      <button type="button" class="btn" title="Cancel (Esc)" @click="emit('close')">Cancel</button>
      <button
        type="submit"
        class="btn primary"
        :title="at.isLink ? 'Change the link (⌘↩)' : 'Insert the link (⌘↩)'"
      >
        {{ at.isLink ? "Change" : "Insert" }}
      </button>
    </template>
  </Modal>
</template>
