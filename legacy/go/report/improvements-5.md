# Performance pass 5 (2026-12-20)

Follows `improvements-1.md` to `improvements-4.md`. Typing was already near the frame floor up to 1 MB, so this pass
tried a larger document: the guide ×750, a 3 MB, 2,626-page document. **Its full preview never appeared.**
Following that led to two bugs and to the Go side of each preview, which now has much less to do on long documents.

## How it was measured

- `mise run perf` plus throwaway variants: the guide ×250 (1 MB, 876 pages) and ×750 (3 MB, 2,626 pages); a probe
  that polls the preview's page count after opening and logs slow or failed bridge calls; the server's own log with
  timing lines added to `LivePreview`.
- `go test -bench` with CPU and allocation profiles: `BenchmarkPreview/live` at ×100 / ×250 / ×750 with timing
  lines in the watch loop (compile arrived, pages read), and micro-benchmarks of `readPage`, `docJSON` and
  `doc.Parse` on the real pages and documents.
- `typst watch` and `typst compile --timings` run by hand on the app's own workspace for 1 MB and 3 MB, to separate
  Typst's time from ours.
- WebKit (Playwright) and Chromium CPU profiles of typing and scrolling at 3 MB.

## Results

| Metric                                       | Before                     | After                |
| -------------------------------------------- | -------------------------- | -------------------- |
| 3 MB document: full preview                  | never (error)              | ~17 s after opening  |
| 3 MB document: an edit's preview             | 47–60 s (cold, every edit) | 6–25 s (live)        |
| 1 MB: last key → preview (`finalMs`, 2 runs) | 3157 / 3088 ms             | 1588 / 1843 ms       |
| 1 MB: preview after each word (p50, 2 runs)  | 1317 / 967 ms              | 839 / 764 ms         |
| Reading a page's SVG (`readPage`)            | 422 µs                     | 163 µs               |
| Reading pages after an edit, 1 MB            | 100–270 ms                 | 5–12 ms (most edits) |
| `docJSON` (doc.json for Typst), 1 MB         | 51 ms, 71 MB               | 22 ms, 40 MB         |
| `doc.Parse`, 1 MB                            | 58 ms                      | 42 ms                |

Typing, scrolling and opening on 36–351 pages are unchanged (final `mise run perf` at the end).

## What I changed

### 1. Documents of more than 10,000 blocks preview again

`internal/render/peanut.typ` (`render`).

The renderer walked the document's blocks with a `while` loop. Typst stops a `while` loop after 10,000 rounds
("loop seems to be infinite"), so a document with more top-level blocks than that (the 3 MB guide has 24,750) failed
to compile. The preview kept showing its first quick render (18 pages) with no error. The loop is now a `for` over
the blocks, which has no limit; a figure that wraps text still takes the paragraphs after it.

### 2. A long compile is no longer taken for a stuck one

`internal/render/live.go` (`live.wait`, `live.compiling`).

The live preview gave the watch 15 s to answer an edit, then stopped it and compiled the cold way. A 3 MB document's
first compile in the watch takes 12–25 s, so it always timed out. The cold compile took another 17 s. The next edit
started a new watch, which timed out again: **every edit took 30–60 s**. Now, when the 15 s run out, the watch's
own output is checked: if its last status is `compiling ...`, the wait goes on, up to 5 minutes.

The "nudge" that rewrites `rev.json` (for the rare edit the watch misses) went every 300 ms. Each nudge during a
compile made Typst compile once more after it, so a 12 s compile was followed by another. Nudges now come after 300
ms, then twice as long each time, and no sooner than the last edit took.

The server mode used by screenshots and `mise run perf` dropped bridge calls longer than Wails' default 30 s write
timeout ("The network connection was lost"). It's 5 minutes now (`main.go`). The desktop app doesn't go through that
server.

### 3. Reading the pages Typst wrote

`internal/render/page.go` (`tagEnd`), `internal/render/live.go` (`live.read`).

- An edit near the start of a long document reflows the rest. `typst watch` rewrote 562 of 876 pages after one edit
  on 1 MB, though only one of them had actually changed. The app saw new modification times and parsed them all
  again. Now it hashes each rewritten file first and keeps the page it already read when the bytes are the same.
  Reading after an edit went from 100–270 ms to 5–12 ms for most edits.
- Parsing a page (`readPage`) went through the SVG byte by byte to find each tag's end. Most of an SVG is path data
  inside quotes, which is now skipped with `IndexByte`: 422 → 163 µs a page. A check over all 351 pages of the
  ×100 guide gave the same tag ends as before at every `<`.

### 4. Making doc.json and parsing

- `docJSON` (`internal/render/render.go`) deep-copied the document with a JSON round trip before rewriting image
  paths. It now copies it with `cloneBlocks`, by hand: 51 → 22 ms and 71 → 40 MB a preview on 1 MB. A check over 104
  documents (the repo's docs, starter and test data) gave byte-identical doc.json, and the original document stayed
  unchanged.
- `doc.Parse` (`internal/doc/parse.go`, `cite.go`) copied every run of text through `splitRefs` and `splitCites`,
  even with no `@` in it, and grew block lists one append at a time. Runs without references now pass through
  as they are, and lists are sized up front: 58 → 42 ms on 1 MB. `go test ./internal/doc` (numbering samples,
  parse tests) passes.

## Investigated, not changed

- **Typst's own time** is most of a long document's preview: ~1 s for an edit on 1 MB and 5–6 s on 3 MB, measured
  with `typst watch` alone on the app's workspace. A cold compile with `--timings` puts it in two layout passes
  (introspection) and SVG export (3.5 ms a page). Typst also rewrites every page after an edit's, unchanged or
  not, which costs the export of those pages. Neither can be changed from the CLI.
- **Within the app the same 3 MB edits took 6–25 s**, against 5–6 s with the CLI. That's likely memory: the test
  machine has 8 GB, and a 2,626-page watch plus the app and browser go into swap. Not confirmed.
- **Typing in a 3 MB document**: key p50 ~52 ms in WebKit (24 ms on 1 MB). A doc-changing update is 14 ms. The
  remaining time is outside JavaScript (layout, GC of the 6 MB string each version of the text makes). In
  Chromium, profiles put ~60 ms a key in `readFrontMatter`, which is the first to read the new 3 MB string. The
  same work in a micro-benchmark is 2 ms in both JSC and V8, so I didn't chase it in WebKit.
- **Background measuring of a 3 MB document**: each offscreen batch's dispatch costs ~9 ms there, and it takes
  1,900 batches. I tried keeping a line's measured height through edits within the line, and not restarting the
  measuring when an edit comes before it has finished. Neither changed key latency or scrollbar resizes measurably
  (WebKit runs varied ±20%), so I reverted both.
- **Scrolling the preview of 2,626 pages**: frames p50 47 ms. A Chromium profile puts ~240 ms of 4 s in Vue
  re-rendering the page list (each visible-page change runs the `v-memo` of every row), and most of the rest in the
  browser's own drawing of newly visible SVG pages. Only virtualizing the list would help much.
- **First-run stalls**: two A/B batches started with a run where a key took 4–6 s. I couldn't reproduce it after a
  2-minute idle, and it never happened mid-batch. Most likely the test machine, but not proven.

## Limits of this stack (additions)

- **Typst's watch scales worse than linearly with document length**: ~0.4 s an edit at 351 pages, ~1 s at 876,
  5–6 s at 2,626, and it keeps the whole document's layout in memory. The CLI exposes no way to typeset part of a
  document or to skip unchanged pages' export. A Rust sidecar could do both, since `typst::compile` can be given
  only part of the content and frames can be compared before exporting.
- **Typst language limits matter for generated documents**: `while` stops at 10,000 rounds. Anything that walks a
  document's blocks in Typst must use `for`.
- **Server mode is not the desktop app**: its HTTP server has timeouts the WKWebView path doesn't. Results from
  `mise run perf` about very long calls need checking in the app.

## Suggestions

1. **Typeset only near the viewport for very long documents**: past ~1,000 pages, render the section around the
   cursor (the "focused section" mode already does this for a chosen section), and the whole document only when
   asked. That makes a 3 MB document's preview as fast as a 40 KB one's.
2. A Rust sidecar (from earlier passes): skip export of unchanged pages, compile in memory, no file-event wait.
3. Virtualize the preview's page list past a few hundred pages.

## Checks run

- `mise run check` (vue-tsc): passes. `go vet ./...`: clean.
- `go test ./internal/...`: all packages pass, including `TestLivePreviewMatchesCold` (live preview against cold,
  edit after edit) and the numbering samples.
- `bun test` with a `localStorage` shim preloaded: 30 pass. Without the shim, one test fails with
  `localStorage is not defined` (pre-existing).
- Throwaway checks, deleted afterwards: tag ends identical over 351 real pages; doc.json identical over 104
  documents; the 3 MB document's full preview appearing (~17–20 s); the 1 MB A/B above.
- `mise run perf` on the final build:

| Document  | Text shown | First pages | Key p50 / p95 / max | Keys > 50 ms | Last key → preview | Editor scroll p95, resizes | Preview scroll p95 |
| --------- | ---------- | ----------- | ------------------- | ------------ | ------------------ | -------------------------- | ------------------ |
| 36 pages  | 136 ms     | 791 ms      | 10 / 19 / 23 ms     | 0            | 303 ms             | 22 ms, 1                   | 19 ms              |
| 141 pages | 145 ms     | 723 ms      | 11 / 19 / 43 ms     | 0            | 381 ms             | 25 ms, 1                   | 21 ms              |
| 351 pages | 149 ms     | 786 ms      | 13 / 21 / 52 ms     | 1            | 599 ms             | 27 ms, 2                   | 25 ms              |
