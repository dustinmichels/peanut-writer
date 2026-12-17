// Page breaks in the editor: `\pagebreak` shown as a tag, moved or deleted whole.

import { syntaxTree } from "@codemirror/language";
import { EditorState } from "@codemirror/state";
import { EditorView, WidgetType } from "@codemirror/view";
import { textOf } from "@/lib/editor/fields";
import { type Span, startMove } from "@/lib/editor/move";
import type { Handlers } from "@/lib/editor/types";
import { deleteButton, gripIcon } from "./icons";

// pageBreakRe matches the paragraphs internal/doc reads as a page break.
export const pageBreakRe = /^\\(?:pagebreak|newpage)$/;

export function pageBreaks(state: EditorState): Span[] {
  const out: Span[] = [];
  const text = textOf(state.doc);
  for (let n = syntaxTree(state).topNode.firstChild; n; n = n.nextSibling) {
    if (n.name !== "Paragraph" || text[n.from] !== "\\") continue;
    if (pageBreakRe.test(text.slice(n.from, n.to).trim())) out.push({ from: n.from, to: n.to });
  }
  return out;
}

export class PageBreakWidget extends WidgetType {
  constructor(readonly handlers: Handlers) {
    super();
  }
  get estimatedHeight() {
    return 77;
  }
  eq() {
    return true;
  }
  toDOM(view: EditorView) {
    const wrap = document.createElement("span");
    wrap.className = "pw-pagebreak-wrap";
    const current = () => {
      const pos = view.posAtDOM(wrap);
      return pageBreaks(view.state).find((x) => Math.abs(x.from - pos) <= 1);
    };
    const grip = document.createElement("span");
    grip.className = "pw-tablebar-grip";
    grip.title = "Move: drag to put it elsewhere in the document";
    grip.append(gripIcon());
    grip.onpointerdown = (e) => startMove(view, wrap, grip, e, current);
    const tag = document.createElement("span");
    tag.className = "pw-badge pw-pagebreak";
    tag.textContent = "Page break";
    const del = deleteButton("Delete page break", () => {
      const p = current();
      if (p) this.handlers.deleteBlock({ name: "the page break", from: p.from, to: p.to });
    });
    const line = () =>
      Object.assign(document.createElement("span"), { className: "pw-pagebreak-line" });
    wrap.append(grip, line(), tag, line(), del);
    return wrap;
  }
}
