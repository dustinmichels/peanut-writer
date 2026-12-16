import { expect, test } from "bun:test";
import { type Completion, CompletionContext } from "@codemirror/autocomplete";
import { markdown, markdownLanguage } from "@codemirror/lang-markdown";
import { ensureSyntaxTree } from "@codemirror/language";
import { EditorState, type TransactionSpec } from "@codemirror/state";
import type { EditorView } from "@codemirror/view";
import { slashCompletions } from "./completion";
import { equationsField, frontMatterEnd, itemsField } from "./fields";

function stateOf(doc: string) {
  const state = EditorState.create({
    doc: doc.replace("‸", ""),
    selection: { anchor: doc.indexOf("‸") },
    extensions: [markdown({ base: markdownLanguage }), itemsField, equationsField, frontMatterEnd],
  });
  ensureSyntaxTree(state, state.doc.length, 5000);
  return state;
}

let ran = 0;
const source = slashCompletions(() => [{ label: "Picture…", run: () => ran++ }]);
const offered = (doc: string) => {
  const s = stateOf(doc);
  return source(new CompletionContext(s, s.selection.main.head, false));
};

test("the / menu opens after a line start or a space, not inside words, URLs or code", () => {
  expect(offered("/pi‸")).not.toBeNull();
  expect(offered("Some text /‸")).not.toBeNull();
  expect(offered("and/‸")).toBeNull();
  expect(offered("see https://‸")).toBeNull();
  expect(offered("`a /‸`")).toBeNull();
  expect(offered("```\n/‸\n```")).toBeNull();
  expect(offered("---\ntitle: /‸\n---\n")).toBeNull();
});

test("taking an item removes the /word, then runs it", () => {
  let state = stateOf("Text /pic‸ more");
  const result = source(new CompletionContext(state, state.selection.main.head, false)) as {
    from: number;
    options: Completion[];
  };
  const view = {
    get state() {
      return state;
    },
    dispatch: (spec: TransactionSpec) => (state = state.update(spec).state),
  } as unknown as EditorView;
  ran = 0;
  (result.options[0].apply as Function)(
    view,
    result.options[0],
    result.from,
    state.selection.main.head,
  );
  expect(state.doc.toString()).toBe("Text  more");
  expect(ran).toBe(1);
});
