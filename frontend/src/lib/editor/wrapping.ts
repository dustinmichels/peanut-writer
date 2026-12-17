// CodeMirror estimates a whole gap by its character count. In prose a blank
// line still takes a full row, and a paragraph wraps between words. Measure
// those wraps once at the writing width, not during the first scroll.
import { syntaxTree } from "@codemirror/language";
import { RangeSetBuilder, StateEffect, StateField } from "@codemirror/state";
import {
  Decoration,
  type DecorationSet,
  EditorView,
  ViewPlugin,
  WidgetType,
} from "@codemirror/view";
import { plain } from "@/lib/markdown";
import { showMarkdown } from "./fields";
import { coverage } from "./hidden";

// Only direct widget decorations can give the height map a line estimate.
class WrapHeight extends WidgetType {
  constructor(readonly height: number) {
    super();
  }
  get estimatedHeight() {
    return this.height;
  }
  eq(other: WrapHeight) {
    return this.height === other.height;
  }
  toDOM() {
    const el = document.createElement("span");
    el.hidden = true;
    return el;
  }
}

const measured = StateEffect.define<DecorationSet>();
const heights = StateField.define<DecorationSet>({
  create: () => Decoration.none,
  update(value, tr) {
    for (const e of tr.effects) if (e.is(measured)) return e.value;
    if (tr.state.facet(showMarkdown) !== tr.startState.facet(showMarkdown)) return Decoration.none;
    if (!tr.docChanged || !value.size) return value;
    // A split, merge or rewrite invalidates the estimate for that line.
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

function measure(view: EditorView, width: number) {
  const { state } = view;
  const source = state.facet(showMarkdown);
  const covered = coverage(state);
  const sample = document.createElement("div");
  sample.className = view.contentDOM.className;
  sample.style.cssText = `position:absolute;visibility:hidden;contain:strict;top:0;width:${width}px;height:0;min-height:0`;
  const starts: number[] = [];
  const minLength = width / view.defaultCharacterWidth / 2;
  // Bound the extra layout work when opening book-length documents.
  let remaining = 200_000;
  for (let n = syntaxTree(state).topNode.firstChild; n; n = n.nextSibling) {
    if (n.name !== "Paragraph" || n.to - n.from < minLength || covered(n.from)) continue;
    for (let pos = n.from; pos < n.to;) {
      const line = state.doc.lineAt(pos);
      if (line.length >= minLength && line.length <= remaining && !covered(line.from)) {
        remaining -= line.length;
        const row = document.createElement("div");
        row.className = "cm-line";
        row.textContent = source ? line.text : plain(line.text);
        sample.append(row);
        starts.push(line.from);
      }
      pos = line.to + 1;
    }
  }
  if (!starts.length) {
    if (state.field(heights).size) view.dispatch({ effects: measured.of(Decoration.none) });
    return;
  }
  view.scrollDOM.append(sample);
  const hints = new RangeSetBuilder<Decoration>();
  for (let i = 0; i < starts.length; i++) {
    const height = sample.children[i].getBoundingClientRect().height;
    if (height > view.defaultLineHeight + 1)
      hints.add(
        starts[i],
        starts[i],
        Decoration.widget({ widget: new WrapHeight(height), side: -1 }),
      );
  }
  sample.remove();
  view.dispatch({ effects: measured.of(hints.finish()) });
}

export const wrapping = [
  heights,
  ViewPlugin.define((view) => {
    let width = 0;
    let timer = 0;
    const observer = new ResizeObserver(([entry]) => {
      const next = entry.contentRect.width;
      if (!next || next === width) return;
      clearTimeout(timer);
      timer = window.setTimeout(() => measure(view, next), width ? 120 : 0);
      width = next;
    });
    observer.observe(view.contentDOM);
    return {
      update(u) {
        if (width && u.state.facet(showMarkdown) !== u.startState.facet(showMarkdown)) {
          clearTimeout(timer);
          timer = window.setTimeout(() => measure(view, width), 0);
        }
      },
      destroy() {
        clearTimeout(timer);
        observer.disconnect();
      },
    };
  }),
];
