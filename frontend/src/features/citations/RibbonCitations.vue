<script setup lang="ts">
// The citation manager's groups on the ribbon's Citations & Footnotes tab:
// cite, see every reference, import, and set the style; and Zotero's:
// whether the document's sources sync with a Zotero collection (asked which
// on turning it on), and update them from it. Zotero's are greyed out until
// Zotero is open with Better BibTeX, asked again whenever the window comes
// back to the front (after installing it, say).
import { onMounted, onUnmounted } from "vue";
import { FileUp, Library, Quote, RefreshCw, Settings2, Wrench, Zap } from "lucide-vue-next";
import RibbonButton from "@/components/ribbon/RibbonButton.vue";
import { openCitations, syncZotero, toggleReferencesPane, updateSources } from "./actions";
import { checkZotero, refs, syncsZotero, zoteroReady, zoteroSync } from "./store";
import { state } from "@/lib/store";

onMounted(() => {
  checkZotero();
  window.addEventListener("focus", checkZotero);
});
onUnmounted(() => window.removeEventListener("focus", checkZotero));
</script>

<template>
  <div class="group">
    <div class="row">
      <RibbonButton
        big
        :icon="Quote"
        label="Citation"
        title="Cite a source, or add one to the document's references"
        @click="openCitations()"
      />
      <RibbonButton
        big
        :icon="Library"
        label="All Sources"
        title="Every reference beside the editor, with how often it's cited"
        :active="refs.paneOpen"
        @click="toggleReferencesPane"
      />
      <RibbonButton
        big
        :icon="FileUp"
        label="Import"
        :title="
          syncsZotero
            ? 'This document syncs with Zotero: turn off Sync Zotero to import references'
            : 'Add references from BibTeX or RIS (another document, a reference manager)'
        "
        :disabled="syncsZotero"
        @click="openCitations({ import: true })"
      />
      <RibbonButton
        big
        :icon="Settings2"
        label="Style"
        title="Citation style (APA, Chicago, IEEE…) and where the reference list goes"
        @click="state.dialog = { kind: 'referenceSettings' }"
      />
    </div>
    <label>Citations</label>
  </div>
  <div class="group">
    <div class="row">
      <RibbonButton
        big
        :icon="Zap"
        label="Sync Zotero"
        :title="
          syncsZotero
            ? `Syncs with Zotero (${zoteroSync}). Click to stop: the document keeps its references`
            : !zoteroReady
              ? 'Needs Zotero, open, with its free Better BibTeX add-on: see Set Up'
              : 'Add sources from a Zotero collection, and keep them up to date'
        "
        :active="syncsZotero"
        :disabled="!zoteroReady && !syncsZotero"
        @click="syncsZotero ? syncZotero('') : openCitations({ sync: true })"
      />
      <RibbonButton
        big
        :icon="RefreshCw"
        label="Update"
        title="Fetch the cited sources from Zotero again, with any changes made there"
        :disabled="!zoteroReady || !syncsZotero"
        @click="updateSources"
      />
      <RibbonButton
        v-if="!zoteroReady"
        big
        :icon="Wrench"
        label="Set Up"
        title="How to set up Zotero and Better BibTeX to cite from your library"
        @click="openCitations({ setup: true })"
      />
    </div>
    <label>Zotero</label>
  </div>
</template>

<style scoped src="@/components/ribbon/ribbon.css"></style>
