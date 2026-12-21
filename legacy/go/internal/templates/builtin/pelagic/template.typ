// Pelagic: a woodcut sea under a setting sun, centered italic pull quotes.
// Template Studio's settings (template.json's "studio") come from the theme.
#import "style.typ": custom-footer, heading-number, page-number, theme as th, theme-color, theme-heading, theme-par
#import "peanut.typ": region

#let font = (th.bodyFont, "Georgia", "Libertinus Serif")
#let display = (th.headingFont, "Baskerville", "Libertinus Serif")
#let mono = (th.monoFont, "Menlo", "DejaVu Sans Mono")
#let ink = theme-color(th.textColor)
#let headings = theme-color(theme-heading(1).color)
#let accent = theme-color(th.accentColor)

// Overlapping swells cut through the sun in successively darker inks.
#let sea = image(bytes(
  "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 480 88'>"
  + "<circle cx='240' cy='45' r='41' fill='" + accent.to-hex() + "'/>"
  + "<path fill='#ACD8D6' d='M0 42 Q48 27 110 42 T240 42 T360 42 T480 42 V88 H0Z'/>"
  + "<path fill='#489FA8' d='M0 51 Q45 68 135 49 T290 54 T480 46 V88 H0Z'/>"
  + "<path fill='#167486' d='M0 64 Q70 42 180 62 T365 63 T480 60 V88 H0Z'/>"
  + "<path fill='#104B60' d='M0 70 Q75 90 210 68 T390 72 T480 69 V88 H0Z'/>"
  + "<path stroke='white' fill='none' d='M191 51h54m-20 5h42m-58 6h34m-27 10h40m-16 6h33'/>"
  + "<path stroke='#104B60' stroke-width='2' fill='none' d='M119 19q9 0 13 6q4-6 13-6 M143 12q5 0 8 4q3-4 8-4'/>"
  + "</svg>",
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
      region("header", text(font: display, size: th.headerSize * 1pt, fill: theme-color(th.headerColor), get("header")))
    },
    footer: custom-footer(if th.pageNumbers != "none" {
      set text(font: display, size: 10pt, fill: headings)
      region("footer", align(center, if th.pageNumbers == "dash" { context [— #counter(page).display() —] } else { page-number }))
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
    set par(justify: false, first-line-indent: 0pt)
    block(above: s.spaceAbove * 1pt, below: s.spaceBelow * 1pt, sticky: true,
      if it.level == 1 {
        // Centered under a short accent rule.
        align(center, { block(below: 7pt, line(length: 27pt, stroke: 1.6pt + accent)); [#heading-number(it)#it.body] })
      } else [#heading-number(it)#it.body])
  }
  show figure.caption: set text(font: display, size: th.captionSize * 1pt, fill: theme-color(th.captionColor),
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
  show raw.where(block: true): block.with(fill: theme-color(th.codeFill), inset: if th.codeFill == "" { 0pt } else { 10pt }, width: 100%)
  show quote.where(block: true): it => block(inset: (x: 9%, y: 6pt),
    align(center, text(font: display, size: 15pt, fill: theme-color(th.quoteColor),
      style: if th.quoteItalic { "italic" } else { "normal" }, it.body)),
  )
  show footnote.entry: set text(size: th.footnoteSize * 1pt)

  align(center, {
    set par(justify: false, first-line-indent: 0pt)
    sea
    if get("title") != "" {
      block(above: 17pt, below: 9pt, region("title", text(font: display, size: th.titleSize * 1pt,
        weight: if th.titleBold { "bold" } else { "regular" }, fill: theme-color(th.titleColor), par(leading: 0.3em, get("title")))))
    }
    if get("subtitle") != "" {
      block(region("subtitle", text(size: th.subtitleSize * 1pt, fill: theme-color(th.subtitleColor),
        style: if th.subtitleItalic { "italic" } else { "normal" }, get("subtitle"))))
    }
    if byline.len() > 0 {
      block(region("byline", text(size: th.bylineSize * 1pt, fill: theme-color(th.bylineColor), byline.join("  ·  "))))
    }
  })
  if get("abstract") != "" {
    block(above: 1.3em, below: 1.4em, text(size: 1.1em, get("abstract")))
  }
  body
}
