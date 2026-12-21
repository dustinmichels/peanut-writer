// The open document's references, as the citation manager's dialog, pane and
// editor hints show them: read when a document opens, and again whenever the
// manager changes them.

import { computed, markRaw, reactive, watch } from "vue";
import { Service } from "@bindings/peanut-writer/internal/citations";
import type { Audit } from "@bindings/peanut-writer/internal/citations/models";
import type { Reference } from "@bindings/peanut-writer/internal/refs/models";
import type { Status } from "@bindings/peanut-writer/internal/zotero/models";
import { type Citation, readFrontMatter } from "@/lib/markdown";
import { errorText, scheduleRender, state } from "@/lib/store";

// What the citation dialog opens to, besides its list: a reference to edit
// (by key), a new one, the import, the BibTeX, a citation in the text to
// change, how to set up Zotero, which collection to sync with, or the cited
// sources outside it.
export type Intent =
  | { edit: string }
  | { add: true; key?: string }
  | { import: true }
  | { bibtex: true }
  | { cite: Citation }
  | { setup: true }
  | { sync: true }
  | { audit: Audit };

export const refs = reactive({
  list: [] as Reference[],
  loaded: false,
  error: "",
  paneOpen: localStorage.getItem("referencesPane") === "1", // the References pane beside the editor
  intent: null as Intent | null,
});

// Whether Zotero is open with Better BibTeX, which citing from it needs:
// null until first asked.
export const zotero = reactive({ status: null as Status | null, checking: false });
export const zoteroReady = computed(() => !!zotero.status?.betterBibTeX);

export async function checkZotero() {
  zotero.checking = true;
  try {
    zotero.status = await Service.ZoteroStatus();
  } catch (e) {
    zotero.status = { zotero: false, betterBibTeX: false, version: "", error: errorText(e) };
  } finally {
    zotero.checking = false;
  }
}

// The Zotero collection the document's sources sync with, as its front
// matter names it (`zotero: My Library / Thesis`, or `zotero: all` for the
// whole library); "" when they don't. Syncing, sources are added from
// Zotero and Update fetches them again; either way they're kept in Name.bib.
export const zoteroSync = computed(() => readFrontMatter(state.content).meta.zotero);
export const syncsZotero = computed(() => zoteroSync.value !== "");
export const syncsAll = computed(() => zoteroSync.value.toLowerCase() === "all");

// The references by key.
export const byKey = computed(() => new Map(refs.list.map((r) => [r.key, r])));

// Only the latest read's answer is kept (documents switch under a slow one).
let asked = 0;
export async function loadReferences() {
  const n = ++asked;
  try {
    const list = (await Service.References()) ?? [];
    if (n !== asked) return;
    // Raw: the editor's citation hints read it on every keystroke; it's only ever replaced whole.
    refs.list = markRaw(list);
    refs.error = "";
  } catch (e) {
    if (n === asked) refs.error = errorText(e);
  }
  if (n === asked) refs.loaded = true;
}

// referencesChanged reads the references again after the manager changed
// them, and renders the preview, whose citations they write.
export async function referencesChanged() {
  scheduleRender();
  await loadReferences();
}

// A document opened (or saved elsewhere) has references of its own.
watch(
  () => [state.path, state.opened],
  () => {
    refs.loaded = false;
    loadReferences();
  },
  { immediate: true },
);
