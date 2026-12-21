<script setup lang="ts">
// SourceLinks says where a reference came from, Zotero or entered by hand,
// and opens the website or file it links to.
import { ExternalLink, FileText } from "lucide-vue-next";
import type { Reference } from "@bindings/peanut-writer/internal/refs/models";
import { openSourceFile, openWebsite, website } from "./actions";

defineProps<{ r: Reference }>();
</script>

<template>
  <span class="links">
    <span
      class="origin"
      :class="{ zotero: r.zotero }"
      :title="r.zotero ? `Copied from Zotero (${r.zotero})` : 'Entered by hand'"
      >{{ r.zotero ? "Zotero" : "Manual" }}</span
    >
    <button
      v-if="website(r)"
      type="button"
      class="btn icon"
      :title="`Open ${website(r)}`"
      @click.stop="openWebsite(website(r))"
    >
      <ExternalLink :size="14" />
    </button>
    <button
      v-if="r.file"
      type="button"
      class="btn icon"
      :title="`Open ${r.file}`"
      @click.stop="openSourceFile(r.key)"
    >
      <FileText :size="14" />
    </button>
  </span>
</template>

<style scoped>
.links {
  display: inline-flex;
  flex: none;
  align-items: center;
  gap: 4px;
}
.origin {
  padding: 1px 7px;
  border-radius: 999px;
  border: 1px solid var(--border);
  color: var(--muted);
  font-size: 11px;
  white-space: nowrap;
}
.origin.zotero {
  border-color: var(--accent);
  color: var(--accent-ink);
}
</style>
