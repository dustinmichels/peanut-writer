<script setup lang="ts">
// DialogHost shows the open dialog, if any (state.dialog), and the cheat sheet
// over it.
import FigureDialog from "./FigureDialog.vue";
import TableDialog from "./TableDialog.vue";
import DeleteBlockDialog from "./DeleteBlockDialog.vue";
import EquationDialog from "./EquationDialog.vue";
import PasteTableDialog from "./PasteTableDialog.vue";
import PictureDialog from "./PictureDialog.vue";
import CrossRefDialog from "./CrossRefDialog.vue";
import { CitationDialog, ReferenceSettingsDialog } from "@/features/citations";
import LinkDialog from "./LinkDialog.vue";
import FootnoteDialog from "./FootnoteDialog.vue";
import FootnotesDialog from "./FootnotesDialog.vue";
import PropertiesDialog from "./PropertiesDialog.vue";
import SettingsDialog from "./SettingsDialog.vue";
import CheatSheet from "./CheatSheet.vue";
import AboutDialog from "./AboutDialog.vue";
import RecentDialog from "./RecentDialog.vue";
import BrowseRecentDialog from "./BrowseRecentDialog.vue";
import StartDialog from "./StartDialog.vue";
import TemplatesDialog from "./TemplatesDialog.vue";
import DesignsDialog from "./DesignsDialog.vue";
import SaveTemplateDialog from "./SaveTemplateDialog.vue";
import CommandPalette from "./CommandPalette.vue";
import ShortcutsDialog from "./ShortcutsDialog.vue";
import StatsDialog from "./StatsDialog.vue";
import CleanupDialog from "./CleanupDialog.vue";
import { editor, state } from "@/lib/store";

defineEmits<{ jump: [line: number] }>();

function close() {
  state.dialog = null;
  editor.value?.focus();
}

// The cheat sheet sits over any open dialog, which stays as it was.
function closeCheatSheet() {
  state.cheatSheet = false;
  if (!state.dialog) editor.value?.focus();
}
</script>

<template>
  <!-- Keyed by item so a new figure, table or equation gets a fresh dialog. -->
  <template v-if="state.dialog">
    <FigureDialog
      v-if="state.dialog.kind === 'figure'"
      :key="state.dialog.item.from"
      :item="state.dialog.item"
      @close="close"
    />
    <TableDialog
      v-else-if="state.dialog.kind === 'table'"
      :key="state.dialog.item?.from ?? -1"
      :item="state.dialog.item"
      :cols="state.dialog.cols"
      :rows="state.dialog.rows"
      :table="state.dialog.table"
      @close="close"
    />
    <DeleteBlockDialog
      v-else-if="state.dialog.kind === 'deleteBlock'"
      :block="state.dialog.block"
      @close="close"
    />
    <EquationDialog
      v-else-if="state.dialog.kind === 'equation'"
      :key="state.dialog.eq?.from ?? -1"
      :eq="state.dialog.eq"
      :tex="state.dialog.tex"
      :replace="state.dialog.replace"
      @close="close"
    />
    <PasteTableDialog v-else-if="state.dialog.kind === 'pasteTable'" @close="close" />
    <PictureDialog v-else-if="state.dialog.kind === 'picture'" @close="close" />
    <CitationDialog v-else-if="state.dialog.kind === 'citation'" @close="close" />
    <ReferenceSettingsDialog v-else-if="state.dialog.kind === 'referenceSettings'" @close="close" />
    <CrossRefDialog
      v-else-if="state.dialog.kind === 'crossref'"
      :key="state.dialog.at?.from ?? -1"
      :at="state.dialog.at"
      @close="close"
    />
    <LinkDialog v-else-if="state.dialog.kind === 'link'" :at="state.dialog.at" @close="close" />
    <FootnoteDialog
      v-else-if="state.dialog.kind === 'footnote'"
      :label="state.dialog.label"
      @close="close"
    />
    <FootnotesDialog v-else-if="state.dialog.kind === 'footnotes'" @close="close" />
    <PropertiesDialog v-else-if="state.dialog.kind === 'properties'" @close="close" />
    <SettingsDialog
      v-else-if="state.dialog.kind === 'settings'"
      :query="state.dialog.query"
      @close="close"
    />
    <AboutDialog v-else-if="state.dialog.kind === 'about'" @close="close" />
    <RecentDialog
      v-else-if="state.dialog.kind === 'recent'"
      :files="state.dialog.files"
      @close="close"
    />
    <BrowseRecentDialog
      v-else-if="state.dialog.kind === 'browseRecent'"
      :files="state.dialog.files"
      @close="close"
    />
    <StartDialog
      v-else-if="state.dialog.kind === 'start'"
      :files="state.dialog.files"
      @close="close"
    />
    <TemplatesDialog v-else-if="state.dialog.kind === 'templates'" @close="close" />
    <DesignsDialog v-else-if="state.dialog.kind === 'designs'" @close="close" />
    <SaveTemplateDialog v-else-if="state.dialog.kind === 'saveTemplate'" @close="close" />
    <CommandPalette
      v-else-if="state.dialog.kind === 'commands'"
      :query="state.dialog.query"
      @close="close"
      @jump="$emit('jump', $event)"
    />
    <ShortcutsDialog v-else-if="state.dialog.kind === 'shortcuts'" @close="close" />
    <StatsDialog v-else-if="state.dialog.kind === 'stats'" @close="close" />
    <CleanupDialog
      v-else-if="state.dialog.kind === 'cleanup'"
      v-bind="state.dialog"
      @close="close"
    />
  </template>
  <CheatSheet v-if="state.cheatSheet" @close="closeCheatSheet" />
</template>
