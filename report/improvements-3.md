# Performance pass 3 (2026-12-20)

Follows `improvements-1.md` and `improvements-2.md`. Pass 2 left typing and scrolling smooth on the 351-page test
document. This pass looked for the pauses that test doesn't hit: typing somewhere other than a plain paragraph,
opening a 1 MB document, and the Go work behind every preview.

## How it was measured

- `mise run perf` as before, plus throwaway variants: the guide ×250 (1 MB, 876 pages), typing in a footnote
  (⌘End, the last note) and typing a word plus Enter each time.
- A frame probe for 8 s after opening, logging every frame over 40 ms and when the preview's page count changed.
- Chromium CPU profiles of opening, sliced by time window (0–300 ms, 300–700 ms, 700–1100 ms after the click) and
  broken down by what each hot function called.
- Counters around `buildDecorations` and the offscreen-measuring dispatches.
- `go test -bench` with a CPU profile on `doc.Parse` and `inputs` for the guide ×100; Typst's `--timings` on the
  first-render workspace.

## Results

| Metric                                     | Before     | After      |
| ------------------------------------------ | ---------- | ---------- |
| Typing in a footnote, key p50 / p95, 1 MB  | 49 / 70 ms | 29 / 44 ms |
| Keys over 50 ms typing in a footnote, 1 MB | 28 of 69   | 3 of 69    |
| Typing in a footnote, key p50, 351 pages   | 18 ms      | 13 ms      |
| Longest frame when opening, 1 MB           | 188 ms     | 87–139 ms  |
| Longest frame when opening, 351 pages      | 119 ms     | 104 ms     |
| `doc.Parse` per preview, 351 pages         | 25 ms      | 18.6 ms    |

Plain typing, scrolling and preview latency are where pass 2 left them (final `mise run perf` numbers are at the
end).

## What I changed

### 1. Typing in a footnote no longer rebuilds every decoration

`frontend/src/lib/editor/decorations.ts` (`moved`).

Each footnote mark in the text shows its note on hover, so an edit inside a note changed the marks' widgets, and
`moved` gave up and rebuilt all of the document's decorations on every key: 15–20 ms per key in WebKit on 1 MB,
and Chromium profiles put the whole keystroke at 30–50 ms. Now an edit in a note maps the decorations along like any
plain edit and redraws only the marks of the notes it touched (in both the decoration and atomic sets).

`decorations.test.ts` checks, for every position in a sample document and four kinds of edit, that mapped decorations
equal a fresh build. It caught a first version that forgot the atomic set, and passes now. It needs `localStorage`
to run; see Checks.

### 2. Opening: two things moved out of the first frame

- **Word count** (`frontend/src/lib/actions/documents.ts`): `loadDoc` counted words in the same frame that builds the
  editor: 40 ms on 1 MB. It now runs 50 ms later, once the document is drawn.
- **Citations redraw** (`frontend/src/features/citations/editor.ts`): when a document's references load, which
  happens as it opens, the citation plugin redrew every decoration so the citation chips could show their sources:
  25 ms on 1 MB. It now redraws only if the document has a citation (`[@`, the same test `citations()` uses).
  Nothing else in the editor reads the references.

### 3. Resolving each image path once per parse

`internal/doc/parse.go` (`parser.images`).

`doc.Parse` runs on every preview. For each picture it called `ImagePath`, which follows symlinks (`EvalSymlinks`,
one `lstat` per folder on the way) twice and stats the file: 20% of a parse's CPU on the guide ×100. A parse now
resolves each distinct reference once. The guide repeats its pictures, so this is the best case: 25 → 18.6 ms. A
document whose 600 pictures are all different still pays per picture. The rest of a parse is allocation (33 MB a
parse) and GC.

## Investigated, not changed

- **The offscreen measuring's dispatches**, which in Chromium profiles cost a whole-document decoration compare each
  (`heightRelevantDecoChanges`). In WebKit they measured 1.3 ms on average on 351 pages and 2.4 ms on 1 MB (max
  8 ms), 607 of them spread over 15 s after opening a 1 MB document: background work in small slices, not a pause.
  Avoiding the compare would mean patching `@codemirror/state`, which isn't worth that risk here.
- **Enter in a long document** rebuilds all decorations twice: for the line break, and for the first letter typed
  on the new line (`moved` only maps edits on a line that already has text). That's 5–8 ms each on 351 pages and
  15–20 ms on 1 MB in WebKit, and 9 of 69 keys went over 50 ms typing word + Enter on 1 MB. A line break can change
  Markdown's block structure in many ways (setext headings, lazy continuation, captions, tables), so mapping it
  safely means rebuilding just the affected blocks. That is a real change to `buildDecorations`, not a quick fix.
- **The first preview of a document** takes ~380 ms on an already running watch even for 7 pages: Typst's own
  trace puts ~130 ms in laying out those pages (pictures, equations) and ~100 ms in waiting for the file change to
  settle. A smaller first render (8k instead of 20k characters) took as long.
- **Sending the document to Go**: every render and save posts the whole text over the Wails bridge
  (`sendChunked` + `fetch`, ~20 ms of main-thread time on 1 MB in Chromium, ~8 ms on 416 KB). Sending edits instead
  of the text would need the Go side to keep and patch the document. That's worth it only for multi-MB documents.
- **`docJSON`** deep-copies the document with JSON marshal + unmarshal before marshaling it again (~8 ms of the
  20 ms `inputs` on 351 pages). A hand-written copy would save that, but it's a small share of a ~500 ms preview.

## Limits of this stack (additions)

- **The Wails bridge carries strings, not edits**: the whole document crosses the bridge as JSON on every render
  and autosave. It's linear in document size and on the main thread.
- **CodeMirror decorations are all-or-nothing per field**: a field either maps its decorations or rebuilds them.
  Anything that changes structure (Enter, typing `:` or `[`) rebuilds the whole document's decorations. Rebuilding
  only the edited block's region needs the build to be split by block, the way `itemScan` and footnote scans
  already rescan incrementally.

## Suggestions

1. Incremental `buildDecorations`: rebuild the blocks an edit touched and map the rest, as the footnote fix does
   for notes. That removes the remaining per-Enter cost and would make 1 MB documents feel like small ones.
2. Everything in passes 1–2: the Rust Typst sidecar (preview latency, raster pages, no 100 ms file-watch settle)
   and upstreaming the CodeMirror height-map patch.

## Checks run

- `mise run check` (vue-tsc): passes.
- `go vet`, `go test ./internal/doc ./internal/render`: pass.
- `bun test`: 29 pass, 1 fails with `localStorage is not defined` (pre-existing). With a `localStorage` shim
  preloaded (`bun test --preload`), all 30 pass, including `decorations.test.ts`, the check for change 1.
- `mise run perf` on the final build (below), and the footnote / Enter / open variants above.

Final `mise run perf` (WebKit, this build):

| Document  | Text shown | First pages | Key p50 / p95 / max | Keys > 50 ms | Last key → preview | Editor scroll p95, heights | Preview scroll p95 |
| --------- | ---------- | ----------- | ------------------- | ------------ | ------------------ | -------------------------- | ------------------ |
| 36 pages  | 159 ms     | 855 ms      | 11 / 19 / 29 ms     | 0            | 296 ms             | 21 ms, 5                   | 19 ms              |
| 141 pages | 140 ms     | 824 ms      | 11 / 20 / 33 ms     | 0            | 395 ms             | 24 ms, 3                   | 20 ms              |
| 351 pages | 173 ms     | 844 ms      | 14 / 19 / 34 ms     | 0            | 547 ms             | 26 ms, 3                   | 23 ms              |
