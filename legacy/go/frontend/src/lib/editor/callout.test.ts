import { expect, test } from "bun:test";
import { markdown, markdownLanguage } from "@codemirror/lang-markdown";
import { EditorState } from "@codemirror/state";
import { calloutOf } from "./fields";

const at = (doc: string, pos = 0) =>
  calloutOf(EditorState.create({ doc, extensions: markdown({ base: markdownLanguage }) }), pos);

// CalloutWidget edits the kind and title through these ranges, so they must
// land on the source text (and a trailing space typed in the title survive).
test("callout ranges", () => {
  const doc = "> [!tip]- Key ideas \n> body";
  const c = at(doc, doc.length - 2)!;
  expect(c.kind).toBe("tip");
  expect(doc.slice(c.kindFrom, c.kindTo)).toBe("tip");
  expect(c.title).toBe("Key ideas ");
  expect(doc.slice(c.titleFrom, c.head.to)).toBe(" Key ideas ");
  expect(c.block).toEqual({ from: 0, to: doc.length });

  const bare = at("> [!NOTE]\n> body")!;
  expect([bare.kind, bare.title, bare.titleFrom]).toEqual(["note", "", 9]);

  expect(at("> [not] a callout")).toBeNull();
  expect(at("[!NOTE] not in a quote")).toBeNull();
});
