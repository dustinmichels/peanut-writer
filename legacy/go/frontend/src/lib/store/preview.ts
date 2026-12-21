// preview.ts renders the preview of the open document.

import { markRaw, shallowRef } from "vue";
import { DocService, type RenderResult } from "@bindings/peanut-writer";
import { focusedLines } from "@/lib/editor";
import { themeSample } from "@/lib/theme-sample";
import { editor, state } from "./state";
import { errorText } from "./toasts";

let renderTimer: ReturnType<typeof setTimeout> | undefined;
let inFlight = false;
let pending = false;
// Bumped for each document opened: a render of one opened before is dropped.
let generation = 0;
// Renders asked for, and the newest answered: a render is shown only once
// those before it are (or dropped), and dropped when a newer one has come
// while it waited for a pause in typing (see typingPause), unless the
// preview has gone staleMs without new pages.
let requested = 0;
let answered = 0;
let showing: Promise<void> = Promise.resolve();
let shownAt = 0;
const staleMs = 1500;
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
// as on moving to another focused section. One at a time, in pauses in
// typing (see typingPause): all at once (an edit that reflows the pages
// after it changes every one in view) held up typing for a few hundred ms.
// False if a newer render made these pages not worth showing.
async function loadNear(pages: { key: string }[], drop: () => boolean): Promise<boolean> {
  const had = new Set(state.pages.map((p) => p.key));
  const last = state.pages.length - 1;
  for (const [i, p] of pages.entries()) {
    if (!nearPages.value.has(Math.min(i, Math.max(0, last))) || had.has(p.key)) continue;
    await typingPause();
    if (drop()) return false;
    const img = new Image();
    img.src = pageURL(p.key);
    await img.decode().catch(() => {});
  }
  return true;
}

// typingPause waits for a pause in typing (quiet ms since the last key), or
// until the preview has gone staleMs without new pages: WebKit draws a new
// page's SVG on the main thread, 40–60ms that held up the key typed
// meanwhile. The preview then lags a word behind while typing, instead of
// the typing stuttering.
let lastKey = 0;
globalThis.addEventListener?.("keydown", () => (lastKey = performance.now()), true);
function typingPause(quiet = 150): Promise<void> {
  const { promise, resolve } = Promise.withResolvers<void>();
  const check = () => {
    const now = performance.now();
    const wait = Math.min(lastKey + quiet - now, shownAt + staleMs - now);
    if (wait <= 0) resolve();
    else setTimeout(check, wait);
  };
  check();
  return promise;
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

// quickEnd is the last line of a long document's first render, about
// quickChars in at a paragraph's end; 0 for a short document. Typesetting
// all of a long one took seconds (2.6s for 350 pages) before any page showed.
const quickChars = 20_000;
function quickEnd(text: string): number {
  if (text.length < 3 * quickChars) return 0;
  const end = text.indexOf("\n\n", quickChars);
  let lines = 1;
  for (let i = text.indexOf("\n"); i >= 0 && i < end; i = text.indexOf("\n", i + 1)) lines++;
  return end < 0 ? 0 : lines;
}

// renderNow asks for a render, one at a time, and the next (pending) as soon
// as it's answered: showing one waits for a pause in typing, and the next
// compile needn't wait for that.
async function renderNow() {
  if (inFlight) {
    pending = true;
    return;
  }
  inFlight = true;
  state.rendering = true;
  const gen = generation;
  const seq = ++requested;
  const sample = state.sampleDoc;
  // Focused on a section, outside Template Studio, the preview shows it alone.
  const f =
    !sample && state.focusSection && !state.customizing && editor.value
      ? focusedLines(editor.value.state)
      : undefined;
  // A newly opened long document: its start, then (pending) all of it.
  const quick =
    !sample && !f && !state.pages.length && !state.renderError ? quickEnd(state.content) : 0;
  let res: RenderResult | undefined;
  try {
    res = await DocService.Render(
      sample ? themeSample(state.template) : state.content,
      f?.first ?? 0,
      f?.last ?? quick,
    );
    answered = seq;
  } catch (e) {
    if (gen === generation) state.renderError = errorText(e);
  } finally {
    inFlight = false;
    if (quick && res && res.error !== "canceled") pending = true;
    if (pending) {
      pending = false;
      renderNow();
    } else if (!res) state.rendering = false;
  }
  if (!res || res.error === "canceled" || gen !== generation) return;
  const shown = res;
  const turn = showing.then(() => show(shown, seq, gen, quick, f?.first ?? 0, !!sample));
  showing = turn.catch(() => {});
  await turn;
}

// show shows a render's pages, outline and warnings, unless a newer one has
// come meanwhile.
async function show(
  res: RenderResult,
  seq: number,
  gen: number,
  quick: number,
  first: number,
  sample: boolean,
) {
  const dropped = () =>
    gen !== generation || (answered > seq && performance.now() - shownAt < staleMs);
  try {
    if (dropped()) return;
    if (quick && res.error) return;
    if (!res.error) {
      if (!(await loadNear(res.pages ?? [], quick ? () => gen !== generation : dropped))) return;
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
    pagesFirst = first;
    if (res.error) state.renderError = res.error;
    else {
      state.pages = markRaw(res.pages ?? []);
      state.renderError = "";
      shownAt = performance.now();
    }
    // A start's warnings may not be the whole document's.
    if (!quick) state.warnings = res.warnings ?? [];
    state.template = res.template || state.template;
  } finally {
    if (seq === requested && !inFlight) state.rendering = false;
  }
}
