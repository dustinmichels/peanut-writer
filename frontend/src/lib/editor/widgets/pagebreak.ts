// Page breaks in the editor: `\pagebreak` shown as a tag, deleted whole.

import { syntaxTree } from "@codemirror/language";
import { EditorState } from "@codemirror/state";
import { WidgetType } from "@codemirror/view";
import { textOf } from "@/lib/editor/fields";
import type { Span } from "@/lib/editor/move";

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
  eq() {
    return true;
  }
  toDOM() {
    const tag = document.createElement("span");
    tag.className = "pw-badge pw-pagebreak";
    tag.textContent = "Page break";
    return tag;
  }
}
