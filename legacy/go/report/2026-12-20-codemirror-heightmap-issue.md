# CodeMirror issue draft: offscreen line keeps a stale height when an inline widget's estimate grows (2026-12-20)

Draft bug report for CodeMirror's tracker, https://code.haverbeke.berlin/codemirror/dev/issues. The GitHub repository
`codemirror/dev` is archived, so the report can't be filed with `gh`. Posting needs a code.haverbeke.berlin account
(sign in with GitHub or Codeberg).

CodeMirror's CONTRIBUTING.md says code written by AI language models is not welcome in pull requests. So this is a
bug report with a reproduction and a suggested one-line change, not a PR. The text and script below were drafted
with an AI assistant: read them, run the script, and rewrite in your own words before posting.

Local copy of the fix: `frontend/patches/@codemirror%2Fview@6.43.15.patch`. Drop it once a release fixes this.

---

## Title

Line height not updated when an offscreen line's inline widget gets a larger `estimatedHeight`

## Body

**Version:** @codemirror/view 6.44.3 (also 6.43.15). Seen in WebKit 27.2 and Chromium 158 on macOS 27.3; the cause
isn't browser-specific.

**What happens:** an inline widget decoration with `estimatedHeight` sits on a line far outside the viewport. When
the decoration is replaced by one with a larger `estimatedHeight`, the line keeps its old height in the height map.
`lineBlockAt(pos).height` and `contentHeight` don't change, so the scrollbar is wrong until the line is scrolled
into view and measured. Then the content height jumps.

**Expected:** the line's height follows the new estimate, as it does the first time a widget is added.

**Steps:** paste this into https://codemirror.net/try/ and check the console:

```js
import { EditorView } from "codemirror";
import { EditorState, StateEffect, StateField } from "@codemirror/state";
import { Decoration, WidgetType } from "@codemirror/view";

class Box extends WidgetType {
  constructor(h) {
    super();
    this.h = h;
  }
  eq(o) {
    return o.h == this.h;
  }
  get estimatedHeight() {
    return this.h;
  }
  toDOM() {
    let d = document.createElement("span");
    d.style.cssText = `display: inline-block; height: ${this.h}px; width: 10px`;
    return d;
  }
}

const setBox = StateEffect.define();
const boxes = StateField.define({
  create: () => Decoration.none,
  update(deco, tr) {
    for (let e of tr.effects)
      if (e.is(setBox))
        return Decoration.set([
          Decoration.widget({ widget: new Box(e.value.h), side: 1 }).range(e.value.pos),
        ]);
    return deco.map(tr.changes);
  },
  provide: (f) => EditorView.decorations.from(f),
});

let doc = Array.from({ length: 2000 }, (_, i) => `line ${i}`).join("\n");
let view = new EditorView({ doc, extensions: [boxes], parent: document.body });
view.scrollDOM.style.height = "300px";

let line = view.state.doc.line(1500); // far below the viewport
let report = (label) => console.log(label, view.lineBlockAt(line.from).height, view.contentHeight);

requestAnimationFrame(() => {
  report("initial");
  view.dispatch({ effects: setBox.of({ pos: line.to, h: 50 }) });
  report("estimatedHeight 50");
  view.dispatch({ effects: setBox.of({ pos: line.to, h: 150 }) });
  report("estimatedHeight 150");
});
```

Output (6.44.3):

```text
initial 18.1875 36383
estimatedHeight 50 50 36414.8125
estimatedHeight 150 50 36414.8125    <- expected 150 36514.8125
```

**Cause:** in `HeightMapText.replace`, a single replacement `HeightMapText` of about the same length (`< 10` chars
difference) keeps the old node's height. That's right when the text changed slightly, but here the new node's
`widgetHeight` is different, so the old height is stale.

Requiring the widget height to match makes the example print 150 / 36514.8125:

```diff
-        if (nodes.length == 1 && (node instanceof HeightMapText || node instanceof HeightMapGap && (node.flags & 4 /* Flag.SingleLine */)) &&
+        if (nodes.length == 1 && (node instanceof HeightMapText && node.widgetHeight == this.widgetHeight || node instanceof HeightMapGap && (node.flags & 4 /* Flag.SingleLine */)) &&
```

**Context:** a Markdown editor that measures offscreen figures and tables in the background and hands their heights
to CodeMirror through `estimatedHeight`, so the scrollbar stays stable. Without the change, a re-measured block kept
its first estimate and the scrollbar jumped when it came into view.
