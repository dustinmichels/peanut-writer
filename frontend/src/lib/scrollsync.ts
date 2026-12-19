// Keeps the editor and preview scrolled to the same place, and tracks the
// heading the editor is scrolled to (for the outline). Every block the preview
// marks (paragraph, heading, figure, table, equation, code) is an anchor: the
// block a third of the way down one pane is a third of the way down the
// other, and between two blocks each pane's position is interpolated from the
// other's. While linked (state.scrollLinked), scrolling either pane brings the
// other along; only the link button unlinks them.

import { watch } from "vue";
import type { EditorView } from "@codemirror/view";
import { bisect } from "@/lib/bisect";
import { focusedLines, lineScrollTop, revealMargin } from "@/lib/editor";
import { pagesFirst, state } from "@/lib/store";

type Point = [editor: number, preview: number]; // scrollTops showing the same place

// Anchors are the points at blocks lo to hi-1 (from at), with start and end
// around them.
interface Anchors {
  at: (i: number) => Point;
  lo: number;
  hi: number;
  start: Point;
  end: Point;
}

// PreviewBlocks is where the preview shows the source's blocks: the lines of
// those that go down the pages in source order, ascending, and the preview's
// content y (px) of a marked line.
export interface PreviewBlocks {
  lines: number[];
  y: (line: number) => number | undefined;
}

// How long after one pane is moved to follow the other its scroll events are
// taken as the echo of following rather than the user's.
const echoMs = 150;

// syncScroll links the editor to the preview's scroller and its blocks. It
// returns the teardown, link, which links the panes and lines the preview up
// with the editor, reveal, which links them with a heading at the preview's
// top, and unlink.
export function syncScroll(
  view: EditorView,
  preview: HTMLElement,
  blocks: () => PreviewBlocks,
): { stop: () => void; link: () => void; reveal: (line: number) => void; unlink: () => void } {
  const ed = view.scrollDOM;
  let previewUntil = 0; // preview scroll events before this are echoes
  let editorUntil = 0; // editor scroll events before this are echoes
  // The heading last revealed: where the editor shows it at the top, the
  // preview shows it at its top too, moving with the editor pixel for pixel
  // rather than where the anchors put it, and the difference fades out over
  // a third of the editor away. An edit or scrolling the preview drops it.
  let pin: { line: number; doc: typeof view.state.doc } | undefined;

  // headings are the outline's headings the editor shows: those in the
  // focused section, if there is one.
  function headings() {
    const f = focusedLines(view.state);
    return f ? state.outline.filter((h) => h.line >= f.first && h.line <= f.last) : state.outline;
  }

  // anchors pairs the panes' positions at the start, at the blocks in [lo,
  // hi) (both can scroll to them, strictly increasing in both), and at the
  // end. Points are computed on demand: a scroll needs only a few, found by
  // bisection. Focused on a section, the editor's start and end are the
  // section's in the preview.
  function anchors(): Anchors {
    const { lines, y } = blocks();
    const eMax = Math.max(0, ed.scrollHeight - ed.clientHeight);
    let pMax = Math.max(0, preview.scrollHeight - preview.clientHeight);
    let p0 = 0;
    let from = 0;
    // Lines past the end are the last render's, of text since deleted.
    let to = bisect(0, lines.length, (i) => lines[i] > view.state.doc.lines);
    const f = focusedLines(view.state);
    if (f) {
      p0 = Math.min(pMax, Math.max(0, (y(f.first) ?? revealMargin) - revealMargin));
      const next = state.outline.find((h) => h.line > f.last);
      const ny = next && y(next.line);
      pMax = Math.max(p0, Math.min(pMax, ny === undefined ? pMax : ny - revealMargin));
      from = bisect(0, to, (i) => lines[i] >= f.first);
      to = bisect(from, to, (i) => lines[i] > f.last);
    }
    const eRef = ed.clientHeight / 3 - revealMargin;
    const pRef = preview.clientHeight / 3;
    const at = (i: number): Point => [lineScrollTop(view, lines[i])! - eRef, y(lines[i])! - pRef];
    const lo = bisect(from, to, (i) => {
      const [e, p] = at(i);
      return e > 0 && p > p0;
    });
    const hi = bisect(lo, to, (i) => {
      const [e, p] = at(i);
      return e >= eMax || p >= pMax;
    });
    return { at, lo, hi, start: [0, p0], end: [eMax, pMax] };
  }

  // follow tracks the editor's heading and, while linked, brings the preview
  // along.
  function follow() {
    // Hidden (the template is being customized), the editor has no place
    // for the preview to follow: a new render would send it to the top.
    if (!ed.clientHeight) return;
    state.currentHeading = currentHeading();
    if (!state.scrollLinked || !state.previewOpen) return;
    // Moved to another section, the preview still shows the last one until
    // it's rendered: scrolled to where the new one isn't, it flashed.
    if ((focusedLines(view.state)?.first ?? 0) !== pagesFirst) return;
    previewUntil = performance.now() + echoMs;
    const a = anchors();
    let p = along(a, ed.scrollTop, 0);
    if (pin && pin.doc !== view.state.doc) pin = undefined;
    const pe = pin && lineScrollTop(view, pin.line);
    if (pin && pe !== undefined) {
      const e = Math.min(a.end[0], Math.max(0, pe));
      const off = ed.scrollTop - e;
      const fade = 1 - Math.abs(off) / (ed.clientHeight / 3);
      const py = fade > 0 ? blocks().y(pin.line) : undefined;
      // 1:1, not through the anchors: revealLine lines up a heading's text,
      // a few px off its line box, and past a page break the anchors would
      // magnify that into hiding the heading's first line.
      if (py !== undefined) p += fade * (py - revealMargin + off - p);
    }
    preview.scrollTop = p;
  }

  // currentHeading is the last heading at or above the editor's top; at the
  // bottom, where later headings can't reach the top, the last one in view.
  function currentHeading(): number {
    const top = ed.scrollTop;
    const eMax = ed.scrollHeight - ed.clientHeight;
    const limit = eMax > 0 && top >= eMax - 2 ? top + ed.clientHeight - 48 : top + 1;
    // Headings go down the editor in order (any past the end last), so by
    // bisection: a long document has thousands.
    const hs = headings();
    const k = bisect(0, hs.length, (i) => {
      const e = lineScrollTop(view, hs[i].line);
      return e === undefined || e > limit;
    });
    return k > 0 ? hs[k - 1].line : 0;
  }

  const onEditor = () => {
    if (performance.now() < editorUntil) state.currentHeading = currentHeading();
    else follow();
  };
  // A mouse button held in the editor: moving the editor under it (the
  // preview's momentum after a flick) would select from the press to
  // wherever the text under the pointer ends up on release.
  let pressed = false;
  const onDown = () => (pressed = true);
  const onUp = () => (pressed = false);
  // While linked, scrolling the preview brings the editor along.
  const onPreview = () => {
    if (!state.previewOpen || !state.scrollLinked || pressed) return;
    if (performance.now() < previewUntil) return;
    pin = undefined;
    editorUntil = performance.now() + echoMs;
    ed.scrollTop = along(anchors(), preview.scrollTop, 1);
  };
  ed.addEventListener("scroll", onEditor, { passive: true });
  preview.addEventListener("scroll", onPreview, { passive: true });
  view.dom.addEventListener("mousedown", onDown);
  window.addEventListener("mouseup", onUp);

  // A new render or zoom moves the blocks in the preview, and focusing on
  // a section (or no longer) changes what the editor shows, maybe without
  // scrolling it: line them up again (after the pages are laid out).
  const stop = watch(
    () => [state.pages, state.outline, state.zoom, state.fitZoom, state.focusedHeading],
    follow,
    { flush: "post" },
  );

  return {
    stop() {
      stop();
      ed.removeEventListener("scroll", onEditor);
      preview.removeEventListener("scroll", onPreview);
      view.dom.removeEventListener("mousedown", onDown);
      window.removeEventListener("mouseup", onUp);
    },
    link() {
      state.scrollLinked = true;
      follow();
    },
    // After revealLine(line): the editor scrolls there now or on its next frame.
    reveal(line) {
      pin = { line, doc: view.state.doc };
      state.scrollLinked = true;
      follow();
    },
    unlink() {
      state.scrollLinked = false;
    },
  };
}

// along maps pane side's scrollTop x (0: editor, 1: preview) to the other
// pane's, linearly between the anchors around it.
function along({ at, lo, hi, start, end }: Anchors, x: number, side: 0 | 1): number {
  const k = bisect(lo, hi, (i) => at(i)[side] > x);
  const a = k > lo ? at(k - 1) : start;
  const b = k < hi ? at(k) : end;
  const o = 1 - side;
  const span = b[side] - a[side];
  const t = span > 0 ? Math.min(1, Math.max(0, (x - a[side]) / span)) : 0;
  return a[o] + t * (b[o] - a[o]);
}
