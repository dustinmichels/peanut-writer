// Hidden Markdown marks: replaced by nothing (or a heading's #s, a bullet, a
// rule), with the cursor moving and deleting past them as the text reads.

import { ensureSyntaxTree, syntaxTree } from "@codemirror/language";
import {
  EditorSelection,
  EditorState,
  findClusterBreak,
  type Line,
  type Range,
} from "@codemirror/state";
import {
  Decoration,
  type DecorationSet,
  EditorView,
  keymap,
  ViewPlugin,
  type ViewUpdate,
  WidgetType,
} from "@codemirror/view";
import type { SyntaxNode } from "@lezer/common";
import {
  calloutAt,
  calloutOf,
  fenceRe,
  frontMatterEnd,
  itemsField,
  showMarkdown,
  shownEquations,
} from "./fields";
import {
  BulletWidget,
  CalloutWidget,
  FenceWidget,
  HeadingMarkWidget,
  QuoteMarkWidget,
  RuleWidget,
} from "./widgets/marks";
import { pageBreakRe } from "./widgets/pagebreak";
import { tocRe } from "./widgets/toc";

// Unless the Markdown is shown, its marks are replaced by nothing (or a
// heading's #s, a quote's >, a bullet, a rule). Each hidden range has a kind:
// "mark" around inline text, "prefix" before a line's text (heading, quote,
// bullet), "line" for a whole line (a rule, a code fence).
type HiddenKind = "mark" | "prefix" | "line";

interface PrefixMark {
  from: number;
  to: number;
  bullet: boolean;
  quote: boolean;
  level: number;
}

// linePrefix is the marks before a line's text that are hidden: an ATX
// heading's #s (level is its count), quote marks and bullets, each with the
// space after it. Indentation and numbers stay visible.
function linePrefix(state: EditorState, line: Line): PrefixMark[] {
  const tree = syntaxTree(state);
  const out: PrefixMark[] = [];
  let pos = line.from;
  for (;;) {
    while (pos < line.to && /[ \t]/.test(line.text[pos - line.from])) pos++;
    if (pos >= line.to) break;
    const n = tree.resolveInner(pos, 1);
    if (n.from !== pos) break;
    const heading = n.name === "HeaderMark" && /^ATXHeading/.test(n.parent?.name ?? "");
    const bullet = n.name === "ListMark" && n.parent?.parent?.name === "BulletList";
    // A `>` shows as typed until its space (or alone on a line inside a longer
    // quote), so the space it needs isn't hidden.
    const quote =
      n.name === "QuoteMark" &&
      (line.text[n.to - line.from] === " " ||
        (n.to === line.to && !!n.parent && (n.parent.from < line.from || n.parent.to > line.to)));
    if (!heading && !bullet && !quote) break;
    let to = n.to;
    if (heading) while (to < line.to && line.text[to - line.from] === " ") to++;
    else if (line.text[to - line.from] === " ") to++;
    out.push({ from: n.from, to, bullet, quote, level: heading ? n.to - n.from : 0 });
    pos = to;
  }
  return out;
}

// quoteOpensAt tells whether the `>` at pos is a quote's first.
function quoteOpensAt(state: EditorState, pos: number): boolean {
  const n = syntaxTree(state).resolveInner(pos, 1).parent;
  return n?.name === "Blockquote" && n.from === pos;
}

function prefixEnd(state: EditorState, line: Line): number {
  const p = linePrefix(state, line);
  return p.length ? p[p.length - 1].to : line.from;
}

// The hidden marks opening styled text, by the node they open.
const openingMarks: Record<string, string> = {
  EmphasisMark: "",
  StrikethroughMark: "",
  HighlightMark: "",
  CodeMark: "InlineCode",
  LinkMark: "Link",
};

// leadingMarksEnd is where the hidden opening marks (`**`, `[`, …) right after
// from end: the start of the text they style, drawn at the same spot as from.
function leadingMarksEnd(state: EditorState, from: number): number {
  const tree = syntaxTree(state);
  for (let p = from; ;) {
    const n = tree.resolveInner(p, 1);
    const parent = openingMarks[n.name];
    const open =
      n.from === p &&
      n.to > p &&
      parent !== undefined &&
      (!parent || (n.parent?.name === parent && n.parent.from === p));
    if (!open) return p;
    p = n.to;
  }
}

// deadLine tells whether line is shown whole as a widget, where the cursor
// can't usefully be: a rule, table of contents or page break ("block",
// deleted whole), a code fence or a callout's title bar.
function deadLine(state: EditorState, line: Line): "block" | "fence" | null {
  const indent = line.text.length - line.text.trimStart().length;
  for (
    let n: SyntaxNode | null = syntaxTree(state).resolveInner(line.from + indent, 1);
    n;
    n = n.parent
  ) {
    if (n.name === "HorizontalRule") return "block";
    if (
      n.name === "Blockquote" &&
      state.doc.lineAt(n.from).number === line.number &&
      calloutAt(state, n)
    )
      return "fence";
    if (n.name === "Paragraph") {
      const text = state.sliceDoc(n.from, n.to).trim();
      return n.parent?.name === "Document" && (tocRe.test(text) || pageBreakRe.test(text))
        ? "block"
        : null;
    }
    if (n.name === "FencedCode") {
      const open = state.doc.lineAt(n.from).number;
      if (open === line.number) return "fence";
      const close = state.doc.lineAt(n.to).number;
      return close === line.number && close > open && fenceRe.test(line.text) ? "fence" : null;
    }
  }
  return null;
}

// coverage tells whether a position is in the front matter or a figure, table
// or display equation shown as a widget, which stands in for its Markdown
// whole.
export function coverage(state: EditorState): (pos: number) => boolean {
  const fmEnd = state.field(frontMatterEnd);
  const spans: { from: number; to: number }[] = state
    .field(itemsField)
    .filter((x) => x.kind !== "equation" && x.prefix === undefined);
  spans.push(...shownEquations(state));
  spans.sort((a, b) => a.from - b.from);
  // They don't overlap: pos is in the last one starting at or before it, if any.
  return (pos) => {
    if (pos < fmEnd) return true;
    let lo = 0;
    let hi = spans.length;
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      if (spans[mid].from <= pos) lo = mid + 1;
      else hi = mid;
    }
    return lo > 0 && pos <= spans[lo - 1].to;
  };
}

const emptyPairs = ["**", "~~", "==", "*", "`"];

// emptyPairAt is the empty pair of marks the cursor is in (as a style
// button leaves them), or null.
function emptyPairAt(state: EditorState, pos: number): { from: number; to: number } | null {
  for (const s of emptyPairs) {
    if (pos >= s.length && state.sliceDoc(pos - s.length, pos + s.length) === s + s)
      return { from: pos - s.length, to: pos + s.length };
  }
  return null;
}

interface Hidden {
  deco: DecorationSet;
  atomic: DecorationSet;
}

function buildHidden(view: EditorView): Hidden {
  const state = view.state;
  if (state.facet(showMarkdown)) return { deco: Decoration.none, atomic: Decoration.none };
  const doc = state.doc;
  const deco: Range<Decoration>[] = [];
  const atomic: Range<Decoration>[] = [];
  const seen = new Set<string>();
  // The callout title bar last hidden: marks inside it are already gone.
  let head = { from: -1, to: -1 };
  const hide = (from: number, to: number, kind: HiddenKind, widget?: WidgetType) => {
    const key = `${from}:${to}`;
    if (from >= to || seen.has(key) || (from >= head.from && to <= head.to)) return;
    seen.add(key);
    const d = Decoration.replace({ widget, kind }).range(from, to);
    deco.push(d);
    atomic.push(d);
  };
  const fence = (line: Line, lang: string | null) => {
    hide(line.from, line.to, "line", new FenceWidget(lang));
    deco.push(Decoration.line({ class: "pw-code-fence" }).range(line.from));
  };
  const covered = coverage(state);
  const sel = state.selection.main;
  const pair = sel.empty ? emptyPairAt(state, sel.head) : null;

  for (const { from, to } of view.visibleRanges) {
    for (let p = from; p <= to;) {
      const line = doc.lineAt(p);
      if (!covered(line.from)) {
        for (const m of linePrefix(state, line)) {
          // Top-level H1–H3 marks are drawn by the state decorations.
          if (
            m.level &&
            m.level <= 3 &&
            syntaxTree(state).resolveInner(m.from, 1).parent?.parent?.name === "Document"
          ) {
            atomic.push(Decoration.replace({ kind: "prefix" }).range(m.from, m.to));
            continue;
          }
          hide(
            m.from,
            m.to,
            "prefix",
            m.level
              ? new HeadingMarkWidget(m.level, m.to - m.from > m.level)
              : m.bullet
                ? new BulletWidget()
                : m.quote && !calloutOf(state, m.from)
                  ? new QuoteMarkWidget(quoteOpensAt(state, m.from))
                  : undefined,
          );
        }
      }
      p = line.to + 1;
    }
    syntaxTree(state).iterate({
      from,
      to,
      enter: (n) => {
        if (n.name === "Document") return;
        if (covered(n.from)) return false;
        // The empty pair a style button left on a line of its own (`****`,
        // `~~~~`) reads as a rule or a fence until something is typed in it.
        if (
          pair &&
          (n.name === "HorizontalRule" || n.name === "FencedCode") &&
          doc.lineAt(n.from).to >= pair.to &&
          n.from <= pair.from
        )
          return false;
        switch (n.name) {
          case "HeaderMark": {
            // A closing run of #s; the opening one is part of the prefix.
            const parent = n.node.parent;
            if (parent && /^ATXHeading/.test(parent.name) && n.from > parent.from) {
              let start = n.from;
              while (start > parent.from && doc.sliceString(start - 1, start) === " ") start--;
              hide(start, n.to, "mark");
            }
            break;
          }
          case "EmphasisMark":
          case "StrikethroughMark":
          case "HighlightMark":
            hide(n.from, n.to, "mark");
            break;
          case "CodeMark":
            if (n.node.parent?.name === "InlineCode") hide(n.from, n.to, "mark");
            break;
          case "Escape":
            hide(n.from, n.from + 1, "mark");
            break;
          case "HorizontalRule":
            hide(n.from, n.to, "line", new RuleWidget());
            break;
          case "Link": {
            const url = n.node.getChild("URL");
            const marks = n.node.getChildren("LinkMark");
            // `](url)` broken across lines can't be hidden by a plugin: such a
            // link stays as written.
            if (!url || marks.length < 2 || doc.lineAt(marks[1].from).to < n.to) break;
            hide(marks[0].from, marks[0].to, "mark");
            hide(marks[1].from, n.to, "mark");
            if (marks[1].from > marks[0].to) {
              const title = doc.sliceString(url.from, url.to);
              deco.push(
                Decoration.mark({
                  class: "pw-link",
                  attributes: { title: `${title}\nClick to edit the link.` },
                }).range(marks[0].to, marks[1].from),
              );
            }
            break;
          }
          case "Blockquote": {
            const c = calloutAt(state, n.node);
            if (c) {
              hide(c.head.from, c.head.to, "line", new CalloutWidget(c.kind, c.title));
              head = c.head;
            }
            break;
          }
          case "FencedCode": {
            const open = doc.lineAt(n.from);
            const close = doc.lineAt(n.to);
            // All after the backticks, as the language field holds it.
            const mark = n.node.getChild("CodeMark");
            fence(open, mark ? doc.sliceString(mark.to, open.to) : "");
            if (close.number > open.number && fenceRe.test(close.text)) fence(close, null);
            return false;
          }
        }
      },
    });
  }

  // A style button with nothing selected leaves an empty pair to type into.
  if (pair) {
    const half = (pair.to - pair.from) / 2;
    deco.push(Decoration.replace({}).range(pair.from, pair.from + half));
    deco.push(Decoration.replace({}).range(pair.to - half, pair.to));
  }
  return {
    deco: Decoration.set(deco, true),
    atomic: Decoration.set(atomic, true),
  };
}

export const hiddenMarks = ViewPlugin.fromClass(
  class {
    hidden: Hidden;
    constructor(view: EditorView) {
      this.hidden = buildHidden(view);
    }
    update(u: ViewUpdate) {
      if (
        u.docChanged ||
        u.viewportChanged ||
        u.selectionSet ||
        syntaxTree(u.state) !== syntaxTree(u.startState) ||
        u.state.facet(showMarkdown) !== u.startState.facet(showMarkdown)
      )
        this.hidden = buildHidden(u.view);
    }
  },
  {
    decorations: (v) => v.hidden.deco,
    provide: (p) =>
      EditorView.atomicRanges.of((v) => v.plugin(p)?.hidden.atomic ?? Decoration.none),
  },
);

// hiddenAt is the hidden range ending (dir -1) or starting (dir 1) at pos.
function hiddenAt(
  view: EditorView,
  pos: number,
  dir: -1 | 1,
): { from: number; to: number; kind: HiddenKind } | null {
  const set = view.plugin(hiddenMarks)?.hidden.atomic;
  let found: { from: number; to: number; kind: HiddenKind } | null = null;
  set?.between(pos, pos, (from, to, d) => {
    if (dir < 0 ? to === pos && from < pos : from === pos && to > pos) {
      found = { from, to, kind: d.spec.kind };
      return false;
    }
  });
  return found;
}

// settle moves a cursor out of places hidden marks make meaningless: off a
// rule or code fence line (onward, in the direction it was going), and past
// a line's hidden prefix, so typing lands in the text.
function settle(state: EditorState, pos: number, forward: boolean, moved: boolean): number {
  // The properties are edited in their dialog, never in place.
  const fmEnd = state.field(frontMatterEnd);
  if (pos < fmEnd) return fmEnd;
  // An empty pair a style button left stays to be typed into, even where it
  // reads as a rule or a fence.
  if (emptyPairAt(state, pos)) return pos;
  const covered = coverage(state);
  for (let i = 0; i < 8; i++) {
    const line = state.doc.lineAt(pos);
    if (covered(line.from)) return pos;
    if (deadLine(state, line)) {
      const next = forward ? line.to + 1 : line.from - 1;
      if (next < 0 || next > state.doc.length) forward = !forward;
      else pos = next;
      continue;
    }
    const start = prefixEnd(state, line);
    // A cursor put (not typed) right after a line's opening marks goes before
    // them, so a quote, heading or bullet typed there isn't styled text.
    if (moved && pos > start && pos === leadingMarksEnd(state, start)) return start;
    return Math.max(pos, start);
  }
  return pos;
}

// cursorBlock moves the cursor to the end (forward) or start of the block it's
// in (a paragraph, heading, quote or callout, list item, code block…) or,
// already there, of the next or previous; with extend, the selection grows to
// it. Ends and starts are where the cursor settles, past hidden marks.
export function cursorBlock(view: EditorView, forward: boolean, extend = false) {
  const { state } = view;
  const { head, anchor } = state.selection.main;
  const fmEnd = state.field(frontMatterEnd);
  const at = (pos: number, fwd: boolean) =>
    state.facet(showMarkdown) ? pos : settle(state, pos, fwd, true);
  const tree = ensureSyntaxTree(state, state.doc.length, 200) ?? syntaxTree(state);
  let to = forward ? state.doc.length : at(fmEnd, true);
  find: for (let n = tree.topNode.firstChild; n; n = n.nextSibling) {
    if (n.to <= fmEnd) continue;
    // A list's blocks are its items.
    const list = n.name === "BulletList" || n.name === "OrderedList";
    for (let b: SyntaxNode | null = list ? n.firstChild : n; b; b = list ? b.nextSibling : null) {
      if (list && b.name !== "ListItem") continue;
      if (forward) {
        const end = at(b.to, false);
        if (end > head) {
          to = end;
          break find;
        }
      } else {
        const start = at(b.from, true);
        if (start >= head) break find;
        to = start;
      }
    }
  }
  view.dispatch({
    selection: EditorSelection.single(extend ? anchor : to, to),
    scrollIntoView: true,
    userEvent: "select",
  });
  return true;
}

// cursorHeading moves the cursor to the start of the next (forward) or
// previous heading's text, or, with none, the document's end or start; with
// extend, the selection grows to it.
export function cursorHeading(view: EditorView, forward: boolean, extend = false) {
  const { state } = view;
  const { head, anchor } = state.selection.main;
  const fmEnd = state.field(frontMatterEnd);
  const at = (pos: number) => (state.facet(showMarkdown) ? pos : settle(state, pos, true, true));
  const tree = ensureSyntaxTree(state, state.doc.length, 200) ?? syntaxTree(state);
  let to = forward ? state.doc.length : at(fmEnd);
  for (let n = tree.topNode.firstChild; n; n = n.nextSibling) {
    if (n.to <= fmEnd || !/Heading/.test(n.name)) continue;
    const start = at(n.from);
    if (forward && start > head) {
      to = start;
      break;
    }
    if (!forward) {
      if (start >= head) break;
      to = start;
    }
  }
  view.dispatch({
    selection: EditorSelection.single(extend ? anchor : to, to),
    scrollIntoView: true,
    userEvent: "select",
  });
  return true;
}

export const settleCursor = EditorState.transactionFilter.of((tr) => {
  if (!tr.selection || tr.state.facet(showMarkdown)) return tr;
  const sel = tr.state.selection.main;
  if (!sel.empty) return tr;
  const pos = settle(
    tr.state,
    sel.head,
    sel.head >= tr.startState.selection.main.head,
    !tr.docChanged,
  );
  return pos === sel.head ? tr : [tr, { selection: { anchor: pos }, sequential: true }];
});

// typedFence turns ``` (or ~~~) typed on a line of its own into a whole code
// block, its language field focused: a lone fence would take the rest of the
// document, and its line is one the cursor can't stay on.
export const typedFence = EditorView.inputHandler.of((view, from, to, text) => {
  const state = view.state;
  if (state.facet(showMarkdown) || from !== to || (text !== "`" && text !== "~")) return false;
  const line = state.doc.lineAt(from);
  const typed = line.text + text;
  if (from !== line.to || typed !== text.repeat(3) || coverage(state)(line.from)) return false;
  for (let n: SyntaxNode | null = syntaxTree(state).resolveInner(line.from, 1); n; n = n.parent)
    if (n.name === "FencedCode") return false; // closing a block
  view.dispatch({
    // At the end, with a line after it to go on writing.
    changes: { from, insert: `${text}\n\n${typed}${from === state.doc.length ? "\n" : ""}` },
    selection: { anchor: from + 2 },
    userEvent: "input.type",
  });
  const { node } = view.domAtPos(line.from);
  (node instanceof Element ? node : node.parentElement)
    ?.closest(".cm-line")
    ?.querySelector<HTMLInputElement>(".pw-fence-lang")
    ?.focus();
  return true;
});

// typedBesideBlock keeps text typed, pasted or dropped on an empty line right
// next to a block shown as a widget (a figure, table, equation, page break,
// table of contents) out of that block's paragraph, which would undo it, by
// putting a blank line between.
export const typedBesideBlock = [
  EditorView.inputHandler.of((view, from, to, text) => {
    if (from !== to) return false;
    const spec = besideBlock(view.state, from, text, "input.type");
    if (spec) view.dispatch(spec);
    return !!spec;
  }),
  EditorState.transactionFilter.of((tr) => {
    const event = tr.isUserEvent("input.paste")
      ? "input.paste"
      : tr.isUserEvent("input.drop")
        ? "input.drop"
        : null;
    if (!event) return tr;
    let insert: { from: number; text: string } | null = null;
    let count = 0;
    tr.changes.iterChanges((fromA, toA, _fromB, _toB, inserted) => {
      count++;
      if (fromA === toA) insert = { from: fromA, text: inserted.toString() };
    });
    if (count !== 1 || !insert) return tr;
    const { from, text } = insert;
    return besideBlock(tr.startState, from, text, event) ?? tr;
  }),
];

function besideBlock(state: EditorState, from: number, text: string, userEvent: string) {
  if (state.facet(showMarkdown)) return null;
  const line = state.doc.lineAt(from);
  if (line.text.trim() !== "") return null;
  const covered = coverage(state);
  const isBlock = (n: number) => {
    if (n < 1 || n > state.doc.lines) return false;
    const l = state.doc.line(n);
    return covered(l.from) || deadLine(state, l) === "block";
  };
  const above = isBlock(line.number - 1);
  const below = isBlock(line.number + 1);
  if (!above && !below) return null;
  const before = above ? "\n" : "";
  return {
    changes: { from: line.from, to: line.to, insert: `${before}${text}${below ? "\n" : ""}` },
    selection: { anchor: line.from + before.length + text.length },
    scrollIntoView: true,
    userEvent,
  };
}

// moveChar moves the cursor one character, stepping over hidden marks as if
// they weren't there. Marks at the end (or start) of a line are a step of
// their own, out of (or into) the styled text, before the line break.
function moveChar(view: EditorView, forward: boolean, extend: boolean): boolean {
  const state = view.state;
  if (state.facet(showMarkdown)) return false;
  const sel = state.selection.main;
  if (!extend && !sel.empty) return false;
  let p = sel.head;
  let last: HiddenKind | null = null;
  for (let r; (r = hiddenAt(view, p, forward ? 1 : -1)) && r.kind !== "line";) {
    p = forward ? r.to : r.from;
    last = r.kind;
  }
  const line = state.doc.lineAt(p);
  const edge = forward ? p === line.to : p === line.from;
  if (last === "mark" && edge) {
    // Stop here: past the marks, before the line break.
  } else if (forward && p < state.doc.length)
    p = p === line.to ? p + 1 : line.from + findClusterBreak(line.text, p - line.from, true);
  else if (!forward && p > 0) {
    p = p === line.from ? p - 1 : line.from + findClusterBreak(line.text, p - line.from, false);
    // Into a line's hidden prefix: on to the end of the line before.
    const at = state.doc.lineAt(p);
    if (p < prefixEnd(state, at) && at.from > 0) p = at.from - 1;
  }
  // Not into a widget standing in for text (a reference, a figure): past it.
  for (const atomic of state.facet(EditorView.atomicRanges)) {
    atomic(view).between(p, p, (a, b) => {
      if (a < p && p < b) p = forward ? b : a;
    });
  }
  if (p === sel.head) return false;
  view.dispatch({
    selection: EditorSelection.single(extend ? sel.anchor : p, p),
    scrollIntoView: true,
    userEvent: "select",
  });
  return true;
}

const wrapperMark: Record<string, string> = {
  Emphasis: "EmphasisMark",
  StrongEmphasis: "EmphasisMark",
  Strikethrough: "StrikethroughMark",
  Highlight: "HighlightMark",
  InlineCode: "CodeMark",
  Link: "LinkMark",
};

// emptied is the styled text or link that deleting from..to would leave
// empty (so it goes whole, marks and all), or null.
function emptied(
  state: EditorState,
  from: number,
  to: number,
): { from: number; to: number } | null {
  for (let n: SyntaxNode | null = syntaxTree(state).resolveInner(from, 1); n; n = n.parent) {
    const mark = wrapperMark[n.name];
    if (!mark) continue;
    const marks = n.getChildren(mark);
    if (marks.length < 2) continue;
    const close = n.name === "Link" ? marks[1] : marks[marks.length - 1];
    if (marks[0].to === from && close.from === to) return { from: n.from, to: n.to };
  }
  return null;
}

// deleteChar deletes the character before (or after) the cursor as it reads,
// past hidden marks: a heading, quote or bullet goes whole from the start of
// its text, a rule from the line after, styled text with its last character,
// and a widget standing in for text (a reference, a footnote mark) whole.
// Code fences are stepped into, not broken.
function deleteChar(view: EditorView, forward: boolean): boolean {
  const state = view.state;
  if (state.facet(showMarkdown)) return false;
  const sel = state.selection.main;
  if (!sel.empty) return false;
  const doc = state.doc;
  const del = (from: number, to: number) => {
    view.dispatch({
      changes: { from, to },
      scrollIntoView: true,
      userEvent: forward ? "delete.forward" : "delete.backward",
    });
    return true;
  };
  const head = sel.head;
  const pair = emptyPairAt(state, head);
  if (pair) return del(pair.from, pair.to);

  let p = head;
  for (let r; (r = hiddenAt(view, p, forward ? 1 : -1));) {
    if (r.kind === "prefix" && !forward) return del(r.from, r.to);
    if (r.kind !== "mark") break;
    p = forward ? r.to : r.from;
  }
  const line = doc.lineAt(p);
  if (forward ? p === line.to : p === line.from) {
    if (forward ? p >= doc.length : p <= 0) return p !== head;
    const other = doc.lineAt(forward ? p + 1 : p - 1);
    const dead = coverage(state)(other.from) ? null : deadLine(state, other);
    if (dead === "block") return del(forward ? p : other.from, forward ? other.to : p);
    if (dead === "fence") {
      const into = forward ? Math.min(other.to + 1, doc.length) : Math.max(other.from - 1, 0);
      view.dispatch({ selection: { anchor: into }, scrollIntoView: true });
      return true;
    }
    if (p === head) return false;
    return forward ? del(p, p + 1) : del(p - 1, p);
  }
  const q = line.from + findClusterBreak(line.text, p - line.from, forward);
  let [from, to] = forward ? [p, q] : [q, p];
  const whole = emptied(state, from, to);
  if (whole) return del(whole.from, whole.to);
  for (const atomic of state.facet(EditorView.atomicRanges)) {
    atomic(view).between(from, to, (a, b) => {
      if (a < to && b > from) [from, to] = [Math.min(from, a), Math.max(to, b)];
    });
  }
  return del(from, to);
}

export const hiddenKeymap = keymap.of([
  {
    key: "ArrowLeft",
    run: (v) => moveChar(v, false, false),
    shift: (v) => moveChar(v, false, true),
  },
  {
    key: "ArrowRight",
    run: (v) => moveChar(v, true, false),
    shift: (v) => moveChar(v, true, true),
  },
  { key: "Backspace", run: (v) => deleteChar(v, false) },
  { key: "Delete", run: (v) => deleteChar(v, true) },
]);
