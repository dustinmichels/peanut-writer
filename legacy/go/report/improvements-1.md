# Performance pass 1 (2026-12-20)

What I measured, what I changed, what it bought, and what this stack can't do faster.

## How it was measured

- **`mise run perf`** (new, `docs/scripts/perf.ts`) runs the server-mode app in headless WebKit (Playwright's
  WebKit 27.2, the engine WKWebView uses) on the welcome guide repeated ×10, ×40 and ×100: 42 KB / 36 pages,
  166 KB / 141 pages, 416 KB / 351 pages. Footnotes are gathered at the end, as the editor keeps them.
  For each document it records:
  - **open**: click in the start dialog → text in the editor (`shownMs`), → the document's first pages drawn
    (`firstPageMs`);
  - **typing**: 15 words at 12 keys/s, mid-document: each key's keydown → the frame after it (`keyMs`), a word's
    last key → a preview page image changing (`previewMs`), and all frame gaps;
  - **scrolling** each pane at 4000 px/s for 4s: frame gaps, frames that didn't land where they were put
    (`jumps`), and how many different heights the editor's content had (`heights`: each one resizes the scrollbar
    thumb).
  - `PEANUT_SERVER=<binary>` runs another build, so a baseline (a worktree of `e23cda2`) and the change can be run
    back to back.
- **CPU profiles** in Chromium over CDP for the same scenarios (the bundle built unminified), to name hot JS
  functions; WebKit itself has no scriptable profiler.
- **Ad-hoc instrumentation** in WebKit: `console.log` timers around `buildDecorations`, `view.update`, the render
  reply's steps, the offscreen measuring plugin, and a `MutationObserver` on the editor DOM. All removed.
- **Backend**: `go test -bench Preview -cpuprofile`, Typst's own `--timings` trace on `typst compile` and on
  `typst watch` for an incremental edit.

The machine was shared with a large Rust build for much of the session (load average 5–37), so single runs swing
±30%. The numbers below are from runs where baseline and change were measured back to back under similar load.

## Results (351 pages unless noted)

| Metric                                          | Before                                 | After                                          |
| ----------------------------------------------- | -------------------------------------- | ---------------------------------------------- |
| Open → first pages drawn, 351 pages             | 2455–2731 ms                           | 842–1059 ms                                    |
| Open → first pages drawn, 141 pages             | 1311–1367 ms                           | 712–737 ms                                     |
| Open → text shown                               | 180–230 ms                             | 180–230 ms (unchanged)                         |
| Key → next frame, p50 / p95                     | 13–15 / 20–44 ms                       | 13–16 / 19–49 ms (same, within noise)          |
| Word → preview updated, p50                     | 380–555 ms                             | 520–566 ms (same, within noise; backend-bound) |
| Editor scroll, p50 / p95 frame                  | 17 / 27–41 ms                          | 17 / 26–49 ms (same, within noise)             |
| Preview scroll, p50 / p95 frame                 | 17 / 23–24 ms                          | 17 / 22–26 ms (same)                           |
| Background `ReadOpen` traffic                   | 440 KB every second                    | 151 bytes every second                         |
| Offscreen re-measuring after a typing pause     | ~260 runs, ~700 ms of main-thread work | ~15 runs, ~45 ms                               |
| Changed pages read by Go after a reflowing edit | 156 ms (224 pages, serial)             | ~30 ms (parallel)                              |

Opening is the clear win. Typing and scrolling were already at 60 fps p50 before, and their numbers didn't move
beyond the noise of a loaded machine. What changed for them is the background work competing with them (the last
four rows), which the benchmark can't separate from that noise.

## What I changed

### 1. Long documents show their first pages ~3× sooner

`frontend/src/lib/store/preview.ts`, `service.go` (`Render`).

Typst typesets the whole document before writing any page: 2.6 s for 351 pages (its own trace: 1.8 s of layout and
evaluation, 1.0 s writing 351 SVGs, 0.4 s scanning fonts). The first render after opening a document over 60k
characters now asks for the document up to the first paragraph end after 20k characters (`Render(content, 0, line)`;
`first = 0` now means "the start, title block included", where before `last > 0` always meant a focused section
without the title). The full render follows at once as the pending render. Measured: first pages in 0.84–1.06 s
instead of 2.5–2.7 s on 351 pages; 0.71 s instead of 1.35 s on 141 pages.

Caveats: until the full render lands (about 2 s later) the status bar's page count and the preview show only the
start; warnings from the partial render are not shown. Cross-references to items past the cut still number
correctly, because `doc.Parse` numbers the whole document before the blocks are cut.

### 2. The file-change poll no longer ships the document every second

`service.go` (`ReadOpen`, `session.seen`, `fileStamp`), `frontend/src/lib/actions/saving.ts`.

`useAppEvents` calls `reloadIfChanged` every second, which called `DocService.ReadOpen`, which read and returned the
whole file: 440 KB through the Wails bridge per second on the 351-page document, JSON-encoded, decoded and compared
in JS whether or not anything changed. Now the backend keeps the file's size and mtime as of the last open, save or
read, and answers `{unchanged: true}` without content when they match. Verified with a throwaway Playwright script:
an outside edit still lands in the editor within a second; the app's own autosave doesn't bounce back; an outside
edit after an autosave is still noticed.

### 3. The editor re-measures only what an edit touched

`frontend/src/lib/editor/wrapping.ts`.

The plugin that measures offscreen lines (so CodeMirror's height map, and so the scrollbar, is right before you
scroll there) threw away all its work on every document change and re-measured the whole document after each pause
in typing: ~260 batches, ~700 ms of main-thread time on 351 pages, interleaved with typing. Now an edit forgets only
the 40-line batches it touched (and any past the new end). Measured: ~15 runs, ~45 ms per pause.

Supporting changes so moved/rebuilt blocks keep their measured heights instead of falling back to estimates:

- `widgets/table.ts`: `tableHeights` keyed by the table's content and caption; `TableBar.estimatedHeight` uses it.
  Cleared with the other height caches in `replaceDoc`.
- `widgets/equation.ts`: an equation's height is recorded once its image loads, keyed by its TeX.
- Quote and callout lines are now measured offscreen (they were skipped and estimated, ~27 px short each).
- Offscreen prose samples are styled as the editor shows them (`sampleHTML`: bold, code and inline math in mono,
  `@fig:` as "Figure 00", footnote marks), not plain text.

### 4. Changed preview pages are read in parallel

`internal/render/live.go` (`live.read`).

After `typst watch` compiles, Go re-reads each page whose file changed and parses it for scroll-sync marks
(`takeMarks`, which also copies the SVG without the marks). Typing in the middle of a long document reflows every
later page the first time, then fewer: 224 changed pages took 156 ms serially. They're now read and parsed on
`NumCPU` goroutines: ~30 ms. `TestLivePreviewMatchesCold` still passes.

### 5. Preview pane: memoized rows, one decode at a time

`frontend/src/components/panes/PreviewPane.vue`, `frontend/src/lib/store/preview.ts`.

- The page `v-for` has a `v-memo` on what each row shows (its page, zoom, whether it's near, its heading links,
  inspector state). Before, every change to `nearPages` (each page crossing the observer while scrolling) re-rendered
  all 351 rows' vnodes.
- `loadNear` decodes new pages one after another instead of all at once. WebKit decodes an SVG `<img>` on the main
  thread (40–60 ms for a typical 430 KB page, measured by inserting one image with a frame clock running: `decode()`
  and `decoding="async"` don't move it off the main thread for SVG). An edit that reflows the visible pages
  changed 3–5 at once, which was one 150–250 ms block; now keys can be handled between pages.

### 6. Tooling and docs

- `mise run perf`, documented in `docs/reference/development.md` → Performance; `docs/scripts/app.ts` takes
  `PEANUT_SERVER`.
- `todo/performance.md` and `CHANGELOG.md` updated.

## Investigated and ruled out

- **Typing JS cost.** Per keystroke on 351 pages: `view.update` 2–3 ms, `handlers.changed` <1 ms, the next frame
  1–2 ms. Decorations are mapped, not rebuilt, for plain typing (`moved()`); `buildDecorations` itself takes 4–7 ms
  when it does run. `wordCount` (8 ms) is already debounced 250 ms. Nothing here worth changing.
- **A 100 ms hitch on the first key typed after opening**: in the benchmark document this was `followFootnotes`
  moving every footnote to the end of the document on the first edit (the test file had them per section). It's
  the documented behaviour ("A note written elsewhere moves to the end at the next edit outside it") and happens
  once, so I fixed the benchmark rather than the app.
- **Render reply handling** in the frontend: 40–60 ms total, nearly all of it `loadNear` waiting for image decodes;
  the Vue watcher, scroll-sync `follow()` and outline comparison are 1–4 ms each.
- **Go-side render cost** per edit at 351 pages: `doc.Parse` 29 ms, `inputs` (doc.json, 1 MB) 23 ms, page reads
  (now) ~30 ms on a reflow and ~5 ms otherwise. The rest is Typst.
- **Typst's incremental compile** of a one-word edit on 351 pages: 40–310 ms depending on how much reflows (its trace
  says most of a reflowing edit is writing SVGs: 600 ms for 224 pages on the first edit).
- **PNG instead of SVG pages**: a PNG of the same page decoded with a 19–48 ms worst frame vs 48–65 ms for SVG in
  WebKit. Better but not decisively, and it needs Typst to write PNGs (`typst watch` writes one format, scroll-sync
  marks come from the SVG), zoom-dependent resolution, and ~3× more memory per page. Not done.
- **Startup**: the start dialog appears ~600–1000 ms after navigation; Peanut (three.js, 618 KB chunk) loads lazily
  after the dialog and turning him off made no measurable difference to the dialog's time.
- **Height estimates**: even after mirroring inline styles, ~10% of prose paragraphs are estimated one row short
  (e.g. 54 vs 82 px). The offscreen sample in WebKit measures exactly the real line's height and width (checked
  side by side), and the `WrapHeight` decoration carries the right value (81.56), yet CodeMirror's height map keeps
  the line at 54.4. My reading of `@codemirror/view` 6.43: `HeightMapText.replace` keeps an old line's height when
  the decoration set changes around it, and the line isn't marked outdated. A one-line patch there didn't change the
  outcome, so I reverted it and left this open rather than guess further. User-visible effect: the scrollbar thumb
  resizes 13–19 times during a full fast scroll through 351 pages (no content jumps were measured).

## Limits of this stack

**Typst renders whole documents.** It has no "lay out pages 40–45" API; a 350-page document costs 2–3 s cold and
40–300 ms per edit, and every page whose content moves is re-written as SVG. The live `typst watch` already caps the
per-edit cost; what remains:

- ~100 ms of every edit is `typst watch` waiting for filesystem events to settle (from the 2026-12-14 work).
- A Rust sidecar using Typst as a library (`typst` + `typst-svg` crates) would remove that wait, could keep the
  document in memory instead of a 1 MB `doc.json` per edit, could hash frames to skip unchanged pages before
  writing SVG, and could return scroll-sync positions directly instead of parsing them out of SVG. Expected: preview
  latency from ~350 ms to ~150–200 ms on long documents. Cost: a third language and Typst's unstable library API
  on every upgrade. This is the single biggest remaining lever.

**WebKit draws SVG pages on the main thread.** Each new or changed page in view costs a 40–60 ms frame in
WKWebView, independent of how the `<img>` is loaded. Options, in increasing cost:

1. Keep doing what we do (only pages near the viewport have images; decode one at a time).
2. PNG pages from Typst at device resolution: ~40% cheaper to draw in our test, more memory, re-render on zoom.
3. Draw pages into a canvas in a Worker (OffscreenCanvas): WebKit has OffscreenCanvas but not SVG rasterization in
   workers (`createImageBitmap` on an SVG blob fails, measured), so this needs PNGs anyway.

**WKWebView has no `requestIdleCallback`.** The offscreen measuring plugin falls back to `setTimeout`, so it can't
yield to input as precisely as in Chromium. It now does far less work after edits, which matters more.

**CodeMirror's height map estimates offscreen content.** Exact scrollbars for a long, styled document need either
measuring everything (what `wrapping.ts` approximates in the background) or living with a thumb that adjusts as you
scroll. Any web editor (ProseMirror, Lexical, Monaco) has the same trade-off; native text systems (TextKit 2) also
estimate.

**What would not help.** Moving off Wails/WebKit (Tauri uses the same WKWebView on macOS; Electron's Chromium would
draw SVG off-thread but adds ~150 MB and loses the native feel), or rewriting the Go backend: neither touches Typst
or SVG drawing, the two real costs.

## Suggestions, in order

1. **Rust sidecar for Typst** (above): the only way to get the preview under ~200 ms on long documents.
2. **Fix the height-map discrepancy** with a minimal CodeMirror reproduction (decorations providing
   `estimatedHeight` on an existing line after a doc change), then report upstream or patch-package it.
3. **Stop the `typst watch` after a minute idle** to give back its ~300 MB on long documents (still open in
   `todo/performance.md`).
4. Consider **PNG pages** only together with (1), where the sidecar can rasterize just the changed pages at the
   current zoom.

## Checks run

- `mise run check` (vue-tsc): passes.
- `go vet`, `go test .`, `go test ./internal/...` (92 tests, including `TestLivePreviewMatchesCold`): pass.
- `bun test` (frontend): 29 pass, 1 fails with `localStorage is not defined` in `decorations.test.ts`. It fails the
  same way with my changes stashed: pre-existing.
- `mise run perf` back to back against the baseline build, twice; the external-edit reload script described in §2.
