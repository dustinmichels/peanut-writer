// view.ts toggles the panes and modes of the window.

import { nextTick } from "vue";
import { refs } from "@/features/citations/store";
import { focusedLines, focusSection, setLineNumbers, setShowMarkdown } from "@/lib/editor";
import { editor, state } from "@/lib/store";

export type Appearance = "system" | "light" | "dark";

// The window's appearance is per computer, like the panes, so it's in
// localStorage, read before the first paint.
export const appearance = (): Appearance =>
  (localStorage.getItem("appearance") as Appearance | null) ?? "system";
const systemDark = matchMedia("(prefers-color-scheme: dark)");

// applyAppearance colors the window light or dark; "system" follows macOS.
export function applyAppearance() {
  const a = appearance();
  const dark = a === "dark" || (a === "system" && systemDark.matches);
  document.documentElement.dataset.theme = dark ? "dark" : "light";
}
systemDark.addEventListener("change", applyAppearance);

export function setAppearance(a: Appearance) {
  localStorage.setItem("appearance", a);
  applyAppearance();
}

export function toggleMarkdown() {
  state.showMarkdown = !state.showMarkdown;
  localStorage.setItem("showMarkdown", state.showMarkdown ? "1" : "0");
  if (editor.value) setShowMarkdown(editor.value, state.showMarkdown);
}

export function toggleLineNumbers() {
  state.lineNumbers = !state.lineNumbers;
  localStorage.setItem("lineNumbers", state.lineNumbers ? "1" : "0");
  if (editor.value) setLineNumbers(editor.value, state.lineNumbers);
}

export function toggleOutline() {
  state.outlineOpen = !state.outlineOpen;
  localStorage.setItem("outline", state.outlineOpen ? "1" : "0");
}

// toggleOutlineFocus moves the focus to the outline (showing it if hidden),
// where j and k step through the headings, or from it back to the editor.
export async function toggleOutlineFocus() {
  if (document.getElementById("outline")?.contains(document.activeElement))
    return editor.value?.focus();
  if (!state.outlineOpen) toggleOutline();
  await nextTick();
  document.getElementById("outline")?.focus({ preventScroll: true });
}

export function toggleFocusSection() {
  state.focusSection = !state.focusSection;
  localStorage.setItem("focusSection", state.focusSection ? "1" : "0");
  if (editor.value && !state.focusSection) focusSection(editor.value, null);
  else focusCurrentSection();
}

// outlineLevels is how many heading levels the outline spans, top to deepest.
export function outlineLevels() {
  const levels = state.outline.map((h) => h.level);
  return levels.length ? Math.max(...levels) - Math.min(...levels) + 1 : 0;
}

// outlineDepth shows one level of headings more (+1) or fewer (-1) in the
// outline, like Zed's fold and unfold; never fewer than the top level. Showing
// every level is stored as 6, so deeper headings added later show too.
export function outlineDepth(d: 1 | -1) {
  setOutlineDepth(Math.min(state.outlineDepth, outlineLevels()) + d);
}

// setOutlineDepth shows the top `depth` levels of headings in the outline.
export function setOutlineDepth(depth: number) {
  const n = outlineLevels();
  state.outlineDepth = Math.max(1, depth) >= n ? 6 : Math.max(1, depth);
  localStorage.setItem("outlineDepth", String(state.outlineDepth));
}

// sectionOf is the top-level heading whose section holds line n: the last
// heading of the outline's top level at or above it (or, above the first of
// those, the last heading of any level).
export function sectionOf(n: number): number | undefined {
  const top = Math.min(...state.outline.map((h) => h.level));
  const above = state.outline.filter((h) => h.line <= n);
  return (above.findLast((h) => h.level === top) ?? above.at(-1))?.line;
}

// focusCurrentSection, focused on sections, shows the top-level section the
// editor is scrolled to (the first above any heading) unless it already shows one.
export function focusCurrentSection() {
  const view = editor.value;
  if (!view || !state.focusSection || focusedLines(view.state)) return;
  const line = sectionOf(state.currentHeading || (state.outline[0]?.line ?? 0));
  if (line) focusSection(view, line);
}

export function toggleVersions() {
  state.versionsOpen = !state.versionsOpen;
  localStorage.setItem("versions", state.versionsOpen ? "1" : "0");
}

export function togglePreview() {
  state.previewOpen = !state.previewOpen;
  localStorage.setItem("preview", state.previewOpen ? "1" : "0");
}

export function toggleReferencesPane() {
  refs.paneOpen = !refs.paneOpen;
  localStorage.setItem("referencesPane", refs.paneOpen ? "1" : "0");
}

// The panes toggleAllPanes last hid, to show again: the outline and preview
// until it has hidden any.
let hiddenPanes = [toggleOutline, togglePreview];

// toggleAllPanes hides every side pane, like Zed's Toggle All Docks; with all
// of them hidden, it shows again the ones it hid.
export function toggleAllPanes() {
  const open = (
    [
      [state.outlineOpen, toggleOutline],
      [state.versionsOpen, toggleVersions],
      [refs.paneOpen, toggleReferencesPane],
      [state.previewOpen, togglePreview],
    ] as const
  )
    .filter(([shown]) => shown)
    .map(([, toggle]) => toggle);
  if (open.length) hiddenPanes = open;
  for (const toggle of hiddenPanes) toggle();
}

// restoreView puts the panes and modes of the window back as they first
// were: Markdown hidden, the outline and preview shown at an even split, the
// versions hidden, no section focused and the preview fit to its width.
export function restoreView() {
  if (state.showMarkdown) toggleMarkdown();
  if (!state.outlineOpen) toggleOutline();
  if (state.focusSection) toggleFocusSection();
  if (state.versionsOpen) toggleVersions();
  if (!state.previewOpen) togglePreview();
  state.split = 0.5;
  localStorage.removeItem("split");
  state.zoom = 0;
}
