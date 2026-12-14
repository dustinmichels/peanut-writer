# Performance

`- [!] Means someone is currently working on this todo task`

The preview takes 290ms (4 pages) to 800ms (141 pages) per edit. Almost all of that is Typst: a new process for
each render, every system font scanned again, nothing kept between runs. Parsing takes under 15ms, and the editor
already redraws only what's on screen. With Typst kept running (`typst watch`), the same edit recompiles in
10–20ms. Measured 2026-12-13 on a 4–141 page document (`starter/welcome.md` repeated, Classic template).

## Clear wins

- [x] **Send preview pages by URL.** Serve each page at `/preview/<key>.svg` through the Wails asset handler, and
      return only the keys from `DocService.Render`. This drops the megabytes of escaped JSON sent over IPC and the
      Blob URLs in `preview.ts`.
- [ ] **One workspace per document.** Keep the temp folder and rewrite only `doc.json` and changed images, instead of
      `MkdirTemp` plus copying mitex on every keystroke. Small (6–12ms), but it needs a lock and stale-output cleanup,
      and the sidecar removes the workspace anyway: skip unless the sidecar stalls.
- [ ] **Typst sidecar in Rust (`peanut-typstd`)**, built on the `typst`, `typst-svg` and `typst-kit` crates, started
      once and talked to over stdin/stdout. Shipped in the .app beside `typst` (a universal build via `lipo`).
  - [ ] Spike first. A long-lived World that compiles a real Peanut document (`peanut.typ`, mitex, template,
        `doc.json`) and is timed on edits. The win depends on reaching the 10–20ms `typst watch` shows. The mitex
        plugin and the template must stay cached between edits.
  - [ ] Hold sources in memory, and read images straight from the document's folder (`workspace` and `linkInto` go
        away).
  - [ ] Key pages by frame hash, not SVG hash, so a page that only moved keeps its key. Turn only changed pages into
        SVG.
  - [ ] Read marks and links from the frames, replacing `takeMarks`. Scroll sync must work exactly as before.
  - [ ] Check bad math in memory, replacing `findBadMath` and `failing`, which spawn Typst again for each bad line.
  - [ ] Move PDF export, template previews and `cite.go` onto the sidecar. Drop the bundled `typst` CLI if nothing
        else uses it.
- [ ] **Shorter delay before rendering.** Once renders take about 20ms, cut `scheduleRender`'s 280ms to about 50ms.
      Only after the sidecar lands.

## Investigate first

- [x] **Font path.** Not worth it. Scanning `/System/Library/Fonts`, `/Library/Fonts` and `~/Library/Fonts` finds
      the same fonts as the system scan, in the same time (~65ms). The earlier speedup came from dropping system
      fonts altogether, which changes how templates look. The scan's ~65ms per render goes away only with the
      sidecar.
- [ ] **Measure what wasn't measured:** app startup, WebKit's time to paint SVG pages, scroll-sync cost, and memory
      with 140+ pages. The last two ideas below depend on these numbers.
- [ ] **Glyph dedupe.** Glyph symbols are about 60% of each page's SVG. Sharing one set of definitions needs
      inline SVG, which costs DOM. Only worth it if the paint measurement says SVG size hurts.
- [ ] **Render only pages near the viewport.** Turn visible ±2 pages into SVG now and the rest when idle. Only if
      long documents are still slow after the sidecar.
- [ ] **PNG pages via `typst-render`.** Only if WebKit's SVG painting turns out to be the bottleneck. The cost is
      CPU per page, and the text can't be selected.
- [ ] **typst.ts (Typst as WASM in the webview)** instead of the sidecar. Worth it only if the preview becomes
      interactive (clicking in it to edit). Downsides: it can't see system fonts, it's 1.5–3× slower than native,
      and it's a second copy of Typst beside PDF export. Decide before building the sidecar, not after.

## Not doing

- GPUI (Zed's UI), Tauri, or rewriting the Go backend in Rust. None of them touch the slow part. GPUI would mean
  rebuilding about 13k lines of CodeMirror widgets and giving up WebKit's spellcheck, input methods,
  accessibility, and the server mode that docs screenshots use.
