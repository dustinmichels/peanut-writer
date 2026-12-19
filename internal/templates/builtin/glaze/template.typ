// Glaze: a loose handful of glazed tiles, heavy uppercase type, a 3×3 tile grid.
// Template Studio's settings (template.json's "studio") come from the theme.
#import "style.typ": custom-footer, heading-number, page-number, theme as th, theme-color, theme-heading, theme-par
#import "peanut.typ": region

#let font = (th.bodyFont, "Avenir Next", "Helvetica Neue", "Libertinus Sans", "DejaVu Sans")
#let display = (th.headingFont, "Avenir Next", "Helvetica Neue", "Libertinus Sans", "DejaVu Sans")
#let mono = (th.monoFont, "Menlo", "DejaVu Sans Mono")
#let ink = theme-color(th.textColor)
#let accent = theme-color(th.accentColor)
#let clay = rgb("#E6DCCB")
// Sage, olive crackle, mustard, terracotta, dusty rose, periwinkle, slate, forest.
#let glazes = ("#A7B59A", "#5E6B45", "#D8A93A", "#C98A5E", "#B79A98", "#9DB2D8", "#5D7894", "#4F6B55").map(rgb)

#let cased(c, body) = if c == "upper" { upper(body) } else if c == "smallcaps" { smallcaps(body) } else { body }

// One handmade tile: glossy where the light hits, pooling darker, the glaze
// breaking thin to pale clay at the rim.
#let tile(size, glaze) = box(width: size, height: size, radius: size * 0.18,
  fill: gradient.radial(glaze.lighten(22%), glaze, glaze.darken(14%), center: (32%, 28%), radius: 85%),
  stroke: size * 0.05 + color.mix((glaze, 45%), (clay, 55%)))

// A loose pile across the page: (x, y, size, angle, glaze).
#let handful = block(width: 100%, height: 64pt, {
  for (x, y, s, a, g) in (
    (0%, 22pt, 30pt, -8deg, 0), (5%, 6pt, 26pt, 12deg, 2), (9.5%, 30pt, 28pt, 4deg, 6),
    (15%, 12pt, 32pt, -14deg, 3), (21%, 30pt, 25pt, 9deg, 1), (25.5%, 4pt, 27pt, -5deg, 5),
    (31%, 24pt, 31pt, 16deg, 4), (37%, 8pt, 26pt, -11deg, 7), (41.5%, 31pt, 28pt, 6deg, 2),
    (47%, 13pt, 30pt, -3deg, 0), (53%, 29pt, 26pt, 13deg, 6), (57.5%, 3pt, 29pt, -15deg, 3),
    (63%, 25pt, 27pt, 7deg, 5), (68.5%, 9pt, 31pt, -9deg, 1), (74%, 31pt, 25pt, 11deg, 4),
    (78.5%, 5pt, 28pt, -6deg, 7), (84%, 23pt, 30pt, 14deg, 0), (89.5%, 9pt, 26pt, -12deg, 2),
    (93.5%, 30pt, 27pt, 5deg, 6),
  ) {
    place(top + left, dx: x, dy: y, rotate(a, tile(s, glazes.at(g))))
  }
})

// The tile-grid icon.
#let motif(cell, color) = grid(columns: 3, gutter: cell * 0.32,
  ..range(9).map(_ => box(width: cell, height: cell, stroke: 1pt + color)))

#let template(meta, body) = {
  let get(k) = meta.at(k, default: "")
  let byline = (get("author"), get("topic"), get("date")).filter(s => s != "")
  set document(
    title: if get("title") != "" { get("title") } else { none },
    author: if get("author") != "" { get("author") } else { () },
  )
  set page(
    paper: if th.paper == "a4" { "a4" } else { "us-letter" },
    margin: (top: th.marginTop * 1in, bottom: th.marginBottom * 1in, left: th.marginLeft * 1in, right: th.marginRight * 1in),
    // The thin warm rule along the top edge.
    background: place(top, rect(width: 100%, height: 4pt, fill: accent)),
    header: if get("header") != "" {
      region("header", text(font: display, size: th.headerSize * 1pt, weight: "bold", tracking: 0.1em,
        fill: theme-color(th.headerColor), upper(get("header"))))
    },
    footer: custom-footer(if th.pageNumbers != "none" {
      set text(font: display, size: 9pt, weight: "bold", fill: theme-color(th.headerColor))
      region("footer", grid(columns: (1fr, auto), align: horizon, column-gutter: 8pt,
        align(right, if th.pageNumbers == "dash" { context [— #counter(page).display() —] } else { page-number }),
        motif(3.2pt, theme-color(th.headerColor))))
    }),
  )
  set text(font: font, size: th.fontSize * 1pt, fill: ink, lang: "en", hyphenate: th.hyphenate)
  set par(..theme-par)
  set outline(title: [Contents], indent: auto)
  show outline.entry.where(level: 1): set text(font: display, weight: "bold")

  set heading(numbering: if th.headingNumbers != "none" { th.headingNumbers })
  show heading: it => {
    let s = theme-heading(it.level)
    set text(font: display, size: s.size * 1pt, weight: if it.level == 1 and s.weight == "bold" { 800 } else { s.weight },
      style: if s.italic { "italic" } else { "normal" }, fill: theme-color(s.color))
    set par(justify: false, first-line-indent: 0pt)
    block(above: s.spaceAbove * 1pt, below: s.spaceBelow * 1pt, sticky: true,
      if it.level == 1 {
        // Each chapter gets the next glaze in the set.
        let n = counter(heading).get().first()
        grid(columns: (auto, 1fr), column-gutter: 0.45em, align: horizon,
          rotate(-6deg, tile(0.72em, glazes.at(calc.rem(n - 1, glazes.len())))),
          [#heading-number(it)#cased(s.case, it.body)])
      } else [#heading-number(it)#cased(s.case, it.body)])
  }
  let bullet-color = if th.bulletColor == "" { accent } else { theme-color(th.bulletColor) }
  set list(marker: th.bullets.map(b => text(fill: bullet-color, b)), indent: th.listIndent * 1em, body-indent: 0.6em)
  set enum(indent: th.listIndent * 1em,
    numbering: n => text(font: display, weight: "bold", fill: theme-color(theme-heading(1).color))[#n.])

  show figure.caption: set text(font: display, size: th.captionSize * 1pt, fill: theme-color(th.captionColor),
    style: if th.captionItalic { "italic" } else { "normal" })
  show figure.where(kind: table): set figure.caption(position: top)
  set table(
    fill: (x, y) => if y == 0 { theme-color(th.tableHeaderFill) },
    stroke: (x, y) => (bottom: if y == 0 { 1.2pt + theme-color(theme-heading(1).color) } else { 0.5pt + theme-color(th.tableRuleColor) }),
    inset: (x: 8pt, y: 6pt),
  )
  show table.cell.where(y: 0): set text(weight: "bold")
  show table: set text(size: th.tableSize * 1em)
  // Links to web pages (not citations, cross-references or the preview's marks).
  show link: it => {
    if type(it.dest) != str or it.dest.starts-with("peanut") { return it }
    let it = if th.linkColor != "" { text(fill: theme-color(th.linkColor), it) } else { it }
    if th.linkUnderline { underline(stroke: 1pt + accent, offset: 2pt, it) } else { it }
  }
  show raw: set text(font: mono, size: th.codeSize * 1em)
  show raw.where(block: true): block.with(fill: theme-color(th.codeFill), radius: 5pt,
    inset: if th.codeFill == "" { 0pt } else { 10pt }, width: 100%)
  // A pull quote set on a bisque tile.
  show quote.where(block: true): it => block(width: 100%, radius: 7pt, inset: (x: 16pt, y: 13pt),
    fill: clay.lighten(45%), stroke: (left: 5pt + glazes.at(0)),
    text(fill: theme-color(th.quoteColor), style: if th.quoteItalic { "italic" } else { "normal" }, it.body))
  show footnote.entry: set text(size: th.footnoteSize * 1pt)

  {
    set par(justify: false, first-line-indent: 0pt)
    handful
    if get("header") != "" or get("title") != "" or get("subtitle") != "" or byline.len() > 0 {
      block(above: 20pt, below: 0pt, grid(columns: (1fr, auto), column-gutter: 18pt, align: (left + bottom, right + bottom),
        {
          if get("title") != "" {
            block(below: 12pt, region("title", text(font: display, size: th.titleSize * 1pt,
              weight: if th.titleBold { 900 } else { "regular" }, tracking: -0.02em, fill: theme-color(th.titleColor),
              par(leading: 0.12em, upper(get("title"))))))
          }
          if get("subtitle") != "" {
            block(below: 8pt, region("subtitle", text(size: th.subtitleSize * 1pt, fill: theme-color(th.subtitleColor),
              style: if th.subtitleItalic { "italic" } else { "normal" }, get("subtitle"))))
          }
          if byline.len() > 0 {
            region("byline", text(font: display, size: th.bylineSize * 1pt, weight: "medium", tracking: 0.08em,
              fill: theme-color(th.bylineColor), upper(byline.join("   ·   "))))
          }
        },
        motif(9pt, theme-color(th.titleColor)),
      ))
    }
  }
  if get("abstract") != "" {
    block(above: 1.6em, below: 1.4em, text(size: 1.12em, get("abstract")))
  }
  body
}
