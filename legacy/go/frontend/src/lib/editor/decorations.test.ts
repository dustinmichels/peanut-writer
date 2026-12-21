import { expect, test } from "bun:test";
import { markdown, markdownLanguage } from "@codemirror/lang-markdown";
import { EditorState, RangeSet } from "@codemirror/state";
import { decorations } from "./decorations";
import {
  equationsField,
  footnotesField,
  frontMatterEnd,
  itemsField,
  typedEquation,
} from "./fields";
import { highlight } from "./highlight";
import { math } from "./math";
import type { Handlers } from "./types";

const field = decorations({} as Handlers);
const extensions = [
  markdown({ base: markdownLanguage, extensions: [math, highlight] }),
  itemsField,
  equationsField,
  typedEquation,
  footnotesField,
  frontMatterEnd,
  field,
];

const doc = `---
title: Test
---

##   Intro

Intro, see @fig:cat and @tbl:t, a note[^a] and \`@fig:cat\` in code.

![A cat](cat.png){#fig:cat}

Figure: A cat[^b].

| a | b |
|---|---|
| 1 | 2 |

Table: Numbers {#tbl:t}

$$
x^2
$$ {#eq:x}

1. Item text x@fig:cat and @eq:x.

Last words.

\\pagebreakx

\\pagebreak

[^a]: The note.
[^b]: Another note.
`;

// Edits typed away from the decorations move them along rather than build
// them again: wherever an edit lands, they must come out as a fresh build of
// the new text would.
test("decorations after an edit are those of the new text", () => {
  const start = EditorState.create({ doc, extensions });
  const edits = [
    (p: number) => ({ from: p, insert: "x" }),
    (p: number) => ({ from: p, insert: " " }),
    (p: number) => ({ from: p, insert: "." }),
    (p: number) => ({ from: p, to: p + 1 }),
  ];
  const wrong: string[] = [];
  for (let p = 0; p < doc.length; p++) {
    for (const edit of edits) {
      const after = start.update({ changes: edit(p) }).state;
      const got = after.field(field);
      const want = EditorState.create({ doc: after.doc, extensions }).field(field);
      if (!RangeSet.eq([got.deco], [want.deco]) || !RangeSet.eq([got.atomic], [want.atomic]))
        wrong.push(`${JSON.stringify(edit(p))} in ${JSON.stringify(doc.slice(p - 8, p + 8))}`);
    }
  }
  expect(wrong).toEqual([]);
});
