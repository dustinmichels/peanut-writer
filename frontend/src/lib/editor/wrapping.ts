// Measure offscreen content a few lines at a time. Only direct decorations
// feed CodeMirror's height map; view plugins alone are too late for that.
import { forceParsing, syntaxTree } from "@codemirror/language";
import { type EditorState, type Range, RangeSet, StateEffect, StateField } from "@codemirror/state";
import {
  Decoration,
  type DecorationSet,
  EditorView,
  ViewPlugin,
  WidgetType,
} from "@codemirror/view";
import { plain } from "@/lib/markdown";
import { showMarkdown } from "./fields";
import { FigureWidget, figureHeights } from "./widgets/figure";
import { TableBar } from "./widgets/table";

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
    readonly block: FigureWidget | TableBar,
    readonly height: number,
  ) {
    super();
  }
  get estimatedHeight() {
    return this.height;
  }
  toDOM(view: EditorView) {
    return this.block.toDOM(view);
  }
}

type Batch = { from: number; to: number };
export const blockHeights = StateEffect.define<Batch & { add: Map<number, Range<Decoration>> }>();
const measured = StateEffect.define<Batch & { add: Range<Decoration>[] }>();
const heights = StateField.define<DecorationSet>({
  create: () => Decoration.none,
  update(value, tr) {
    for (const e of tr.effects)
      if (e.is(measured)) {
        const { from, to, add } = e.value;
        return value.update({ filterFrom: from, filterTo: to, filter: () => false, add });
      }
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
                  else run();
                },
                { timeout: 250 },
              );
            } else run();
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
      function run() {
        // The compositor can move before the next scroll event arrives.
        if (lastTop !== scroller.scrollTop) {
          lastTop = scroller.scrollTop;
          pause();
          return;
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
          return;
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
          return;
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
          block?: FigureWidget | TableBar;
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
            if (block instanceof FigureWidget) {
              const key = block.key;
              const id = fingerprint(key, seed);
              const height = pictures.get(key);
              if (height) rows.push({ pos: range.from, end: range.to, key: id, height, block });
              else if (loading?.key === key && loading.ready) {
                const el = loading.el;
                loading = undefined;
                sample.append(el);
                rows.push({ pos: range.from, end: range.to, key: id, el, block });
              } else if (loading?.key !== key) {
                // Load one figure at a time. A late result must not touch a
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
          if (!heading && (line.length < minLength || (!source && node?.name !== "Paragraph")))
            continue;
          const key = fingerprint(line.text, seed ^ (heading + 2));
          const height = cache.get(key);
          if (height) rows.push({ pos: line.from, end: line.to, key, height });
          else {
            const el = document.createElement("div");
            el.className = heading ? `cm-line pw-h pw-h${heading}` : "cm-line";
            if (heading) el.style.fontWeight = "700";
            el.textContent = source ? line.text : plain(line.text);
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
        if (effects.length) view.dispatch({ effects });
        if (!more) schedule();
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
      return {
        update(u) {
          if (
            u.docChanged ||
            u.state.facet(showMarkdown) !== u.startState.facet(showMarkdown) ||
            (syntaxTree(u.state).length > syntaxTree(u.startState).length && done.size)
          )
            reset();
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
