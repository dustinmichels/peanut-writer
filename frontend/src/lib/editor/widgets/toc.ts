// The table of contents in the editor: `[TOC]` shown as a bar to move or
// delete whole, with how many heading levels it lists.

import { syntaxTree } from "@codemirror/language";
import { EditorState } from "@codemirror/state";
import { EditorView, WidgetType } from "@codemirror/view";
import { textOf } from "@/lib/editor/fields";
import { type Span, startMove } from "@/lib/editor/move";
import { block } from "./block";
import { gripIcon } from "./icons";

// tocRe matches internal/doc's: `[TOC]`, or `[TOC]{depth=2}` for levels 1–2.
export const tocRe = /^\[(?:TOC|toc)\](?:\{\s*depth=([1-6])\s*\})?$/;
const defaultDepth = 3;

export interface Toc extends Span {
  depth: number;
}

// tocBlocks are the paragraphs of only `[TOC]`, which internal/doc reads as
// the table of contents.
export function tocBlocks(state: EditorState): Toc[] {
  const out: Toc[] = [];
  const text = textOf(state.doc);
  for (let n = syntaxTree(state).topNode.firstChild; n; n = n.nextSibling) {
    if (n.name !== "Paragraph" || text[n.from] !== "[") continue;
    const m = tocRe.exec(text.slice(n.from, n.to).trim());
    if (m) out.push({ from: n.from, to: n.to, depth: m[1] ? Number(m[1]) : defaultDepth });
  }
  return out;
}

// TocWidget stands in for `[TOC]`: it is kept or deleted whole, moved by its
// grip, and its depth picked from a menu.
export class TocWidget extends WidgetType {
  constructor(readonly depth: number) {
    super();
  }
  eq(o: TocWidget) {
    return o.depth === this.depth;
  }
  toDOM(view: EditorView) {
    const bar = document.createElement("div");
    bar.className = "pw-tablebar pw-toc";
    const current = () => {
      const pos = view.posAtDOM(bar);
      return tocBlocks(view.state).find((x) => Math.abs(x.from - pos) <= 1);
    };
    const grip = document.createElement("div");
    grip.className = "pw-tablebar-grip";
    grip.title = "Move: drag to put it elsewhere in the document";
    grip.append(gripIcon());
    grip.onpointerdown = (e) => startMove(view, bar, grip, e, current);
    const badge = document.createElement("span");
    badge.className = "pw-badge";
    badge.textContent = "TOC";
    const cap = document.createElement("span");
    cap.className = "pw-tablebar-caption";
    cap.textContent = "Table of contents";
    const depth = document.createElement("select");
    depth.className = "pw-widget-btn";
    depth.title = "Contents depth: heading levels listed";
    for (let d = 1; d <= 6; d++)
      depth.append(new Option(d === 1 ? "Level 1 only" : `Levels 1–${d}`, String(d)));
    depth.value = String(this.depth);
    depth.onchange = () => {
      const t = current();
      if (!t) return;
      const d = Number(depth.value);
      const insert = d === defaultDepth ? "[TOC]" : `[TOC]{depth=${d}}`;
      view.dispatch({ changes: { from: t.from, to: t.to, insert } });
    };
    bar.append(grip, badge, cap, depth);
    return block(bar, "pw-toc-block");
  }
  ignoreEvent() {
    return true;
  }
}
