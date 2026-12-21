# Performance pass 6 (2026-12-20)

Follows `improvements-1.md` to `improvements-5.md`. Pass 5 made 3 MB documents preview at all. This pass looked at
what a long document still costs after it opens: the editor measuring offscreen lines (until it finishes, scrolling
resizes the scrollbar), main-thread work that grows with the document (the word count), and what scrolling a
long preview redraws.

## How it was measured

- A probe that opens the guide ×100 / ×250 / ×750 (416 KB / 1 MB / 3 MB) in WebKit with a build that logs when the
  offscreen measuring has covered the whole document, counts frames over 50 ms meanwhile, then scrolls the editor
  fast twice (and again with the preview hidden), counting scrollbar resizes.
- Chromium CPU profiles of opening (busy stretches over 40 ms, by function) and of a 4 s fast preview scroll at 3 MB.
- `wordCount` timed in JSC (bun) at each size.
- `mise run perf`, and a variant with the 1 MB and 3 MB documents, A/B against the pass-5 build, two runs each.
- Behaviour checks in WebKit: the status bar's word count after opening and typing, and the outline's lit heading
  while scrolling, after a click and after `j`, old build against new.

## Results

| Metric                                              | Before        | After         |
| --------------------------------------------------- | ------------- | ------------- |
| Editor's offscreen measuring done, 416 KB           | 4.3 s         | 1.8 s         |
| Same, 1 MB                                          | 11.3 s        | 3.6 s         |
| Same, 3 MB                                          | 44 s          | 12 s          |
| Word count on the main thread, 1 MB / 3 MB (JSC)    | 23 / 71 ms    | 0             |
| Fast preview scroll at 3 MB, Vue's share (Chromium) | ~600 ms / 4 s | ~170 ms / 4 s |

Until the measuring is done, scrolling into a part not yet measured resizes the scrollbar. The table shows that
window shrinking three- to fourfold. Typing, scrolling and preview numbers in WebKit didn't change beyond its ±20%
run-to-run noise (final `mise run perf` at the end).

## What I changed

### 1. The editor measures several batches per transaction

`frontend/src/lib/editor/wrapping.ts` (`run`, `step`), plus the `heights` field and the decorations field taking
several batches in one transaction.

Offscreen lines are measured 40 at a time in idle time, so CodeMirror knows their real height before they're
scrolled to. Each batch was dispatched as its own transaction, and each transaction costs a compare of all of the
document's decorations: 3–9 ms on 1–3 MB, more than measuring the batch. Now one idle slot measures batches for
the time it has (about 8 ms) and dispatches them together. Scrolling or typing still stops it at once, as
before.

### 2. The word count runs in a worker

`frontend/src/lib/markdown/words.worker.ts` (new), `frontend/src/lib/actions/documents.ts` (`countWords`).

Counting a document's words is a chain of whole-text regexes: 23 ms on 1 MB, 71 ms on 3 MB in JSC. It ran on the
main thread after opening and after every pause in typing, so a key typed just then waited for it. It now runs in
a Web Worker. Vite bundles the worker on its own (15 KB), and it's created on first use. Counting a selection stays
on the main thread (it's small). The status bar shows the same counts as before (checked after opening and after
typing three words).

### 3. Scrolling no longer redraws the outline

`frontend/src/components/panes/OutlinePane.vue` (`light`).

The outline lights the heading the editor is scrolled to. That highlight was in the template, so each heading
scrolled past re-ran the outline's render function. That checked every row's memo: with a 3 MB document's ~7,500
headings it was ~340 ms of a 4 s fast scroll in Chromium. The highlight (`current`, `aria-current`) is now set
directly on the lit row's button, again after any redraw, and the outline's `lost` class with it. The lit heading
matched the old build's at every step checked: scrolled to 25%, 50% and 90%, clicked, and after `j`.

### 4. Cheaper redraws of the preview's page list

`frontend/src/components/panes/PreviewPane.vue` (`linkLines`).

Each page row's memo listed its heading links' lines, worked out on every redraw for every row. The list redraws
whenever a page comes near the view. It's now worked out once per render: the list's redraws went from ~255 to
~80 ms of a 4 s scroll at 3 MB in Chromium.

### 5. The section word count doesn't split the text on every key

`frontend/src/components/layout/StatusBar.vue` (`picked`).

With a heading picked in the outline, the status bar counts its section's words. That computed property read the
text, so every key split the whole document by lines and counted the section. It now updates with the document's
word count, once typing pauses.

## Investigated, not changed

- **Opening a 1 MB document**: the click's task is ~200 ms in Chromium. Creating the editor state is ~52 ms
  (scanning items 21 ms, footnotes 15 ms, decorations 9 ms), and focusing the editor forces the first layout of the
  new text (34 ms). The rest is the browser's own layout. The layout has to happen before the first paint anyway,
  so moving the focus later wouldn't shorten it.
- **The first fast scroll through a 3 MB document** still resizes the scrollbar ~15 times, 1 px at a time. The second
  pass: once. CodeMirror's measured line heights differ from the estimates by a fraction of a pixel per line, and
  it adds up. It's invisible, but each change costs a little. I couldn't find why 1 MB shows it far less.
- **Typing and scrolling in WebKit at 3 MB** (key p50 ~53 ms, editor scroll p50 30–45 ms) are mostly outside
  JavaScript: in Chromium most of a scroll is the browser's own work, and the editor following the preview
  (CodeMirror measuring and drawing new lines) is the largest JS part. Playwright gives no CPU profiler for WebKit,
  so I couldn't take this further there.

## Limits of this stack (additions)

- **No JS profiler for WebKit in automation.** Playwright drives WebKit but exposes no CPU profiler. Chromium's
  profiles name the JavaScript, but the native costs (layout, painting SVG pages, GC) differ between engines.
  Several fixes here save measurable JS in Chromium without moving WebKit's frame times beyond noise. Safari's
  Web Inspector, by hand, is the way to see WebKit's native costs.
- **Main-thread JavaScript**: every whole-document pass (word counts, scans, rebuilds) competes with typing. Workers
  fit pure functions of the text, like the word count. Anything that needs CodeMirror's state (decorations,
  syntax tree) stays on the main thread.
- **Windows would use WebView2, which is Chromium**: there, the JS savings measured in Chromium apply directly.

## Suggestions

1. Virtualize the preview's page list and the outline past a few thousand rows. The redraws are now cheap, but the
   DOM still holds every row.
2. Move `scanItems`/`scanFootnotes` on open to a worker, handing their results to the editor state, to shorten
   opening's first frame on 3 MB documents.
3. From earlier passes: typeset only near the viewport for very long documents, and the Rust Typst sidecar.

## Checks run

- `mise run check` (vue-tsc): passes.
- `bun test` with a `localStorage` shim preloaded: 30 pass, including `decorations.test.ts`. Without the shim, one
  test fails with `localStorage is not defined` (pre-existing).
- The behaviour checks and A/B runs above (throwaway scripts, deleted).
- `mise run perf` on the final build:

| Document  | Text shown | First pages | Key p50 / p95 / max | Keys > 50 ms | Last key → preview | Editor scroll p95, resizes | Preview scroll p95 |
| --------- | ---------- | ----------- | ------------------- | ------------ | ------------------ | -------------------------- | ------------------ |
| 36 pages  | 197 ms     | 795 ms      | 10 / 18 / 30 ms     | 0            | 314 ms             | 24 ms, 1                   | 19 ms              |
| 141 pages | 146 ms     | 709 ms      | 12 / 21 / 46 ms     | 0            | 372 ms             | 23 ms, 1                   | 20 ms              |
| 351 pages | 146 ms     | 781 ms      | 14 / 19 / 43 ms     | 0            | 546 ms             | 27 ms, 2                   | 22 ms              |
