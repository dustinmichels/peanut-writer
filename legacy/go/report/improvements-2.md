# Performance pass 2 (2026-12-20)

Follows `improvements-1.md`. This pass went after what pass 1 left: the editor's scrollbar resizing as you scroll,
typing stalls while the preview updates, and how all of it holds up on a 1 MB document.

## How it was measured

- `mise run perf` (`docs/scripts/perf.ts`) as in pass 1: the welcome guide ×10, ×40, ×100 in the server-mode app in
  headless WebKit. It now also reports `typing.finalMs`: the last key typed → the preview's last page change (see
  §2 for why the per-word `previewMs` stopped meaning what it did).
- A throwaway ×250 variant (1 MB, 876 pages) for scaling.
- A probe that reads CodeMirror's height map for every line before scrolling (the estimate) and after scrolling
  through everything (the measured height), and lists the lines that differ.
- Chromium CPU profiles over CDP (self and inclusive time, and "what did this function call") for typing and
  scrolling on the 1 MB document, with an unminified build.
- Instrumented builds (Go timings around `Render`, `inputs` and the Typst watch; `console.log` in CodeMirror's
  height map), all removed.
- A/B runs against a build without the change, back to back, several times; the machine's load varied.

## Results

Before = end of pass 1. After = now. Same machine, back-to-back runs; ranges are over runs.

| Metric                                                                           | Before                             | After                            |
| -------------------------------------------------------------------------------- | ---------------------------------- | -------------------------------- |
| Editor content heights during a fast scroll (scrollbar thumb resizes), 141 pages | 16–19                              | 3                                |
| Same, 351 pages                                                                  | 13–15                              | 3                                |
| Same, 36 pages                                                                   | 13–15                              | 5                                |
| Lines estimated wrong before scrolling to them, 141 pages                        | 322 of 3161 (5000 px off in total) | ~120, all footnotes (≤6 px each) |
| Key → next frame, p95, 351 pages                                                 | 20–50 ms                           | 19–23 ms                         |
| Key → next frame, max, 351 pages                                                 | 47–58 ms                           | 29–46 ms                         |
| Keys over 50 ms, 351 pages                                                       | 0–3 per 69                         | 0                                |
| Last key → preview final, 351 pages                                              | 550–810 ms                         | 520–565 ms                       |
| Key → next frame, p50 / max, 876 pages (1 MB)                                    | 22–47 / 90–264 ms                  | 21–23 / 49–66 ms                 |

Opening, preview scrolling and short documents are unchanged (within noise).

## What I changed

### 1. The editor's height estimates are now right before you scroll (scrollbar no longer resizes)

The editor measures offscreen lines in the background (`wrapping.ts`) and gives CodeMirror each one's height, so the
scrollbar's size and position stay put. Four separate faults kept those measurements from landing:

**a. A CodeMirror bug** (`@codemirror/view` 6.43.15, patched with `bun patch`:
`frontend/patches/@codemirror%2Fview@6.43.15.patch`, applied on every `bun install`). When a line's decorations
change, `HeightMapText.replace` keeps the line's old height if the new node has about the same length, and marks it up
to date. A line that gains a widget with a larger `estimatedHeight` (our measured height arriving for an offscreen
line) kept its old estimate. Traced with logging in the height map: the node had `widgetHeight 81.56` and
`height 54.375` and was never recomputed. The patch reuses the old height only when the widget height is unchanged.
It's a one-line condition; worth reporting upstream with a minimal reproduction (a `Decoration.widget` with
`estimatedHeight` added to an offscreen wrapped line).

**b. References and footnote marks were sampled with the wrong text.** The sample said "Figure 00"; the editor says
"Figure 100" from the hundredth figure on, and wraps a row earlier. Samples now take the text from the actual
widgets on the line (`RefWidget.text`, `FootnoteMarkWidget.number`), keep punctuation after a reference on its row
as the editor does (`glued`, `pw-nowrap`), show inline math's `$` in the text font and keep its backslashes
(`\dots` had become `dots`), and the measurement cache key includes those texts.

**c. Equations were never measured offscreen.** They're drawn from images, so their height is only known once drawn
(102 px estimated vs 126–150 px real). They're now measured like figures: drawn offscreen one at a time (`toDOM`
takes a `ready` callback), their heights kept by content (`equationHeights`). The first one asks for all of the
document's equations at once, so they're drawn in a single Typst run instead of one run each.

**d. A batch that met a picture or equation still loading elsewhere was marked done without being measured.** In a
document that shows the same picture twice, or repeats an equation, everything after the second copy in that batch
kept its estimate for good. Such a batch now waits for the load and is measured then.

Also: footnotes are measured with their smaller type and their number in place of `[^label]: `.

What's left: short footnotes are estimated a few px too tall. CodeMirror never estimates a line below one row of
the editor's text, and footnotes use smaller type; a widget can raise an estimate but not lower it.

### 2. Typing doesn't stall while the preview updates

`frontend/src/lib/store/preview.ts`.

WebKit draws each new page's SVG on the main thread, about 40–60 ms a page, and a page drawn while you type delays the
next letter. Pass 1 already decoded new pages one at a time. Now:

- **New pages wait for a pause in typing** (`typingPause`: 150 ms since the last key), or until the preview has gone
  1.5 s without new pages, so continuous typing still sees it update.
- **Renders are pipelined.** As soon as one render's pages arrive, the next compile starts (if the text changed
  meanwhile); showing pages no longer holds up the next compile. Results are shown in order, and one that's already
  behind a newer result is dropped instead of being decoded for nothing.

Measured on 351 pages over 5 A/B pairs: key p95 20–50 ms → 19–23 ms, max 47–58 → 34–51 ms, no key over 50 ms; the
last word reaches the preview a little sooner (550–810 → 520–565 ms). The trade-off: while you type, the preview shows
the text as of your last pause, a word or so behind, instead of catching up mid-word. `previewMs` per word now
usually measures an earlier word's render, so `finalMs` is the number to watch.

Checked by script: open, type, Focus on Section and back, with the status bar's "typesetting" indicator clearing each
time.

### 3. Word count waits longer on long documents

`frontend/src/lib/actions/documents.ts`. Counting words takes ~45 ms on 1 MB, run 250 ms after typing stops; a key
typed in that pause waited for it. The wait is now `max(250 ms, 1 ms per KB)`.

## Tried and reverted

**Only drawing inline decorations near the viewport.** On every keystroke, CodeMirror compares the old and new
decoration sets to find height changes (`heightRelevantDecoChanges` → `RangeSet.compare`). It can skip unchanged
chunks only when they hold no replacing decorations, and ours are full of them (heading marks, references,
footnote marks: 8,251 of 11,501 ranges on 1 MB). That's ~9 ms a keystroke in Chromium on 1 MB. Drawing all but block
widgets only in the viewport cut it to ~2 ms, but made offscreen height estimates worse (heights during a fast scroll
3 → 12): CodeMirror estimates a line's height from its text length minus what decorations hide, and with
references unhidden offscreen that estimate exceeded the measured one. Key latency in WebKit didn't measurably
improve, so I reverted it.

**A smaller first preview** (8k characters instead of 20k): the first render took the same ~450 ms. It's fixed
cost: Typst starting on a new document and the 100 ms file-watch settle, not page count.

## Where the time goes now

Per keystroke on 351 pages (WebKit, key → next frame p50 13 ms): CodeMirror's update and drawing. On 1 MB (p50
~22 ms): the decoration compare above (~9 ms), incremental Markdown parsing (~2 ms), the app's per-edit scans of the
document for items, notes and front matter (~2 ms), and the rest in WebKit's own layout and paint (CPU profiles
show that as "(program)"; JavaScript is a minority).

Per edit, behind the preview, 351 pages: Go parses the document (35–45 ms) and builds Typst's input (doc.json, 1 MB,
~22 ms); then Typst notices the file (~100 ms), recompiles and writes changed pages (200–250 ms); then the pages are
read and drawn. On 1 MB the last key → preview final is ~1.9–3.2 s, almost all Typst.

## Limits of this stack (new findings)

- **CodeMirror compares all replacing decorations on every edit.** Cost grows with the document: ~9 ms a keystroke
  at 1 MB. Avoiding it means fewer replacing decorations (e.g. heading marks drawn with CSS instead of a widget), or
  drawing them only near the viewport with exact offscreen heights, which needs a CodeMirror change: a way for a
  widget's height to be authoritative rather than a lower bound.
- **CodeMirror can't estimate a line shorter than one row** of the editor's main text, so a smaller-type line
  (footnotes) is overestimated until scrolled to.
- **WebKit draws SVG images on the main thread.** Holding page swaps for typing pauses hides this from typing, not
  from scrolling: a fast scroll through the preview still has an occasional 50–200 ms frame as new pages come in
  (preview scroll p95 22–25 ms on 351 pages, 31–41 ms on 876). Raster pages (PNG) from a Typst sidecar, drawn at the
  current zoom, are the fix (see pass 1).
- **Typst's incremental compile still lays out the whole document after an edit** (200–250 ms at 351 pages, ~1.5 s
  at 876). Only typesetting less (the pages near the edit, or the viewport) would change that, which Typst's CLI
  can't do; a sidecar using Typst as a library could lay out the edited section alone for a fast first look, then
  the whole.

## Suggestions, in order

1. Report the height-map bug upstream with a minimal reproduction; drop the patch once a release fixes it. The
   patch is pinned to 6.43.15: upgrading `@codemirror/view` needs it rebased or removed.
2. Rust sidecar for Typst (from pass 1): in-memory compile, no 100 ms file-watch settle, PNG pages at the current
   zoom, and the edited section typeset first.
3. Heading marks as CSS (`::before` with the `#`s hidden by a mark decoration rather than replaced) would remove 2,500
   of the 8,251 replacing decorations on 1 MB: worth it only if 1 MB documents matter.

## Checks run

- `mise run check` (vue-tsc): passes.
- `bun test`: 29 pass, 1 fails (`localStorage is not defined` in `decorations.test.ts`), the same failure as before
  these changes.
- `mise run perf` (all three documents) on the final build, plus the A/B runs and scripted checks above.
