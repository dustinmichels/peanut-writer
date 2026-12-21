// Peanut Writer's document renderer: turns the document model (doc.json,
// written from internal/doc) into Typst content. Templates style the result
// with show and set rules; this file only says what each element is.

// LaTeX math is read by mitex (bundled, so nothing is downloaded).
#import "mitex/lib.typ": mimath
#import "style.typ": heading-icon, style

#let _align(a) = if a == "left" { left } else if a == "center" { center } else if a == "right" { right } else { auto }

// The live preview (not PDF export) compiles with `--input peanut-preview=1`.
#let _preview = sys.inputs.at("peanut-preview", default: "") == "1"
#let _inspect = _preview and style.at("inspector", default: false)

// _math is LaTeX math (display: on its own line), or its source in red when
// it can't be read: displayed, still an equation, so its number and the
// references to it stay. Empty math has no text (doc.json omits empty
// fields).
#let _math(n, display: false, ..args) = {
  let tex = n.at("text", default: "")
  if n.at("error", default: "") != "" {
    let src = text(fill: rgb("#b42318"), raw(tex))
    if display { math.equation(block: true, src, ..args) } else { src }
  } else {
    mimath(tex, block: display, ..args)
  }
}

// In the preview, blocks carry an invisible `peanut:<line>` link to their
// source line, which the app takes out of the SVG (render.readPage): to keep the editor and
// preview scrolled together, and to show where a click on a page is in the
// source. _mark puts it where a block (or a heading's text) starts, without
// moving anything; lists and quotes have their blocks marked instead.
#let _mark(line, dy: 0pt) = if _preview and line > 0 { place(dy: dy, link("peanut:" + str(line), box(width: 0.01pt, height: 0.01pt))) }
#let _placed(n) = if n.type in ("paragraph", "codeblock", "equation", "figure", "table") { _mark(n.at("line", default: 0)) }
// _unmarked drops the marks from content shown twice (the outline's copy of
// headings) or out of source order (footnotes, at the page's foot). The
// place a block's mark sits in goes too: left empty, it would split a
// footnote's number from its text.
#let _peanut-link(l) = type(l.dest) == str and l.dest.starts-with("peanut:")
#let _unmarked(body) = {
  show place: p => if p.body.func() == link and _peanut-link(p.body) { none } else { p }
  show link: l => if _peanut-link(l) { none } else { l }
  body
}

// _source-line is the line in the first mark in c, 0 when it has none.
#let _source-line(c) = {
  if type(c) != content { return 0 }
  if c.func() == link and _peanut-link(c) { return int(c.dest.slice(7)) }
  if c.has("children") {
    for x in c.children {
      let l = _source-line(x)
      if l > 0 { return l }
    }
  }
  if c.has("body") { return _source-line(c.body) }
  0
}

// Link annotations use Typst's actual laid-out fragments, including page
// breaks. They add no ink or boxes; readPage removes their SVG anchors.
// Only Theme Studio's preview inspects (style.json's inspector).
#let region(kind, body, level: 0, line: 0) = {
  if not _inspect { return body }
  let line = if line > 0 { line } else { _source-line(body) }
  link("peanut-region:" + kind + ":" + str(level) + ":" + str(line), body)
}

// inspectable marks the document's elements for Theme Studio's inspector,
// whatever template draws them (main.typ applies it inside the template's
// rules, so each is marked as the template draws it). Templates mark what
// they draw from the front matter themselves: title, subtitle, byline,
// header and footer.
#let inspectable(body) = {
  if not _inspect { return body }
  show heading: it => region(if it.outlined { "heading" } else { "toc" }, it, level: it.level)
  show list: it => region("list", it)
  show enum: it => region("list", it)
  show quote.where(block: true): it => region("quote", it)
  show figure: it => region(if it.kind == table { "table" } else { "figure" }, it)
  show figure.caption: it => region("caption", it)
  show math.equation: it => region("equation", it)
  show outline: it => region("toc", it)
  show raw: it => region("code", it)
  show footnote.entry: it => region("footnote", it)
  body
}

// Whether content is being laid out inside the outline.
#let _in_outline = state("peanut-in-outline", false)

// A callout (`> [!NOTE] Title`): a tinted panel with a colored rule and
// title. GitHub's five kinds have their colors; any other kind is a note's.
#let _callout-colors = (
  note: rgb("#0969da"),
  tip: rgb("#1a7f37"),
  important: rgb("#8250df"),
  warning: rgb("#9a6700"),
  caution: rgb("#cf222e"),
)
#let _callout(kind, title, body) = {
  let c = _callout-colors.at(kind, default: _callout-colors.note)
  block(
    width: 100%,
    fill: c.lighten(93%),
    stroke: (left: 3pt + c),
    radius: (right: 3pt),
    inset: (x: 12pt, y: 10pt),
    {
      block(above: 0pt, below: 0.7em, text(fill: c, weight: "bold", title))
      body
    },
  )
}

#let _missing(what) = block(
  width: 60%,
  height: 3cm,
  stroke: (paint: luma(170), dash: "dashed", thickness: 0.8pt),
  radius: 4pt,
  inset: 8pt,
  align(center + horizon, text(fill: luma(120), size: 0.85em)[Missing image \ #raw(what)]),
)

// A figure's border (`border=…`), drawn around each picture: the template's
// own (its `figure-borders`, name: picture => content) or one of these.
// Another name draws none. doc.Borders lists these.
#let _borders = state("peanut-borders", (:))
#let _frame-stroke = 0.75pt + luma(150)
#let _shadowed(img) = layout(size => {
  let m = measure(img, width: size.width)
  // Typst can't blur: rings of faint fills, each a little larger, fade out.
  // The box is left to fit the picture, whose width may be relative.
  box({
    for i in range(1, 7) {
      place(dx: 1.5pt, dy: 2.5pt, box(width: m.width, height: m.height, outset: i * 0.8pt, radius: i * 0.8pt, fill: black.transparentize(95%)))
    }
    img
  })
})
#let _bordered(name, img) = if name == "" { img } else {
  context {
    let own = _borders.get()
    if name in own { (own.at(name))(img) }
    else if name == "line" { box(stroke: _frame-stroke, img) }
    else if name == "rounded" { box(stroke: _frame-stroke, radius: 6pt, clip: true, img) }
    else if name == "shadow" { _shadowed(img) }
    else { img }
  }
}

// paragraphs sets the body's paragraphs apart the way front matter's
// `paragraphs` asks, if not the template's way: "spaced" (a gap) or
// "indented" (the first line). templates.DocxStyle.WithParagraphs matches it
// in Word.
#let paragraphs(meta, body) = {
  let p = meta.at("paragraphs", default: "")
  if p not in ("spaced", "indented") { return body }
  context {
    let indented = par.first-line-indent.amount != 0pt
    if p == "spaced" and indented {
      set par(first-line-indent: 0pt, spacing: par.leading + 0.75em)
      body
    } else if p == "indented" and not indented {
      set par(first-line-indent: 1.5em, spacing: par.leading)
      body
    } else { body }
  }
}

// overlong lets a word too wide for its line (a long URL, a hash, a key held
// down) break anywhere, rather than run off the page: Typst breaks lines only
// where the script allows. A word here is a run of letters, digits and the
// marks lines don't break around (not brackets, slashes, dashes, ? or !),
// in scripts that don't break between letters (as CJK and Thai do). One
// that fits is left as it is. The broken word's lines are filled one by one:
// Typst's optimized (justified) line breaking can take seconds over a word's
// thousands of break points. Where Typst hyphenates (justified text), a word
// of letters under 40 long is left to it: one in a box can't be hyphenated.
#let overlong(body) = {
  show regex("[\p{L}\p{M}\p{N}\p{Pc}.,:;=&#@*~^<>+$%\\\\'\"--[\p{Han}\p{Hiragana}\p{Katakana}\p{Hangul}\p{Thai}\p{Lao}\p{Khmer}\p{Myanmar}]]{20,}"): it => context {
    let hyphenates = if text.hyphenate == auto { par.justify } else { text.hyphenate }
    let word = it.text.match(regex("^[^\p{L}\p{M}\p{N}]*[\p{L}\p{M}']+[^\p{L}\p{M}\p{N}]*$")) != none
    if hyphenates and word and it.text.clusters().len() < 40 { it } else {
      box(layout(size => {
        if measure(it).width > size.width {
          set par(linebreaks: "simple")
          it.text.clusters().join("\u{200B}")
        } else { it }
      }))
    }
  }
  body
}

// node renders one block or inline (one function, since Typst functions
// can't call each other before they're defined). In a note (note: true), as
// in Word and the web page, a heading is bold text, kept out of the outline
// and its numbering, and a note within the note is its text in brackets,
// not a note numbered among the others.
#let node(n, note: false, body-style: "text") = {
  // doc.json omits empty fields: an empty code block's text, a link's
  // children (`[](url)`) or URL (`[a]()`), an empty quote's blocks.
  let body-style = if note { "footnote" } else if n.type in ("list", "quote") { n.type } else { body-style }
  let all(xs) = { for x in xs { node(x, note: note, body-style: body-style) } }
  let kids = n.at("children", default: ())
  let marked(x) = { _placed(x); node(x, note: note, body-style: body-style) }
  // Quotes, list items and notes are containers, where a page break (ours,
  // or a template's before chapter headings) is an error that stops the
  // whole document: there they're left out.
  let contained(c) = { show pagebreak: none; c }
  let blocks(xs) = contained(xs.map(marked).join(parbreak()))
  let t = n.type

  // Inlines.
  if t == "text" { n.at("text", default: "") }
  else if t == "strong" { strong(all(kids)) }
  else if t == "emph" { emph(all(kids)) }
  else if t == "strike" { strike(all(kids)) }
  else if t == "highlight" { highlight(all(kids)) }
  else if t == "code" { raw(n.at("text", default: "")) }
  else if t == "link" {
    // Typst can't link to an empty URL.
    let url = n.at("url", default: "")
    if url == "" { all(kids) } else { link(url, all(kids)) }
  }
  else if t == "linebreak" { linebreak() }
  else if t == "math" { _math(n, display: n.at("display", default: false)) }
  else if t == "image" {
    if n.at("src", default: "") != "" { box(image(n.src, height: 1.2em), baseline: 20%) } else { [\[image\]] }
  }
  else if t == "ref" {
    if n.at("kind", default: "") != "" { ref(label(n.label)) } else { text(weight: "bold")[??] }
  }
  else if t == "cite" {
    // Citations side by side are one group, "(Lee, 2019; Smith, 2020)". A
    // source the references lack is its key, as LaTeX shows one.
    for c in n.cites {
      if c.at("missing", default: false) { text(weight: "bold", "[" + c.key + "?]") }
      else {
        let args = (form: c.at("form", default: "normal"))
        if c.at("locator", default: "") != "" { args.insert("supplement", c.locator) }
        // Typst's year form is bare ("2019"); Pandoc's `[-@key]` reads "(2019)".
        if args.form == "year" [(#cite(label(c.key), ..args))] else { cite(label(c.key), ..args) }
      }
    }
  }
  else if t == "footnote" {
    // A note whose text isn't typed yet ("[^1]: ") has no blocks.
    let bs = n.at("blocks", default: ())
    if note { [ (#bs.map(x => node(x, note: true)).join([ ]))] } else {
      let body = bs.map(x => { _placed(x); node(x, note: true) }).join(parbreak())
      // A heading's note stays out of the outline's copy of the heading (a
      // show rule can't hide it: it would still be numbered and listed).
      context if not _in_outline.get() { footnote(_unmarked(contained(if body == none [] else { body }))) }
    }
  }

  // Blocks. Paragraphs are separated with parbreak() by whoever lays them out.
  else if t == "paragraph" {
    let body = all(n.at("inlines", default: ()))
    if _inspect { region(body-style, body, line: n.at("line", default: 0)) } else { body }
  }
  else if t == "heading" {
    if note { strong(all(n.at("inlines", default: ()))) } else {
      // The heading's mark is in its text, where the outline pane looks for
      // it; boxed, as a bare place would split the number from the text, and
      // raised from the baseline to the text's top, where scroll sync puts it.
      // A custom template's icon is left out of the outline's copy.
      let mark = _mark(n.at("line", default: 0), dy: -1em)
      let icon = if heading-icon != none { context if not _in_outline.get() { heading-icon } }
      heading(level: n.level, [#if mark != none { box(mark) }#icon#all(n.at("inlines", default: ()))])
    }
  }
  else if t == "list" {
    // Tight items: a nested list follows its text without a paragraph break.
    let tight = n.at("tight", default: false)
    let items = n.items.map(xs => if tight { contained(xs.map(marked).join()) } else { blocks(xs) })
    if n.at("ordered", default: false) {
      enum(start: n.at("start", default: 1), tight: n.at("tight", default: false), ..items)
    } else {
      list(tight: n.at("tight", default: false), ..items)
    }
  }
  else if t == "quote" {
    if "callout" in n { _callout(n.callout, n.title, blocks(kids)) } else { quote(block: true, blocks(kids)) }
  }
  else if t == "codeblock" { raw(n.at("text", default: ""), block: true, lang: n.at("lang", default: none)) }
  else if t == "rule" { block(above: 1.2em, below: 1.2em, line(length: 100%, stroke: 0.6pt + luma(160))) }
  else if t == "pagebreak" { pagebreak(weak: true) }
  else if t == "toc" {
    let depth = n.at("level", default: 3)
    if "title" in n { outline(depth: depth, title: if n.title == "" { none } else { n.title }) } else { outline(depth: depth) }
  }
  else if t == "bibliography" {
    // The style is set only when a citation is of a source refs.bib has.
    let style = n.at("text", default: "")
    if style != "" { bibliography("/refs.bib", title: none, style: style) }
  }
  else if t == "equation" {
    // Only a labelled equation is numbered (doc.json leaves the label out
    // when an earlier block has it).
    let numbered = n.at("number", default: 0) > 0
    let eq = _math(n, display: true, numbering: if numbered { "(1)" } else { none })
    let l = n.at("label", default: "")
    if numbered and l != "" [#eq#label(l)] else { eq }
  }
  else if t == "figure" {
    let w = n.at("width", default: 0)
    let pics = n.at("pictures", default: ())
    let border = n.at("border", default: "")
    let body = if pics.len() > 0 {
      // A grid: rows of pictures, each row's in equal columns (columns
      // holds the room in each row), together w wide (or the full width).
      let cell = p => if p.at("src", default: "") != "" {
        _bordered(border, image(p.src, width: 100%))
      } else { _missing(p.at("missing", default: "")) }
      let rows = ()
      let i = 0
      for room in n.at("columns", default: (pics.len(),)) {
        rows.push(grid(
          columns: (1fr,) * room,
          gutter: 0.6em,
          align: center + horizon,
          ..pics.slice(i, calc.min(i + room, pics.len())).map(cell),
        ))
        i += room
      }
      block(width: if w > 0 { w * 1% } else { 100% }, stack(spacing: 0.6em, ..rows))
    } else if n.at("src", default: "") != "" {
      _bordered(border, image(n.src, width: if w > 0 { w * 1% } else { auto }))
    } else { _missing(n.at("missing", default: "")) }
    let cap = n.at("caption", default: ())
    let f = figure(body, kind: image, caption: if cap.len() > 0 { all(cap) } else { none })
    let l = n.at("label", default: "")
    let f = if l != "" [#f#label(l)] else { f }
    // Left and right figures take their caption with them, as in Word.
    let pos = n.at("position", default: "")
    if pos == "" { f } else {
      show figure: set align(_align(pos))
      f
    }
  }
  else if t == "table" {
    let header = n.at("header", default: ())
    let rows = n.at("rows", default: ())
    let cols = calc.max(header.len(), 1)
    let tbl = table(
      columns: cols,
      align: (x, y) => _align(n.align.at(x, default: "")),
      table.header(..header.map(c => strong(all(c)))),
      ..rows.map(r => r.map(c => all(c))).flatten(),
    )
    let cap = n.at("caption", default: ())
    let f = figure(tbl, kind: table, caption: if cap.len() > 0 { all(cap) } else { none })
    let l = n.at("label", default: "")
    if l != "" [#f#label(l)] else { f }
  }
}

// _pieces is inlines xs as words and the spaces between them (each a
// dictionary, `(gap: space)`), each styled by f as its inline is: a paragraph
// that can be split between any two words. Code, math, notes, citations and
// the like are a word each.
#let _pieces(xs, f) = {
  let out = ()
  for x in xs {
    let t = x.type
    if t == "text" {
      for (i, s) in x.at("text", default: "").split(regex("[ \t\n]+")).enumerate() {
        if i > 0 { out.push((gap: f(" "))) }
        if s != "" { out.push(f(s)) }
      }
    } else if t in ("strong", "emph", "strike", "highlight", "link") {
      let url = x.at("url", default: "")
      let g = if t == "strong" { strong } else if t == "emph" { emph } else if t == "strike" { strike } else if t == "highlight" { highlight } else if url == "" { c => c } else { c => link(url, c) }
      out += _pieces(x.at("children", default: ()), c => f(g(c)))
    } else { out.push(f(node(x))) }
  }
  out
}

// _words is inlines xs as words, each `(gap: space before, word: content)`.
#let _words(xs) = {
  let ws = ()
  let gap = none
  for p in _pieces(xs, c => c) {
    if type(p) == dictionary { gap = p.gap }
    else if gap != none or ws.len() == 0 { ws.push((gap: gap, word: p)); gap = none }
    else { ws.at(-1).word = ws.at(-1).word + p }
  }
  ws
}

// _joined is words ws (from _words) as text again.
#let _joined(ws) = ws.enumerate().map(((i, w)) => if i == 0 or w.gap == none { w.word } else { w.gap + w.word }).join()

// Largest prefix satisfying a monotone layout constraint.
#let _fit(count, fits) = {
  let (lo, hi) = (0, count + 1)
  while hi - lo > 1 {
    let mid = calc.div-euclid(lo + hi, 2)
    if fits(mid) { lo = mid } else { hi = mid }
  }
  lo
}

// Let a figure rise into the preceding paragraph when the following prose
// would leave a hole. Never pull text across a non-paragraph block.
#let _wrapped(fig, paras, prev, before) = layout(size => {
  let whole(p) = { _placed(p); node(p) }
  let w = fig.at("width", default: 0)
  let fw = if w > 0 { w * 1% * size.width }
    else if fig.at("pictures", default: ()).len() == 0 and fig.at("src", default: "") != "" { calc.min(measure(image(fig.src)).width, size.width / 2) }
    else { size.width / 2 }
  let gap = 1.2em.to-absolute()
  let tw = size.width - fw - gap
  let normal() = (before + (whole(fig),) + paras.map(whole)).join(parbreak())
  if tw < 12em.to-absolute() or (prev == none and paras.len() == 0) { return normal() }
  // Drawn 100% of fw wide: the caption wraps to the picture's width, aligned
  // as the template aligns captions.
  let f = block(width: fw, node(fig + (width: 100, position: "")))
  let fh = measure(f).height
  let height(xs) = measure(block(width: tw, xs.join(parbreak()))).height
  let two = height(([Ag\ Ag],))
  let line = two - height(([Ag],))
  if fh < two - line / 2 or fh > size.height { return normal() }
  let para(p, body) = if _inspect { region("text", body, line: p.at("line", default: 0)) } else { body }
  let prefix(p, ws, n) = {
    _placed(p)
    para(p, _joined(ws.slice(0, n)))
    if par.justify { linebreak(justify: true) }
  }
  let lead = before
  let side = ()
  let rest = ()
  if prev != none {
    let following = ()
    for p in paras {
      following.push(node(p))
      if height(following) >= 0.7 * fh { break }
    }
    if height(following) < 0.7 * fh {
      if height(before + following) <= fh + line {
        side = before
        lead = ()
      } else {
        // Take a suffix, finishing the last full-width line above the figure.
        let ws = _words(prev.at("inlines", default: ()))
        let n = _fit(ws.len(), k => height((_joined(ws.slice(-k)),) + following) <= fh)
        if n > 0 and n < ws.len() {
          let full(k) = measure(block(width: size.width, _joined(ws.slice(0, k)))).height
          let h = full(ws.len() - n)
          let cut = _fit(ws.len(), k => full(k) <= h)
          if cut < ws.len() {
            lead = (prefix(prev, ws, cut),)
            side.push(para(prev, _joined(ws.slice(cut))))
          }
        }
      }
    }
  }
  for p in paras {
    if rest.len() > 0 { rest.push(whole(p)); continue }
    // One extra line is cheaper than a stranded ending below the picture.
    if height(side + (node(p),)) <= fh + line { side.push(whole(p)); continue }
    if fh - height(side) < two - line / 2 { rest.push(whole(p)); continue }
    let ws = _words(p.at("inlines", default: ()))
    let n = _fit(ws.len(), k => height(side + (_joined(ws.slice(0, k)),)) <= fh)
    if n == 0 { rest.push(whole(p)) } else {
      side.push(prefix(p, ws, n))
      rest.push(para(p, _joined(ws.slice(n))))
    }
  }
  if height(side) < two { return normal() }
  let beside = side.join(parbreak())
  let left = fig.at("position", default: "") == "left"
  let g = block(breakable: false, grid(
    columns: if left { (fw, 1fr) } else { (1fr, fw) },
    column-gutter: gap,
    ..if left { (f, beside) } else { (beside, f) },
  ))
  (lead + ({ _placed(fig); g },) + rest).join(parbreak())
})

// render renders the whole document body. borders are the template's figure
// borders (see _bordered).
#let render(doc, format-block: none, borders: (:)) = {
  _borders.update(borders)
  // Footnote numbers are drawn smaller and raised rather than with the
  // font's superscript glyphs: many fonts have ¹ ² ³ but not 4 and up. The
  // size and rise are set, not read from the font (Typst's default): some
  // fonts' metrics (Optima, Helvetica Neue) make them specks.
  set super(typographic: false, size: 0.6em, baseline: -0.5em)
  // Braille (the editor's ⠿ grip, written in prose) is in few text fonts, and
  // Typst's own fallback can pick macOS's LastResort, which draws a box.
  // Name fonts that have it: macOS, Linux, Windows.
  show regex("[\u{2800}-\u{28FF}]+"): set text(font: ("Apple Braille", "Apple Symbols", "DejaVu Sans", "Segoe UI Symbol"))
  // A table that fits on a page is kept whole with its caption, moving to the
  // next page if need be. One taller than a page continues on the next (its
  // header repeats) rather than running off the bottom; a caption above it
  // still goes with its first rows.
  show figure.where(kind: table): set block(breakable: true)
  show figure.where(kind: table): it => layout(size => {
    if measure(width: size.width, it).height <= size.height {
      set block(breakable: false)
      it
    } else {
      show figure.caption.where(position: top): c => block(sticky: true, c)
      it
    }
  })
  // A display equation too wide for its line (Typst doesn't break one, and
  // its number would be drawn over it) is drawn smaller, to fit.
  show math.equation.where(block: true): it => layout(size => {
    let w = measure(it).width
    if w <= size.width { it } else {
      set text(size: text.size * (size.width / w))
      it
    }
  })
  // Outline entries repeat heading text: leave the preview's marks and
  // footnotes out.
  show outline: it => {
    // In the preview, an entry is covered by a `peanut-goto:<line>` link to
    // its heading's source line, for a click on it to go there
    // (render.readPage). Set over it, as the entry's own link would win
    // inside it, and isn't in the SVG.
    show outline.entry: e => {
      let l = _source-line(e.element.body)
      if not _preview or l == 0 { return e }
      layout(size => {
        let h = measure(e, width: size.width).height
        place(dy: -0.3em, link("peanut-goto:" + str(l), box(width: size.width, height: h + 0.6em)))
        e
      })
    }
    show: _unmarked
    _in_outline.update(true)
    it
    _in_outline.update(false)
  }
  // A template can style a block according to its neighbors without losing
  // the normal inline rendering or the source marks used by the preview.
  // Only an independently rendered paragraph can be borrowed by a figure.
  let prev = none
  let bs = doc.blocks
  let out = ()
  // Typst stops a while loop after 10,000 rounds, even on a longer document.
  let skip = 0
  for (at, b) in bs.enumerate() {
    if at < skip { continue }
    let wrap = b.type == "figure" and b.at("wrap", default: false)
    let c = if wrap {
      let j = at + 1
      for k in range(at + 1, bs.len()) {
        if bs.at(k).type != "paragraph" { break }
        j = k + 1
      }
      skip = j
      _wrapped(b, bs.slice(at + 1, j), prev, if prev == none { () } else { (out.pop(),) })
    } else { node(b) }
    out.push({ if not wrap { _placed(b) }; if format-block == none { c } else { format-block(doc, at, c) } })
    prev = if b.type == "paragraph" and format-block == none { b }
  }
  out.join(parbreak())
}
