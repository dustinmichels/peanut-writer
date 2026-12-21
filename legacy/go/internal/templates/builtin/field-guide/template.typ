// Field Guide: a cut-paper treeline, numbered trail markers and a pocket ruler.
// Template Studio's settings (template.json's "studio") come from the theme.
#import "style.typ": custom-footer, heading-number, page-number, theme as th, theme-color, theme-heading, theme-par
#import "peanut.typ": region

#let font = (th.bodyFont, "Charter", "Georgia", "Libertinus Serif")
#let sans = (th.headingFont, "Avenir Next", "Helvetica Neue", "Libertinus Sans", "DejaVu Sans")
#let mono = (th.monoFont, "Menlo", "DejaVu Sans Mono")
#let forest = rgb("#103F33")
#let sand = rgb("#F6F1DE")
#let ink = theme-color(th.textColor)
#let accent = theme-color(th.accentColor)

#let landscape = block(width: 212pt, height: 136pt, {
  let pine(x, base, height) = place(top + left, dx: x - height * 0.22, dy: base - height,
    block(width: height * 0.44, height: height, polygon(fill: forest,
      (50%, 0%), (79%, 36%), (64%, 32%), (91%, 59%), (70%, 54%),
      (100%, 83%), (55%, 76%), (55%, 100%), (45%, 100%), (45%, 76%),
      (0%, 83%), (30%, 54%), (9%, 59%), (36%, 32%), (21%, 36%),
    )))
  place(top + left, dx: 54pt, dy: 13pt, circle(radius: 42pt, fill: accent))
  place(top + left, dy: 58pt, polygon(fill: rgb("#A7BFA3"),
    (0pt, 78pt), (54pt, 14pt), (77pt, 31pt), (109pt, 0pt), (166pt, 45pt), (212pt, 17pt), (212pt, 78pt),
  ))
  place(top + left, dy: 73pt, polygon(fill: rgb("#558776"),
    (0pt, 63pt), (38pt, 30pt), (91pt, 42pt), (152pt, 0pt), (212pt, 29pt), (212pt, 63pt),
  ))
  place(top + left, dy: 92pt, polygon(fill: forest,
    (0pt, 44pt), (72pt, 37pt), (136pt, 24pt), (212pt, 0pt), (212pt, 44pt),
  ))
  pine(21pt, 136pt, 42pt)
  pine(40pt, 134pt, 69pt)
  pine(66pt, 133pt, 37pt)
  pine(118pt, 123pt, 61pt)
  pine(156pt, 114pt, 105pt)
  pine(192pt, 103pt, 77pt)
})

// A ruler n centimeters long.
#let ruler(n) = block(width: n * 1cm, height: 19pt, {
  set line(stroke: 0.7pt + forest)
  place(top + left, line(length: n * 1cm))
  for i in range(2 * n + 1) {
    let x = i * 5mm
    place(top + left, dx: x, line(angle: 90deg, length: if calc.even(i) { 7pt } else { 4pt }))
    if calc.even(i) {
      place(top + left, dx: x - 7pt, dy: 10pt, block(width: 14pt, align(center, str(int(i / 2)))))
    }
  }
})

#let template(meta, body) = {
  let get(k) = meta.at(k, default: "")
  let banner = get("title") != "" or get("subtitle") != ""
  set document(
    title: if get("title") != "" { get("title") } else { none },
    author: if get("author") != "" { get("author") } else { () },
  )
  set page(
    paper: if th.paper == "a4" { "a4" } else { "us-letter" },
    margin: (top: th.marginTop * 1in, bottom: th.marginBottom * 1in, left: th.marginLeft * 1in, right: th.marginRight * 1in),
    header: context if get("header") != "" and (not banner or here().page() > 1) {
      text(font: mono, size: th.headerSize * 1pt, fill: theme-color(th.headerColor), region("header", upper(get("header"))))
    },
    footer: custom-footer(if th.pageNumbers != "none" {
      set text(font: mono, size: 8pt, fill: forest)
      // As many whole centimeters as fit beside the page number.
      layout(size => grid(columns: (calc.min(15, calc.floor((size.width - 60pt) / 1cm)) * 1cm, 1fr, auto),
        column-gutter: 12pt, align: horizon,
        ruler(calc.min(15, calc.floor((size.width - 60pt) / 1cm))), [cm],
        text(font: sans, size: 12pt, weight: "bold", region("footer", page-number)),
      ))
    }),
  )
  set text(font: font, size: th.fontSize * 1pt, fill: ink, lang: "en", hyphenate: th.hyphenate)
  set par(..theme-par)

  set heading(numbering: if th.headingNumbers != "none" { th.headingNumbers })
  show heading: it => {
    let s = theme-heading(it.level)
    set text(font: sans, size: s.size * 1pt, weight: s.weight, style: if s.italic { "italic" } else { "normal" },
      fill: theme-color(s.color))
    set par(justify: false, first-line-indent: 0pt)
    block(above: s.spaceAbove * 1pt, below: s.spaceBelow * 1pt, sticky: true,
      if it.level == 1 and it.numbering != none {
        // The trail marker.
        grid(columns: (auto, 1fr), align: horizon, column-gutter: 9pt,
          block(fill: accent, inset: (x: 8pt, y: 6pt), text(font: mono, size: s.size * 0.67pt, fill: forest,
            counter(heading).display(it.numbering))),
          it.body,
        )
      } else [#heading-number(it)#it.body])
  }
  let bullet-color = if th.bulletColor == "" { ink } else { theme-color(th.bulletColor) }
  set list(marker: th.bullets.map(b => text(fill: bullet-color, b)), indent: th.listIndent * 1em, body-indent: 0.65em)
  set enum(indent: th.listIndent * 1em,
    numbering: n => text(font: sans, weight: "bold", fill: theme-color(theme-heading(1).color))[#n.])
  set outline(title: [Contents], indent: auto)
  show outline.entry.where(level: 1): set text(font: sans, weight: "bold")

  show figure.caption: set text(font: sans, size: th.captionSize * 1pt, fill: theme-color(th.captionColor),
    style: if th.captionItalic { "italic" } else { "normal" })
  show figure.where(kind: table): set figure.caption(position: top)
  show figure: set block(above: 1.2em, below: 1.2em)
  set table(
    fill: (x, y) => if y == 0 { theme-color(th.tableHeaderFill) },
    stroke: (x, y) => (bottom: if y == 0 { 1pt + forest } else { 0.5pt + theme-color(th.tableRuleColor) }),
    inset: (x: 8pt, y: 6pt),
  )
  show table: set text(font: sans, size: th.tableSize * 1em)
  // Links to web pages (not citations, cross-references or the preview's marks).
  show link: it => {
    if type(it.dest) != str or it.dest.starts-with("peanut") { return it }
    let it = if th.linkColor != "" { text(fill: theme-color(th.linkColor), it) } else { it }
    if th.linkUnderline { underline(stroke: 1pt + accent, offset: 2pt, it) } else { it }
  }
  show raw: set text(font: mono, size: th.codeSize * 1em)
  show raw.where(block: true): block.with(fill: theme-color(th.codeFill), inset: 10pt, width: 100%)
  show quote.where(block: true): it => block(
    width: 100%, fill: sand, stroke: (left: 4pt + accent), inset: (x: 13pt, y: 11pt),
    [#text(font: sans, size: 8.5pt, weight: "bold", tracking: 0.12em, fill: forest)[FIELD NOTE] \
      #text(fill: theme-color(th.quoteColor), style: if th.quoteItalic { "italic" } else { "normal" }, it.body)],
  )
  show footnote.entry: set text(size: th.footnoteSize * 1pt)

  if banner {
    block(width: 100%, fill: sand, below: 0pt, grid(columns: (1fr, 212pt), align: (left + horizon, right + bottom),
      block(inset: (left: 19pt, y: 18pt), {
        set par(justify: false, first-line-indent: 0pt)
        if get("header") != "" {
          block(below: 14pt, text(font: mono, size: 9pt, weight: "bold", tracking: 0.08em, fill: forest, upper(get("header"))))
        }
        if get("title") != "" {
          block(below: 11pt, text(font: sans, size: th.titleSize * 1pt, weight: if th.titleBold { "bold" } else { "regular" },
            tracking: -0.03em, fill: theme-color(th.titleColor), par(leading: 0.35em, region("title", get("title")))))
        }
        if get("subtitle") != "" {
          text(size: th.subtitleSize * 1pt, fill: theme-color(th.subtitleColor),
            style: if th.subtitleItalic { "italic" } else { "normal" }, region("subtitle", get("subtitle")))
        }
      }),
      landscape,
    ))
  }
  let byline = (get("author"), get("topic"), get("date")).filter(s => s != "")
  if byline.len() > 0 {
    block(width: 100%, above: 0pt, fill: forest, inset: (x: 19pt, y: 9pt),
      text(font: mono, size: th.bylineSize * 1pt, fill: theme-color(th.bylineColor), region("byline", upper(byline.join("   /   ")))),
    )
  }
  if get("abstract") != "" {
    block(above: 1.4em, below: 1.4em, text(size: 12.5pt, get("abstract")))
  }
  body
}
