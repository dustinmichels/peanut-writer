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

## 2026-12-20 pass (report/improvements-1.md)

- [x] `mise run perf` (`docs/scripts/perf.ts`): opening, key latency, preview latency, frames while typing and
      scrolling, on the guide ×10/×40/×100, against any server build (`PEANUT_SERVER`).
- [x] **First pages of a long document in ~0.9s, not ~2.6s** (351 pages): the first render after opening typesets
      only the first ~20k characters, then the whole.
- [x] **The 1s file-change poll no longer reads the document**: `ReadOpen` compares size and mtime first (440 KB
      per second over the bridge before).
- [x] **Changed preview pages are read in parallel** (an edit that reflows a long document's later pages: 156ms →
      ~30ms of the render).
- [x] **Offscreen editor measuring after an edit**: only the 40-line batches the edit touched, not the whole
      document again (was ~0.7s of work after every pause in typing on 351 pages).
- [x] Measured heights kept for tables and equations rebuilt by an edit; quotes measured offscreen; prose samples
      mirror bold, code, math and references.
- [x] Preview page rows memoized (`v-memo`); new pages decoded one at a time so keys get through between them.

- [x] **Editor height estimates** (report/improvements-2.md): a CodeMirror height-map bug (patched,
      `frontend/patches/`), references and footnote marks sampled with their real text, equations measured
      offscreen, batches no longer skipped behind a loading picture. Scrollbar resizes in a fast scroll: 13–19 → 3.
- [x] **New preview pages wait for a pause in typing**, and renders are pipelined: key p95 on 351 pages 20–50 →
      19–23 ms.

- [x] **Pass 3** (report/improvements-3.md): typing in a footnote maps decorations instead of rebuilding them all
      (1 MB: key p50 49 → 29 ms); word count and the citations redraw moved off opening's first frame; `doc.Parse`
      resolves each picture path once.

- [x] **Pass 4** (report/improvements-4.md): rebuilding decorations reads each table once and walks the blocks once
      (Enter on 1 MB: 13.6 → 9.9 ms in JSC), and keeps offscreen measured heights (no whole-document height
      recompute per Enter; keys over 50 ms typing word + Enter on 1 MB: ~10 → ~7 of 69).

- [x] **Pass 5** (report/improvements-5.md): documents over 10,000 blocks preview again (a Typst `while` limit);
      a long compile isn't taken for a stuck watch; pages Typst rewrites unchanged aren't parsed again; faster
      SVG reading, `docJSON` and `doc.Parse`. 1 MB: last key → preview ~3.1 s → ~1.7 s.

- [x] **Pass 6** (report/improvements-6.md): offscreen measuring sends several batches per transaction (1 MB: 11 s →
      3.6 s to finish, 3 MB: 44 s → 12 s); word count in a worker; the outline's highlight and the preview rows'
      memo no longer redraw whole lists while scrolling.

## Next

- [ ] **Virtualize the preview's page list and the outline** past a few thousand rows.
- [ ] **Typeset only near the viewport past ~1,000 pages**: a 3 MB document's edit takes Typst 5–6 s (6–25 s in
      the app on 8 GB). The focused-section render already shows how.
- [ ] **Virtualize the preview's page list** past a few hundred pages: 2,626 rows scroll at p50 47 ms.

- [ ] **Incremental `buildDecorations`**: Enter (and `:`, `[`…) still rebuild every decoration, ~7–10ms a time on
      1 MB, twice per new paragraph. Rebuild the edited blocks and map the rest.

- [ ] **Report the CodeMirror height-map bug upstream** (for Dustin, by hand). Draft, repro script and suggested fix:
      `report/2026-12-20-codemirror-heightmap-issue.md`. Still present in `@codemirror/view` 6.44.3.
  - [ ] Sign in at https://code.haverbeke.berlin (with GitHub or Codeberg). GitHub's `codemirror/dev` is archived,
        so `gh` can't file it.
  - [ ] Search that tracker for an existing report (GitHub's archived issues had none).
  - [ ] Paste the draft's script into https://codemirror.net/try/ and confirm the stale height there.
  - [ ] Rewrite the draft in your own words and open an issue, not a PR: their CONTRIBUTING.md doesn't accept
        AI-written code.
  - [ ] Once a release has the fix: upgrade `@codemirror/view`, delete `frontend/patches/` and the
        `patchedDependencies` entry in `frontend/package.json`, `bun install`, then check the editor scrollbar stays
        steady (`mise run perf`, editor-scroll `heights`). Until then, upgrading `@codemirror/view` needs the patch
        rebased.
- [ ] **1 MB documents: ~9 ms a keystroke comparing decorations** (`RangeSet.compare` walks every replacing
      decoration). Showing inline decorations only near the viewport fixed that but broke offscreen heights;
      see report/improvements-2.md.
- [ ] **Preview latency floor ~300ms** (100ms debounce + ~100ms for `typst watch` to notice the file + compile).
      Only the Rust sidecar removes the middle part.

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
