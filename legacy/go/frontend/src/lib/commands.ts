// What the command palette (⇧⌘P) offers: everything the menus and the ribbon
// can do, by name.

import {
  copyLineDown,
  copyLineUp,
  deleteLine,
  moveLineDown,
  moveLineUp,
} from "@codemirror/commands";
import { findNext, findPrevious } from "@codemirror/search";
import type { EditorView } from "@codemirror/view";
import {
  choosePictureGrid,
  cleanUpPictures,
  customizeTemplate,
  openThemeStudio,
  editLink,
  importTemplate,
  insertLoremIpsum,
  newEquation,
  newFootnote,
  menu,
  openTemplatesFolder,
  packageOf,
  setTemplate,
  showInFolder,
  showPackageContents,
  showStart,
  shiftHeadings,
  restoreView,
  toggleFocusSection,
  toggleLineNumbers,
  appearance,
  type Appearance,
  setAppearance,
} from "@/lib/actions";
import {
  type BlockStyle,
  clearFormatting,
  indentListLess,
  indentListMore,
  insertBlock,
  insertDivider,
  selectLine,
  cursorBlock,
  cursorHeading,
  setBlockStyle,
  setCallout,
  toggleCodeBlock,
  toggleList,
  toggleMark,
} from "@/lib/editor";
import { cleanUpSources } from "@/features/citations";
import { DocService } from "@bindings/peanut-writer";
import { canSave, canSync, docTemplates, editor, state } from "@/lib/store";

export interface Command {
  id: string;
  group: string;
  label: string;
  shortcut?: string;
  run: () => unknown;
  // Whether it would do anything now; a command that wouldn't is shown dimmed.
  enabled?: () => boolean;
}

// inEditor runs f on the editor, which keeps the focus.
function inEditor(f: (v: EditorView) => unknown) {
  return () => {
    const v = editor.value;
    if (!v) return;
    f(v);
    v.focus();
  };
}

const style = (s: BlockStyle) => inEditor((v) => setBlockStyle(v, s));

const fixed: Command[] = [
  { id: "new", group: "File", label: "New", shortcut: "⌘N", run: () => menu("new") },
  {
    id: "newWindow",
    group: "File",
    label: "New Window",
    shortcut: "⇧⌘N",
    run: () => void DocService.NewWindow(),
  },
  { id: "open", group: "File", label: "Open…", shortcut: "⌘O", run: () => menu("open") },
  {
    id: "recent",
    group: "File",
    label: "Open Recent…",
    shortcut: "⇧⌘O",
    run: () => menu("recent"),
  },
  {
    id: "browseRecent",
    group: "File",
    label: "Browse Recent Documents…",
    run: () => menu("browseRecent"),
  },
  {
    id: "save",
    group: "File",
    label: "Save",
    shortcut: "⌘S",
    run: () => menu("save"),
    enabled: () => canSave.value,
  },
  { id: "saveAs", group: "File", label: "Save As…", shortcut: "⇧⌘S", run: () => menu("saveAs") },
  {
    id: "exportPdf",
    group: "File",
    label: "Export as PDF…",
    shortcut: "⌘E",
    run: () => menu("exportPdf"),
  },
  {
    id: "exportDocx",
    group: "File",
    label: "Export as Word…",
    shortcut: "⇧⌘E",
    run: () => menu("exportDocx"),
  },
  {
    id: "exportHtml",
    group: "File",
    label: "Export as Web Page…",
    shortcut: "⌥⌘E",
    run: () => menu("exportHtml"),
  },
  {
    id: "syncFiles",
    group: "File",
    label: "Sync Files",
    shortcut: "⇧⌘Y",
    run: () => menu("syncFiles"),
    enabled: () => canSync.value,
  },
  {
    id: "reveal",
    group: "File",
    label: "Show in Finder",
    run: showInFolder,
    enabled: () => !!state.path,
  },
  {
    id: "revealPackage",
    group: "File",
    label: "Show Package Contents",
    run: showPackageContents,
    enabled: () => !!packageOf(state.path),
  },
  {
    id: "properties",
    group: "File",
    label: "Properties…",
    run: () => (state.dialog = { kind: "properties" }),
  },
  {
    id: "settings",
    group: "File",
    label: "Settings…",
    shortcut: "⌘,",
    run: () => menu("settings"),
  },
  {
    id: "checkForUpdates",
    group: "App",
    label: "Check for Updates…",
    run: () => DocService.CheckForUpdates(),
    enabled: () => state.updates,
  },

  { id: "undo", group: "Edit", label: "Undo", shortcut: "⌘Z", run: () => menu("undo") },
  { id: "redo", group: "Edit", label: "Redo", shortcut: "⇧⌘Z", run: () => menu("redo") },
  { id: "find", group: "Edit", label: "Find…", shortcut: "⌘F", run: () => menu("find") },
  { id: "findNext", group: "Edit", label: "Find Next", shortcut: "⌘G", run: inEditor(findNext) },
  {
    id: "findPrevious",
    group: "Edit",
    label: "Find Previous",
    shortcut: "⇧⌘G",
    run: inEditor(findPrevious),
  },

  // Bound in the editor: selectLine, cursorBlock and cursorHeading in setup.ts, the rest by CodeMirror's defaultKeymap.
  {
    id: "selectLine",
    group: "Selection",
    label: "Select Line",
    shortcut: "⌘L",
    run: inEditor(selectLine),
  },
  {
    id: "blockStart",
    group: "Selection",
    label: "Move to Start of Block",
    shortcut: "⌘←",
    run: inEditor((v) => cursorBlock(v, false)),
  },
  {
    id: "blockEnd",
    group: "Selection",
    label: "Move to End of Block",
    shortcut: "⌘→",
    run: inEditor((v) => cursorBlock(v, true)),
  },
  {
    id: "headingPrevious",
    group: "Selection",
    label: "Move to Previous Heading",
    shortcut: "⌘↑",
    run: inEditor((v) => cursorHeading(v, false)),
  },
  {
    id: "headingNext",
    group: "Selection",
    label: "Move to Next Heading",
    shortcut: "⌘↓",
    run: inEditor((v) => cursorHeading(v, true)),
  },
  {
    id: "moveLineUp",
    group: "Selection",
    label: "Move Line Up",
    shortcut: "⌥↑",
    run: inEditor(moveLineUp),
  },
  {
    id: "moveLineDown",
    group: "Selection",
    label: "Move Line Down",
    shortcut: "⌥↓",
    run: inEditor(moveLineDown),
  },
  {
    id: "copyLineUp",
    group: "Selection",
    label: "Copy Line Up",
    shortcut: "⇧⌥↑",
    run: inEditor(copyLineUp),
  },
  {
    id: "copyLineDown",
    group: "Selection",
    label: "Copy Line Down",
    shortcut: "⇧⌥↓",
    run: inEditor(copyLineDown),
  },
  {
    id: "deleteLine",
    group: "Selection",
    label: "Delete Line",
    shortcut: "⇧⌘K",
    run: inEditor(deleteLine),
  },

  {
    id: "bold",
    group: "Format",
    label: "Bold",
    shortcut: "⌘B",
    run: inEditor((v) => toggleMark(v, "strong")),
  },
  {
    id: "italic",
    group: "Format",
    label: "Italic",
    shortcut: "⌘I",
    run: inEditor((v) => toggleMark(v, "emph")),
  },
  {
    id: "strike",
    group: "Format",
    label: "Strikethrough",
    shortcut: "⇧⌘X",
    run: inEditor((v) => toggleMark(v, "strike")),
  },
  {
    id: "highlight",
    group: "Format",
    label: "Highlight",
    shortcut: "⇧⌘H",
    run: inEditor((v) => toggleMark(v, "highlight")),
  },
  {
    id: "code",
    group: "Format",
    label: "Code",
    shortcut: "⌘`",
    run: inEditor((v) => toggleMark(v, "code")),
  },
  {
    id: "clear",
    group: "Format",
    label: "Clear Formatting",
    shortcut: "⌘\\",
    run: inEditor(clearFormatting),
  },
  { id: "normal", group: "Format", label: "Normal Text", shortcut: "⌥⌘0", run: style("p") },
  { id: "h1", group: "Format", label: "Heading 1", shortcut: "⌥⌘1", run: style("h1") },
  { id: "h2", group: "Format", label: "Heading 2", shortcut: "⌥⌘2", run: style("h2") },
  { id: "h3", group: "Format", label: "Heading 3", shortcut: "⌥⌘3", run: style("h3") },
  { id: "h4", group: "Format", label: "Heading 4", shortcut: "⌥⌘4", run: style("h4") },
  {
    id: "headings-down",
    group: "Format",
    label: "Increase All Heading Levels (# → ##)",
    run: () => shiftHeadings(1),
  },
  {
    id: "headings-up",
    group: "Format",
    label: "Decrease All Heading Levels (## → #)",
    run: () => shiftHeadings(-1),
  },
  {
    id: "quote",
    group: "Format",
    label: "Quote",
    shortcut: "⇧⌘9",
    run: () => style(state.block === "quote" ? "p" : "quote")(),
  },
  ...["Note", "Tip", "Important", "Warning", "Caution"].map((kind) => ({
    id: `callout-${kind.toLowerCase()}`,
    group: "Format",
    label: `${kind} Callout`,
    run: inEditor((v) => setCallout(v, kind)),
  })),
  {
    id: "bullets",
    group: "Format",
    label: "Bullets",
    shortcut: "⇧⌘8",
    run: inEditor((v) => toggleList(v, "bullet")),
  },
  {
    id: "numbering",
    group: "Format",
    label: "Numbering",
    shortcut: "⇧⌘7",
    run: inEditor((v) => toggleList(v, "ordered")),
  },
  {
    id: "indent",
    group: "Format",
    label: "Increase Indent",
    shortcut: "⌘]  ⇥",
    run: inEditor(indentListMore),
  },
  {
    id: "outdent",
    group: "Format",
    label: "Decrease Indent",
    shortcut: "⌘[  ⇧⇥",
    run: inEditor(indentListLess),
  },

  {
    id: "picture",
    group: "Insert",
    label: "Picture…",
    run: () => (state.dialog = { kind: "picture" }),
  },
  { id: "pictureGrid", group: "Insert", label: "Picture Grid…", run: choosePictureGrid },
  { id: "table", group: "Insert", label: "Table…", run: () => (state.dialog = { kind: "table" }) },
  {
    id: "pasteTable",
    group: "Insert",
    label: "Paste Table…",
    run: () => (state.dialog = { kind: "pasteTable" }),
  },
  { id: "link", group: "Insert", label: "Link…", shortcut: "⌘K", run: editLink },
  { id: "footnote", group: "Insert", label: "Footnote…", shortcut: "⌥⌘F", run: newFootnote },
  {
    id: "footnotes",
    group: "View",
    label: "All Footnotes",
    run: () => (state.dialog = { kind: "footnotes" }),
  },
  { id: "equation", group: "Insert", label: "Equation…", run: newEquation },
  { id: "codeBlock", group: "Insert", label: "Code Block", run: inEditor(toggleCodeBlock) },
  { id: "divider", group: "Insert", label: "Divider", run: inEditor(insertDivider) },
  {
    id: "pageBreak",
    group: "Insert",
    label: "Page Break",
    shortcut: "⌘↩",
    run: inEditor((v) => insertBlock(v, "\\pagebreak")),
  },
  {
    id: "toc",
    group: "Insert",
    label: "Table of Contents",
    run: inEditor((v) => insertBlock(v, "[TOC]")),
  },
  {
    id: "crossref",
    group: "Insert",
    label: "Cross-reference…",
    run: () => (state.dialog = { kind: "crossref" }),
  },
  { id: "lorem", group: "Insert", label: "Lorem Ipsum", run: insertLoremIpsum },

  {
    id: "designs",
    group: "Design",
    label: "Change Template (See All Templates)…",
    run: () => (state.dialog = { kind: "designs" }),
  },
  { id: "customize", group: "Design", label: "Customize Template", run: customizeTemplate },
  { id: "themeStudio", group: "Design", label: "Template Studio", run: openThemeStudio },
  {
    id: "saveTemplate",
    group: "Design",
    label: "Save as Template…",
    run: () => (state.dialog = { kind: "saveTemplate" }),
    enabled: () => !!state.custom,
  },
  {
    id: "manageTemplates",
    group: "Design",
    label: "Manage Templates…",
    run: () => (state.dialog = { kind: "templates" }),
  },
  { id: "importTemplate", group: "Design", label: "Import Template…", run: importTemplate },
  {
    id: "templatesFolder",
    group: "Design",
    label: "Open Templates Folder",
    run: openTemplatesFolder,
  },

  { id: "unusedPictures", group: "Cleanup", label: "Unused Pictures…", run: cleanUpPictures },
  { id: "unusedSources", group: "Cleanup", label: "Unused Sources…", run: cleanUpSources },

  {
    id: "markdown",
    group: "View",
    label: "Toggle Raw Markdown View",
    shortcut: "⌘/",
    run: () => menu("markdown"),
  },
  {
    id: "lineNumbers",
    group: "View",
    label: "Toggle Line Numbers",
    run: toggleLineNumbers,
  },
  {
    id: "outline",
    group: "View",
    label: "Toggle Outline",
    shortcut: "⇧⌘B",
    run: () => menu("outline"),
  },
  {
    id: "outlineFocus",
    group: "View",
    label: "Focus Outline",
    shortcut: "⌥⌘O",
    run: () => menu("outlineFocus"),
  },
  {
    id: "focusSection",
    group: "View",
    label: "Toggle Focus on Section",
    shortcut: "⇧⌘F",
    run: toggleFocusSection,
    enabled: () => state.outline.length > 0,
  },
  {
    id: "outlineFewer",
    group: "View",
    label: "Outline: Show Fewer Heading Levels",
    shortcut: "⌥⌘[",
    run: () => menu("outlineFewer"),
    enabled: () => state.outline.length > 0,
  },
  {
    id: "outlineMore",
    group: "View",
    label: "Outline: Show More Heading Levels",
    shortcut: "⌥⌘]",
    run: () => menu("outlineMore"),
    enabled: () => state.outline.length > 0,
  },
  { id: "versions", group: "View", label: "Toggle Versions", run: () => menu("versions") },
  {
    id: "stats",
    group: "View",
    label: "Word Stats (Sections, History, Word Cloud)",
    run: () => (state.dialog = { kind: "stats" }),
  },
  {
    id: "preview",
    group: "View",
    label: "Toggle Preview",
    shortcut: "⌘R",
    run: () => menu("preview"),
  },
  {
    id: "allPanes",
    group: "View",
    label: "Toggle All Panes",
    shortcut: "⌥⌘Y",
    run: () => menu("allPanes"),
  },
  { id: "restoreView", group: "View", label: "Restore Default View", run: restoreView },
  {
    id: "goto",
    group: "View",
    label: "Go to Heading…",
    shortcut: "⌘P",
    run: () => menu("goto"),
    enabled: () => state.outline.length > 0,
  },
  {
    id: "peanutPad",
    group: "Peanut",
    label: "Controller",
    run: () => (state.peanutPad = !state.peanutPad),
    enabled: () => state.showPeanut,
  },
  ...(
    [
      ["light", "Appearance: Light Mode"],
      ["dark", "Appearance: Dark Mode"],
      ["system", "Appearance: Follow System"],
    ] as [Appearance, string][]
  ).map(([a, label]): Command => ({
    id: `appearance:${a}`,
    group: "View",
    label,
    run: () => setAppearance(a),
    enabled: () => appearance() !== a,
  })),
  { id: "zoomIn", group: "View", label: "Zoom In", shortcut: "⌘=", run: () => menu("zoomIn") },
  { id: "zoomOut", group: "View", label: "Zoom Out", shortcut: "⌘-", run: () => menu("zoomOut") },
  {
    id: "zoomReset",
    group: "View",
    label: "Actual Size",
    shortcut: "⌘0",
    run: () => menu("zoomReset"),
  },

  { id: "start", group: "Help", label: "Start Screen (New, Open, Recent)", run: showStart },
  { id: "welcome", group: "Help", label: "Welcome Guide", run: () => menu("welcome") },
  { id: "cheatsheet", group: "Help", label: "Markdown Cheat Sheet", run: () => menu("cheatsheet") },
  {
    id: "shortcuts",
    group: "Help",
    label: "Keyboard Shortcuts",
    shortcut: "⌥⌘/",
    run: () => menu("shortcuts"),
  },
  { id: "docs", group: "Help", label: "Documentation", run: () => menu("docs") },
  { id: "about", group: "Help", label: "About Peanut Writer", run: () => menu("about") },
];

// commands lists every command, with one per template to switch to it.
export function commands(): Command[] {
  const templates = docTemplates.value.map((t): Command => ({
    id: `template:${t.id}`,
    group: "Template",
    label: t.name,
    run: () => setTemplate(t.id),
    enabled: () => state.template !== t.id,
  }));
  return [...fixed, ...templates];
}

// matches reports whether every word of the query begins a word of the
// command's group or label ("ex wo" finds "Export as Word…"). Words are runs
// of letters and digits, in any script (template names are the user's). A
// query of only punctuation matches nothing; a blank one, everything.
export function matches(c: Command, query: string): boolean {
  const split = (s: string) =>
    s
      .normalize("NFC")
      .toLowerCase()
      .split(/[^\p{L}\p{M}\p{N}]+/u)
      .filter(Boolean);
  const qs = split(query);
  if (qs.length === 0) return query.trim() === "";
  const words = split(`${c.group} ${c.label}`);
  return qs.every((q) => words.some((w) => w.startsWith(q)));
}
