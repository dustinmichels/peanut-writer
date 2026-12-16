// Theme Studio's template: every part of the look comes from theme.json
// (templates.Theme), which Theme Studio edits. Colors are RRGGBB, "" for
// none; sizes in points unless noted.

#import "style.typ": ruled
#import "peanut.typ": region

#let th = json("theme.json")

#let color(hex) = if hex == "" { none } else { rgb("#" + hex) }
#let align-of(a) = if a == "center" { center } else if a == "right" { right } else { left }
#let cased(c, body) = if c == "upper" { upper(body) } else if c == "smallcaps" { smallcaps(body) } else { body }
#let style-of(italic) = if italic { "italic" } else { "normal" }

#let ink = color(th.textColor)
#let accent = color(th.accentColor)
#let body-font = (th.bodyFont, "Libertinus Serif")
#let heading-font = (th.headingFont,) + body-font
#let mono-font = (th.monoFont, "DejaVu Sans Mono")
#let level(n) = th.headings.at(calc.min(n, th.headings.len()) - 1)
// As Word: about 1.2em from line to line, single spaced. Leading is the gap
// under a line's baseline down to the next one's cap height (~0.7em).
#let leading = (1.2 * th.lineSpacing - 0.7) * 1em

#let page-number = context {
  let n = counter(page).display()
  if th.pageNumbers == "page" [Page #n]
  else if th.pageNumbers == "of" [#n of #counter(page).final().first()]
  else if th.pageNumbers == "dash" [– #n –]
  else { n }
}

#let template(meta, body) = {
  let get(k) = meta.at(k, default: "")
  set document(
    title: if get("title") != "" { get("title") } else { none },
    author: if get("author") != "" { get("author") } else { () },
  )
  let small = (size: th.headerSize * 1pt, fill: color(th.headerColor))
  set page(
    paper: if th.paper == "a4" { "a4" } else { "us-letter" },
    margin: (
      top: th.marginTop * 1in,
      bottom: th.marginBottom * 1in,
      left: th.marginLeft * 1in,
      right: th.marginRight * 1in,
    ),
    columns: th.columns,
    header: if get("header") != "" {
      set text(..small, style: style-of(th.headerItalic))
      block(
        width: 100%,
        inset: (bottom: if th.headerRule { 4pt } else { 0pt }),
        stroke: if th.headerRule { (bottom: 0.5pt + color(th.headerColor)) },
        align(align-of(th.headerAlign), region("header", get("header"))),
      )
    },
    footer: if th.pageNumbers != "none" { align(align-of(th.pageNumberAlign), text(..small, region("footer", page-number))) },
  )
  set columns(gutter: th.columnGap * 1in)
  set text(font: body-font, size: th.fontSize * 1pt, fill: ink, lang: "en", hyphenate: th.hyphenate)
  set par(
    justify: th.justify,
    leading: leading,
    spacing: leading + th.paragraphSpacing * 1pt,
    first-line-indent: th.firstLineIndent * 1em,
  )

  show list: it => region("list", it)
  show enum: it => region("list", it)
  show figure: it => region(if it.kind == table { "table" } else { "figure" }, it)
  show math.equation: it => region("equation", it)
  show outline: it => region("toc", it)

  // Headings: each level drawn as Theme Studio sets it.
  set heading(numbering: if th.headingNumbers != "none" { th.headingNumbers })
  show heading: it => {
    let s = level(it.level)
    if it.level == 1 and th.chapterBreak { pagebreak(weak: true) }
    set text(
      font: heading-font,
      size: s.size * 1pt,
      weight: s.weight,
      style: style-of(s.italic),
      fill: color(s.color),
    )
    set par(justify: false, first-line-indent: 0pt, leading: 0.35em)
    let rule = 0.6pt + accent
    block(
      above: s.spaceAbove * 1pt,
      below: s.spaceBelow * 1pt,
      sticky: true,
      width: 100%,
      stroke: if s.rule == "below" { (bottom: rule) } else if s.rule == "above" { (top: rule) },
      inset: if s.rule == "below" { (bottom: 0.3em) } else if s.rule == "above" { (top: 0.45em) } else { 0pt },
      align(align-of(s.align), region(if it.outlined { "heading" } else { "toc" }, level: it.level)[
        #if it.numbering != none [#counter(heading).display(it.numbering)#h(0.5em)]#cased(s.case, it.body)
      ]),
    )
  }

  // Lists.
  let marker(m) = text(fill: if th.bulletColor == "" { ink } else { color(th.bulletColor) }, m)
  set list(marker: th.bullets.map(marker), indent: th.listIndent * 1em, body-indent: 0.55em)
  set enum(indent: th.listIndent * 1em, body-indent: 0.55em)

  // Links to web pages (not citations, cross-references or the preview's marks).
  show link: it => {
    if type(it.dest) != str or it.dest.starts-with("peanut") { return it }
    let it = if th.linkColor != "" { text(fill: color(th.linkColor), it) } else { it }
    if th.linkUnderline { underline(offset: 2pt, it) } else { it }
  }

  // Block quotes.
  show quote.where(block: true): it => {
    let body = region("quote", text(fill: color(th.quoteColor), style: style-of(th.quoteItalic), it.body))
    if th.quoteStyle == "bar" {
      block(inset: (left: 1em, y: 2pt), stroke: (left: 2pt + accent), body)
    } else if th.quoteStyle == "box" {
      block(width: 100%, inset: (x: 1em, y: 0.8em), radius: 4pt, fill: accent.lighten(90%), body)
    } else { pad(x: 1.5em, body) }
  }

  // Code.
  show raw: set text(font: mono-font, size: th.codeSize * 1em)
  show raw: it => region("code", it)
  show raw.where(block: true): block.with(
    width: 100%,
    fill: color(th.codeFill),
    inset: if th.codeFill == "" { (left: 1em) } else { (x: 10pt, y: 8pt) },
    radius: th.codeRadius * 1pt,
  )
  show raw.where(block: false): box.with(fill: color(th.codeFill), inset: (x: 2pt), outset: (y: 2.5pt), radius: 2pt)

  // Tables.
  let rule = color(th.tableRuleColor)
  set table(
    inset: (x: 7pt, y: 4.5pt),
    fill: (x, y) => if y == 0 { color(th.tableHeaderFill) } else if calc.even(y) { color(th.tableStripeFill) },
    stroke: (x, y) => if th.tableStyle == "grid" { 0.5pt + rule }
      else if th.tableStyle == "lines" { (bottom: 0.5pt + rule) }
      else if y == 0 { (bottom: 0.6pt + rule) },
  )
  show table.cell.where(y: 0): it => {
    set text(fill: color(th.tableHeaderColor)) if th.tableHeaderColor != ""
    // The renderer makes header cells strong.
    show strong: s => if th.tableHeaderBold { s } else { s.body }
    it
  }
  show table: it => if th.tableStyle == "ruled" { ruled((top: 0.9pt + rule, bottom: 0.9pt + rule))(it) } else { it }
  show table: set text(size: th.tableSize * 1em)
  show table: set par(justify: false)

  // Captions: "Figure 1" styled as the theme labels it.
  set figure.caption(separator: [.#h(0.4em)])
  show figure.caption: it => {
    let l = [#it.supplement #context it.counter.display(it.numbering)]
    let l = if th.captionLabel == "bold" { strong(l) }
      else if th.captionLabel == "smallcaps" { smallcaps(l) }
      else if th.captionLabel == "accent" { text(fill: accent, weight: "bold", l) }
      else { l }
    region("caption", align(align-of(th.captionAlign), text(
      size: th.captionSize * 1pt,
      fill: color(th.captionColor),
      style: style-of(th.captionItalic),
    )[#l#it.separator#it.body]))
  }
  show figure.where(kind: table): set figure.caption(position: if th.tableCaptionTop { top } else { bottom })
  show figure: set block(above: 1.6em, below: 1.6em)

  show footnote.entry: set text(size: th.footnoteSize * 1pt)
  show footnote.entry: it => region("footnote", it)
  set outline(title: [Contents], indent: auto)

  // The title block, across every column.
  let byline = (get("author"), get("topic"), get("date")).filter(s => s != "")
  let title-block = {
    set par(first-line-indent: 0pt, justify: false, leading: 0.4em)
    set align(align-of(th.titleAlign))
    if get("title") != "" {
      block(below: 0.45em, text(
        font: heading-font,
        size: th.titleSize * 1pt,
        weight: if th.titleBold { "bold" } else { "regular" },
        fill: color(th.titleColor),
        region("title", cased(th.titleCase, get("title"))),
      ))
    }
    if get("subtitle") != "" {
      block(below: 0.6em, text(
        font: heading-font,
        size: th.subtitleSize * 1pt,
        fill: color(th.subtitleColor),
        style: style-of(th.subtitleItalic),
        region("subtitle", get("subtitle")),
      ))
    }
    if byline.len() > 0 {
      block(above: 1em, text(
        size: th.bylineSize * 1pt,
        fill: color(th.bylineColor),
        tracking: if th.bylineCase == "upper" { 0.08em } else { 0pt },
        region("byline", cased(th.bylineCase, byline.join([#h(0.5em)·#h(0.5em)]))),
      ))
    }
    if th.titleRule { block(above: 1em, line(length: 100%, stroke: 0.7pt + accent)) }
    if get("abstract") != "" {
      set align(left)
      block(inset: (x: 0.3in), above: 1.4em, text(size: 0.92em)[
        #text(weight: "bold", fill: accent)[Abstract]#h(0.6em)#get("abstract")
      ])
    }
  }
  let has-title = ("title", "subtitle", "author", "topic", "date", "abstract").any(k => get(k) != "")
  if has-title {
    if th.columns > 1 {
      place(top, float: true, scope: "parent", clearance: th.titleSpaceBelow * 1pt, block(width: 100%, title-block))
    } else {
      block(below: th.titleSpaceBelow * 1pt, title-block)
    }
  }
  body
}
