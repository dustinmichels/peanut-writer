// The document scan the editor's parts share: items, front matter and
// footnotes kept up to date as state fields, cross-references, and whether
// the Markdown is shown.

import { syntaxTree } from "@codemirror/language";
import {
  type ChangeSet,
  EditorState,
  Facet,
  StateEffect,
  StateField,
  type Text,
} from "@codemirror/state";
import { Decoration, type DecorationSet, EditorView, WidgetType } from "@codemirror/view";
import type { SyntaxNode, Tree } from "@lezer/common";
import type { Handlers } from "./types";
import {
  type Citation,
  type DisplayEquation,
  type FootnoteScan,
  type Item,
  type ItemScan,
  readFrontMatter,
  rescanFootnotes,
  rescanItems,
  scanFootnotes,
  scanItems,
} from "@/lib/markdown";

// topBlocks are the document's top-level blocks the decorations look for, in
// one walk of the tree for all of them, made once per tree: walking it was a
// third of building the decorations of a long document.
export interface TopBlocks {
  headings: SyntaxNode[]; // ATX headings of levels 1–3
  bracketed: Span[]; // paragraphs starting `[` (a `[TOC]`?)
  backslashed: Span[]; // paragraphs starting `\` (a page break?)
}
interface Span {
  from: number;
  to: number;
}
const tops = new WeakMap<Tree, { doc: Text; t: TopBlocks }>();
export function topBlocks(state: EditorState): TopBlocks {
  const tree = syntaxTree(state);
  const had = tops.get(tree);
  if (had?.doc === state.doc) return had.t;
  const t: TopBlocks = { headings: [], bracketed: [], backslashed: [] };
  const text = textOf(state.doc);
  const c = tree.cursor();
  for (let more = c.firstChild(); more; more = c.nextSibling()) {
    if (c.name === "Paragraph") {
      if (text[c.from] === "[") t.bracketed.push({ from: c.from, to: c.to });
      else if (text[c.from] === "\\") t.backslashed.push({ from: c.from, to: c.to });
    } else if (/^ATXHeading[123]$/.test(c.name)) t.headings.push(c.node);
  }
  tops.set(tree, { doc: state.doc, t });
  return t;
}

// textOf is doc as a string, made once for all the fields and filters.
const texts = new WeakMap<Text, string>();
export function textOf(doc: Text): string {
  let s = texts.get(doc);
  if (s === undefined) texts.set(doc, (s = doc.toString()));
  return s;
}

// edited is what changes did as one edit: fromA–toA of the old text became
// fromA–toB.
function edited(changes: ChangeSet): [number, number, number] {
  let fromA = -1;
  let toA = 0;
  let toB = 0;
  changes.iterChangedRanges((fa, ta, _fb, tb) => {
    if (fromA < 0) fromA = fa;
    toA = ta;
    toB = tb;
  });
  return [fromA, toA, toB];
}

// The items and display equations, read again after an edit only from
// around it.
const itemScan = StateField.define<ItemScan>({
  create: (s) => scanItems(textOf(s.doc)),
  update: (scan, tr) =>
    tr.docChanged ? rescanItems(scan, textOf(tr.state.doc), ...edited(tr.changes)) : scan,
});

export const itemsField = StateField.define<Item[]>({
  create: (s) => s.field(itemScan).items,
  update: (_, tr) => tr.state.field(itemScan).items,
  provide: () => itemScan,
});

// The display equations at the top level.
export const equationsField = StateField.define<DisplayEquation[]>({
  create: (s) => s.field(itemScan).equations,
  update: (_, tr) => tr.state.field(itemScan).equations,
  provide: () => itemScan,
});

// The start of the display equation being typed, -1 for none. Typing its
// closing `$$` would otherwise turn it into a block under the cursor, before
// its label is typed; it stays as its Markdown until the cursor leaves it.
export const typedEquation = StateField.define<number>({
  create: () => -1,
  update(at, tr) {
    const head = tr.state.selection.main.head;
    const eq = tr.state.field(equationsField).find((x) => head > x.from && head <= x.to);
    if (!eq) return -1;
    const held = at >= 0 && tr.changes.mapPos(at) === eq.from;
    return held || tr.isUserEvent("input.type") ? eq.from : -1;
  },
});

// shownEquations are the display equations shown as blocks: all but the one
// being typed.
export function shownEquations(state: EditorState): DisplayEquation[] {
  const typed = state.field(typedEquation);
  return state.field(equationsField).filter((x) => x.from !== typed);
}

// Where the front matter ends (0 without one).
export const frontMatterEnd = StateField.define<number>({
  create: (s) => readFrontMatter(textOf(s.doc)).to,
  update: (end, tr) => (tr.docChanged ? readFrontMatter(textOf(tr.state.doc)).to : end),
});

// The footnote marks and notes, read again after an edit only from around
// it.
export const footnotesField = StateField.define<FootnoteScan>({
  create: (s) => scanFootnotes(textOf(s.doc)),
  update: (fn, tr) =>
    tr.docChanged ? rescanFootnotes(fn, textOf(tr.state.doc), ...edited(tr.changes)) : fn,
});

// bodyHint shows "Begin typing…" where the text goes while there's none, under
// the properties too (CodeMirror's placeholder only shows in an empty document).
class BodyHint extends WidgetType {
  eq() {
    return true;
  }
  toDOM() {
    const span = document.createElement("span");
    span.className = "cm-placeholder";
    span.setAttribute("aria-hidden", "true");
    span.textContent = "Begin typing…";
    return span;
  }
  ignoreEvent() {
    return false;
  }
}

export const bodyHint = EditorView.decorations.compute(["doc", frontMatterEnd], (s) => {
  const doc = s.doc;
  const fmEnd = s.field(frontMatterEnd);
  if (doc.lineAt(doc.length).from < fmEnd) return Decoration.none;
  // Stops at the first word: a long document isn't copied for each keystroke.
  for (const it = doc.iterRange(fmEnd); !it.next().done;)
    if (/\S/.test(it.value)) return Decoration.none;
  return Decoration.set(Decoration.widget({ widget: new BodyHint(), side: 1 }).range(fmEnd));
});

// Characters that can start or end code, math, HTML, a figure, table, label,
// caption, footnote, citation or cross-reference, or join lines.
const markup = /[\n\r`$~<>\\[\]@^|{}:]/;
// Text before an edit that makes its line more than a block's markers
// (`1.`, `-`, `>`, `#`, indentation), which typing after could change.
const content = /[^\s\d\-*+>#=_.)]/;

// plainEdit is whether changes only typed or deleted plain text inside a
// line, after some of its text: what can't change the blocks, code, math,
// figures, tables, footnotes, citations or references, so decorations of
// those can be moved along rather than built again (unless it touches one,
// see touches).
export function plainEdit(changes: ChangeSet, before: Text, after: Text): boolean {
  let plain = true;
  changes.iterChanges((fromA, toA, fromB, toB, inserted) => {
    if (!plain) return;
    const line = after.lineAt(fromB);
    plain =
      toA - fromA <= 500 &&
      toB <= line.to &&
      !markup.test(before.sliceString(fromA, toA)) &&
      !markup.test(inserted.toString()) &&
      content.test(after.sliceString(line.from, fromB)) &&
      // An `@` the edit put after a space or took a letter from.
      after.sliceString(toB, toB + 1) !== "@";
  });
  return plain;
}

// touches is whether changes reach any of decos (ends included).
export function touches(decos: DecorationSet, changes: ChangeSet): boolean {
  let hit = false;
  changes.iterChangedRanges((fromA, toA) => {
    if (!hit) decos.between(fromA, toA, () => ((hit = true), false));
  });
  return hit;
}

// parsedTo is how far the syntax tree reaches: decorations told code by it
// are built again as it reaches further (see crossRefs).
export const parsedTo = (state: EditorState) => syntaxTree(state).length;

// startSelection puts the cursor right under the properties, where the body
// starts (at 0 it would sit beside the properties card, drawn as tall as it).
export function startSelection(doc: string): { anchor: number } {
  return { anchor: readFrontMatter(doc).to };
}

const refRe = /(^|[^\w])@((?:fig|tbl|eq):[A-Za-z0-9_-]*[A-Za-z0-9_])/g;
// Code and math: text read as written, no Markdown inside.
export const codeNodes = new Set([
  "InlineCode",
  "FencedCode",
  "CodeBlock",
  "InlineMath",
  "BlockMath",
]);

interface RefSpan {
  from: number;
  to: number;
  label: string;
}

// crossRefs finds the cross-references (`@fig:name`) in the text, outside the
// front matter, code and math. Code is told by tree, which by default is as
// far as the editor has parsed: what it shows.
export function crossRefs(state: EditorState, tree: Tree = syntaxTree(state)): RefSpan[] {
  const text = textOf(state.doc);
  const fm = readFrontMatter(text).to;
  const inCode = (pos: number) => {
    for (let n: SyntaxNode | null = tree.resolve(pos, 1); n; n = n.parent) {
      if (codeNodes.has(n.name)) return true;
    }
    return false;
  };
  const refs: RefSpan[] = [];
  for (const m of text.matchAll(refRe)) {
    const from = m.index! + m[1].length;
    if (from >= fm && !inCode(from)) refs.push({ from, to: from + m[2].length + 1, label: m[2] });
  }
  return refs;
}

// Whether the editor shows the document's Markdown as plain text (mono, only
// syntax colors), or hides its marks and puts figures and tables in place
// of theirs.
export const showMarkdown = Facet.define<boolean, boolean>({
  combine: (v) => v.some(Boolean),
});
export const fenceRe = /^\s{0,3}(```|~~~)/;

// A callout's first line, as internal/doc/parse.go reads it: `[!NOTE]`, `[!tip]- Title`.
const calloutRe = /^\[!([A-Za-z][\w-]*)\][+-]?(?:[ \t](.*))?$/;

export interface Callout {
  kind: string; // lowercase
  kindFrom: number; // the kind as written, inside the brackets
  kindTo: number;
  titleFrom: number; // after the marker (and its fold mark) to the line's end
  title: string; // as typed, less the one space after the marker
  head: { from: number; to: number }; // the marker and title
  block: { from: number; to: number }; // the whole quote
}

// calloutAt reads a Blockquote node that opens with a callout line; null for
// a plain quote or another node.
export function calloutAt(state: EditorState, n: SyntaxNode): Callout | null {
  if (n.name !== "Blockquote") return null;
  const line = state.doc.lineAt(n.from);
  const mark = n.getChild("QuoteMark");
  if (!mark || mark.from > line.to) return null;
  let from = mark.to;
  while (from < line.to && /[ \t]/.test(line.text[from - line.from])) from++;
  const m = calloutRe.exec(state.sliceDoc(from, line.to));
  if (!m) return null;
  const kindFrom = from + 2;
  const kindTo = kindFrom + m[1].length;
  return {
    kind: m[1].toLowerCase(),
    kindFrom,
    kindTo,
    titleFrom: line.to - (m[2] === undefined ? 0 : m[2].length + 1),
    title: m[2] ?? "",
    head: { from, to: line.to },
    block: { from: n.from, to: n.to },
  };
}

// calloutOf is the callout whose quote holds pos, innermost first; null when
// none does.
export function calloutOf(state: EditorState, pos: number): Callout | null {
  for (let n: SyntaxNode | null = syntaxTree(state).resolveInner(pos, 1); n; n = n.parent) {
    const c = calloutAt(state, n);
    if (c) return c;
  }
  return null;
}

// How the citation manager shows a citation, and changes it on a click, for
// captions (which it can't decorate inside a figure or table); without one,
// a caption's citations read as written.
export interface CiteView {
  text(c: Citation): { text: string; ok: boolean };
  open(c: Citation): void;
}
export const citeView = Facet.define<CiteView, CiteView | null>({
  combine: (v) => v[0] ?? null,
});

// The app's handlers, for widgets built where they aren't passed in.
export const editorHandlers = Facet.define<Handlers, Handlers | null>({
  combine: (v) => v[0] ?? null,
});

// A citation's label on el: cut short when long (it doesn't wrap), whole on hover.
export function citeLabel(el: HTMLElement, text: string) {
  const max = 40;
  el.textContent = text.length > max ? text.slice(0, max - 2).trimEnd() + "…)" : text;
  el.title = text;
}

// Punctuation right after an inline widget (a citation, "Figure 2") stays on
// its line: CodeMirror's caret buffers around the widget let it wrap alone.
const nowrap = Decoration.mark({ class: "pw-nowrap", inclusiveStart: true });
export function glued(doc: Text, from: number, to: number) {
  const p = /^[.,;:!?)\]}”’»]+/.exec(doc.sliceString(to, to + 4));
  return p ? nowrap.range(from, to + p[0].length) : null;
}

// redraw asks for the decorations to be drawn again: what they show (the
// references, say) changed outside the document.
export const redraw = StateEffect.define<null>();
