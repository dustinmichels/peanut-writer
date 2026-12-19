// preview.ts renders the preview of the open document.

import { markRaw, shallowRef } from "vue";
import { DocService } from "@bindings/peanut-writer";
import { focusedLines } from "@/lib/editor";
import { themeSample } from "@/lib/theme-sample";
import { editor, state } from "./state";
import { errorText } from "./toasts";

let renderTimer: ReturnType<typeof setTimeout> | undefined;
let inFlight = false;
let pending = false;
// Bumped for each document opened: a render of one opened before is dropped.
let generation = 0;
// The first line of the section the shown pages are of (0: the whole
// document).
export let pagesFirst = 0;

// A page's SVG, served by the app (DocService.servePages): a long document's
// pages take megabytes, so they don't come with the render.
export const pageURL = (key: string) => `/preview/${key}.svg`;

// The pages within a screen of the preview's visible part, by index: only
// they have their image (see PreviewPane).
export const nearPages = shallowRef(new Set<number>());

// addedNear adds to nearPages a render's pages past the last one shown, when
// that one is near: they'd come in view without an image (blank) until the
// observer saw them.
export function addedNear(count: number, shown: number) {
  if (count <= shown || !nearPages.value.has(shown - 1)) return;
  const s = new Set(nearPages.value);
  for (let i = shown; i < count; i++) s.add(i);
  nearPages.value = s;
}

// loadNear loads the images of a render's new pages in view. Swapped in
// unloaded, they showed blank for a moment: a flash when every page is new,
// as on moving to another focused section.
function loadNear(pages: { key: string }[]) {
  const had = new Set(state.pages.map((p) => p.key));
  const last = state.pages.length - 1;
  return Promise.all(
    pages
      .filter((p, i) => nearPages.value.has(Math.min(i, Math.max(0, last))) && !had.has(p.key))
      .map((p) => {
        const img = new Image();
        img.src = pageURL(p.key);
        return img.decode().catch(() => {});
      }),
  );
}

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
    // Focused on a section, outside Template Studio, the preview shows it alone.
    const f =
      !sample && state.focusSection && !state.customizing && editor.value
        ? focusedLines(editor.value.state)
        : undefined;
    const res = await DocService.Render(
      sample ? themeSample(state.template) : state.content,
      f?.first ?? 0,
      f?.last ?? 0,
    );
    if (res.error === "canceled" || gen !== generation) return;
    if (!res.error) {
      await loadNear(res.pages ?? []);
      if (gen !== generation) return;
    }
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
    // Set on an error too: no render of that section is coming, and left at
    // the last one, scroll sync would wait for it forever.
    pagesFirst = f?.first ?? 0;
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
