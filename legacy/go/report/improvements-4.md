# Performance pass 4 (2026-12-20)

Follows `improvements-1.md` to `improvements-3.md`. Pass 3 left one known pause: **Enter in a long document**, which
rebuilds every editor decoration (15–20 ms each time on 1 MB in WebKit, twice per new paragraph), and typing word +
Enter on 1 MB still had 9 of 69 keys over 50 ms. This pass made that rebuild cheaper and found a second cost hidden
behind it: every rebuild threw away the heights measured for offscreen figures and tables.

## How it was measured

- A bun bench (JavaScriptCore, WebKit's JS engine) that builds an `EditorState` with the real editor extensions on the
  guide ×250 (1 MB, 876 pages) and times 300 Enter transactions. With `--cpu-prof` for profiles, and temporary timers
  around each section of `buildDecorations`.
- A temporary `mise run perf` variant on the guide ×100 / ×250 typing `word⏎` instead of ` word`, in WebKit, A/B
  against a build of pass 3, three runs each, back to back.
- A production build with `EditorView.update` wrapped to log every update over 25 ms, with whether it changed the
  document and how much the content height moved.
- Chromium CPU profiles of the same typing, split into busy stretches.

## Results

| Metric (1 MB, guide ×250)                         | Pass 3      | Now         |
| ------------------------------------------------- | ----------- | ----------- |
| Enter transaction, JSC bench, p50                 | 13.6 ms     | 9.9 ms      |
| Building decorations: reading tables              | 3.5 ms      | 1.1 ms      |
| Typing word + Enter, keys over 50 ms (of 69)      | 12 / 9 / 9  | 5 / 7 / 8   |
| Typing word + Enter, key p95                      | 66–68 ms    | 55–58 ms    |
| Editor updates over 80 ms that shrink the content | 2–3 per run | ≤ 1 per run |
| Scrollbar resizes in a fast scroll after typing   | 3–5         | 1–2         |

On 351 pages, typing word + Enter was already under 50 ms per key and stays there (p95 25–34 ms). Plain typing,
opening and preview latency are unchanged (final `mise run perf` at the end). WebKit numbers move ±20% between runs
on this machine; the table compares runs made back to back.

## What I changed

### 1. Tables are read once, not on every rebuild

`frontend/src/lib/editor/decorations.ts` (`tableOf`).

Profiling the bench put `splitRow`, the pipe-table cell splitter, at 12% of an Enter: each rebuild parsed every
table in the document again to make its widget. Tables are now kept in a map by their Markdown (cleared past 5,000
entries), so a rebuild only parses tables whose text changed. Parsed tables are never changed in place by the
widgets. The table dialog changes its copy, so it still calls `parseTable` itself.

### 2. One walk of the document's blocks for headings, `[TOC]` and page breaks

`frontend/src/lib/editor/fields.ts` (`topBlocks`), used by `tocBlocks`, `pageBreaks` and the heading marks in
`buildDecorations`.

Each of the three walked every top-level block of the syntax tree (~20,000 on 1 MB), making a node object per block.
Now one cursor walk collects the candidates for all three, cached per tree and document.

### 3. A rebuild keeps the heights measured offscreen

`frontend/src/lib/editor/wrapping.ts` (`SizedBlock.eq`, `keepSized`), used by the decorations field.

Offscreen figures, tables and equations are measured once and replaced by a `SizedBlock` carrying their height, so
CodeMirror's height map is right without drawing them. A rebuild made fresh widgets without that wrapper. CodeMirror
only treats a widget as unchanged if it's the same class and `eq` says so, so after every Enter every measured block
in the document counted as changed. CodeMirror then recomputed the heights of the whole document from rougher
estimates: 80 ms updates and the scrollbar shifting by ~100 px. Now a rebuild wraps each block that's unchanged in
its measured height again, and two `SizedBlock`s of the same block and height compare equal.

## Investigated, not changed

- **Mapping Enter instead of rebuilding.** A line break can turn a paragraph into a setext heading, end a table,
  merge a line into the paragraph before it, or detach a caption. Mapping it safely means rebuilding the affected
  blocks only, which needs `buildDecorations` split by block. With the changes above a rebuild costs ~7 ms on 1 MB in
  JSC, so I didn't take that risk.
- **The first letter on a new line** also rebuilds (`moved` only maps edits to lines that have text). Same reason.
- **Cross-references** (`crossRefs`, 2.4 ms on 1 MB) resolve the syntax node at every `@fig:` to skip code. Sorting
  the references and walking the code nodes once would be cheaper, but it's a small share now.
- **The remaining long stretches while typing on 1 MB** are mostly outside JavaScript. In Chromium profiles a 110–
  170 ms busy stretch has 20–30 ms of JS (making the transaction, building decorations); the rest is native work and
  garbage collection. Each edit makes a fresh 1 MB string of the document (`textOf`, shared by every field), plus
  the rebuilt decorations.

## Limits of this stack (additions)

- **CodeMirror compares widgets by class.** Any wrapper class that a field adds to a widget (as the height
  measuring does) makes that widget "changed" whenever another field rebuilds it plainly. Decorations that are
  built from scratch and later patched have to rebuild the patch too, as `keepSized` does.
- **The document as one string.** Fields and scanners read `textOf(doc)`: one string per document version, built
  once and shared. It's simpler and fast to scan, but on a 1 MB document each edit allocates 2 MB (UTF-16), and that
  shows up as garbage collection in the longest frames. Scanning `Text` chunks instead would avoid it, at the cost of
  rewriting every regex-based scan.

## Suggestions

1. An incremental `buildDecorations` (rebuild the edited blocks, map the rest) is still the only way to make Enter
   cost the same on 1 MB as on 40 KB. The three caches here (`tableOf`, `topBlocks`, `keepSized`) are the pieces it
   would keep.
2. From earlier passes: the Rust Typst sidecar (preview latency, raster pages) and upstreaming the CodeMirror
   height-map patch.

## Checks run

- `mise run check` (vue-tsc): passes.
- `bun test --preload <localStorage shim>`: 30 pass, including `decorations.test.ts` (mapped decorations equal a
  fresh build at every position). Without the shim, `src/lib/store/state.ts` fails with `localStorage is not
  defined` (pre-existing).
- `go test ./internal/...`: 92 pass (Go unchanged this pass).
- The word + Enter A/B above, and `mise run perf` on the final build:

| Document  | First pages | Key p50 / p95 / max | Last key → preview | Scrollbar resizes |
| --------- | ----------- | ------------------- | ------------------ | ----------------- |
| 36 pages  | 741 ms      | 11 / 19 / 21 ms     | 302 ms             | 1                 |
| 141 pages | 707 ms      | 13 / 22 / 43 ms     | 379 ms             | 1                 |
| 351 pages | 879 ms      | 13 / 20 / 44 ms     | 615 ms             | 2                 |
