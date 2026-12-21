// Setting up the editor, and swapping in a new document.

import { acceptCompletion, autocompletion, type CompletionSource } from "@codemirror/autocomplete";
import { defaultKeymap, history, historyKeymap } from "@codemirror/commands";
import { codeFolding, syntaxTree } from "@codemirror/language";
import { markdown, markdownKeymap, markdownLanguage } from "@codemirror/lang-markdown";
import { highlightSelectionMatches, search, searchKeymap } from "@codemirror/search";
import { EditorSelection, EditorState, type Extension } from "@codemirror/state";
import {
  drawSelection,
  dropCursor,
  EditorView,
  highlightActiveLine,
  keymap,
  BlockType,
  ViewPlugin,
  type ViewUpdate,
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
  calloutOf,
  equationsField,
  footnotesField,
  frontMatterEnd,
  editorHandlers,
  itemsField,
  showMarkdown,
  startSelection,
  typedEquation,
} from "./fields";
import { followFootnotes, followLabels, guardProperties, straightQuotes } from "./filters";
import { focusField, focusGuard, focusKeymap } from "./focus";
import {
  cursorBlock,
  cursorHeading,
  hiddenKeymap,
  hiddenMarks,
  settleCursor,
  typedBesideBlock,
  typedFence,
} from "./hidden";
import { highlight } from "./highlight";
import { flashField } from "./reveal";
import { math } from "./math";
import { numbersExtension, numbersSlot, showExtension, showSlot, theme } from "./theme";
import type { Handlers } from "./types";
import { figureHeights, imageCache, pictureSizes } from "./widgets/figure";
import { tableHeights } from "./widgets/table";
import { codeHover } from "./widgets/marks";

// selectedBlocks marks block widgets (figures, tables…) inside the selection
// .pw-selected: drawSelection leaves them to the browser, whose highlight
// lands on them in patches.
const selectedBlocks = ViewPlugin.fromClass(
  class {
    constructor(view: EditorView) {
      this.docViewUpdate(view);
    }
    update(u: ViewUpdate) {
      // A changed document redraws first; docViewUpdate follows.
      if (u.selectionSet && !u.docChanged) this.docViewUpdate(u.view);
    }
    docViewUpdate(view: EditorView) {
      const { from, to } = view.state.selection.main;
      for (const el of view.contentDOM.children) {
        if (el.classList.contains("cm-line")) continue;
        let on = false;
        if (from < to) {
          // A widget beside a line shares its line block: take its own part.
          const at = view.posAtDOM(el);
          const line = view.lineBlockAt(at);
          const b = Array.isArray(line.type)
            ? (line.type.find((c) => c.type !== BlockType.Text && c.from === at) ?? line)
            : line;
          on = from <= b.from && to >= b.to;
        }
        el.classList.toggle("pw-selected", on);
      }
    }
  },
);

// An add-on to the editor (a feature such as the citation manager): its
// completions, offered beside the cross-references', and its extensions.
export interface EditorAddon {
  completions: CompletionSource[];
  extensions: Extension[];
}

// deleteBlockAt asks to delete the code block, quote or callout holding the
// cursor (innermost), as its × does; false when there's none.
function deleteBlockAt(view: EditorView, handlers: Handlers) {
  const { state } = view;
  const sel = state.selection.main;
  if (!sel.empty) return false;
  const line = state.doc.lineAt(sel.head);
  for (let n: SyntaxNode | null = syntaxTree(state).resolveInner(line.to, -1); n; n = n.parent) {
    if (n.name === "FencedCode") {
      const from = state.doc.lineAt(n.from).from;
      handlers.deleteBlock({ name: "this code block", from, to: n.to });
      return true;
    }
    if (n.name === "Blockquote") {
      const callout = calloutOf(state, n.from)?.block.from === n.from;
      handlers.deleteBlock({
        name: callout ? "this callout" : "this quote",
        from: n.from,
        to: n.to,
      });
      return true;
    }
  }
  return false;
}

// A pixel of jitter can cross a wrap or, while scrolling, many paragraphs.
const clickOrDrag = EditorView.mouseSelectionStyle.of((view, down) => {
  if (down.button || down.detail !== 1) return null;
  if (down.shiftKey || down.metaKey || down.ctrlKey || down.altKey) return null;

  const start = view.posAndSideAtCoords(down, false);
  let dragging = false;
  return {
    update(u) {
      if (u.docChanged) start.pos = u.changes.mapPos(start.pos);
    },
    get(e) {
      if (!dragging && Math.hypot(e.clientX - down.clientX, e.clientY - down.clientY) < 4)
        return EditorSelection.create([EditorSelection.cursor(start.pos, start.assoc)]);
      dragging = true;
      const head = view.posAndSideAtCoords(e, false);
      return EditorSelection.create([EditorSelection.range(start.pos, head.pos, head.assoc)]);
    },
  };
});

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
    // Over defaultKeymap's delete to line start, only with the cursor in a code block, quote or callout.
    { mac: "Cmd-Backspace", run: (v) => deleteBlockAt(v, handlers) },
    { key: "Mod-Alt-f", run: () => (handlers.newNote(), true) },
    // Before defaultKeymap's Mod-Enter (insertBlankLine).
    { key: "Mod-Enter", run: (v) => (insertBlock(v, "\\pagebreak"), true) },
    { key: "Mod-k", run: (v) => (handlers.editLink(linkAt(v.state)), true) },
    { key: "Tab", run: (v) => acceptCompletion(v) || indentListMore(v), shift: indentListLess },
    // Over defaultKeymap's: the list-aware indent, as Tab.
    { key: "Mod-]", run: indentListMore },
    { key: "Mod-[", run: indentListLess },
    { key: "Mod-l", run: selectLine },
    // Over defaultKeymap's line start and end. Mac only: Ctrl-←/→ elsewhere go word by word.
    {
      mac: "Cmd-ArrowLeft",
      run: (v) => cursorBlock(v, false),
      shift: (v) => cursorBlock(v, false, true),
    },
    {
      mac: "Cmd-ArrowRight",
      run: (v) => cursorBlock(v, true),
      shift: (v) => cursorBlock(v, true, true),
    },
    // Over defaultKeymap's document start and end.
    {
      mac: "Cmd-ArrowUp",
      run: (v) => cursorHeading(v, false),
      shift: (v) => cursorHeading(v, false, true),
    },
    {
      mac: "Cmd-ArrowDown",
      run: (v) => cursorHeading(v, true),
      shift: (v) => cursorHeading(v, true, true),
    },
  ]);

  const extensions: Extension[] = [
    itemsField,
    equationsField,
    typedEquation,
    footnotesField,
    frontMatterEnd,
    history(),
    drawSelection(),
    selectedBlocks,
    clickOrDrag,
    dropCursor(),
    highlightActiveLine(),
    highlightSelectionMatches(),
    search({ top: true }),
    EditorView.lineWrapping,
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
    typedBesideBlock,
    codeHover,
    codeFolding(),
    guardProperties,
    straightQuotes,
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
  tableHeights.clear();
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
  handlers.changed(view.state, false); // setState skips update listeners
}
