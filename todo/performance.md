# Performance

`- [!] Means someone is currently working on this todo task`

## Where it stands (2026-12-14)

Measured in the app (server-mode build in WebKit, Playwright): from a keystroke to the preview showing it, on the
welcome guide (4 pages) and on 40 copies of it (144 pages). "Before" is `ff4608a`, the commit before this work.

|                                 | Before | Now                          |
| ------------------------------- | ------ | ---------------------------- |
| Keystroke → preview, 4 pages    | 560ms  | 279ms                        |
| Keystroke → preview, 144 pages  | 1824ms | 386ms                        |
| Render reply, 4 pages           | 370 KB | 2.3 KB                       |
| Render reply, 144 pages         | 474 KB | 103 KB                       |
| Memory, 144 pages (app + Typst) | 98 MB  | 59 MB + 335 MB `typst watch` |
| Memory, 4 pages (app + Typst)   | 28 MB  | 28 MB + 46 MB `typst watch`  |
| First preview after opening     | ~1.0s  | ~1.0–1.3s                    |

`BenchmarkPreview` (`go test ./internal/render -bench Preview`) times the backend part of an edit:

| Document  | Cold (`typst compile`) | Live (`typst watch`) |
| --------- | ---------------------- | -------------------- |
| 4 pages   | 212ms                  | 166ms                |
| 36 pages  | 359ms                  | 154ms                |
| 141 pages | 770ms                  | 214ms                |

About 100ms of each live edit is the watch waiting for file events to settle: the floor without Rust.

## Done

- [x] **Send preview pages by URL.** Pages are served at `/preview/<key>.svg`; the render reply carries keys, sizes and
      marks only (370 KB → 2.3 KB a render on the welcome guide).
- [x] **One workspace per document.** Part of the live preview: one workspace, rewritten only where it changed.
- [x] **Keep `typst watch` running** (`internal/render/live.go`, `Typst.LivePreview`). One watch per app, kept
      across documents, started with the first preview.
  - [x] Each edit writes `doc.json` and a revision number to `rev.json`. `main.typ` draws the revision as an
        invisible link that `readPage` takes out again, so the edit's compile is the one whose pages carry its
        revision. The set of files Typst watches stays the same, because the watch drops events while it changes
        that set. If no compile comes, `rev.json` is written again every 300ms.
  - [x] Page count: the watch writes the pages of each compile to a named pipe (`--deps`, JSON). Those are exactly
        the document's pages, so stale files from a longer version are ignored. Only pages whose file changed are
        read again.
  - [x] The cold render is the fallback for a failed compile (bad math, unreadable images, a broken template), a
        watch that dies or goes quiet for 15s, and platforms without named pipes. PDF export and template previews
        stay cold.
  - [x] `TestLivePreviewMatchesCold` checks a sequence of edits against the cold preview: same page keys, marks
        and warnings, a shorter document, new bad math, a template switch. It runs Typst's watch output through
        the same diagnostics filter, so a change in its log format fails the test.
  - [x] Restarted when fonts are installed (font folders' mtimes), stopped on quit. `/bin/sh` wraps it so it also
        stops if the app crashes.
- [x] **Shorter delay before rendering:** `scheduleRender` waits 100ms, down from 280ms.
- [x] **Font path.** Not worth it: scanning only the font folders finds the same fonts in the same ~65ms.
- [x] **Only pages near the preview's view have an image** (`PreviewPane.vue`, an `IntersectionObserver` a screen
      either side). With all 141 pages of the 40-copy guide loaded, typing at a normal pace froze WebKit for 1.3–2.8s
      every few seconds (gone when page requests were blocked, so it's the page SVGs, not JS). Now the worst frame
      while typing is ~150ms. Cost: scrolling decodes pages as they come into range, so scroll frames are p95 34–44ms
      (was 25ms), worst ~110ms. `loading="lazy"` didn't help: WebKit loaded 140 of 141 anyway.
- [x] **Pasting a long document is fast**: a real paste event of 164 KB takes ~150ms to the next frame. The 31s
      was Playwright's `insertText`.
- [x] **Render replies no longer redraw the outline.** On 540 pages (the guide ×150) handling each render reply took
      ~300ms in WebKit, nearly all of it re-rendering the outline's ~3,000 headings, which every reply replaced.
      Now the outline is kept when unchanged (most edits) and its rows are memoized (`v-memo`), so a reply takes
      ~10–20ms; the outline's current heading is found by bisection instead of a layout read per heading.
- [x] **Measured what wasn't measured:**
  - Startup: the start dialog shows about 0.5s after load, the welcome guide's first preview about 1s after that.
    Unchanged.
  - Scroll sync: scrolling the editor through 144 pages gives 17ms frames at p50, 24ms at p95, 43ms at worst. Fine.
  - Paint: the 144-page preview's images are drawn within the keystroke times above. No sign that SVG painting is
    the bottleneck.
  - Memory: see the table. The live watch is the new cost: ~335 MB on a 144-page document, because Typst keeps its
    layout caches.

## Next

- [ ] **The watch's memory on long documents.** 335 MB resident for 144 pages. Options: stop the watch after a
      minute idle (the next edit pays a cold start, ~1s), or restart it when the document is closed. Measure on
      real long documents first.
- [ ] **Each changed page costs a ~40ms frame.** Decoding a page's 200–500 KB SVG blocks the main thread; one page
      changes per render while typing. Measured in headless WebKit, the cost is drawing the glyphs, not the
      SVG's size: rounding coordinates (−40% bytes), `<path>` instead of `<symbol>` glyphs, or one merged path per
      text run each saved under 10%; dropping the glyphs saved ~60%, and the same page as a PNG ~40%. With
      typing at one frame per key up to ~144 pages, this is now the main jank while typing.

## Only if still needed

- [ ] **Typst sidecar in Rust (`peanut-typstd`).** Would remove the ~100ms the watch waits for file events, and give
      access to Typst's in-memory document: page keys by frame hash, marks without SVG parsing, click-in-preview to
      source (`typst-ide`). Cost: a third language, Typst's unstable library API on every upgrade, a slower release
      build. At 279ms from keystroke to preview it isn't needed for speed.
- [ ] **Glyph dedupe.** Glyph symbols are about 60% of each page's SVG, but shrinking the SVG barely changes its
      draw time (see above); only worth it for memory or transfer size.
- [ ] **Typeset only pages near the viewport.** Long documents are at 386ms; skip unless that grows.
- [ ] **PNG pages via `typst-render`.** A page as a PNG drew ~40% faster than its SVG in headless WebKit. But scroll
      sync's marks come out of the SVG and `typst watch` writes one format, and zooming would need new PNGs: likely
      needs the Rust sidecar.
- [ ] **typst.ts (Typst as WASM in the webview).** Only if the preview becomes interactive.

## Not doing

- GPUI (Zed's UI), Tauri, or rewriting the Go backend in Rust. None of them touch the slow part. GPUI would mean
  rebuilding about 13k lines of CodeMirror widgets and giving up WebKit's spellcheck, input methods,
  accessibility, and the server mode that docs screenshots use.
