// Word clouds of the document or one of its sections (after wordcloudy). It's
// mounted in one place; take that out and delete this folder to go without it:
//   - components/dialogs/StatsDialog.vue: WordCloud, the Word Cloud tab
// DocService.SavePNG (service.go) saves its pictures; nothing else uses it.

export { default as WordCloud } from "./WordCloud.vue";
