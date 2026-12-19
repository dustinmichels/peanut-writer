import { expect, test } from "bun:test";
import { wordFrequencies } from "./words";

test("counts prose words, not markup, stop words or code", () => {
  const md = [
    "---",
    "title: Gardens",
    "---",
    "# Community gardens {#sec:gardens}",
    "",
    "The community gardens feed Ada's street (@fig:g). See [the plan](https://example.com/plan) [@smith2020].",
    "",
    "\\pagebreak",
    "[TOC]{depth=2}",
    "",
    "```",
    "gardens gardens gardens",
    "```",
    "",
    "![Gardens](images/g.png){#fig:g}",
    "",
    "![](a.png) ![](b.png) Figure: Community gardens",
    "",
    "Gardens[^note]",
    "",
    "[^note]: Hidden gardens",
  ].join("\n");
  const f = Object.fromEntries(wordFrequencies(md, true).map((w) => [w.text, w.value]));
  expect(f).toEqual({
    "community gardens": 2,
    community: 2,
    gardens: 3,
    feed: 1,
    ada: 1,
    street: 1,
    see: 1,
    plan: 1,
  });
});
