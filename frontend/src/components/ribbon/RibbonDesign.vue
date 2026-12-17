<script setup lang="ts">
// The ribbon's Design tab: the template gallery, and customizing and managing
// templates.
import { BookmarkPlus, FolderCog, Palette, SwatchBook } from "lucide-vue-next";
import RibbonButton from "./RibbonButton.vue";
import TemplateGallery from "./TemplateGallery.vue";
import { customizeTemplate, openThemeStudio } from "@/lib/actions";
import { state } from "@/lib/store";
</script>

<template>
  <div class="group">
    <TemplateGallery />
    <label>Templates</label>
  </div>
  <div class="group">
    <div class="row">
      <RibbonButton
        big
        :icon="Palette"
        label="Customize"
        title="Customize: change this document's fonts, colors, spacing, bullets and heading icons"
        :active="state.customizing && !state.custom?.theme"
        @click="customizeTemplate"
      />
      <RibbonButton
        big
        :icon="SwatchBook"
        label="Template Studio"
        title="Template Studio: design every part of this document's look (page, headings, title, lists, tables, code, captions) and save it as a template"
        :active="state.customizing && !!state.custom?.theme"
        @click="openThemeStudio"
      />
      <RibbonButton
        v-if="state.custom"
        big
        :icon="BookmarkPlus"
        label="Save as Template"
        title="Save as Template: add this document's fonts and colors to your templates, for any document to use"
        @click="state.dialog = { kind: 'saveTemplate' }"
      />
      <RibbonButton
        big
        :icon="FolderCog"
        label="Manage Templates"
        title="Manage Templates: rename, edit, share, delete and import your templates"
        @click="state.dialog = { kind: 'templates' }"
      />
    </div>
    <label>Look</label>
  </div>
</template>

<style scoped src="./ribbon.css"></style>
