// Helpers for templates. A document's custom template (Design → Customize)
// changes some of its base template's fonts and colors; the changes are in
// style.json (see templates.Style). Each helper gives the changed value, or
// the template's own when it isn't changed.

#let style = json("style.json")

// The chosen font first, the template's after it as fallbacks.
#let custom-font(key, fonts) = if key in style {
  (style.at(key),) + if type(fonts) == array { fonts } else { (fonts,) }
} else { fonts }

#let custom-color(key, color) = if key in style { rgb("#" + style.at(key)) } else { color }

#let custom-size(key, size) = if key in style { style.at(key) * 1pt } else { size }

// The page footer a custom template picks (templates.Footers), or the
// template's own. For the template's set page: set in the body, after its
// title, it would start a new page.
#let custom-footer(footer) = if "footer" not in style { footer } else if style.footer == "page" {
  context align(center, text(size: 9pt, counter(page).display()))
}

// A tiny peanut: two overlapping blobs.
#let peanut(size: 8pt, fill: custom-color("accentColor", rgb("#D99E82"))) = box(baseline: 15%, stack(
  dir: ttb,
  spacing: -size * 0.32,
  ellipse(width: size * 0.82, height: size * 0.86, fill: fill),
  ellipse(width: size * 0.95, height: size, fill: fill),
))

// What a custom template puts before each heading's text (see
// templates.HeadingIcons); none for nothing.
#let heading-icon = if "headingIcon" in style and style.headingIcon != "none" {
  let icon = style.headingIcon
  [#if icon == "peanut" { peanut(size: 0.7em) } else { icon }#h(0.3em)]
}

// heading-number is a heading's number and a gap, for a template's show rule
// that draws the heading itself; none when it isn't numbered.
#let heading-number(it) = if it.numbering != none [#counter(heading).display(it.numbering)#h(0.4em)]

// custom-look sets the body's bullets, line spacing and heading numbers as a
// custom template changes them, over the template's own (main.typ applies it
// after the template).
#let custom-look(body) = {
  set list(marker: [#style.at("bullet", default: "")]) if "bullet" in style
  set heading(numbering: if style.headingNumbers != "none" { style.headingNumbers }) if "headingNumbers" in style
  if "lineSpacing" in style {
    // As Word: about 1.2em from line to line, single spaced. Leading is the
    // gap under a line's baseline down to the next one's cap height (~0.7em).
    let leading = (1.2 * style.lineSpacing - 0.7) * 1em
    context {
      // Paragraphs keep the gap they had beyond a line's.
      set par(leading: leading, spacing: par.spacing - par.leading + leading)
      body
    }
  } else { body }
}

// A table drawn with rules above and below (`show table: ruled((top: …))`). A
// block as wide as the table, not a box, so a long one continues on the next
// page, its rules drawn on each.
#let ruled(stroke) = t => layout(size => block(
  width: calc.min(measure(t, width: size.width).width, size.width),
  stroke: stroke,
  t,
))
