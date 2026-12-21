// Perigee: a midnight orbital diagram beside the title, numbered sections.
// Template Studio's settings (template.json's "studio") come from the theme.
#import "style.typ": custom-footer, heading-number, page-number, theme as th, theme-color, theme-heading, theme-par
#import "peanut.typ": region

#let font = (th.bodyFont, "Charter", "Libertinus Serif")
#let display = (th.headingFont, "Avenir Next", "Libertinus Sans")
#let mono = (th.monoFont, "Menlo", "DejaVu Sans Mono")
#let ink = theme-color(th.textColor)
#let accent = theme-color(th.accentColor)

#let orbit = image(bytes(
  "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 168 132'>"
  + "<rect width='168' height='132' fill='#191735'/>"
  + "<path stroke='#565173' stroke-width='.6' d='M84 0v132M0 66h168M42 0v132M126 0v132M0 33h168M0 99h168'/>"
  + "<g transform='rotate(-29 84 66)' fill='none' stroke='#C7BBFF' stroke-width='.8'>"
  + "<ellipse cx='84' cy='66' rx='89' ry='43'/><ellipse cx='72' cy='66' rx='66' ry='31'/>"
  + "<ellipse cx='61' cy='66' rx='43' ry='21'/><circle cx='48' cy='66' r='14' fill='#FFBD72' stroke='none'/>"
  + "<circle cx='138' cy='66' r='5' fill='#C7BBFF'/><circle cx='84' cy='109' r='3' fill='white'/>"
  + "<circle cx='61' cy='45' r='2' fill='white'/></g>"
  + "<path stroke='white' d='M19 21h10m-5-5v10m116 80h8m-4-4v8'/></svg>",
), width: 168pt)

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
      set text(font: mono, size: 10pt, fill: theme-color(theme-heading(1).color))
      grid(columns: (1fr, auto), align: horizon, column-gutter: 10pt,
        line(length: 100%, stroke: 0.6pt + accent),
        region("footer", if th.pageNumbers == "1" { context counter(page).display("01") } else { page-number }),
      )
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
    if it.level == 1 {
      block(width: 100%, above: s.spaceAbove * 1pt, below: s.spaceBelow * 1pt, sticky: true,
        stroke: (top: 0.65pt + accent), inset: (top: 9pt), {
          text(font: mono, size: s.size * 13pt / 17, fill: accent, heading-number(it))
          it.body
        })
    } else {
      block(above: s.spaceAbove * 1pt, below: s.spaceBelow * 1pt, sticky: true,
        if it.numbering != none [#counter(heading).display(it.numbering)#h(0.3em)#it.body] else { it.body })
    }
  }
  set list(indent: th.listIndent * 1em)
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
    block(stroke: (left: 2pt + accent), inset: (x: 13pt, y: 6pt), it)
  }
  show footnote.entry: set text(size: th.footnoteSize * 1pt)

  if get("title") != "" or get("subtitle") != "" {
    block(width: 100%, fill: rgb("#F2EFFB"), below: 0pt,
      grid(columns: (1fr, 168pt), align: horizon,
        block(inset: 16pt, {
          set par(spacing: 1em) // the subtitle's gap scales with its size
          if get("title") != "" {
            block(region("title", text(font: display, size: th.titleSize * 1pt, fill: theme-color(th.titleColor),
              weight: if th.titleBold { "bold" } else { "regular" }, par(leading: 0.35em, get("title")))))
          }
          if get("subtitle") != "" {
            region("subtitle", text(size: th.subtitleSize * 1pt, fill: theme-color(th.subtitleColor),
              style: if th.subtitleItalic { "italic" } else { "normal" }, get("subtitle")))
          }
        }), orbit,
      ),
    )
  }
  if byline.len() > 0 {
    block(width: 100%, above: 0pt, fill: rgb("#191735"), inset: (x: 16pt, y: 9pt),
      region("byline", text(font: mono, size: th.bylineSize * 1pt, fill: theme-color(th.bylineColor), byline.join("   /   "))),
    )
  }
  if get("abstract") != "" {
    block(above: 1.3em, below: 1.4em, text(size: 1.1em, get("abstract")))
  }
  body
}
