// useTemplatePreviews draws each template's sample first page (as an image
// URL) for the templates in list, and frees them when the component goes.
import { onMounted, onUnmounted, reactive, watch } from "vue";
import { DocService } from "@bindings/peanut-writer";
import type { Template } from "@bindings/peanut-writer/internal/templates/models";

export function useTemplatePreviews(list: () => Template[]) {
  // Preview URLs by key: a template's id and when its files last changed, and
  // for the document's own one its changes too, so a changed one is drawn again.
  const previews = reactive<Record<string, string>>({});
  const key = (t: Template) => `${t.id}:${t.modified}:${t.base}:${JSON.stringify(t.style)}`;
  let mounted = true;

  async function load() {
    // Drop the previews of templates since changed or gone.
    const keys = new Set(list().map(key));
    for (const [k, url] of Object.entries(previews)) {
      if (keys.has(k)) continue;
      if (url) URL.revokeObjectURL(url);
      delete previews[k];
    }
    // All at once: cached ones come back at once, the rest render side by side.
    const todo = list().filter((t) => !(key(t) in previews));
    for (const t of todo) previews[key(t)] = "";
    await Promise.all(
      todo.map(async (t) => {
        const k = key(t);
        try {
          const svg = await DocService.TemplatePreview(t.id);
          // An <img> keeps each SVG's ids to itself.
          const url = URL.createObjectURL(new Blob([svg], { type: "image/svg+xml" }));
          // Unless it was dropped (or the component closed) meanwhile.
          if (mounted && k in previews) previews[k] = url;
          else URL.revokeObjectURL(url);
        } catch {
          // Shown as loading.
        }
      }),
    );
  }
  onMounted(load);
  onUnmounted(() => {
    mounted = false;
    for (const url of Object.values(previews)) if (url) URL.revokeObjectURL(url);
  });
  watch(() => list().map(key).join("\n"), load);

  // The preview of t, "" while it's drawn.
  return (t: Template) => previews[key(t)] ?? "";
}
