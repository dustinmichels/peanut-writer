// documents.ts loads documents: new, opened, recent, the welcome guide, and
// quitting.

import { DocService } from "@bindings/peanut-writer";
import type { DocInfo } from "@bindings/peanut-writer/models";
import type { EditorState } from "@codemirror/state";
import { markRaw } from "vue";
import { itemsField, replaceDoc } from "@/lib/editor";
import { scan, wordCount } from "@/lib/markdown";
import { behindCopies, clearPreview, editor, scheduleRender, state } from "@/lib/store";
import { syncCopies } from "./export";
import { run } from "./run";
import { effectiveSettings, queueSave, scheduleAutosave } from "./saving";

export function loadDoc(info: DocInfo) {
  state.path = info.path;
  state.name = info.name || "Untitled";
  state.saved = info.content;
  state.content = info.content;
  state.dirty = false;
  state.synced = null;
  state.opened = info.content;
  // A dialog still open (⌘O and the Dock's recent documents work over one)
  // was about the document this replaces.
  state.dialog = null;
  clearPreview();
  state.customizing = false;
  state.custom = null;
  if (editor.value) replaceDoc(editor.value, info.content);
  contentChanged(info.content);
  countWords();
  scheduleRender(0);
  loadCustom();
  loadSettings();
}

// loadSettings applies the settings that take effect without saving (Peanut,
// Sync on save and quit) for the open document and returns what they come to, unless
// another document is opened meanwhile.
export async function loadSettings() {
  const path = state.path;
  const info = await run("Settings", () => DocService.Settings());
  if (!info || state.path !== path) return undefined;
  const s = effectiveSettings(info);
  state.showPeanut = s.peanut;
  state.peanutBusy = s.peanutActivity === "busy";
  state.autoFormat = s.autoFormat;
  state.headingCase = s.headingCase;
  state.topLevelH2 = s.topLevelH2;
  state.syncOnSave = s.syncOnSave;
  state.syncOnQuit = s.syncOnQuit;
  return s;
}

// loadCustom fetches the document's own template, if it has one, unless
// another document is opened meanwhile.
export async function loadCustom() {
  const path = state.path;
  const t = await run("Document template", () => DocService.CustomTemplate());
  if (t !== undefined && state.path === path) state.custom = t;
}

// contentChanged updates what's derived from the text after an edit.
export function contentChanged(content: string) {
  state.content = content;
  // Raw: replaced whole on every keystroke, never changed in place, so proxying it is wasted work.
  state.items = markRaw(editor.value ? editor.value.state.field(itemsField) : scan(content));
  // Counted once typing pauses, longer the longer the document.
  clearTimeout(wordsTimer);
  wordsTimer = setTimeout(countWords, Math.max(250, content.length / 1000));
  const dirty = content !== state.saved;
  if (dirty !== state.dirty) {
    state.dirty = dirty;
    DocService.SetDirty(dirty);
  }
  scheduleAutosave();
  scheduleRender();
}

let wordsTimer: ReturnType<typeof setTimeout> | undefined;

// Off the main thread: a count takes 23ms on 1 MB, 70ms on 3 MB, a pause
// after opening and after every pause in typing. Answers come in order, so
// the last is the latest text's.
let words: Worker | undefined;
function countWords() {
  clearTimeout(wordsTimer);
  if (!words) {
    words = new Worker(new URL("../markdown/words.worker.ts", import.meta.url), { type: "module" });
    words.onmessage = (e: MessageEvent<number>) => (state.words = e.data);
  }
  words.postMessage(state.content);
}

let selectionTimer: ReturnType<typeof setTimeout> | undefined;

// selectionChanged counts the words selected once the selection settles:
// dragging over a long document would otherwise count on every mouse move.
export function selectionChanged(s: EditorState) {
  clearTimeout(selectionTimer);
  const { from, to, empty } = s.selection.main;
  if (empty) state.selectedWords = null;
  else
    selectionTimer = setTimeout(() => (state.selectedWords = wordCount(s.sliceDoc(from, to))), 100);
}

// ensureSaved deals with unsaved changes before they'd be lost; false means
// the user canceled. A document with a file is just saved; only an untitled
// one asks. With Sync on quit, copies behind the document are synced too.
export async function ensureSaved(): Promise<boolean> {
  if (state.dirty) {
    let choice = "save";
    if (!state.path) choice = await DocService.ConfirmDiscard(state.name);
    if (choice === "cancel") return false;
    if (choice === "save" && !(await queueSave())) return false;
  }
  if (state.syncOnQuit && behindCopies.value) await syncCopies();
  return true;
}

export async function newDoc() {
  if (!(await ensureSaved())) return;
  const info = await run("New document", () => DocService.NewDocument());
  if (!info || info.canceled) return;
  loadDoc(info);
  editor.value?.focus();
}

export async function openDoc() {
  if (!(await ensureSaved())) return;
  const info = await run("Open", () => DocService.OpenDocument());
  if (info && !info.canceled) loadDoc(info);
}

export async function openRecent(path: string) {
  if (!(await ensureSaved())) return;
  const info = await run("Open", () => DocService.OpenPath(path));
  if (info && !info.canceled) loadDoc(info);
}

// fewRecent is how many recent documents the start and Open Recent dialogs
// list (Go's shownRecent, for the File menu); browseRecent lists them all.
export const fewRecent = 8;

// showRecent offers the recent documents.
export async function showRecent() {
  const files = await run("Recent documents", () => DocService.RecentFiles());
  if (files) state.dialog = { kind: "recent", files };
}

// browseRecent offers every recent document in a table.
export async function browseRecent() {
  const files = await run("Recent documents", () => DocService.RecentFiles());
  if (files) state.dialog = { kind: "browseRecent", files };
}

// showStart brings back the dialog the app opens with.
export async function showStart() {
  const files = await run("Recent documents", () => DocService.RecentFiles());
  if (files) state.dialog = { kind: "start", files };
}

// forgetRecent takes a document off the recent list.
export async function forgetRecent(path: string) {
  await run("Recent documents", () => DocService.ForgetRecent(path));
}

export async function openWelcome() {
  if (!(await ensureSaved())) return;
  const info = await run("Welcome guide", () => DocService.OpenWelcome());
  if (info) loadDoc(info);
}

// Closing the window asks again each time; one question at a time.
let quitting = false;
export async function quit() {
  if (quitting) return;
  quitting = true;
  try {
    if (await ensureSaved()) DocService.Quit();
  } finally {
    quitting = false;
  }
}
