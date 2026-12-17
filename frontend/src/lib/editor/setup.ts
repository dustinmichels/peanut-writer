// Setting up the editor, and swapping in a new document.

import { acceptCompletion, autocompletion, type CompletionSource } from "@codemirror/autocomplete";
import { defaultKeymap, history, historyKeymap } from "@codemirror/commands";
import { forceParsing, syntaxTree } from "@codemirror/language";
import { markdown, markdownKeymap, markdownLanguage } from "@codemirror/lang-markdown";
import { highlightSelectionMatches, search, searchKeymap } from "@codemirror/search";
import { EditorState, type Extension } from "@codemirror/state";
import {
  drawSelection,
  dropCursor,
  EditorView,
  highlightActiveLine,
  keymap,
} from "@codemirror/view";
import type { SyntaxNode } from "@lezer/common";
import {
  blockStyleAt,
  clearFormatting,
  indentListLess,
  indentListMore,
  insertBlock,
  linkAt,
  selectLine,
  setBlockStyle,
  toggleList,
  toggleMark,
} from "./commands";
import { commandCompletions, refCompletions } from "./completion";
import { decorations, lineStyles } from "./decorations";
import {
  bodyHint,
  equationsField,
  footnotesField,
  frontMatterEnd,
  editorHandlers,
  itemsField,
  showMarkdown,
  startSelection,
  typedEquation,
} from "./fields";
import { followFootnotes, followLabels, guardProperties } from "./filters";
import { focusField, focusGuard, focusKeymap } from "./focus";
import { hiddenKeymap, hiddenMarks, settleCursor, typedBelowBlock, typedFence } from "./hidden";
import { highlight } from "./highlight";
import { flashField } from "./reveal";
import { math } from "./math";
import { numbersExtension, numbersSlot, showExtension, showSlot, theme } from "./theme";
import type { Handlers } from "./types";
import { figureHeights, imageCache, pictureSizes } from "./widgets/figure";
import { codeHover } from "./widgets/marks";
import { wrapping } from "./wrapping";

// An add-on to the editor (a feature such as the citation manager): its
// completions, offered beside the cross-references', and its extensions.
export interface EditorAddon {
  completions: CompletionSource[];
  extensions: Extension[];
}

export function createEditor(
  parent: HTMLElement,
  doc: string,
  handlers: Handlers,
  show: boolean,
  numbers: boolean,
  addon: EditorAddon = { completions: [], extensions: [] },
): EditorView {
  const formatting = keymap.of([
    { key: "Mod-b", run: (v) => toggleMark(v, "strong") },
    { key: "Mod-i", run: (v) => toggleMark(v, "emph") },
    { key: "Mod-Shift-x", run: (v) => toggleMark(v, "strike") },
    { key: "Mod-Shift-h", run: (v) => toggleMark(v, "highlight") },
    { key: "Mod-`", run: (v) => toggleMark(v, "code") },
    { key: "Mod-Alt-1", run: (v) => (setBlockStyle(v, "h1"), true) },
    { key: "Mod-Alt-2", run: (v) => (setBlockStyle(v, "h2"), true) },
    { key: "Mod-Alt-3", run: (v) => (setBlockStyle(v, "h3"), true) },
    { key: "Mod-Alt-4", run: (v) => (setBlockStyle(v, "h4"), true) },
    { key: "Mod-Alt-0", run: (v) => (setBlockStyle(v, "p"), true) },
    { key: "Mod-Shift-7", run: (v) => (toggleList(v, "ordered"), true) },
    { key: "Mod-Shift-8", run: (v) => (toggleList(v, "bullet"), true) },
    {
      key: "Mod-Shift-9",
      run: (v) => (setBlockStyle(v, blockStyleAt(v.state) === "quote" ? "p" : "quote"), true),
    },
    { key: "Mod-\\", run: (v) => (clearFormatting(v), true) },
    { key: "Mod-Alt-f", run: () => (handlers.newNote(), true) },
    // Before defaultKeymap's Mod-Enter (insertBlankLine).
    { key: "Mod-Enter", run: (v) => (insertBlock(v, "\\pagebreak"), true) },
    { key: "Mod-k", run: (v) => (handlers.editLink(linkAt(v.state)), true) },
    { key: "Tab", run: (v) => acceptCompletion(v) || indentListMore(v), shift: indentListLess },
    // Over defaultKeymap's: the list-aware indent, as Tab.
    { key: "Mod-]", run: indentListMore },
    { key: "Mod-[", run: indentListLess },
    { key: "Mod-l", run: selectLine },
  ]);

  const extensions: Extension[] = [
    itemsField,
    equationsField,
    typedEquation,
    footnotesField,
    frontMatterEnd,
    history(),
    drawSelection(),
    dropCursor(),
    highlightActiveLine(),
    highlightSelectionMatches(),
    search({ top: true }),
    EditorView.lineWrapping,
    wrapping,
    EditorState.allowMultipleSelections.of(false),
    bodyHint,
    markdown({ base: markdownLanguage, addKeymap: false, extensions: [math, highlight] }),
    // Highlighting comes with showSlot.
    theme,
    hiddenKeymap,
    focusKeymap,
    formatting,
    // Not ⌘/ (toggleComment, `<!-- -->`): that's View → Markdown, the menu's.
    keymap.of([
      ...markdownKeymap,
      ...defaultKeymap.filter((b) => b.key !== "Mod-/"),
      ...historyKeymap,
      ...searchKeymap,
    ]),
    autocompletion({
      override: [refCompletions, commandCompletions, ...addon.completions],
      icons: false,
    }),
    ...addon.extensions,
    decorations(handlers),
    editorHandlers.of(handlers),
    lineStyles,
    hiddenMarks,
    settleCursor,
    typedFence,
    typedBelowBlock,
    codeHover,
    guardProperties,
    focusField,
    flashField,
    followLabels,
    followFootnotes,
    // Last, so its filter runs first (filters run last to first).
    focusGuard,
    // Prose gets the system's spelling and capitals; code, none.
    EditorView.contentAttributes.of((view) => {
      for (
        let n: SyntaxNode | null = syntaxTree(view.state).resolveInner(
          view.state.selection.main.head,
          -1,
        );
        n;
        n = n.parent
      )
        if (n.name === "FencedCode" || n.name === "InlineCode") return null;
      return { spellcheck: "true", autocorrect: "on", autocapitalize: "sentences" };
    }),
    EditorView.updateListener.of((u) => {
      const refocused = u.startState.field(focusField) !== u.state.field(focusField);
      if (u.docChanged || u.selectionSet || refocused) handlers.changed(u.state, u.docChanged);
    }),
    EditorView.domEventHandlers({
      // A plain click on a link opens it to edit, as a cross-reference does,
      // instead of putting the cursor in its text.
      mousedown(e, view) {
        if (e.button || e.shiftKey || e.metaKey || e.ctrlKey || e.altKey) return false;
        const el = (e.target as Element).closest?.(".pw-link");
        if (!el) return false;
        e.preventDefault();
        const pos = view.posAtDOM(el);
        handlers.editLink(linkAt(view.state, pos, pos));
        return true;
      },
      paste(e, view) {
        const files = [...(e.clipboardData?.files ?? [])].filter((f) =>
          f.type.startsWith("image/"),
        );
        if (!files.length) return false;
        e.preventDefault();
        handlers.pasteImages(files, view.state.selection.main.head);
        return true;
      },
    }),
  ];
  const view = new EditorView({
    parent,
    state: EditorState.create({
      doc,
      selection: startSelection(doc),
      extensions: [
        extensions,
        showSlot.of(showExtension(show)),
        numbersSlot.of(numbersExtension(numbers)),
      ],
    }),
  });
  // Include offscreen blocks in the initial height map, not on the first
  // scroll through each section. Bound the work for very large documents.
  forceParsing(view, view.state.doc.length, 40);
  editorSetup.set(view, { extensions, handlers });
  return view;
}

const editorSetup = new WeakMap<EditorView, { extensions: Extension[]; handlers: Handlers }>();

// replaceDoc swaps in a new document, starting a fresh undo history.
export function replaceDoc(view: EditorView, doc: string) {
  // Picture paths are relative to the document.
  imageCache.clear();
  pictureSizes.clear();
  figureHeights.clear();
  const { extensions, handlers } = editorSetup.get(view)!;
  const show = showSlot.of(showExtension(view.state.facet(showMarkdown)));
  const numbers = numbersSlot.of(numbersSlot.get(view.state) ?? []);
  view.setState(
    EditorState.create({
      doc,
      selection: startSelection(doc),
      extensions: [extensions, show, numbers],
    }),
  );
  forceParsing(view, view.state.doc.length, 40);
  handlers.changed(view.state, false); // setState skips update listeners
}
