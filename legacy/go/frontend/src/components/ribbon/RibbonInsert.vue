<script setup lang="ts">
// The ribbon's Insert tab: pictures and tables, links, notes and references,
// equations, and layout blocks.
import { ref } from "vue";
import {
  ClipboardPaste,
  CodeXml,
  Footprints,
  Image,
  Images,
  Link,
  Link2,
  ListTree,
  Minus,
  Quote,
  Sigma,
  SquareSplitVertical,
  Table,
} from "lucide-vue-next";
import RibbonButton from "./RibbonButton.vue";
import TableGridPicker from "./TableGridPicker.vue";
import { withView } from "./withView";
import { openCitations } from "@/features/citations";
import {
  choosePicture,
  choosePictureGrid,
  editLink,
  newEquation,
  newFootnote,
} from "@/lib/actions";
import { insertBlock, insertDivider, toggleCodeBlock } from "@/lib/editor";
import { state } from "@/lib/store";

const tablePicker = ref(false);

function pickTable(cols: number, rows: number) {
  tablePicker.value = false;
  state.dialog = { kind: "table", cols, rows };
}
</script>

<template>
  <div class="group">
    <div class="row">
      <RibbonButton
        big
        :icon="Image"
        label="Picture"
        title="Picture: insert one, or drag one in"
        @click="choosePicture"
      />
      <RibbonButton
        big
        :icon="Images"
        label="Picture Grid"
        title="Picture Grid: insert several pictures side by side, sharing one caption"
        @click="choosePictureGrid"
      />
      <div class="pop" @mouseleave="tablePicker = false">
        <RibbonButton
          big
          :icon="Table"
          label="Table"
          title="Table: pick its size from a grid"
          @click="tablePicker = !tablePicker"
        />
        <div v-if="tablePicker" class="popover">
          <TableGridPicker @pick="pickTable" />
        </div>
      </div>
      <RibbonButton
        big
        :icon="ClipboardPaste"
        label="Paste Table"
        title="Paste Table: make a table from CSV or cells copied from Excel or Google Sheets"
        @click="state.dialog = { kind: 'pasteTable' }"
      />
    </div>
    <label>Figures &amp; Tables</label>
  </div>
  <div class="group">
    <div class="row">
      <RibbonButton
        big
        :icon="Link"
        label="Link"
        title="Link: add or edit a link (⌘K)"
        @click="editLink"
      />
      <RibbonButton
        big
        :icon="Footprints"
        label="Footnote"
        title="Footnote: add a note at the cursor (⌥⌘F)"
        @click="newFootnote"
      />
      <RibbonButton
        big
        :icon="Quote"
        label="Citation"
        title="Citation: cite a source, or add one to the document's references"
        @click="openCitations()"
      />
      <RibbonButton
        big
        :icon="Link2"
        label="Cross-reference"
        title="Cross-reference: refer to a figure, table or equation by its number"
        @click="state.dialog = { kind: 'crossref' }"
      />
      <RibbonButton
        big
        :icon="Sigma"
        label="Equation"
        title="Equation: insert one; selected text becomes inline math"
        @click="newEquation"
      />
    </div>
    <label>Text</label>
  </div>
  <div class="group">
    <div class="row">
      <RibbonButton
        big
        :icon="CodeXml"
        label="Code"
        title="Code Block: start or end a block of code"
        @click="withView(toggleCodeBlock)"
      />
      <RibbonButton
        big
        :icon="Minus"
        label="Divider"
        title="Divider: insert a horizontal line"
        @click="withView(insertDivider)"
      />
      <RibbonButton
        big
        :icon="SquareSplitVertical"
        label="Page Break"
        title="Page Break: start a new page here (⌘↩)"
        @click="withView((v) => insertBlock(v, '\\pagebreak'))"
      />
      <RibbonButton
        big
        :icon="ListTree"
        label="Contents"
        title="Contents: insert a table of contents"
        @click="withView((v) => insertBlock(v, '[TOC]'))"
      />
    </div>
    <label>Layout</label>
  </div>
</template>

<style scoped src="./ribbon.css"></style>
