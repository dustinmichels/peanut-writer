// Measure offscreen content a few lines at a time. Only direct decorations
// feed CodeMirror's height map; view plugins alone are too late for that.
import { forceParsing, syntaxTree } from "@codemirror/language";
import { type EditorState, type Range, RangeSet, StateEffect, StateField } from "@codemirror/state";
import {
  Decoration,
  type DecorationSet,
  EditorView,
  ViewPlugin,
  type ViewUpdate,
  WidgetType,
} from "@codemirror/view";
import { calloutAt, equationsField, showMarkdown } from "./fields";
import { FigureWidget, figureHeights } from "./widgets/figure";
import { TableBar, tableHeights } from "./widgets/table";
import { EquationWidget, equationHeights } from "./widgets/equation";
import { FootnoteMarkWidget } from "./widgets/footnotes";
import { RefWidget } from "./widgets/refs";

class WrapHeight extends WidgetType {
  constructor(readonly height: number) {
    super();
  }
  get estimatedHeight() {
    return this.height;
  }
  eq(other: WrapHeight) {
    return this.estimatedHeight === other.estimatedHeight;
  }
  toDOM() {
    const el = document.createElement("span");
    el.hidden = true;
    return el;
  }
}

// Keep the original widget's editing and drag handlers, replacing only its estimate.
class SizedBlock extends WidgetType {
  constructor(
    readonly block: FigureWidget | TableBar | EquationWidget,
    readonly height: number,
  ) {
    super();
  }
  get estimatedHeight() {
    return this.height;
  }
  // Built again, the same block of the same height is unchanged: otherwise
  // every rebuild of the decorations (an Enter) changed every measured block,
  // and CodeMirror redid the heights of the whole document (80ms on 1 MB).
  eq(o: SizedBlock) {
    return (
      o.height === this.height &&
      o.block.constructor === this.block.constructor &&
      (this.block as WidgetType).eq(o.block)
    );
  }
  toDOM(view: EditorView) {
    return this.block.toDOM(view);
  }
}

// keepSized gives the blocks of fresh, decorations just built again, the
// measured heights they had in old (mapped to the same document).
export function keepSized(old: DecorationSet, fresh: DecorationSet): DecorationSet {
  const add: Range<Decoration>[] = [];
  old.between(0, 1e9, (from, to, d) => {
    const s = d.spec.widget;
    if (!(s instanceof SizedBlock)) return;
    fresh.between(from, from, (f, t, n) => {
      const w = n.spec.widget;
      if (
        f === from &&
        t === to &&
        n.spec.block &&
        w?.constructor === s.block.constructor &&
        w.eq(s.block)
      )
        add.push(
          Decoration.replace({ block: true, widget: new SizedBlock(w, s.height) }).range(from, to),
        );
    });
  });
  if (!add.length) return fresh;
  const at = new Set(add.map((a) => a.from));
  return fresh.update({
    filter: (from, _to, d) => !(d.spec.block && d.spec.widget && at.has(from)),
    add,
  });
}

type Batch = { from: number; to: number };
export const blockHeights = StateEffect.define<Batch & { add: Map<number, Range<Decoration>> }>();
const measured = StateEffect.define<Batch & { add: Range<Decoration>[] }>();
const heights = StateField.define<DecorationSet>({
  create: () => Decoration.none,
  update(value, tr) {
    // Measuring sends several batches at once (see run).
    let got = false;
    for (const e of tr.effects)
      if (e.is(measured)) {
        const { from, to, add } = e.value;
        value = value.update({ filterFrom: from, filterTo: to, filter: () => false, add });
        got = true;
      }
    if (got) return value;
    if (tr.state.facet(showMarkdown) !== tr.startState.facet(showMarkdown)) return Decoration.none;
    if (!tr.docChanged || !value.size) return value;
    tr.changes.iterChangedRanges((from, to) => {
      value = value.update({
        filterFrom: tr.startState.doc.lineAt(from).from,
        filterTo: to,
        filter: () => false,
      });
    });
    return value.map(tr.changes);
  },
  provide: (field) => EditorView.decorations.from(field),
});

// Only fingerprints and dimensions go to disk, never the document or pictures.
const cacheKey = "editor-layout-v1";
function fingerprint(text: string, seed: number) {
  let h = seed;
  for (let i = 0; i < text.length; i++) h = Math.imul(h ^ text.charCodeAt(i), 16777619);
  return h >>> 0;
}
function loadCache(): Map<number, number> {
  try {
    const saved = JSON.parse(localStorage.getItem(cacheKey) ?? "[]");
    const cache = new Map<number, number>();
    for (const [key, height] of saved) {
      if (Number.isInteger(key) && Number.isFinite(height) && height > 0) cache.set(key, height);
    }
    return cache;
  } catch {
    return new Map();
  } // Storage can be disabled or cleared.
}

// sampleHTML is a line of prose as the editor shows it, near enough to wrap
// where it does: marks hidden, bold bold, code and math mono, references and
// footnote marks as their widgets show them (refs, marks: in order; "Figure
// 100" wraps where "Figure 99" didn't). Plain text wrapped a row early or
// late in about one paragraph in ten.
const escapes: Record<string, string> = { "&": "&amp;", "<": "&lt;", ">": "&gt;" };
const escape = (s: string) => s.replace(/[&<>]/g, (c) => escapes[c]);
const refNames: Record<string, string> = { fig: "Figure", tbl: "Table", eq: "Equation" };
function sampleHTML(text: string, refs: string[] = [], marks: string[] = []): string {
  let r = 0;
  let m = 0;
  return (
    escape(text)
      // Punctuation after a reference stays with it (see glued).
      .replace(
        /(^|[^\w])@(fig|tbl|eq):[\w-]*\w([.,;:!?)\]}”’»]*)/g,
        (_, pre, kind, punct) =>
          `${pre}<span class="pw-nowrap"><span class="pw-ref">${escape(refs[r++] ?? `${refNames[kind]} 00`)}</span>${punct}</span>`,
      )
      .replace(
        /(?<!\\)\[\^[^\]\s]+\]/g,
        () => `<span class="pw-footnote-ref pw-footnote-mark">${marks[m++] ?? "0"}</span>`,
      )
      .replace(/!?\[([^\]]*)\]\([^)]*\)/g, "$1")
      .replace(
        /`([^`]+)`|(?<![\\$])\$([^$\s](?:[^$]*[^$\s])?)\$/g,
        // Inline math keeps its `$`s in the editor, in the text's font. Its
        // backslashes stay (&#92; escapes the unescaping below).
        (_, code, math) => {
          const mono = `<span style="font-family:var(--mono);font-size:.92em">${(code ?? math).replace(/\\/g, "&#92;")}</span>`;
          return code === undefined ? `$${mono}$` : mono;
        },
      )
      .replace(/(\*\*|__)(\S(?:.*?\S)?)\1/g, "<b>$2</b>")
      .replace(/(?<![\w"])[*_~]+|[*_~]+(?![\w"])|==/g, "")
      .replace(/\\(.)/g, "$1")
  );
}

const noteHead = /^\[\^[^\]\s]+\]:[ \t]*/;

const batchLines = 40;
export function wrapping(decorations: (state: EditorState) => DecorationSet) {
  return [
    heights,
    ViewPlugin.define((view) => {
      let width = 0,
        timer = 0,
        idle = 0;
      let cache: Map<number, number> | undefined;
      let dirty = false;
      const done = new Set<number>();
      let center = 0,
        distance = 0;
      const pictures = new Map<string, number>();
      let loading: { key: string; el: HTMLElement; index: number; ready: boolean } | undefined;
      let resumeAt = 0;
      const scroller = view.scrollDOM;
      let lastTop = scroller.scrollTop;

      function cancel() {
        clearTimeout(timer);
        if (idle) window.cancelIdleCallback(idle);
        idle = 0;
      }
      function schedule() {
        cancel();
        if (!width) return;
        timer = window.setTimeout(
          () => {
            if (typeof window.requestIdleCallback === "function") {
              idle = window.requestIdleCallback(
                (deadline) => {
                  idle = 0;
                  if (!deadline.didTimeout && deadline.timeRemaining() < 3) schedule();
                  else run(deadline.timeRemaining());
                },
                { timeout: 250 },
              );
            } else run(8);
          },
          Math.max(8, resumeAt - performance.now()),
        );
      }
      function pause() {
        distance = 0;
        resumeAt = performance.now() + 140;
        schedule();
      }
      function reset() {
        done.clear();
        loading = undefined;
        pause();
      }
      // run measures batches for about ms, and puts what they measured in one
      // transaction: each one costs a compare of all the document's
      // decorations, which was most of measuring a long document (one batch
      // a transaction took 44s to measure a 3 MB one).
      let queued: StateEffect<unknown>[] = [];
      function run(ms: number) {
        const until = performance.now() + Math.max(4, ms - 2);
        let next = false;
        try {
          while ((next = step()) && performance.now() < until);
        } finally {
          if (queued.length) {
            const effects = queued;
            queued = [];
            view.dispatch({ effects });
          }
        }
        if (next) schedule();
      }
      // step measures a batch; true if the next can follow at once.
      function step(): boolean {
        // The compositor can move before the next scroll event arrives.
        if (lastTop !== scroller.scrollTop) {
          lastTop = scroller.scrollTop;
          pause();
          return false;
        }
        const { state, viewport } = view;
        const { doc } = state;
        const count = Math.ceil(doc.lines / batchLines);
        if (done.size === count) {
          if (dirty && cache) {
            try {
              localStorage.setItem(cacheKey, JSON.stringify([...cache]));
            } catch {
              /* A full or disabled store only prevents reuse after reopening. */
            }
            dirty = false;
          }
          return false;
        }
        const at = Math.floor((doc.lineAt(viewport.from).number - 1) / batchLines);
        if (center !== at) {
          center = at;
          distance = 0;
        }
        // Alternate below and above the viewport. A jump changes the starting point.
        let index: number;
        if (loading?.ready) index = loading.index;
        else {
          do {
            index = center + (distance % 2 ? (distance + 1) / 2 : -distance / 2);
            distance++;
          } while (index < 0 || index >= count || done.has(index));
        }
        const first = index * batchLines + 1;
        const last = Math.min(doc.lines, first + batchLines - 1);
        const from = doc.line(first).from,
          to = doc.line(last).to;
        const source = state.facet(showMarkdown);
        if (!source && syntaxTree(state).length < to) {
          forceParsing(view, doc.length, 3);
          distance = 0;
          schedule();
          return false;
        }
        cache ??= loadCache();
        const style = getComputedStyle(view.contentDOM);
        const seed = fingerprint(
          `${width}:${source}:${style.fontFamily}:${style.fontSize}:${style.lineHeight}`,
          2166136261,
        );
        const sample = document.createElement("div");
        sample.className = view.contentDOM.className;
        sample.style.cssText = `position:absolute;visibility:hidden;contain:strict;top:0;padding:0;width:${width}px;height:0;min-height:0`;
        const rows: {
          pos: number;
          end: number;
          key: number;
          height?: number;
          el?: HTMLElement;
          block?: FigureWidget | TableBar | EquationWidget;
        }[] = [];
        const tree = syntaxTree(state).topNode;
        let more = false;
        const minLength = width / view.defaultCharacterWidth / 2;
        const blocks = new Map<number, Range<Decoration>>();
        const decos = decorations(state);
        let skip = -1;
        decos.between(from, to, (pos, end, d) => {
          if (!d.spec.block || end <= pos) return;
          if (pos < from) skip = Math.max(skip, end);
          else if (pos <= to) blocks.set(doc.lineAt(pos).number, d.range(pos, end));
        });
        for (let i = first; i <= last; i++) {
          const line = doc.line(i);
          if (line.from < skip) continue;
          const range = blocks.get(i);
          if (range) {
            skip = range.to;
            const w = range.value.spec.widget;
            const block = w instanceof SizedBlock ? w.block : w;
            // Figures and equations are drawn from images: measured once loaded.
            if (block instanceof FigureWidget || block instanceof EquationWidget) {
              const key = block.key;
              const id = fingerprint(key, seed);
              const height = pictures.get(key);
              if (height) rows.push({ pos: range.from, end: range.to, key: id, height, block });
              else if (loading?.key === key) {
                // The same picture or equation elsewhere, still loading: this
                // batch waits for it (marked done, it was never measured).
                if (!loading.ready) {
                  more = true;
                  break;
                }
                const el = loading.el;
                loading = undefined;
                sample.append(el);
                rows.push({ pos: range.from, end: range.to, key: id, el, block });
              } else {
                // Load one at a time. A late result must not touch a
                // different document, width, or a batch currently scrolling.
                if (loading) {
                  more = true;
                  break;
                }
                // The image can change independently of its Markdown. Use a
                // saved height provisionally, then check the current picture.
                const saved = cache.get(id);
                if (saved)
                  rows.push({ pos: range.from, end: range.to, key: id, height: saved, block });
                // Asked for together, the document's equations are drawn in one
                // Typst run, not one each as they're measured (cached after).
                if (block instanceof EquationWidget)
                  for (const e of state.field(equationsField))
                    if (e.tex) block.handlers.equationURL(e.tex);
                const el = block.toDOM(view, () => {
                  if (loading?.el !== el) return;
                  loading.ready = true;
                  done.delete(index);
                  distance = 0;
                  schedule();
                });
                loading = { key, el, index, ready: false };
              }
            } else if (block instanceof TableBar) {
              const key = fingerprint(state.sliceDoc(range.from, range.to), seed ^ 1);
              const height = cache.get(key);
              const el = height ? undefined : block.toDOM(view);
              if (el) sample.append(el);
              rows.push({ pos: range.from, end: range.to, key, height, el, block });
            }
            continue;
          }
          if (!line.length) continue;
          const node = tree.childAfter(line.from);
          if (!source && (!node || node.from > line.to)) continue;
          const heading =
            node && node.from <= line.to && node.name.startsWith("ATXHeading")
              ? Number(node.name.slice(10))
              : 0;
          // A standard heading already has an estimate on its clickable prefix.
          if (heading && !source && line.length < minLength) continue;
          // Quotes and callouts are styled as lineStyles styles them (a
          // callout's first line holds its title widget: left to estimate).
          const callout = !source && node?.name === "Blockquote" ? calloutAt(state, node) : null;
          // A note's first line: smaller, its `[^label]: ` shown as a number
          // (Markdown parses a one-line note as a link reference).
          const note =
            !source &&
            (node?.name === "Paragraph" || node?.name === "LinkReference") &&
            noteHead.exec(line.text);
          const quote =
            !source && node?.name === "Blockquote"
              ? callout
                ? line.from > node.from && `pw-callout-line pw-callout-${callout.kind}`
                : "pw-quote-line"
              : note
                ? "pw-note-line"
                : "";
          if (
            !heading &&
            ((line.length < minLength && !note) ||
              (!source && node?.name !== "Paragraph" && !quote))
          )
            continue;
          const refs: string[] = [];
          const marks: string[] = [];
          let cls = quote || "";
          if (!source)
            decos.between(line.from, line.to, (f, t, d) => {
              const w = d.spec.widget;
              if (w instanceof RefWidget) refs.push(w.text);
              else if (w instanceof FootnoteMarkWidget)
                marks.push(w.number > 0 ? `${w.number}` : "?");
              // The first of a run of notes has the rule above it.
              else if (note && f === t && !w && d.spec.class) cls = d.spec.class;
            });
          const key = fingerprint(
            `${cls}\n${refs.join("\t")}\n${marks.join(" ")}\n${line.text}`,
            seed ^ (heading + 2),
          );
          const height = cache.get(key);
          if (height) rows.push({ pos: line.from, end: line.to, key, height });
          else {
            const el = document.createElement("div");
            el.className = heading ? `cm-line pw-h pw-h${heading}` : `cm-line ${cls}`;
            if (heading) el.style.fontWeight = "700";
            if (source) el.textContent = line.text;
            else if (note)
              el.innerHTML =
                '<span class="pw-note-head">00</span>' +
                sampleHTML(line.text.slice(note[0].length), refs, marks);
            else
              el.innerHTML = sampleHTML(
                quote ? line.text.replace(/^(?:[ \t]*>[ \t]?)+/, "") : line.text,
                refs,
                marks,
              );
            sample.append(el);
            rows.push({ pos: line.from, end: line.to, key, el });
          }
        }
        if (sample.childElementCount) view.scrollDOM.append(sample);
        const add: Range<Decoration>[] = [];
        const replacements = new Map<number, Range<Decoration>>();
        for (const row of rows) {
          const { pos, end, block, key } = row;
          const height = row.height ?? row.el!.getBoundingClientRect().height;
          if (block instanceof FigureWidget && row.el) {
            pictures.set(block.key, height);
            figureHeights.set(block.key, height);
          }
          if (block instanceof EquationWidget && row.el) {
            pictures.set(block.key, height);
            equationHeights.set(block.key, height);
          }
          if (block instanceof TableBar) tableHeights.set(block.key, height);
          if (!row.height && cache.get(key) !== height) {
            if (cache.size >= 4096) cache.delete(cache.keys().next().value!);
            cache.set(key, height);
            dirty = true;
          }
          if (block) {
            const current = blocks.get(doc.lineAt(pos).number)!.value.spec.widget;
            if (
              (end < viewport.from || pos > viewport.to) &&
              (!(current instanceof SizedBlock) || current.estimatedHeight !== height)
            ) {
              replacements.set(
                pos,
                Decoration.replace({ block: true, widget: new SizedBlock(block, height) }).range(
                  pos,
                  end,
                ),
              );
            }
          } else if (height > view.defaultLineHeight + 1) {
            add.push(Decoration.widget({ widget: new WrapHeight(height), side: -1 }).range(pos));
          }
        }
        sample.remove();
        const effects: StateEffect<unknown>[] = [];
        const old = state.field(heights);
        if ((add.length || old.size) && !RangeSet.eq([old], [Decoration.set(add)], from, to))
          effects.push(measured.of({ from, to, add }));
        if (replacements.size) effects.push(blockHeights.of({ from, to, add: replacements }));
        if (!more) done.add(index);
        else distance = 0;
        queued.push(...effects);
        return !more;
      }
      const observer = new ResizeObserver(([entry]) => {
        const next = entry.contentRect.width;
        if (!next || next === width) return;
        if (width) reset();
        width = next;
        pictures.clear();
        schedule();
      });
      observer.observe(view.contentDOM);
      function onScroll() {
        lastTop = scroller.scrollTop;
        pause();
      }
      scroller.addEventListener("scroll", onScroll, { passive: true });
      scroller.addEventListener("wheel", pause, { passive: true });
      // edited forgets the measured batches an edit touched. Measuring all
      // again after every keystroke kept the page busy for seconds on a long
      // document. Batches after an edit that adds or removes lines hold other
      // lines than they did, but ones measured all the same (figures and
      // tables built again keep theirs: see figureHeights, tableHeights).
      function edited(u: ViewUpdate) {
        const before = Math.ceil(u.startState.doc.lines / batchLines);
        if (loading || done.size < before) return reset();
        const { doc } = u.state;
        const count = Math.ceil(doc.lines / batchLines);
        for (let i = count; i < before; i++) done.delete(i);
        u.changes.iterChangedRanges((_fa, _ta, from, to) => {
          const last = Math.floor((doc.lineAt(to).number - 1) / batchLines);
          for (let i = Math.floor((doc.lineAt(from).number - 1) / batchLines); i <= last; i++)
            done.delete(i);
        });
        pause();
      }
      return {
        update(u) {
          if (u.state.facet(showMarkdown) !== u.startState.facet(showMarkdown)) reset();
          else if (u.docChanged) edited(u);
        },
        destroy() {
          loading = undefined;
          cancel();
          observer.disconnect();
          scroller.removeEventListener("scroll", onScroll);
          scroller.removeEventListener("wheel", pause);
        },
      };
    }),
  ];
}
