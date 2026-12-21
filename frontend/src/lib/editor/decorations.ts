// The decorations standing in for Markdown: the properties card, figures,
// tables, equations, cross-references and footnotes, and the block styles of
// lines.

import { syntaxTree } from "@codemirror/language";
import {
  EditorState,
  type Extension,
  type Range,
  RangeSetBuilder,
  StateField,
  Transaction,
} from "@codemirror/state";
import {
  Decoration,
  type DecorationSet,
  EditorView,
  ViewPlugin,
  type ViewUpdate,
} from "@codemirror/view";
import {
  type FootnoteMark,
  type Item,
  kindName,
  parseTable,
  type Table,
  readFrontMatter,
} from "@/lib/markdown";
import {
  crossRefs,
  footnotesField,
  glued,
  frontMatterEnd,
  itemsField,
  equationsField,
  parsedTo,
  plainEdit,
  showMarkdown,
  shownEquations,
  touches,
  typedEquation,
  textOf,
  topBlocks,
  redraw,
  calloutAt,
} from "./fields";
import { coverage } from "./hidden";
import { blockHeights, keepSized, wrapping } from "./wrapping";
import type { Handlers } from "./types";
import { EquationWidget } from "./widgets/equation";
import { FigureWidget } from "./widgets/figure";
import { HeadingMarkWidget } from "./widgets/marks";
import { FootnoteMarkWidget, NoteHeadWidget } from "./widgets/footnotes";
import { PropertiesCard } from "./widgets/properties";
import { RefWidget } from "./widgets/refs";
import { TableBar } from "./widgets/table";
import { captionParts } from "./widgets/caption";
import { pageBreakRe, pageBreaks, PageBreakWidget } from "./widgets/pagebreak";
import { tocBlocks, TocWidget } from "./widgets/toc";

interface Decos {
  deco: DecorationSet;
  atomic: DecorationSet;
  parsedTo: number; // how far the syntax tree reached when they were built
}

// shownDate is the date as the document shows it: `today` is today's date,
// written as internal/doc writes it ("January 2, 2006").
const dateFormat = new Intl.DateTimeFormat("en-US", {
  month: "long",
  day: "numeric",
  year: "numeric",
});
function shownDate(date: string | undefined): string | undefined {
  if (date?.trim().toLowerCase() !== "today") return date;
  return dateFormat.format(new Date());
}

// Tables read by their Markdown, shared by the builds (never changed in
// place): every build read every table again, a quarter of an Enter's work
// in a long document.
const tables = new Map<string, Table>();
function tableOf(src: string): Table {
  let t = tables.get(src);
  if (!t) {
    if (tables.size > 5000) tables.clear();
    tables.set(src, (t = parseTable(src)));
  }
  return t;
}

function buildDecorations(state: EditorState, handlers: Handlers): Decos {
  // Shown Markdown is plain text.
  if (state.facet(showMarkdown))
    return { deco: Decoration.none, atomic: Decoration.none, parsedTo: state.doc.length };
  const doc = state.doc;
  const items = state.field(itemsField);
  // The first of a label wins, as in internal/doc.
  const labels = new Map<string, Item>();
  for (const x of items) if (x.label && !labels.has(x.label)) labels.set(x.label, x);
  const ranges: {
    from: number;
    to: number;
    deco: Decoration;
    atomic?: boolean;
  }[] = [];

  const text = textOf(doc);
  const fm = readFrontMatter(text);
  if (fm.to === 0) {
    // No properties yet (a new document, or one on the default template):
    // the card still sits on top, so they can be added.
    ranges.push({
      from: 0,
      to: 0,
      deco: Decoration.widget({
        widget: new PropertiesCard("", "", handlers),
        block: true,
        side: -1,
      }),
    });
  } else {
    const by = [fm.meta.author, fm.meta.topic, shownDate(fm.meta.date)].filter(Boolean).join(" · ");
    const end = doc.lineAt(Math.max(fm.to - 1, 0)).to;
    ranges.push({
      from: 0,
      to: end,
      deco: Decoration.replace({
        widget: new PropertiesCard(fm.meta.title, by, handlers),
        block: true,
      }),
      atomic: true,
    });
  }

  // Figures, tables and display equations replace their Markdown; nothing
  // else is decorated inside them. Those in lists and quotes stay as their
  // Markdown.
  for (const it of items) {
    if (it.kind === "equation" || it.prefix !== undefined) continue;
    if (it.kind === "figure") {
      ranges.push({
        from: it.from,
        to: it.to,
        deco: Decoration.replace({
          widget: new FigureWidget(it, handlers, captionParts(state, it.caption)),
          block: true,
        }),
        atomic: true,
      });
    } else {
      const table = tableOf(text.slice(it.tableFrom!, it.tableTo!));
      ranges.push({
        from: it.from,
        to: it.to,
        deco: Decoration.replace({
          widget: new TableBar(it, handlers, table, captionParts(state, it.caption)),
          block: true,
        }),
        atomic: true,
      });
    }
  }
  const numbers = new Map<number, number>();
  for (const x of items) if (x.kind === "equation") numbers.set(x.from, x.number);
  for (const eq of shownEquations(state)) {
    const n = numbers.get(eq.from) ?? 0;
    ranges.push({
      from: eq.from,
      to: eq.to,
      deco: Decoration.replace({ widget: new EquationWidget(eq, n, handlers), block: true }),
      atomic: true,
    });
  }
  for (const t of tocBlocks(state)) {
    if (t.from < fm.to) continue;
    ranges.push({
      from: t.from,
      to: t.to,
      deco: Decoration.replace({ widget: new TocWidget(t.depth, t.title, handlers), block: true }),
      atomic: true,
    });
  }
  for (const p of pageBreaks(state)) {
    if (p.from < fm.to) continue;
    ranges.push({
      from: p.from,
      to: p.to,
      deco: Decoration.replace({ widget: new PageBreakWidget(handlers) }),
      atomic: true,
    });
  }

  const out = coverage(state);
  // Only state decorations contribute to offscreen height. Give the taller
  // headings their mark here; hiddenMarks still handles cursor movement.
  for (const n of topBlocks(state).headings) {
    if (out(n.from)) continue;
    const mark = n.firstChild!;
    const level = mark.to - mark.from;
    const start = doc.lineAt(mark.from).from;
    ranges.push({
      from: start,
      to: start,
      deco: Decoration.line({ class: `pw-h pw-h${level}` }),
    });
    let to = mark.to;
    while (text[to] === " ") to++;
    ranges.push({
      from: mark.from,
      to,
      deco: Decoration.replace({
        widget: new HeadingMarkWidget(level, to > mark.to),
      }),
    });
  }

  // Cross-references and footnote marks, outside code and math.
  for (const r of crossRefs(state)) {
    if (out(r.from)) continue;
    const target = labels.get(r.label);
    const text = target ? `${kindName[target.kind]} ${target.number}` : `?? ${r.label}`;
    const g = glued(doc, r.from, r.to);
    if (g) ranges.push({ from: g.from, to: g.to, deco: g.value });
    ranges.push({
      from: r.from,
      to: r.to,
      deco: Decoration.replace({
        widget: new RefWidget(r.label, text, !!target, handlers),
      }),
      atomic: true,
    });
  }
  const { marks, notes } = state.field(footnotesField);
  const noteText = new Map<string, string>();
  for (const n of notes) if (!noteText.has(n.label)) noteText.set(n.label, n.text);
  for (const m of marks) {
    if (out(m.from)) continue;
    if (m.inNote) {
      // A note within a note is printed in brackets (Word, the web) or as
      // a note of its own: its mark stays as written.
      ranges.push({ from: m.from, to: m.to, deco: Decoration.mark({ class: "pw-footnote-ref" }) });
      continue;
    }
    ranges.push({
      from: m.from,
      to: m.to,
      deco: Decoration.replace({
        widget: new FootnoteMarkWidget(m.label, m.number, noteText.get(m.label) ?? null, handlers),
      }),
      atomic: true,
    });
  }
  // Notes: smaller text, the `[^label]: ` shown as the note's number, and a
  // rule above each run of notes (with only blank lines between them).
  const first = new Map<string, FootnoteMark>();
  for (const m of marks)
    if (!first.has(m.label) || (first.get(m.label)!.inNote && !m.inNote)) first.set(m.label, m);
  let prevLast = -1; // last line of the note before
  for (const n of notes) {
    if (out(n.from)) continue;
    const last = doc.lineAt(Math.max(n.to, n.textFrom)).number;
    let starts = prevLast < 0;
    for (let l = prevLast + 1; !starts && l < n.line; l++) starts = doc.line(l).text.trim() !== "";
    prevLast = last;
    for (let l = n.line; l <= last; l++) {
      const at = doc.line(l).from;
      const cls = l === n.line && starts ? "pw-note-line pw-notes-start" : "pw-note-line";
      ranges.push({ from: at, to: at, deco: Decoration.line({ class: cls }) });
    }
    const mark = first.get(n.label);
    ranges.push({
      from: n.from,
      to: n.textFrom,
      deco: Decoration.replace({
        widget: new NoteHeadWidget(n.label, mark && !mark.inNote ? mark.number : 0, !!mark),
      }),
      atomic: true,
    });
  }

  ranges.sort((a, b) => a.from - b.from || a.deco.startSide - b.deco.startSide);
  const all = new RangeSetBuilder<Decoration>();
  const atomic = new RangeSetBuilder<Decoration>();
  for (const r of ranges) {
    all.add(r.from, r.to, r.deco);
    if (r.atomic) atomic.add(r.from, r.to, r.deco);
  }
  return { deco: all.finish(), atomic: atomic.finish(), parsedTo: parsedTo(state) };
}

// moved is d moved along an edit that changes none of them: typing plain
// text away from them, which leaves every item, equation and footnote (and
// so their numbers) as it was. Otherwise null: they're built again.
function moved(d: Decos, tr: Transaction): Decos | null {
  const a = tr.startState;
  const b = tr.state;
  if (!plainEdit(tr.changes, a.doc, b.doc) || touches(d.deco, tr.changes)) return null;
  const fa = a.field(footnotesField);
  const fb = b.field(footnotesField);
  if (
    a.field(itemsField).length !== b.field(itemsField).length ||
    a.field(equationsField).length !== b.field(equationsField).length ||
    fa.marks.length !== fb.marks.length ||
    fa.notes.length !== fb.notes.length
  )
    return null;
  // A note's text shows on its marks: those of the notes edited are drawn
  // again (building everything again took 30–50ms a key in a 1 MB document).
  const edited = new Set<string>();
  tr.changes.iterChangedRanges((fromA, toA) => {
    for (const n of fa.notes) if (n.from <= toA && n.to >= fromA) edited.add(n.label);
  });
  // Typing the last letter of `\pagebreak` is plain text, but makes one.
  let pageBreak = false;
  tr.changes.iterChangedRanges((_fa, _ta, fromB) => {
    pageBreak ||= pageBreakRe.test(b.doc.lineAt(fromB).text.trim());
  });
  if (pageBreak) return null;
  let deco = d.deco.map(tr.changes);
  let atomic = d.atomic.map(tr.changes);
  if (edited.size) {
    const text = new Map<string, string>();
    for (const n of fb.notes)
      if (edited.has(n.label) && !text.has(n.label)) text.set(n.label, n.text);
    const add: Range<Decoration>[] = [];
    for (const m of fb.marks) {
      if (!edited.has(m.label) || m.inNote) continue;
      deco.between(m.from, m.to, (from, to, v) => {
        const w = v.spec.widget;
        if (from === m.from && to === m.to && w instanceof FootnoteMarkWidget)
          add.push(
            Decoration.replace({
              widget: new FootnoteMarkWidget(
                w.label,
                w.number,
                text.get(m.label) ?? null,
                w.handlers,
              ),
            }).range(from, to),
          );
      });
    }
    if (add.length) {
      const at = new Set(add.map((a) => a.from));
      // In both sets: the marks are atomic.
      const swap = {
        filterFrom: Math.min(...at),
        filterTo: Math.max(...add.map((a) => a.to)),
        filter: (from: number, _to: number, v: Decoration) =>
          !(v.spec.widget instanceof FootnoteMarkWidget && at.has(from)),
        add,
        sort: true,
      };
      deco = deco.update(swap);
      atomic = atomic.update(swap);
    }
  }
  return {
    deco,
    atomic,
    parsedTo: tr.changes.mapPos(d.parsedTo, 1),
  };
}

export function decorations(handlers: Handlers): Extension {
  const field = StateField.define<Decos>({
    create: (s) => buildDecorations(s, handlers),
    update(d, tr: Transaction) {
      // Built again, keeping the heights measured offscreen (see keepSized).
      const rebuild = () => {
        const fresh = buildDecorations(tr.state, handlers);
        const old = tr.docChanged ? d.deco.map(tr.changes) : d.deco;
        return { ...fresh, deco: keepSized(old, fresh.deco) };
      };
      if (
        tr.state.field(typedEquation) !== tr.startState.field(typedEquation) ||
        tr.state.facet(showMarkdown) !== tr.startState.facet(showMarkdown) ||
        tr.effects.some((e) => e.is(redraw))
      )
        return rebuild();
      if (tr.docChanged) return moved(d, tr) ?? rebuild();
      // Parsed further: code there hides references.
      if (parsedTo(tr.state) > d.parsedTo) return rebuild();
      // Measuring sends several batches at once (see wrapping's run).
      let deco = d.deco;
      for (const e of tr.effects) {
        if (e.is(blockHeights)) {
          const { from, to, add } = e.value;
          deco = deco.update({
            filterFrom: from,
            filterTo: to,
            filter: (pos, end, deco) => pos === end || !deco.spec.block || !add.has(pos),
            add: [...add.values()],
            sort: true,
          });
        }
      }
      return deco === d.deco ? d : { ...d, deco };
    },
    provide: (f) => [
      EditorView.decorations.from(f, (d) => d.deco),
      wrapping((s) => s.field(f).deco),
      EditorView.atomicRanges.of((v) => v.state.field(f).atomic),
    ],
  });
  return field;
}

// Block-level line styling from the syntax tree: headings, quotes, code, math.
const blockLineClass: Partial<Record<string, string>> = {
  Blockquote: "pw-quote-line",
  FencedCode: "pw-code-line",
  BlockMath: "pw-math-line",
};
export const lineStyles = ViewPlugin.fromClass(
  class {
    decorations: DecorationSet;
    constructor(view: EditorView) {
      this.decorations = this.build(view);
    }
    update(u: ViewUpdate) {
      if (
        u.docChanged ||
        u.viewportChanged ||
        syntaxTree(u.state) !== syntaxTree(u.startState) ||
        u.state.facet(showMarkdown) !== u.startState.facet(showMarkdown)
      )
        this.decorations = this.build(u.view);
    }
    build(view: EditorView) {
      const b = new RangeSetBuilder<Decoration>();
      const seen = new Set<number>();
      const add = (pos: number, cls: string) => {
        const line = view.state.doc.lineAt(pos);
        if (seen.has(line.from)) return;
        seen.add(line.from);
        b.add(line.from, line.from, Decoration.line({ class: cls }));
      };
      // Shown Markdown dims its front matter (otherwise a card covers it).
      if (view.state.facet(showMarkdown)) {
        const end = view.state.field(frontMatterEnd);
        for (let p = 0; p < end;) {
          add(p, "pw-meta-line");
          p = view.state.doc.lineAt(p).to + 1;
        }
      }
      for (const { from, to } of view.visibleRanges) {
        syntaxTree(view.state).iterate({
          from,
          to,
          enter: (n) => {
            const h = /^ATXHeading(\d)$/.exec(n.name);
            const callout = n.name === "Blockquote" ? calloutAt(view.state, n.node) : null;
            const cls = callout
              ? `pw-callout-line pw-callout-${callout.kind}`
              : blockLineClass[n.name];
            if (h) {
              if (+h[1] > 3 || n.node.parent?.name !== "Document" || view.state.facet(showMarkdown))
                add(n.from, `pw-h pw-h${h[1]}`);
            } else if (cls) {
              for (let p = Math.max(n.from, from); p <= Math.min(n.to, to);) {
                const line = view.state.doc.lineAt(p);
                const head = callout && line.from <= n.from ? " pw-callout-head" : "";
                if (line.from >= from && line.from <= to) add(line.from, cls + head);
                p = line.to + 1;
              }
              return false;
            }
          },
        });
      }
      return b.finish();
    }
  },
  { decorations: (v) => v.decorations },
);
