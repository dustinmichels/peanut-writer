// Wayfinder: a transit map under the title; each section is a stop on the line.
// Template Studio's settings (template.json's "studio") come from the theme.
#import "style.typ": custom-footer, heading-number, page-number, theme as th, theme-color, theme-heading, theme-par
#import "peanut.typ": region

#let font = (th.bodyFont, "Helvetica Neue", "Libertinus Sans")
#let display = (th.headingFont, "Helvetica Neue", "Libertinus Sans")
#let mono = (th.monoFont, "Menlo", "DejaVu Sans Mono")
#let ink = theme-color(th.textColor)
#let accent = theme-color(th.accentColor)

#let route = image(bytes(
  "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 480 66'>"
  + "<g fill='none' stroke-width='8' stroke-linejoin='round'>"
  + "<path stroke='#FFB41B' d='M0 51H100L140 11H269L309 51H480'/>"
  + "<path stroke='#EA5440' d='M0 31H184L204 51H351L391 11H480'/>"
  + "<path stroke='" + accent.to-hex() + "' d='M0 11H65L105 51H153L173 31H480'/></g>"
  + "<g fill='white' stroke='#123B40' stroke-width='3'>"
  + "<circle cx='30' cy='11' r='5'/><circle cx='85' cy='31' r='8'/><circle cx='120' cy='31' r='8'/>"
  + "<circle cx='153' cy='51' r='5'/><circle cx='180' cy='31' r='8'/><circle cx='226' cy='11' r='5'/>"
  + "<circle cx='252' cy='51' r='5'/><circle cx='289' cy='31' r='8'/><circle cx='330' cy='51' r='8'/>"
  + "<circle cx='371' cy='31' r='8'/><circle cx='412' cy='11' r='5'/><circle cx='451' cy='31' r='5'/></g></svg>",
), width: 100%)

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
    header: if get("header") != "" {
      region("header", text(font: mono, size: th.headerSize * 1pt, fill: theme-color(th.headerColor), get("header")))
    },
    footer: custom-footer(if th.pageNumbers != "none" {
      set text(font: mono, size: 10pt)
      align(right, block(fill: accent, radius: 12pt, inset: (x: 10pt, y: 5pt),
        region("footer", text(fill: white, weight: "bold", page-number)),
      ))
    }),
  )
  set text(font: font, size: th.fontSize * 1pt, fill: ink, lang: "en", hyphenate: th.hyphenate)
  set par(..theme-par)
  set outline(title: [Contents], indent: auto)
  set heading(numbering: if th.headingNumbers != "none" { th.headingNumbers })
  show heading: it => {
    let s = theme-heading(it.level)
    set text(font: display, size: s.size * 1pt, weight: s.weight, style: if s.italic { "italic" } else { "normal" },
      fill: theme-color(s.color))
    block(above: s.spaceAbove * 1pt, below: s.spaceBelow * 1pt, sticky: true, {
      // The stop on the line.
      if it.level == 1 { place(left + top, dx: -32pt, dy: 2pt, circle(radius: 7pt, stroke: 4pt + accent, fill: white)) }
      [#heading-number(it)#it.body]
    })
  }
  let bullet-color = if th.bulletColor == "" { ink } else { theme-color(th.bulletColor) }
  set list(marker: th.bullets.map(b => text(fill: bullet-color, b)), indent: th.listIndent * 1em)
  set enum(indent: th.listIndent * 1em)
  show figure.caption: set text(font: mono, size: th.captionSize * 1pt, fill: theme-color(th.captionColor),
    style: if th.captionItalic { "italic" } else { "normal" })
  show figure.where(kind: table): set figure.caption(position: top)
  set table(
    fill: (x, y) => if y == 0 { theme-color(th.tableHeaderFill) },
    stroke: (x, y) => (bottom: if y == 0 { 1pt + accent } else { 0.5pt + theme-color(th.tableRuleColor) }),
    inset: (x: 7pt, y: 5pt),
  )
  show table: set text(size: th.tableSize * 1em)
  // Links to web pages (not citations, cross-references or the preview's marks).
  show link: it => {
    if type(it.dest) != str or it.dest.starts-with("peanut") { return it }
    let it = if th.linkColor != "" { text(fill: theme-color(th.linkColor), it) } else { it }
    if th.linkUnderline { underline(stroke: 0.8pt + accent, offset: 2pt, it) } else { it }
  }
  show raw: set text(font: mono, size: th.codeSize * 1em)
  show raw.where(block: true): block.with(fill: theme-color(th.codeFill), inset: 10pt, width: 100%)
  show quote.where(block: true): it => {
    set text(fill: theme-color(th.quoteColor), style: if th.quoteItalic { "italic" } else { "normal" })
    block(fill: rgb("#D8F4EA"), inset: 13pt, radius: 8pt, it)
  }
  show footnote.entry: set text(size: th.footnoteSize * 1pt)

  if get("title") != "" {
    block(below: 8pt, region("title", text(font: display, size: th.titleSize * 1pt, weight: if th.titleBold { "bold" } else { "regular" },
      fill: theme-color(th.titleColor), tracking: -0.035em, par(leading: 0.28em, get("title")))))
  }
  if get("subtitle") != "" {
    block(region("subtitle", text(size: th.subtitleSize * 1pt, fill: theme-color(th.subtitleColor),
      style: if th.subtitleItalic { "italic" } else { "normal" }, get("subtitle"))))
  }
  route
  if byline.len() > 0 {
    block(region("byline", text(font: mono, size: th.bylineSize * 1pt, fill: theme-color(th.bylineColor), byline.join("   /   "))))
  }
  if get("abstract") != "" {
    block(above: 1.3em, below: 1.4em, text(size: 1.1em, get("abstract")))
  }
  body
}
