// Captions (and table cells) in the editor's figures and tables: their text,
// with footnote marks as their numbers and citations as the citation manager
// shows them, each changed with a click, as in the text.

import type { EditorState } from "@codemirror/state";
import type { EditorView } from "@codemirror/view";
import { citations, type Item, plain } from "@/lib/markdown";
import { citeLabel, citeView, footnotesField, textOf } from "@/lib/editor/fields";
import type { Handlers } from "@/lib/editor/types";
import { FootnoteMarkWidget } from "./footnotes";

// A part of a caption: text, a footnote mark, or a citation (its Markdown).
export type CaptionPart =
  | { text: string }
  | { note: string; number: number; tip: string | null }
  | { cite: string; text: string; ok: boolean };

const markRe = /(?<!\\)\[\^([^\]\s]+)\]/g;

// captionParts reads s, a caption's Markdown, as the editor shows it.
export function captionParts(state: EditorState, s: string): CaptionPart[] {
  const cites = state.facet(citeView);
  const found = [
    ...[...s.matchAll(markRe)].map((m) => ({
      from: m.index,
      to: m.index + m[0].length,
      note: m[1],
    })),
    ...(cites ? citations(s) : []).map((c) => ({ from: c.from, to: c.to, c })),
  ].sort((a, b) => a.from - b.from);
  if (!found.length) return s ? [{ text: plain(s) }] : [];
  const { marks, notes } = state.field(footnotesField);
  const parts: CaptionPart[] = [];
  let at = 0;
  const text = (to: number) => {
    const t = plain(s.slice(at, to));
    if (t) parts.push({ text: t });
  };
  for (const x of found) {
    text(x.from);
    if ("note" in x) {
      const mark = marks.find((m) => m.label === x.note && !m.inNote);
      const note = notes.find((n) => n.label === x.note);
      parts.push({ note: x.note, number: mark?.number ?? 0, tip: note ? note.text : null });
    } else parts.push({ cite: s.slice(x.from, x.to), ...cites!.text(x.c) });
    at = x.to;
  }
  text(s.length);
  return parts;
}

// captionNodes draws parts; item finds the figure or table they're in as the
// document has it now, to change a citation in it.
export function captionNodes(
  view: EditorView,
  parts: CaptionPart[],
  item: () => Item | undefined,
  handlers: Handlers,
): Node[] {
  return parts.map((p) => {
    if ("note" in p) return new FootnoteMarkWidget(p.note, p.number, p.tip, handlers).toDOM(view);
    if (!("cite" in p)) return document.createTextNode(p.text);
    const el = document.createElement("span");
    el.className = p.ok ? "pw-ref" : "pw-ref broken";
    citeLabel(el, p.text);
    el.onmousedown = (e) => e.preventDefault();
    el.onclick = () => {
      const it = item();
      const cites = view.state.facet(citeView);
      if (!it || !cites) return;
      // shortcut: of twin citations in one figure or table, the first changes; upgrade if that bites.
      const doc = textOf(view.state.doc);
      const c = citations(doc.slice(it.from, it.to)).find(
        (c) => doc.slice(it.from + c.from, it.from + c.to) === p.cite,
      );
      if (c) cites.open({ ...c, from: it.from + c.from, to: it.from + c.to });
    };
    return el;
  });
}
