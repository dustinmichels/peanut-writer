// Studio Résumé: a compact CV with a cobalt nameplate, a contact column and ruled section labels.
// Template Studio's settings (template.json's "studio") come from the theme.
#import "style.typ": custom-footer, heading-number, page-number, theme as th, theme-color, theme-heading, theme-par
#import "peanut.typ": region

#let sans = (th.bodyFont, "Helvetica Neue", "Arial", "DejaVu Sans")
#let display = (th.headingFont, "Avenir Next", "Avenir", "DejaVu Sans")
#let ink = theme-color(th.textColor)
#let blue = theme-color(th.accentColor)

#let template(meta, body) = {
  let get(k) = meta.at(k, default: "")
  set document(title: get("title"), author: get("author"))
  set page(
    paper: if th.paper == "a4" { "a4" } else { "us-letter" },
    margin: (top: th.marginTop * 1in, bottom: th.marginBottom * 1in, left: th.marginLeft * 1in, right: th.marginRight * 1in),
    footer: custom-footer(if th.pageNumbers != "none" {
      align(right, text(font: display, size: th.headerSize * 1pt, fill: theme-color(th.headerColor), weight: "bold", region("footer", page-number)))
    }),
    header: context if here().page() > 1 {
      text(font: display, size: th.headerSize * 1pt, fill: theme-color(th.headerColor), weight: "bold", region("header", get("title")))
    })
  set text(font: sans, size: th.fontSize * 1pt, fill: ink, lang: "en", hyphenate: th.hyphenate)
  set par(..theme-par)
  set heading(numbering: if th.headingNumbers != "none" { th.headingNumbers })
  show heading: it => {
    let s = theme-heading(it.level)
    set text(font: display, size: s.size * 1pt, weight: s.weight, style: if s.italic { "italic" } else { "normal" },
      fill: theme-color(s.color))
    set par(justify: false, first-line-indent: 0pt)
    block(width: 100%, above: s.spaceAbove * 1pt, below: s.spaceBelow * 1pt, sticky: true,
      // The first level is a tracked label on a rule.
      if it.level == 1 {
        grid(columns: (auto, 1fr), column-gutter: 12pt, align: horizon,
          text(tracking: 0.14em, upper[#heading-number(it)#it.body]),
          line(length: 100%, stroke: 0.65pt + blue))
      } else [#heading-number(it)#it.body])
  }
  // Links to web pages (not citations, cross-references or the preview's marks).
  show link: it => {
    if type(it.dest) != str or it.dest.starts-with("peanut") { return it }
    let it = if th.linkColor != "" { text(fill: theme-color(th.linkColor), it) } else { it }
    if th.linkUnderline { underline(offset: 2pt, it) } else { it }
  }
  show figure.caption: set text(size: th.captionSize * 1pt, fill: theme-color(th.captionColor),
    style: if th.captionItalic { "italic" } else { "normal" })
  show raw: set text(font: (th.monoFont, "Menlo", "DejaVu Sans Mono"), size: th.codeSize * 1em)
  show raw.where(block: true): block.with(fill: theme-color(th.codeFill), inset: if th.codeFill == "" { 0pt } else { 8pt }, width: 100%)
  show quote.where(block: true): it => block(inset: (left: 12pt), stroke: (left: 2pt + blue),
    text(fill: theme-color(th.quoteColor), style: if th.quoteItalic { "italic" } else { "normal" }, it.body))
  let bullet-color = if th.bulletColor == "" { ink } else { theme-color(th.bulletColor) }
  set list(marker: th.bullets.map(b => text(fill: bullet-color, b)), indent: th.listIndent * 1em, body-indent: 0.6em, spacing: 0.45em)
  set enum(indent: th.listIndent * 1em)
  set table(stroke: none, inset: 5pt, fill: (_, y) => if y == 0 { theme-color(th.tableHeaderFill) })
  show table: set text(size: th.tableSize * 1em)
  set outline(title: [Contents])
  show footnote.entry: set text(size: th.footnoteSize * 1pt)

  let contact = (get("header"), get("author"), get("topic"), get("date")).filter(s => s != "")
  let name = {
    set text(font: display)
    set par(justify: false, first-line-indent: 0pt)
    if get("title") != "" {
      block(below: 9pt, text(size: th.titleSize * 1pt, tracking: -0.04em, weight: if th.titleBold { "bold" } else { "regular" },
        fill: theme-color(th.titleColor), par(leading: 0.25em, region("title", get("title")))))
    }
    if get("subtitle") != "" {
      text(size: th.subtitleSize * 1pt, weight: "medium", fill: theme-color(th.subtitleColor),
        style: if th.subtitleItalic { "italic" } else { "normal" }, region("subtitle", get("subtitle")))
    }
  }
  if get("title") != "" or get("subtitle") != "" or contact.len() > 0 {
    block(width: 100%, above: 0pt, below: 18pt, inset: (top: 16pt), stroke: (top: 5pt + blue), {
      set text(size: th.bylineSize * 1pt, fill: theme-color(th.bylineColor))
      if contact.len() == 0 { name }
      else if get("title") == "" and get("subtitle") == "" { region("byline", contact.join([ · ])) }
      else {
        grid(columns: (3fr, 2fr), column-gutter: 14pt, align: (left + horizon, right + horizon), name,
          par(justify: false, region("byline", contact.join(linebreak()))))
      }
    })
  }
  if get("abstract") != "" {
    block(below: 16pt, width: 100%, inset: 13pt, fill: rgb("#EEF1FF"), text(size: 11.5pt, get("abstract")))
  }
  body
}
