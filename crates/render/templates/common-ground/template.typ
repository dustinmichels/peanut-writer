// Common Ground: a street of mixed homes under the title; each section has a house beside it.
// Template Studio's settings (template.json's "studio") come from the theme.
#import "style.typ": custom-footer, heading-number, page-number, theme as th, theme-color, theme-heading, theme-par
#import "peanut.typ": region

#let font = (th.bodyFont, "Charter", "Georgia", "Libertinus Serif")
#let display = (th.headingFont, "Avenir Next", "Helvetica Neue", "Libertinus Sans")
#let mono = (th.monoFont, "Menlo", "DejaVu Sans Mono")
#let ink = theme-color(th.textColor)
#let accent = theme-color(th.accentColor)

// A continuous street elevation. Reuse the same joinery across the different facades.
#let street = image(bytes(
  "<svg xmlns='http://www.w3.org/2000/svg' xmlns:xlink='http://www.w3.org/1999/xlink' viewBox='0 0 480 64'>"
  + "<defs>"
  + "<g id='window'><path fill='#fffdf2' d='M0 0h8v11H0z'/><path fill='#31566a' d='M1 1h6v3H1zM1 5h6v5H1z'/></g>"
  + "<g id='row'><use xlink:href='#window'/><use xlink:href='#window' x='15'/><use xlink:href='#window' x='30'/></g>"
  + "<g id='door'><path fill='#fffdf2' d='M0 0h12v18H0z'/><path fill='" + accent.to-hex() + "' d='M1 1h10v17H1z'/>"
  + "<path fill='#fffdf2' d='M3 3h6v5H3z'/><circle fill='#fffdf2' cx='9' cy='12' r='0.8'/></g>"
  + "<g id='tree'><ellipse cy='-24' rx='11' ry='19' fill='#579580'/><path fill='#317564' d='M0 -43a11 19 0 0 1 0 38z'/>"
  + "<path stroke='#19394c' stroke-width='1.5' fill='none' d='M0 0v-30M0 -16l-6 -7M0 -21l5 -6'/></g>"
  + "<g id='gable'><path d='M2 0v-29l20 -16 20 16V0z'/><path fill='#19394c' d='M0 -30l22 -18 22 18v5L22 -43 0 -25z'/>"
  + "<use xlink:href='#window' x='18' y='-33'/><use xlink:href='#window' x='8' y='-17'/><use xlink:href='#door' x='23' y='-18'/></g>"
  + "<g id='flats'><path d='M0 0v-53h54V0z'/><path fill='#19394c' d='M-2 -56h58v4H-2zM18 -21h18v3H18z'/>"
  + "<use xlink:href='#row' x='8' y='-48'/><use xlink:href='#row' x='8' y='-34'/>"
  + "<use xlink:href='#window' x='8' y='-16'/><use xlink:href='#window' x='38' y='-16'/><use xlink:href='#door' x='21' y='-18'/></g>"
  + "</defs><g transform='translate(0 62)'>"
  + "<circle cx='379' cy='-41' r='16' fill='#f8c35c'/>"
  + "<path fill='#dceae6' d='M0 0v-13h37v-21h32v18h74v-11h58v12h82v-24h34v18h91v-12h36v18h36V0z'/>"
  + "<use xlink:href='#gable' x='20' fill='#edbd70'/><use xlink:href='#flats' x='84' fill='#91bfbe'/>"
  + "<use xlink:href='#gable' x='148' fill='#e79a79'/><use xlink:href='#gable' x='192' fill='#f3cb88'/>"
  + "<use xlink:href='#flats' x='259' fill='#e9a98b'/>"
  + "<path fill='#8ab8b7' d='M329 0v-35h70V0z'/><path fill='#19394c' d='M326 -38h76v4h-76zM336 -22h35V0h-35z'/>"
  + "<path stroke='#fffdf2' d='M348 -22V0M359 -22V0'/><path fill='#fffdf2' d='M333 -28h41l3 9h-47z'/>"
  + "<path fill='" + accent.to-hex() + "' d='M333 -28h6l-2 9h-7zM345 -28h6v9h-7zM357 -28h6l1 9h-7zM369 -28h5l3 9h-7z'/>"
  + "<use xlink:href='#door' x='381' y='-18'/><use xlink:href='#gable' x='417' fill='#f3cb88'/>"
  + "<use xlink:href='#tree' x='11'/><use xlink:href='#tree' x='72'/><use xlink:href='#tree' x='246'/>"
  + "<use xlink:href='#tree' x='410'/><use xlink:href='#tree' x='469'/>"
  + "<path stroke='#19394c' stroke-width='2' d='M0 0h480'/></g></svg>",
), width: 100%)

// A little house: the marker beside each main heading.
#let house(size, fill) = polygon(fill: fill, ..(
  (0, 0.42), (0.5, 0), (1, 0.42), (1, 1), (0.62, 1), (0.62, 0.6),
  (0.38, 0.6), (0.38, 1), (0, 1),
).map(((x, y)) => (x * size, y * size)))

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
      set text(font: display, size: 9pt, weight: "bold", fill: theme-color(th.headerColor))
      stack(spacing: 6pt, line(length: 100%, stroke: 0.6pt + theme-color(th.tableRuleColor)),
        align(right, box(baseline: 1pt, house(8pt, accent)) + h(5pt) + region("footer", page-number)))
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
      if it.level == 1 { place(left + top, dx: -21pt, dy: 1pt, house(11pt, accent)) }
      [#heading-number(it)#it.body]
    })
  }
  let bullet-color = if th.bulletColor == "" { ink } else { theme-color(th.bulletColor) }
  set list(marker: th.bullets.map(b => text(fill: bullet-color, b)), indent: th.listIndent * 1em)
  set enum(indent: th.listIndent * 1em)
  show figure.caption: set text(font: display, size: th.captionSize * 1pt, fill: theme-color(th.captionColor),
    style: if th.captionItalic { "italic" } else { "normal" })
  show figure.where(kind: table): set figure.caption(position: top)
  set table(
    fill: (x, y) => if y == 0 { theme-color(th.tableHeaderFill) },
    stroke: (x, y) => (bottom: if y == 0 { 1pt + accent } else { 0.5pt + theme-color(th.tableRuleColor) }),
    inset: (x: 8pt, y: 4pt),
  )
  show table: set text(font: display, size: th.tableSize * 1em)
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
    block(inset: (x: 11pt, y: 4pt), stroke: (left: 2pt + accent), width: 100%, it.body)
  }
  show footnote.entry: set text(size: th.footnoteSize * 1pt)

  if get("title") != "" {
    block(below: 8pt, region("title", text(font: display, size: th.titleSize * 1pt, weight: if th.titleBold { "bold" } else { "regular" },
      fill: theme-color(th.titleColor), tracking: -0.02em, par(leading: 0.28em, get("title")))))
  }
  if get("subtitle") != "" {
    block(region("subtitle", text(size: th.subtitleSize * 1pt, fill: theme-color(th.subtitleColor),
      style: if th.subtitleItalic { "italic" } else { "normal" }, get("subtitle"))))
  }
  if byline.len() > 0 {
    block(above: 7pt, region("byline", text(font: display, size: th.bylineSize * 1pt, fill: theme-color(th.bylineColor), byline.join("   ·   "))))
  }
  block(above: 12pt, street)
  if get("abstract") != "" {
    block(above: 1.3em, below: 1.4em, text(size: 1.1em, get("abstract")))
  }
  body
}
