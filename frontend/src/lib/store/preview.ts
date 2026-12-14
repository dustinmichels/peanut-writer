// preview.ts renders the preview of the open document.

import { markRaw } from "vue";
import { DocService } from "@bindings/peanut-writer";
import { state } from "./state";
import { errorText } from "./toasts";

let renderTimer: ReturnType<typeof setTimeout> | undefined;
let inFlight = false;
let pending = false;
// Bumped for each document opened: a render of one opened before is dropped.
let generation = 0;

// Each page's SVG as an image, by page key, for the panes that show the pages
// (state.pages doesn't keep the SVG: a long document's pages take megabytes).
const urls = new Map<string, string>();
export const pageURL = (key: string) => urls.get(key) ?? "";

// keepURLs lets go of the images of pages not in keys, once the panes have
// moved on to the new ones.
function keepURLs(keys: Set<string>) {
  const gone = [...urls].filter(([k]) => !keys.has(k));
  for (const [k] of gone) urls.delete(k);
  if (gone.length) setTimeout(() => gone.forEach(([, u]) => URL.revokeObjectURL(u)), 1000);
}

// clearPreview empties the preview, and what it shows in the outline, for a
// newly opened document.
export function clearPreview() {
  generation++;
  state.pages = [];
  keepURLs(new Set());
  state.outline = [];
  state.currentHeading = 0;
  state.renderError = "";
  state.warnings = [];
}

// scheduleRender renders the preview shortly after typing stops, one render
// at a time, always ending with the latest text.
export function scheduleRender(delay = 280) {
  clearTimeout(renderTimer);
  renderTimer = setTimeout(renderNow, delay);
}

async function renderNow() {
  if (inFlight) {
    pending = true;
    return;
  }
  inFlight = true;
  state.rendering = true;
  const gen = generation;
  try {
    // The pages shown, by key: one still the same comes back without its SVG.
    const res = await DocService.Render(state.content, [...urls.keys()]);
    if (res.error === "canceled" || gen !== generation) return;
    state.outline = res.outline ?? [];
    if (res.error) state.renderError = res.error;
    else {
      const pages = res.pages ?? [];
      for (const p of pages)
        if (p.svg && !urls.has(p.key))
          urls.set(p.key, URL.createObjectURL(new Blob([p.svg], { type: "image/svg+xml" })));
      keepURLs(new Set(pages.map((p) => p.key)));
      state.pages = markRaw(pages.map((p) => ({ ...p, svg: "" })));
      state.renderError = "";
    }
    state.warnings = res.warnings ?? [];
    state.template = res.template || state.template;
  } catch (e) {
    if (gen === generation) state.renderError = errorText(e);
  } finally {
    inFlight = false;
    state.rendering = pending;
    if (pending) {
      pending = false;
      renderNow();
    }
  }
}
