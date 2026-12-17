// Broadsheet: a local newspaper with a masthead, a ruled issue line and pull quotes.
// Template Studio's settings (template.json's "studio") come from the theme.
#import "style.typ": custom-footer, heading-number, page-number, theme as th, theme-color, theme-heading, theme-par
#import "peanut.typ": region

#let serif = (th.bodyFont, "Georgia", "Libertinus Serif")
#let display = (th.headingFont, "Baskerville", "Times New Roman", "Libertinus Serif")
#let sans = ("Helvetica Neue", "Arial", "DejaVu Sans")
#let ink = theme-color(th.textColor)
#let red = theme-color(th.accentColor)
#let label(s, size: 8pt) = text(font: sans, size: size, tracking: 0.09em, weight: "bold", upper(s))

#let template(meta, body) = {
  let get(k) = meta.at(k, default: "")
  set document(title: get("title"), author: get("author"))
  set page(
    paper: if th.paper == "a4" { "a4" } else { "us-letter" },
    margin: (top: th.marginTop * 1in, bottom: th.marginBottom * 1in, left: th.marginLeft * 1in, right: th.marginRight * 1in),
    columns: th.columns,
    footer: custom-footer(if th.pageNumbers != "none" {
      set text(fill: ink)
      line(length: 100%, stroke: 0.5pt + ink)
      grid(columns: (1fr, auto), label(get("header")), text(fill: red, region("footer", label(page-number))))
    }),
  )
  set columns(gutter: th.columnGap * 1in)
  set text(font: serif, size: th.fontSize * 1pt, fill: ink, lang: "en", hyphenate: th.hyphenate)
  set par(..theme-par)
  set heading(numbering: if th.headingNumbers != "none" { th.headingNumbers })
  show heading: it => {
    let s = theme-heading(it.level)
    set text(font: display, size: s.size * 1pt, weight: s.weight, style: if s.italic { "italic" } else { "normal" },
      fill: theme-color(s.color), tracking: if it.level == 1 { -0.02em } else { 0pt })
    set par(justify: false, first-line-indent: 0pt, leading: 0.25em)
    block(above: s.spaceAbove * 1pt, below: s.spaceBelow * 1pt, sticky: true,
      // The third level is a small-caps kicker.
      if it.level >= 3 { label([#heading-number(it)#it.body], size: s.size * 1pt) } else [#heading-number(it)#it.body])
  }
  show quote.where(block: true): it => block(
    width: 100%, above: 1.25em, below: 1.25em, inset: (y: 9pt, x: 5pt),
    stroke: (top: 1pt + red, bottom: 0.5pt + red),
    align(center, text(font: display, style: if th.quoteItalic { "italic" } else { "normal" }, size: 16pt,
      fill: theme-color(th.quoteColor), par(justify: false, first-line-indent: 0pt, leading: 0.35em, it.body))),
  )
  // Links to web pages (not citations, cross-references or the preview's marks).
  show link: it => {
    if type(it.dest) != str or it.dest.starts-with("peanut") { return it }
    let it = if th.linkColor != "" { text(fill: theme-color(th.linkColor), it) } else { it }
    if th.linkUnderline { underline(offset: 2pt, it) } else { it }
  }
  show raw: set text(font: (th.monoFont, "Menlo", "DejaVu Sans Mono"), size: th.codeSize * 1em)
  show raw.where(block: true): block.with(fill: theme-color(th.codeFill), inset: if th.codeFill == "" { 0pt } else { 8pt }, width: 100%)
  show figure.caption: set text(font: sans, size: th.captionSize * 1pt, fill: theme-color(th.captionColor),
    style: if th.captionItalic { "italic" } else { "normal" })
  show table: set text(font: sans, size: th.tableSize * 1em)
  show table: set par(justify: false)
  set table(stroke: (x, y) => (bottom: if y == 0 { 1pt + ink } else { 0.4pt + theme-color(th.tableRuleColor) }), inset: (x: 10pt, y: 4pt),
    fill: (_, y) => if y == 0 { theme-color(th.tableHeaderFill) })
  let bullet-color = if th.bulletColor == "" { ink } else { theme-color(th.bulletColor) }
  set list(marker: th.bullets.map(b => text(fill: bullet-color, b)), indent: th.listIndent * 1em)
  set enum(indent: th.listIndent * 1em)
  set outline(title: [Contents])
  show footnote.entry: set text(size: th.footnoteSize * 1pt)

  let issue = (get("topic"), get("date"), get("author")).filter(s => s != "")
  if issue.len() > 0 or get("title") != "" or get("subtitle") != "" or get("abstract") != "" {
    place(top + center, float: true, scope: "parent", clearance: 16pt, {
      set par(justify: false, first-line-indent: 0pt, leading: 0.25em)
      set align(center)
      line(length: 100%, stroke: 3pt + ink)
      if get("title") != "" {
        block(above: 12pt, below: 10pt, text(font: display, weight: if th.titleBold { "bold" } else { "regular" },
          size: th.titleSize * 1pt, tracking: -0.035em, fill: theme-color(th.titleColor), region("title", get("title"))))
      }
      if get("subtitle") != "" {
        block(below: 10pt, text(font: display, size: th.subtitleSize * 1pt, fill: theme-color(th.subtitleColor),
          style: if th.subtitleItalic { "italic" } else { "normal" }, region("subtitle", get("subtitle"))))
      }
      if issue.len() > 0 {
        block(width: 100%, inset: (y: 6pt), stroke: (top: 0.5pt + ink, bottom: 1.5pt + ink),
          text(fill: theme-color(th.bylineColor), region("byline", label(issue.join([#h(1em)#text(fill: red)[◆]#h(1em)]), size: th.bylineSize * 1pt))))
      }
      if get("abstract") != "" {
        block(above: 12pt, text(size: 12pt, par(leading: 0.55em, get("abstract"))))
      }
    })
  }
  body
}
