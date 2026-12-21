# Performance overview (2026-12-20)

Six passes on 2026-12-20 made Peanut Writer faster and smoother on long documents. Each pass has a detailed report
(`improvements-N.md`): how it was measured, what changed and why, what was tried and dropped, and the stack's limits.
This page is the overview: where things stand, how the app stays fast, how to measure it, and what's left.

## Where things stand

The test documents are the welcome guide (`starter/welcome.md`) repeated N times, with footnotes gathered at the end.
All numbers come from headless WebKit (the engine the macOS app's WKWebView uses) running the server-mode app. None
were taken in the desktop app itself.

| Document   | Size   | Pages | Key → frame p50 / p95 | Last key → preview | Status             |
| ---------- | ------ | ----- | --------------------- | ------------------ | ------------------ |
| Guide ×10  | 42 KB  | 36    | 10 / 18 ms            | ~0.3 s             | Smooth             |
| Guide ×40  | 166 KB | 141   | 12 / 21 ms            | ~0.4 s             | Smooth             |
| Guide ×100 | 416 KB | 351   | 14 / 19 ms            | ~0.55 s            | Smooth             |
| Guide ×250 | 1 MB   | 876   | ~24 ms                | ~1.7 s             | Good; preview lags |
| Guide ×750 | 3 MB   | 2,626 | ~53 ms                | 5–25 s             | Works, not smooth  |

A frame is 16.7 ms at 60 Hz. At p95, a key typed in documents up to 351 pages shows within about one or two frames.

### Headline gains

| What                                           | Before    | After      | Pass |
| ---------------------------------------------- | --------- | ---------- | ---- |
| Open → first preview pages, 351 pages          | 2.5–2.7 s | 0.8–1.0 s  | 1    |
| Background file check traffic, 416 KB document | 440 KB/s  | 151 B/s    | 1    |
| Scrollbar resizes while scrolling the editor   | many      | 1–3        | 2, 4 |
| Enter in a 1 MB document (JS)                  | 13.6 ms   | 9.9 ms     | 4    |
| 3 MB document: full preview                    | never     | ~17 s      | 5    |
| 1 MB: last key → preview                       | ~3.1 s    | ~1.7 s     | 5    |
| Editor's offscreen measuring finished, 1 MB    | 11.3 s    | 3.6 s      | 6    |
| Word count on the main thread, 1 MB            | 23 ms     | 0 (worker) | 6    |

## The reports

| Pass                   | Focus                                                                                                      |
| ---------------------- | ---------------------------------------------------------------------------------------------------------- |
| [1](improvements-1.md) | `mise run perf`; quick first render; stop re-sending unchanged files; re-measure only edited lines         |
| [2](improvements-2.md) | CodeMirror height-map bug (patched); accurate offscreen heights; preview page swaps wait for typing pauses |
| [3](improvements-3.md) | Typing in footnotes; less work in the opening frame; image paths resolved once per parse                   |
| [4](improvements-4.md) | Cheaper decoration rebuilds (tables, block walks); measured heights survive rebuilds                       |
| [5](improvements-5.md) | Documents over 10,000 blocks preview again; long compiles no longer timed out; faster Go preview path      |
| [6](improvements-6.md) | Offscreen measuring batched; word count in a worker; outline and preview lists no longer redraw on scroll  |

## How the app stays fast

Most of these were added during this work. Each is easy to undo without noticing, so check here before changing
the code around it.

### Opening

- **Quick first render** (`frontend/src/lib/store/preview.ts`, `quickEnd`): a long document's preview first
  typesets only about the first 20,000 characters, ending at a paragraph break, then the whole document.
- **Work kept out of the first frame** (`frontend/src/lib/actions/documents.ts`): the word count runs after the
  text is shown, in a worker (`frontend/src/lib/markdown/words.worker.ts`).

### Typing

- **Edits map decorations instead of rebuilding them** where it's safe (`decorations.ts`, `moved()`): typing inside
  a paragraph or a footnote only shifts existing decorations. `decorations.test.ts` checks the result matches a
  fresh build at every position: keep it passing.
- **Cheaper rebuilds** when one is needed (Enter, `:`, `[`): tables are parsed once per distinct source text
  (`tableOf`), and headings, `[TOC]` and page breaks share one walk of the top-level blocks (`fields.ts`,
  `topBlocks`).
- **Preview swaps wait for a typing pause** (`preview.ts`, `typingPause`): new pages are shown after 150 ms without
  keys, or after 1.5 s at most, so drawing SVG pages doesn't stall keys.
- **Footnote numbers and citations redraw only when needed** (`decorations.ts`, `features/citations/editor.ts`).

### Scrolling

- **Offscreen lines are measured in the background** (`frontend/src/lib/editor/wrapping.ts`) so CodeMirror knows
  real heights before you scroll to them and the scrollbar doesn't resize. Figures, tables and equations are
  rendered offscreen to measure them. Batches are sent several per transaction (pass 6), an edit forgets only the
  batches it touched, and heights survive decoration rebuilds (`keepSized`, `SizedBlock.eq`).
- **CodeMirror patch** (`frontend/patches/@codemirror%2Fview@6.43.15.patch`): fixes `HeightMapText.replace` reusing
  a stale height. Without it, the scrollbar jumps after edits.
- **Lists don't redraw while scrolling**: preview page rows use `v-memo`, and the outline's highlighted heading is
  set on the row directly (`OutlinePane.vue`, `light`).
- **Preview pages near the viewport are decoded one at a time** (`preview.ts`, `loadNear`).

### Preview pipeline (Go)

- **One `typst watch` per open document** (`internal/render/live.go`). A compile that is still running isn't treated
  as stuck: the wait continues while Typst's log says `compiling`, for up to 5 minutes.
- **Only pages that actually changed are re-read**: rewritten files are hashed and compared, and changed pages are
  read in parallel. `tagEnd` (`page.go`) skips quoted SVG path data.
- **Cheaper input for Typst**: `cloneBlocks` (`render.go`) replaces a JSON round trip, and `doc.Parse` caches image
  paths and skips text with no references.
- **No `while` loops over blocks in `peanut.typ`**: Typst stops a `while` loop after 10,000 rounds. Use `for`.
- **Unchanged files aren't re-sent** (`service.go`, `fileStamp`): the once-a-second external-change check compares
  size and modification time.

## Measuring

```sh
mise run perf                                        # 36, 141 and 351 pages in headless WebKit
PEANUT_SERVER=/path/to/peanut-writer-server mise run perf   # another build, for A/B
go test ./internal/render -bench Preview             # the Go side of an edit
```

`docs/reference/development.md` → Performance describes what `perf` reports. Practical notes:

- Compare runs made back to back. WebKit timings vary about ±20% between runs, more when the machine is busy.
- WebKit has no scriptable CPU profiler. To name hot JavaScript, profile the same scenario in Chromium over CDP
  with an unminified build (`bun run build:dev`). Native costs (layout, SVG drawing, GC) differ between engines;
  Safari's Web Inspector shows WebKit's.
- Pure functions (word count, table parsing, decoration builds) can be timed in bun, which runs JavaScriptCore,
  WebKit's JS engine.
- For documents above 351 pages, repeat the guide more times. At 3 MB, allow minutes for the first compile.

## Limits of this stack

- **Typst typesets the whole document after every edit, and the CLI can't do less.** An edit costs about 0.4 s at
  351 pages, 1 s at 876 and 5–6 s at 2,626. `typst watch` also waits about 100 ms for file events to settle.
- **WebKit draws SVG pages on the main thread**: 40–60 ms per newly visible page. Typing pauses hide this while
  typing, not while scrolling the preview fast.
- **CodeMirror compares every replacing decoration on each edit**, so a keystroke's cost grows with the document
  (~9 ms at 1 MB). It also only estimates offscreen heights, hence the background measuring.
- **WKWebView has no `requestIdleCallback`**; background work uses `setTimeout` and yields less precisely.
- **Main-thread JavaScript competes with typing.** Workers fit pure functions of the text; anything that needs
  CodeMirror's state stays on the main thread.
- **Changing frameworks wouldn't help much.** Tauri uses the same WKWebView on macOS, and Electron adds about 150 MB
  without touching Typst, which is the main cost.

## What's next

Roughly in order of payoff. `todo/performance.md` tracks them.

1. **Typeset only near the cursor past ~1,000 pages.** The focused-section mode already does this by hand.
2. **A Rust process embedding Typst as a library**: no file-watch delay, the document kept in memory, unchanged
   pages skipped before export, and PNG pages at the current zoom (cheaper for WebKit to draw).
3. **Render only the visible rows** of the preview's page list and the outline once they reach thousands of rows.
4. **Scan figures and footnotes in a worker** on open, to shorten the first frame of very large documents.
5. **Report the height-map bug to CodeMirror** with a minimal reproduction, and drop the patch once a release
   fixes it.

## Maintenance notes

- **Upgrading `@codemirror/view`** needs the patch rebased or removed. It is pinned to 6.43.15 through
  `patchedDependencies` in `frontend/package.json`.
- **Numbering rules** live in both `internal/doc` and `frontend/src/lib/markdown/`. Several caches above key on
  source text, so a rule change in one place still has to be made in the other.
- **`bun test` needs `localStorage`.** One test fails with `localStorage is not defined` unless a stand-in is
  loaded first (`bun test --preload <shim>`). This predates this work.
