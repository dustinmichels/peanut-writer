// Tables in the editor: a bar naming the table over a grid drawing it.

import { EditorView, WidgetType } from "@codemirror/view";
import type { Item, Table } from "@/lib/markdown";
import { itemsField } from "@/lib/editor/fields";
import { startMove } from "@/lib/editor/move";
import type { Handlers } from "@/lib/editor/types";
import { type CaptionPart, captionNodes, captionParts } from "./caption";
import { deleteButton, gripIcon, itemBlock } from "./icons";

// Measured heights of tables by key (see wrapping): a table's widget built
// again keeps its height, so the editor's height doesn't jump.
export const tableHeights = new Map<string, number>();

// TableBar stands in for a table's Markdown: it names the table, opens it
// for editing and draws it below.
export class TableBar extends WidgetType {
  #key?: string;
  constructor(
    readonly item: Item,
    readonly handlers: Handlers,
    readonly table: Table,
    readonly caption: CaptionPart[],
  ) {
    super();
  }
  get key() {
    return (this.#key ??= JSON.stringify([this.table, this.caption]));
  }
  get estimatedHeight() {
    // Padding, bar, grid spacing, then a header and single-line rows.
    return tableHeights.get(this.key) ?? 72 + 26 * (1 + this.table.rows.length);
  }
  eq(o: TableBar) {
    // Not by JSON: every table's widget is compared on each keystroke.
    const same = <T>(a: T[], b: T[]) => a.length === b.length && a.every((x, i) => x === b[i]);
    const a = o.table;
    const b = this.table;
    return (
      o.item.number === this.item.number &&
      JSON.stringify(o.caption) === JSON.stringify(this.caption) &&
      same(a.align, b.align) &&
      same(a.header, b.header) &&
      a.rows.length === b.rows.length &&
      a.rows.every((r, i) => same(r, b.rows[i]))
    );
  }
  toDOM(view: EditorView) {
    const bar = document.createElement("div");
    bar.className = "pw-tablebar";
    const root = document.createElement("div");
    const badge = document.createElement("span");
    badge.className = "pw-badge";
    badge.textContent = `Table ${this.item.number}`;
    const cap = document.createElement("span");
    cap.className = "pw-tablebar-caption";
    const text = captionNodes(view, this.caption, () => current(), this.handlers);
    cap.append(...(text.length ? text : ["No caption yet"]));
    const edit = document.createElement("button");
    edit.className = "pw-widget-btn";
    edit.textContent = "Edit table";
    edit.title = "Edit table: change cells, caption and label";
    edit.onmousedown = (e) => e.preventDefault();
    const current = () => {
      const pos = view.posAtDOM(root);
      return view.state
        .field(itemsField)
        .find((x) => x.kind === "table" && Math.abs(x.from - pos) <= 1);
    };
    const open = () => {
      const item = current();
      if (item) this.handlers.editTable(item);
    };
    edit.onclick = open;
    const grip = document.createElement("div");
    grip.className = "pw-tablebar-grip";
    grip.title = "Move: drag to put it elsewhere in the document";
    grip.append(gripIcon());
    grip.onpointerdown = (e) => startMove(view, root, grip, e, current);
    bar.append(
      grip,
      badge,
      cap,
      edit,
      deleteButton("Delete table: remove it from the document", () => {
        const it = current();
        if (it) this.handlers.deleteBlock(itemBlock(it));
      }),
    );

    root.className = "pw-table";
    const grid = document.createElement("table");
    const t = this.table;
    const row = (cells: string[], tag: "th" | "td") => {
      const tr = document.createElement("tr");
      cells.forEach((c, i) => {
        const cell = document.createElement(tag);
        cell.append(...captionNodes(view, captionParts(view.state, c), current, this.handlers));
        if (t.align[i]) cell.style.textAlign = t.align[i];
        tr.append(cell);
      });
      return tr;
    };
    const head = document.createElement("thead");
    head.append(row(t.header, "th"));
    const body = document.createElement("tbody");
    for (const r of t.rows) body.append(row(r, "td"));
    grid.append(head, body);
    grid.ondblclick = open;
    root.append(bar, grid);
    return root;
  }
  ignoreEvent() {
    return true;
  }
}
