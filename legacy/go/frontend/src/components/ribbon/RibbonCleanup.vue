<script setup lang="ts">
// The ribbon's Cleanup tab: finding pictures and sources the document no
// longer uses, to remove them.
import { BookX, ImageOff } from "lucide-vue-next";
import RibbonButton from "./RibbonButton.vue";
import { cleanUpPictures } from "@/lib/actions";
import { cleanUpSources } from "@/features/citations";
</script>

<template>
  <div class="group">
    <div class="row">
      <RibbonButton
        big
        :icon="ImageOff"
        label="Unused Pictures"
        title="Unused Pictures: find pictures in the images folder that nothing shows, to move them to the Trash"
        @click="cleanUpPictures"
      />
    </div>
    <label>Pictures</label>
  </div>
  <div class="group">
    <div class="row">
      <RibbonButton
        big
        :icon="BookX"
        label="Unused Sources"
        title="Unused Sources: find references the document doesn't cite, to delete them"
        @click="cleanUpSources"
      />
    </div>
    <label>Citations</label>
  </div>
</template>

<style scoped src="./ribbon.css"></style>
