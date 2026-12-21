// Concert Program: a centered playbill with a gold frame and a rosette of interlaced strings.
// Template Studio's settings (template.json's "studio") come from the theme.

#import "style.typ": custom-footer, heading-number, page-number, ruled, theme as th, theme-color, theme-heading, theme-par
#import "peanut.typ": region

#let font = (th.bodyFont, "Baskerville", "Palatino", "Libertinus Serif")
#let heading-font = (th.headingFont,) + font
#let mono-font = (th.monoFont, "Menlo", "DejaVu Sans Mono")
#let gold = theme-color(th.accentColor)
#let plum = theme-color(theme-heading(2).color)
#let ink = theme-color(th.textColor)
#let paper = rgb("#FFFDF7")

#let rosette(size) = box(width: size, height: size, {
  let overlay = place.with(center + horizon)
  overlay(circle(radius: size / 2, fill: paper))
  for i in range(8) {
    overlay(rotate(22.5deg * i, ellipse(width: size * 0.92, height: size * 0.31, stroke: 0.45pt + gold)))
  }
  overlay(circle(radius: size * 0.09, fill: plum))
})

#let frame = block(width: 100%, height: 100%, inset: 29pt, block(
  width: 100%, height: 100%, stroke: 0.6pt + gold,
  {
    for (x, dx) in ((left, -11pt), (right, 11pt)) {
      for (y, dy) in ((top, -11pt), (bottom, 11pt)) {
        place(x + y, dx: dx, dy: dy, rosette(22pt))
      }
    }
  },
))

#let template(meta, body) = {
  let get(k) = meta.at(k, default: "")
  set document(
    title: if get("title") != "" { get("title") } else { none },
    author: if get("author") != "" { get("author") } else { () },
  )
  set page(
    paper: if th.paper == "a4" { "a4" } else { "us-letter" },
    margin: (top: th.marginTop * 1in, bottom: th.marginBottom * 1in, left: th.marginLeft * 1in, right: th.marginRight * 1in),
    fill: paper,
    background: frame,
    header: if get("header") != "" {
      align(center, text(font: font, size: th.headerSize * 1pt, tracking: 0.1em, fill: theme-color(th.headerColor), region("header", upper(get("header")))))
    },
    footer: custom-footer(if th.pageNumbers != "none" {
      align(center, text(font: font, size: th.headerSize * 1pt, fill: theme-color(th.headerColor), region("footer", page-number)))
    }),
  )
  set align(center)
  set text(font: font, size: th.fontSize * 1pt, fill: ink, lang: "en", hyphenate: th.hyphenate)
  set par(..theme-par)

  set heading(numbering: if th.headingNumbers != "none" { th.headingNumbers })
  show heading: it => {
    let s = theme-heading(it.level)
    set text(font: heading-font, size: s.size * 1pt, weight: s.weight, style: if s.italic { "italic" } else { "normal" },
      fill: theme-color(s.color))
    set par(justify: false, first-line-indent: 0pt)
    block(above: s.spaceAbove * 1pt, below: s.spaceBelow * 1pt, sticky: true,
      // The first level is a spaced-out composer's name.
      if it.level == 1 { text(tracking: 0.15em, upper[#heading-number(it)#it.body]) } else [#heading-number(it)#it.body])
  }

  set figure.caption(separator: [. ])
  show figure.caption: set text(size: th.captionSize * 1pt, fill: theme-color(th.captionColor),
    style: if th.captionItalic { "italic" } else { "normal" })
  show figure.where(kind: table): set figure.caption(position: top)
  set table(
    stroke: (x, y) => if y == 0 { (bottom: 0.5pt + theme-color(th.tableRuleColor)) } else { none },
    fill: (x, y) => if y == 0 { theme-color(th.tableHeaderFill) },
    inset: (x: 8pt, y: 5pt),
  )
  show table: set text(size: th.tableSize * 1em)
  show table: ruled((top: 0.7pt + theme-color(th.tableRuleColor), bottom: 0.7pt + theme-color(th.tableRuleColor)))
  // Links to web pages (not citations, cross-references or the preview's marks).
  show link: it => {
    if type(it.dest) != str or it.dest.starts-with("peanut") { return it }
    let it = if th.linkColor != "" { text(fill: theme-color(th.linkColor), it) } else { it }
    if th.linkUnderline { underline(offset: 2pt, it) } else { it }
  }
  show raw: set text(font: mono-font, size: th.codeSize * 1em)
  show raw.where(block: true): set align(left)
  show raw.where(block: true): block.with(fill: theme-color(th.codeFill), inset: if th.codeFill == "" { 0pt } else { 8pt }, width: 100%)
  show quote.where(block: true): it => block(above: 24pt, below: 24pt, inset: (x: 1em, y: 7pt),
    stroke: (top: 0.5pt + gold, bottom: 0.5pt + gold),
    text(size: 0.95em, style: if th.quoteItalic { "italic" } else { "normal" }, fill: theme-color(th.quoteColor), it.body),
  )
  let bullet-color = if th.bulletColor == "" { ink } else { theme-color(th.bulletColor) }
  set list(marker: th.bullets.map(b => text(fill: bullet-color, b)), indent: th.listIndent * 1em)
  set enum(indent: th.listIndent * 1em)
  show list: set align(left)
  show enum: set align(left)
  set outline(title: [Contents], indent: auto)
  show outline: set align(left)
  show footnote.entry: set text(size: th.footnoteSize * 1pt)

  let details = (get("author"), get("date")).filter(s => s != "")
  if ("topic", "title", "subtitle", "abstract").any(k => get(k) != "") or details.len() > 0 {
    set par(leading: 0.4em, first-line-indent: 0pt, justify: false)
    if get("topic") != "" {
      block(below: 15pt, text(size: 10pt, tracking: 0.18em, fill: gold, upper(get("topic"))))
    }
    if get("title") != "" {
      block(below: 12pt, text(font: heading-font, size: th.titleSize * 1pt, weight: if th.titleBold { "bold" } else { "regular" },
        fill: theme-color(th.titleColor), region("title", get("title"))))
    }
    if get("subtitle") != "" {
      block(below: 12pt, text(size: th.subtitleSize * 1pt, style: if th.subtitleItalic { "italic" } else { "normal" },
        fill: theme-color(th.subtitleColor), region("subtitle", get("subtitle"))))
    }
    if details.len() > 0 {
      block(text(size: th.bylineSize * 1pt, fill: theme-color(th.bylineColor), region("byline", details.join([#h(0.5em)#text(fill: gold)[·]#h(0.5em)]))))
    }
    if get("abstract") != "" {
      block(above: 12pt, inset: (x: 2em), text(size: 11pt, style: "italic", get("abstract")))
    }
    let rule = line(length: 100%, stroke: 0.55pt + gold)
    block(width: 68%, above: 18pt, below: 16pt, grid(
      columns: (1fr, auto, 1fr), column-gutter: 12pt, align: center + horizon,
      rule, rosette(46pt), rule,
    ))
  }
  body
}
