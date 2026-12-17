// Bicycle: a vintage road bike rolls along the title's road, wheels mark the
// bullets, and a little bike rides the footer, further along on
// each page. Template Studio's settings (template.json's "studio") come from
// the theme.
#import "style.typ": custom-footer, heading-number, page-number, theme as th, theme-color, theme-heading, theme-par
#import "peanut.typ": region

#let sans = (th.bodyFont, "Avenir Next", "Source Sans 3", "Helvetica Neue", "Libertinus Sans")
#let display = (th.headingFont, "Futura") + sans
#let ink = theme-color(th.textColor)
#let accent = theme-color(th.accentColor)
#let muted = theme-color(th.captionColor)
#let blush = accent.lighten(90%)

// The Classic Bike illustration from Resume Builder, in one color.
#let bike(height, paint) = {
  let c = paint.to-hex()
  // Drawn in millimetres of a real bike, bottom bracket at the origin, y up.
  let spokes = for cx in (-414, 583) {
    for a in range(0, 180, step: 10) {
      let (x, y) = (310 * calc.cos(a * 1deg), 310 * calc.sin(a * 1deg))
      "M" + str(cx + x) + " " + str(70 + y) + " L" + str(cx - x) + " " + str(70 - y) + " "
    }
  }
  image(bytes(
    "<svg xmlns='http://www.w3.org/2000/svg' viewBox='-770 -760 1720 1060' fill='none' stroke='" + c + "' stroke-linecap='round' stroke-linejoin='round'><g transform='scale(1,-1)' opacity='0.75'>"
      // tires, rims, spokes, hubs
      + "<g stroke-width='26'><circle cx='-414' cy='70' r='327'/><circle cx='583' cy='70' r='327'/></g>"
      + "<g stroke-width='7'><circle cx='-414' cy='70' r='298'/><circle cx='583' cy='70' r='298'/></g>"
      + "<path stroke-width='2.5' d='" + spokes + "'/>"
      + "<g stroke='none' fill='" + c + "'><circle cx='-414' cy='70' r='24'/><circle cx='583' cy='70' r='24'/></g>"
      // chain, chainring, cog
      + "<path stroke-width='6' d='M-31 -95 L-426 32 M2 100 L-413 110'/>"
      + "<circle cx='0' cy='0' r='100' stroke-width='12'/><circle cx='-414' cy='70' r='40' stroke-width='10'/>"
      // level top tube frame, head tube, raked fork
      + "<path stroke-width='22' d='M0 0 L-414 70 L-157 508 M0 0 L-168 552 M-160 522 L401 522 M0 0 L433 414'/>"
      + "<path stroke-width='30' d='M393 560 L444 390'/>"
      + "<path stroke-width='20' d='M440 400 L497 205 Q515 135 583 70'/>"
      // seatpost, leather saddle with springs
      + "<path stroke-width='16' d='M-166 545 L-205 690'/>"
      + "<path stroke='none' fill='" + c + "' d='M-55 700 Q-120 716 -300 722 Q-345 720 -338 690 Q-330 672 -290 676 Q-200 686 -55 690 Z'/>"
      + "<path stroke-width='8' d='M-280 678 Q-270 655 -240 660 M-205 690 L-130 688'/>"
      // quill stem, drop bar, brake lever
      + "<path stroke-width='18' d='M393 560 L374 622 L470 630'/>"
      + "<path stroke-width='20' d='M470 630 C550 634 590 615 595 565 C600 505 575 470 520 470'/>"
      + "<path stroke-width='12' d='M588 600 Q612 545 590 492'/>"
      // cranks, pedals, toe clip
      + "<path stroke-width='20' d='M0 0 L150 -86 M0 0 L-150 86'/>"
      + "<path stroke-width='16' d='M115 -86 L185 -86 M-185 86 L-115 86'/>"
      + "<path stroke-width='8' d='M185 -86 Q225 -80 215 -50 Q205 -30 175 -40'/>"
      + "</g></svg>",
  ), height: height)
}

// A spoked wheel `size` across.
#let wheel(size, paint) = box(width: size, height: size, baseline: 0.12 * size, {
  let r = size / 2
  place(circle(radius: r, stroke: 0.14 * size + paint))
  for a in range(0, 180, step: 30) {
    let (x, y) = (0.82 * r * calc.cos(a * 1deg), 0.82 * r * calc.sin(a * 1deg))
    place(line(start: (r - x, r - y), end: (r + x, r + y), stroke: 0.05 * size + paint))
  }
  place(dx: 0.38 * size, dy: 0.38 * size, circle(radius: 0.12 * size, fill: paint))
})

// Speed lines, trailing a bike that's `height` tall.
#let whoosh(height, paint) = box(width: height * 0.7, height: height * 0.5, {
  for (i, w) in ((0, 0.7), (1, 0.45), (2, 0.6)).map(((i, w)) => (i, w)) {
    place(dx: (0.7 - w) * height, dy: i * 0.2 * height, line(length: w * height, stroke: (paint: paint, thickness: 0.035 * height, cap: "round")))
  }
})

// Holds a `width` by `height` space for `art`, which the page background draws
// there, so the PDF paints the bikes underneath the text.
#let backdrop(width, height, art) = box(width: width, height: height)[#metadata(art)<bicycle-art>]
#let bike-width(height) = height * 1720 / 1060

// The road: a solid line under the title.
#let road(paint) = line(length: 100%, stroke: 1.4pt + paint)

#let template(meta, body) = {
  let get(k) = meta.at(k, default: "")
  set document(
    title: if get("title") != "" { get("title") } else { none },
    author: if get("author") != "" { get("author") } else { () },
  )
  set page(
    paper: if th.paper == "a4" { "a4" } else { "us-letter" },
    background: context {
      let p = here().page()
      for m in query(<bicycle-art>).filter(m => m.location().page() == p) {
        let pos = m.location().position()
        place(top + left, dx: pos.x, dy: pos.y, m.value)
      }
    },
    margin: (top: th.marginTop * 1in, bottom: th.marginBottom * 1in, left: th.marginLeft * 1in, right: th.marginRight * 1in),
    header: context if get("header") != "" and here().page() > 1 {
      align(right, text(size: th.headerSize * 1pt, fill: theme-color(th.headerColor), tracking: 0.08em,
        region("header", upper(get("header")))))
    },
    // A little bike rides along the bottom, as far along as the page is
    // through the document.
    footer: custom-footer(if th.pageNumbers != "none" {
      context {
        let (n, total) = (here().page(), counter(page).final().first())
        let along = if total > 1 { (n - 1) / (total - 1) } else { 0 }
        grid(columns: (1fr, auto), column-gutter: 10pt, align: bottom,
          layout(size => {
            let rider = 26pt
            block(width: 100%, height: rider * 0.62 + 4pt, {
              place(bottom, line(length: 100%, stroke: (paint: accent.lighten(55%), thickness: 0.8pt, dash: (5pt, 4pt))))
              place(bottom + left, dx: along * (size.width - rider), dy: -1.4pt,
                backdrop(bike-width(rider * 0.62), rider * 0.62, bike(rider * 0.62, accent)))
            })
          }),
          text(font: display, size: th.headerSize * 1pt, weight: "bold", fill: theme-color(th.headerColor),
            region("footer", page-number)),
        )
      }
    }),
  )
  set text(font: sans, size: th.fontSize * 1pt, fill: ink, lang: "en", hyphenate: th.hyphenate)
  set par(..theme-par)

  set heading(numbering: if th.headingNumbers != "none" { th.headingNumbers })
  show heading: it => {
    let s = theme-heading(it.level)
    set text(font: display, size: s.size * 1pt, weight: s.weight, style: if s.italic { "italic" } else { "normal" },
      fill: theme-color(s.color))
    set par(justify: false, first-line-indent: 0pt)
    block(above: s.spaceAbove * 1pt, below: s.spaceBelow * 1pt, sticky: true, width: 100%,
      if it.level <= 2 [#heading-number(it)#it.body]
      else { text(tracking: 0.06em, upper[#heading-number(it)#it.body]) })
  }

  let bullet-color = if th.bulletColor == "" { ink } else { theme-color(th.bulletColor) }
  set list(marker: (wheel(0.6em, bullet-color), text(fill: bullet-color)[–]), indent: th.listIndent * 1em, body-indent: 0.6em)
  set enum(indent: th.listIndent * 1em, numbering: n => text(font: display, weight: "bold", fill: accent)[#n.])
  // Links to web pages (not citations, cross-references or the preview's marks).
  show link: it => {
    if type(it.dest) != str or it.dest.starts-with("peanut") { return it }
    let it = if th.linkColor != "" { text(fill: theme-color(th.linkColor), it) } else { it }
    if th.linkUnderline { underline(stroke: (paint: accent, dash: "dotted", thickness: 1pt), offset: 2.5pt, it) } else { it }
  }
  show raw: set text(font: (th.monoFont, "Menlo", "DejaVu Sans Mono"), size: th.codeSize * 1em)
  show raw.where(block: true): block.with(fill: theme-color(th.codeFill), inset: 9pt, radius: 4pt, width: 100%)
  // A note from the road, a bead chain down its side.
  show quote.where(block: true): it => block(width: 100%, above: 1.3em, below: 1.3em, fill: blush,
    stroke: (left: (paint: accent, thickness: 3pt, cap: "round", dash: (0pt, 5pt))),
    inset: (left: 14pt, right: 12pt, y: 10pt),
    text(fill: theme-color(th.quoteColor), style: if th.quoteItalic { "italic" } else { "normal" }, it.body))
  show figure.caption: set text(size: th.captionSize * 1pt, fill: theme-color(th.captionColor),
    style: if th.captionItalic { "italic" } else { "normal" })
  show figure.where(kind: table): set figure.caption(position: top)
  set table(
    inset: (x: 8pt, y: 5pt),
    fill: (_, y) => if y == 0 { theme-color(th.tableHeaderFill) },
    stroke: (x, y) => (bottom: if y == 0 { 1pt + accent } else { 0.5pt + theme-color(th.tableRuleColor) }),
  )
  show table: set text(size: th.tableSize * 1em)
  show table.cell.where(y: 0): set text(font: display, fill: accent, weight: "bold")
  show footnote.entry: set text(size: th.footnoteSize * 1pt)
  set outline(title: [Contents], indent: auto)

  // The title block: the bike on the road, speed lines behind it.
  let byline = (get("author"), get("topic"), get("date")).filter(s => s != "")
  if get("title") != "" or get("subtitle") != "" or byline.len() > 0 {
    let rider = 1.15in
    block(width: 100%, below: th.titleSpaceBelow * 1pt, {
      set par(justify: false, first-line-indent: 0pt)
      grid(columns: (1fr, auto, auto), align: (left + bottom, right + bottom, right + bottom), column-gutter: 6pt, {
        if get("title") != "" {
          // The gap is below the title's descenders, which hang under its baseline.
          block(below: 4pt + th.titleSize * 0.22pt, text(font: display, size: th.titleSize * 1pt, weight: if th.titleBold { "bold" } else { "regular" },
            tracking: -0.02em, fill: theme-color(th.titleColor), par(leading: 0.3em, region("title", get("title")))))
        }
        if get("subtitle") != "" {
          block(below: 8pt, text(size: th.subtitleSize * 1pt, fill: theme-color(th.subtitleColor),
            style: if th.subtitleItalic { "italic" } else { "normal" }, region("subtitle", get("subtitle"))))
        }
      }, pad(bottom: rider * 0.3, backdrop(rider * 0.35, rider * 0.25, whoosh(rider * 0.5, accent.lighten(35%)))),
        backdrop(bike-width(rider), rider, bike(rider, accent)))
      v(-2pt)
      road(accent)
      if byline.len() > 0 {
        block(above: 7pt, text(size: th.bylineSize * 1pt, fill: theme-color(th.bylineColor), tracking: 0.06em,
          region("byline", upper(byline.join([#h(0.6em)#wheel(0.75em, accent)#h(0.6em)])))))
      }
    })
  }
  if get("abstract") != "" {
    block(below: 1.4em, inset: (x: 14pt, y: 11pt), fill: blush, radius: 4pt, width: 100%,
      text(size: 1.05em, get("abstract")))
  }
  body
}
