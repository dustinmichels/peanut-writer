// Widgets standing in for hidden Markdown marks: a heading's #s, a quote's
// >, bullets, rules and code fences.

import { syntaxTree } from "@codemirror/language";
import { type EditorView, ViewPlugin, WidgetType } from "@codemirror/view";
import type { SyntaxNode } from "@lezer/common";
import { type BlockStyle, setBlockStyle } from "@/lib/editor/commands";
import { editorHandlers } from "@/lib/editor/fields";
import { startMove } from "@/lib/editor/move";
import { state } from "@/lib/store/state";
import { deleteButton, gripIcon } from "./icons";

// One line plus top padding in editor.css.
const headingHeights = [0, 51.8, 40.3, 37.74];

// HeadingMarkWidget shows a heading's #s, which stay out of the cursor's way
// like the rest of the line's prefix. The space after them shows only when
// it's typed: `##` alone is a heading, but `##Title` isn't.
export class HeadingMarkWidget extends WidgetType {
  constructor(
    readonly level: number,
    readonly space: boolean,
  ) {
    super();
  }
  get estimatedHeight() {
    return headingHeights[this.level] ?? -1;
  }
  eq(o: HeadingMarkWidget) {
    return o.level === this.level && o.space === this.space;
  }
  toDOM(view: EditorView) {
    const el = document.createElement("span");
    el.className = "pw-heading-mark";
    el.title = "Change heading level";
    el.textContent = "#".repeat(this.level) + (this.space ? " " : "");
    el.onmousedown = (e) => {
      e.preventDefault();
      const r = el.getBoundingClientRect();
      headingMenu(view, r.left, r.bottom + 4, this.level, () =>
        view.state.doc.lineAt(view.posAtDOM(el)),
      );
    };
    return el;
  }
}

// Each item is the style it sets and the look it's labelled with.
const levels: [BlockStyle, string][] = [
  ["h1", "h1"],
  ["h2", "h2"],
  ["h3", "h3"],
  ["h4", "h4"],
  ["p", "p"],
];
// With "Make ## the top-level heading" on, ## is Heading 1, ### Heading 2...
const shifted: [BlockStyle, string][] = [
  ["h2", "h1"],
  ["h3", "h2"],
  ["h4", "h3"],
  ["p", "p"],
];

// headingMenu pops out the levels a heading can take at (x, y); line reads
// the heading's line once one is picked.
export function headingMenu(
  view: EditorView,
  x: number,
  y: number,
  level: number,
  line: () => { to: number },
) {
  const menu = document.createElement("div");
  menu.className = "pw-heading-menu";
  menu.setAttribute("role", "menu");
  const close = () => {
    menu.remove();
    document.removeEventListener("mousedown", outside, true);
    document.removeEventListener("keydown", key, true);
  };
  const outside = (e: MouseEvent) => {
    if (!menu.contains(e.target as Node)) close();
  };
  const key = (e: KeyboardEvent) => {
    if (e.key !== "Escape") return;
    e.preventDefault();
    close();
    view.focus();
  };
  for (const [style, look] of state.autoFormat && state.topLevelH2 ? shifted : levels) {
    const item = document.createElement("button");
    item.className = `pw-heading-menu-${look}`;
    item.setAttribute("role", "menuitem");
    item.textContent = look === "p" ? "Text" : `Heading ${look[1]}`;
    if (style === `h${level}`) item.classList.add("pw-current");
    item.onmousedown = (e) => e.preventDefault();
    item.onclick = () => {
      close();
      // Put the cursor in the heading, so setBlockStyle styles just its line.
      view.dispatch({ selection: { anchor: line().to } });
      setBlockStyle(view, style);
    };
    menu.append(item);
  }
  menu.style.left = `${x}px`;
  menu.style.top = `${y}px`;
  document.body.append(menu);
  document.addEventListener("mousedown", outside, true);
  document.addEventListener("keydown", key, true);
}

// QuoteMarkWidget shows a quote's >, so a quote just begun shows it's one.
export class QuoteMarkWidget extends WidgetType {
  eq() {
    return true;
  }
  toDOM() {
    const el = document.createElement("span");
    el.className = "pw-quote-mark";
    el.textContent = "> ";
    return el;
  }
}

export class BulletWidget extends WidgetType {
  eq() {
    return true;
  }
  toDOM() {
    const el = document.createElement("span");
    el.className = "pw-bullet";
    el.textContent = "•";
    return el;
  }
}

export class RuleWidget extends WidgetType {
  eq() {
    return true;
  }
  toDOM() {
    const el = document.createElement("span");
    el.className = "pw-rule";
    return el;
  }
}

// FenceWidget stands in for a code fence. The opening one (lang not null)
// holds a field for the block's language, so it's set without touching the
// backticks, and a grip moving the block and a button deleting it (shown
// while it's hovered).
export class FenceWidget extends WidgetType {
  constructor(readonly lang: string | null) {
    super();
  }
  eq(o: FenceWidget) {
    return o.lang === this.lang;
  }
  // Typing in the field changes lang: keep the field (and its focus).
  updateDOM(dom: HTMLElement) {
    const input = dom.querySelector("input");
    if (!input || this.lang === null) return false;
    if (input.value !== this.lang) input.value = this.lang;
    return true;
  }
  toDOM(view: EditorView) {
    const el = document.createElement("span");
    el.className = "pw-fence";
    if (this.lang === null) return el;
    el.classList.add("pw-fence-open");
    const grip = document.createElement("span");
    grip.className = "pw-tablebar-grip";
    grip.title = "Move: drag to put it elsewhere in the document";
    grip.append(gripIcon());
    grip.onpointerdown = (e) =>
      startMove(view, el, grip, e, () => {
        const { line, block } = fenceAt(view, el);
        return block ? { from: line.from, to: block.to } : undefined;
      });
    const del = deleteButton("Delete code block: remove it from the document", () => {
      const { line, block } = fenceAt(view, el);
      if (block)
        view.state
          .facet(editorHandlers)
          ?.deleteBlock({ name: "this code block", from: line.from, to: block.to });
    });
    const input = document.createElement("input");
    input.className = "pw-fence-lang";
    input.placeholder = "language";
    input.value = this.lang;
    input.spellcheck = false;
    input.setAttribute("autocapitalize", "off");
    input.setAttribute("autocorrect", "off");
    input.addEventListener("input", () => {
      const { info, fence } = fenceAt(view, el);
      if (!info) return;
      // A backtick fence's info string can't hold a backtick.
      const insert = fence === "`" ? input.value.replaceAll("`", "") : input.value;
      view.dispatch({ changes: { ...info, insert }, userEvent: "input.type" });
    });
    input.addEventListener("keydown", (e) => {
      const { line, block } = fenceAt(view, el);
      if (!block || e.metaKey || e.ctrlKey || e.altKey) return;
      const doc = view.state.doc;
      let anchor: number;
      if (
        e.key === "Enter" ||
        e.key === "Escape" ||
        e.key === "ArrowDown" ||
        (e.key === "Tab" && !e.shiftKey)
      )
        anchor = Math.min(line.to + 1, doc.length);
      else if (e.key === "ArrowUp" && line.from > 0) anchor = line.from - 1;
      else if (e.key === "Backspace" && !input.value && !block.body.trim()) {
        // A block just begun, with nothing in it, goes as a typed fence would.
        e.preventDefault();
        view.dispatch({
          changes: { from: line.from, to: block.to },
          selection: { anchor: line.from },
          userEvent: "delete.backward",
        });
        view.focus();
        return;
      } else return;
      e.preventDefault();
      view.dispatch({ selection: { anchor }, scrollIntoView: true });
      view.focus();
    });
    el.append(grip, input, del);
    return el;
  }
}

// codeHover marks the opening fence of the code block under the pointer, to
// show its delete button.
export const codeHover = ViewPlugin.fromClass(
  class {
    el: Element | null = null;
    set(el: Element | null) {
      if (el === this.el) return;
      this.el?.classList.remove("pw-hover");
      el?.classList.add("pw-hover");
      this.el = el;
    }
  },
  {
    eventHandlers: {
      mousemove(e, view) {
        const lineEl = (e.target as Element).closest?.(".cm-line");
        let open: Element | null = null;
        if (lineEl) {
          const pos = view.posAtDOM(lineEl);
          let n: SyntaxNode | null = syntaxTree(view.state).resolveInner(pos, 1);
          while (n && n.name !== "FencedCode") n = n.parent;
          if (n) {
            const { node } = view.domAtPos(n.from);
            open =
              (node instanceof Element ? node : node.parentElement)
                ?.closest(".cm-line")
                ?.querySelector(".pw-fence-open") ?? null;
          }
        }
        this.set(open);
      },
      mouseleave() {
        this.set(null);
      },
    },
  },
);

// fenceAt reads the opening fence a FenceWidget's el stands in for: its
// line, info string range, fence character and the block's body and end.
function fenceAt(view: EditorView, el: HTMLElement) {
  const state = view.state;
  const line = state.doc.lineAt(view.posAtDOM(el));
  let n = syntaxTree(state).resolveInner(line.to, -1);
  while (n.name !== "FencedCode" && n.parent) n = n.parent;
  const mark = n.name === "FencedCode" ? n.getChild("CodeMark") : null;
  if (!mark || mark.to > line.to) return { line, info: null, fence: "", block: null };
  const close = n.lastChild?.name === "CodeMark" && n.lastChild !== mark ? n.lastChild.from : n.to;
  return {
    line,
    info: { from: mark.to, to: line.to },
    fence: state.sliceDoc(mark.from, mark.from + 1),
    block: { to: n.to, body: state.sliceDoc(line.to, Math.max(line.to, close)) },
  };
}
