// The table of contents in the editor: `[TOC]` shown as a bar to move or
// delete whole, with how many heading levels it lists.

import { syntaxTree } from "@codemirror/language";
import { EditorState } from "@codemirror/state";
import { EditorView, WidgetType } from "@codemirror/view";
import { textOf } from "@/lib/editor/fields";
import { type Span, startMove } from "@/lib/editor/move";
import { block } from "./block";
import type { Handlers } from "@/lib/editor/types";
import { deleteButton, gripIcon } from "./icons";

// tocRe matches internal/doc's: `[TOC]`, `[TOC]{depth=2}` for levels 1–2,
// `[TOC]{title="Outline"}` to rename its heading, `{title=""}` for none.
export const tocRe = /^\[(?:TOC|toc)\](?:\{\s*(?:depth=([1-6]))?\s*(?:title="([^"]*)")?\s*\})?$/;
const defaultDepth = 3;
const defaultTitle = "Contents";

export interface Toc extends Span {
  depth: number;
  title: string; // "" for none
}

function tocSource(depth: number, title: string): string {
  const attrs = [
    depth !== defaultDepth ? `depth=${depth}` : "",
    title !== defaultTitle ? `title="${title}"` : "",
  ].filter(Boolean);
  return attrs.length ? `[TOC]{${attrs.join(" ")}}` : "[TOC]";
}

// tocBlocks are the paragraphs of only `[TOC]`, which internal/doc reads as
// the table of contents.
export function tocBlocks(state: EditorState): Toc[] {
  const out: Toc[] = [];
  const text = textOf(state.doc);
  for (let n = syntaxTree(state).topNode.firstChild; n; n = n.nextSibling) {
    if (n.name !== "Paragraph" || text[n.from] !== "[") continue;
    const m = tocRe.exec(text.slice(n.from, n.to).trim());
    if (m)
      out.push({
        from: n.from,
        to: n.to,
        depth: m[1] ? Number(m[1]) : defaultDepth,
        title: m[2] ?? defaultTitle,
      });
  }
  return out;
}

// TocWidget stands in for `[TOC]`: it is kept or deleted whole, moved by its
// grip, its heading renamed in place, and its depth picked from a menu.
export class TocWidget extends WidgetType {
  constructor(
    readonly depth: number,
    readonly title: string,
    readonly handlers: Handlers,
  ) {
    super();
  }
  get estimatedHeight() {
    return 56; // bar and wrapper padding
  }
  eq(o: TocWidget) {
    return o.depth === this.depth && o.title === this.title;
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
    const write = (t: Toc, depth: number, title: string) =>
      view.dispatch({ changes: { from: t.from, to: t.to, insert: tocSource(depth, title) } });
    const cap = document.createElement("input");
    cap.className = "pw-tablebar-caption pw-toc-title";
    cap.value = this.title;
    cap.placeholder = "No heading";
    cap.title = "Heading: what the table of contents is titled; clear it for none";
    cap.spellcheck = false;
    cap.onkeydown = (e) => {
      if (e.key === "Enter" || e.key === "Escape") cap.blur();
    };
    cap.onchange = () => {
      const t = current();
      // A quote would end the attribute, so it's left out.
      if (t) write(t, t.depth, cap.value.replaceAll('"', "").trim());
    };
    const depth = document.createElement("select");
    depth.className = "pw-widget-btn";
    depth.title = "Contents depth: heading levels listed";
    for (let d = 1; d <= 6; d++)
      depth.append(new Option(d === 1 ? "Level 1 only" : `Levels 1–${d}`, String(d)));
    depth.value = String(this.depth);
    depth.onchange = () => {
      const t = current();
      if (!t) return;
      write(t, Number(depth.value), t.title);
    };
    const del = deleteButton("Delete table of contents: remove it from the document", () => {
      const t = current();
      if (t) this.handlers.deleteBlock({ name: "the table of contents", from: t.from, to: t.to });
    });
    bar.append(grip, badge, cap, depth, del);
    return block(bar, "pw-toc-block");
  }
  ignoreEvent() {
    return true;
  }
}
