// preview.ts renders the preview of the open document.

import { markRaw } from "vue";
import { DocService } from "@bindings/peanut-writer";
import { themeSample } from "@/lib/theme-sample";
import { state } from "./state";
import { errorText } from "./toasts";

let renderTimer: ReturnType<typeof setTimeout> | undefined;
let inFlight = false;
let pending = false;
// Bumped for each document opened: a render of one opened before is dropped.
let generation = 0;

// A page's SVG, served by the app (DocService.servePages): a long document's
// pages take megabytes, so they don't come with the render.
export const pageURL = (key: string) => `/preview/${key}.svg`;

// clearPreview empties the preview, and what it shows in the outline, for a
// newly opened document.
export function clearPreview() {
  generation++;
  state.pages = [];
  state.outline = [];
  state.currentHeading = 0;
  state.renderError = "";
  state.warnings = [];
}

// scheduleRender renders the preview shortly after typing stops, one render
// at a time, always ending with the latest text. An edit compiles in about
// 130ms (DocService.Render keeps Typst running), so the wait can be short.
export function scheduleRender(delay = 100) {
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
    const sample = state.sampleDoc;
    const res = await DocService.Render(sample ? themeSample(state.template) : state.content);
    if (res.error === "canceled" || gen !== generation) return;
    // Raw, and kept when unchanged (most edits): re-rendering a long outline
    // on every render stalled typing.
    const outline = res.outline ?? [];
    const prev = state.outline;
    if (sample) {
      // The outline stays the document's.
    } else if (
      outline.length !== prev.length ||
      outline.some(
        (h, i) => h.line !== prev[i].line || h.level !== prev[i].level || h.text !== prev[i].text,
      )
    )
      state.outline = markRaw(outline);
    if (res.error) state.renderError = res.error;
    else {
      state.pages = markRaw(res.pages ?? []);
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
