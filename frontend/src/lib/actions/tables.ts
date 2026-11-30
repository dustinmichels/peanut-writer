// tables.ts writes tables into the document.

import { insertBlock, itemsField } from "@/lib/editor";
import { captionMarkdown, type Item, type Table, uniqueLabel, writeTable } from "@/lib/markdown";
import { refLabel } from "./crossrefs";
import { view } from "./run";

// applyTable writes table in place of item's, or inserts it, with its caption
// line; a table with neither caption nor name gets none. With caret (an
// offset into the caption, which needs one), the cursor goes there, for a
// footnote or citation.
export function applyTable(
  item: Item | undefined,
  table: Table,
  caption: string,
  label: string,
  caret?: number,
) {
  const v = view();
  const items = v.state.field(itemsField);
  const id =
    refLabel("tbl", label) || (caption && uniqueLabel("tbl", caption, items, item?.label ?? ""));
  const grid = writeTable(table);
  const text = grid + (caption || id ? `\n\n${captionMarkdown(caption, id)}` : "");
  const at = caret === undefined ? undefined : grid.length + "\n\nTable: ".length + caret;
  if (item) {
    v.dispatch({
      changes: { from: item.tableFrom!, to: item.to, insert: text },
      selection: at === undefined ? undefined : { anchor: item.tableFrom! + at },
      userEvent: "input",
    });
    v.focus();
  } else {
    insertBlock(v, text, { cursorOffset: at });
  }
}
