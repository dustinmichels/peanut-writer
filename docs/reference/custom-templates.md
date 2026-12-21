# Making your own template

Most people never need this: pick a [built-in template](../guide/templates#built-in-templates) and
[customize](../guide/templates#customizing-one-document) its fonts and colors. But if you want a look that's entirely
your own, a template is a small folder you can write, share and import.

## Where templates live

Each template is a folder in your templates folder:

```text
~/Library/Application Support/Peanut Writer GPUI/templates/<name>/
├── template.typ    how it looks in the PDF and the preview
└── template.json   its name, description, and how it looks in Word
```

Design → Manage Templates → **Open Folder** (or **Design → Open Templates Folder** in the menu bar) opens it. Folders
named like a built-in template, or `custom`, are skipped. Templates made with the earlier Peanut Writer, in
`~/Library/Application Support/Peanut Writer/templates`, are listed too. Edits to a template show up in the preview
within a second of saving, so it's easy to work with the preview open.

The quickest start is to copy a built-in template's two files from
[`crates/render/templates`](https://github.com/dustinmichels/peanut-writer/tree/main/crates/render/templates) and
change them.

## `template.typ`

A [Typst](https://typst.app/docs) file exporting `template(meta, body)`: a function that sets up the page, fonts,
headings, captions and tables, writes the title block from `meta` (`title`, `subtitle`, `author`, `topic`, `date`,
`abstract`), then shows `body`. The built-in templates show `topic` beside the author and date. `meta` also has
`header` (a class, team, project or company), which the built-in templates show in the page header or footer. Missing
properties, and ones the document hides, are absent, so read them with a default.

```typst
#import "style.typ": custom-color, custom-font, custom-size

#let font = custom-font("bodyFont", ("Helvetica Neue", "Arial"))
#let ink = custom-color("textColor", rgb("#111111"))

#let template(meta, body) = {
  let get(k) = meta.at(k, default: "")
  set page(
    paper: "us-letter",
    margin: 1in,
    header: if get("header") != "" { align(right, text(size: 9pt, get("header"))) },
  )
  set text(font: font, size: custom-size("fontSize", 11pt), fill: ink)
  show heading.where(level: 1): set text(size: 16pt)

  if get("title") != "" {
    block(below: 1em, text(size: 28pt, weight: "bold", get("title")))
  }
  body
}
```

Importing `style.typ` and wrapping your fonts, colors and size in `custom-font`, `custom-color` and `custom-size` is
optional, but it's what lets **Customize** change them. A template that doesn't import `style.typ` can only be
customized in Word.

### Figure borders

Besides the built-in `line`, `rounded` and `shadow`, a template can add figure borders: export `figure-borders`, a
dictionary of functions taking the picture and returning it framed, and list them in `template.json` so the figure
dialog offers them. A template can also redraw a built-in border by defining one with its name.

```typst
#let figure-borders = (
  matted: img => box(inset: 7pt, stroke: 0.5pt + rgb("#2E5E4E"), img),
)
```

```json
"borders": [{ "id": "matted", "name": "Matted" }]
```

Word and web pages draw a template's own border as a thin line.

A template is typeset apart from the rest of your computer: it can read only the files Peanut Writer gives Typst
(`style.typ` and the document's pictures), not other files, such as images or fonts of its own beside
`template.typ`. Fonts come from those installed on the computer.

## `template.json`

Its name and description, and a `docx` block describing how it looks in Word. Colors are `RRGGBB`; keys left out of
`docx` take Wordy's look. A template saved
from **Customize** also has a `style` block: its font and color changes, passed to Typst through `style.typ`. One saved
from **Template Studio** has a `theme` block instead, the whole look, which its `template.typ` (the studio's own) reads as
`theme.json`; its `docx` block is made from the theme each time it's read.

A template can stay itself in Template Studio with a `studio` block: the Template Studio settings it reads (as in a saved
`theme` block: `marginTop`, `accentColor`, `headings` and so on) with its own values. Template Studio then keeps its
`template.typ` and offers only those settings; the template reads them as `theme` from `style.typ`
(`#import "style.typ": theme`, e.g. `theme.marginTop * 1in`), along with `theme-color`, `theme-heading(level)`,
`theme-par` and `page-number`. Field Guide (`crates/render/templates/field-guide`) is a worked example.

```json
{
  "name": "Minimal",
  "description": "Quiet Swiss-style sans: black and grays, generous white space, hairline rules.",
  "tags": ["Everyday", "Minimal"],
  "docx": {
    "paper": "letter",
    "margin": 1.1,
    "bodyFont": "Helvetica Neue",
    "headingFont": "Helvetica Neue",
    "monoFont": "Menlo",
    "fontSize": 10.5,
    "lineSpacing": 1.25,
    "spaceAfter": 10,
    "firstLineIndent": 0,
    "justify": false,
    "textColor": "111111",
    "headingColor": "111111",
    "headingSizes": [16, 12.5, 10.5],
    "headingBold": true,
    "numberedHeadings": false,
    "titleSize": 32,
    "titleColor": "111111",
    "titleAlign": "left",
    "titleRule": true,
    "captionSize": 8.5,
    "captionColor": "737373",
    "captionItalic": false,
    "accentColor": "111111",
    "tableHeaderFill": "",
    "pageNumbers": true,
    "bullet": "–"
  }
}
```

| Key                                            | Meaning                                                                                                       |
| ---------------------------------------------- | ------------------------------------------------------------------------------------------------------------- |
| `paper`                                        | `letter` or `a4`                                                                                              |
| `margin`                                       | Inches, every side                                                                                            |
| `columns`                                      | Text columns below the title block; leave out for one. The PDF needs `page(columns: 2)` in `template.typ` too |
| `entryTabs`                                    | Right-align text after `\|` in level 2–3 headings (dotted leader) and their next paragraph (plain tab)        |
| `bodyFont`, `headingFont`, `monoFont`          | Body text; headings and title; code                                                                           |
| `fontSize`                                     | Body text, points                                                                                             |
| `lineSpacing`                                  | Multiple of single spacing                                                                                    |
| `spaceAfter`                                   | Points after each paragraph                                                                                   |
| `firstLineIndent`                              | Inches; `0` for none                                                                                          |
| `justify`                                      | Justify body text                                                                                             |
| `headingSizes`                                 | Points for levels 1–3; deeper levels use the last                                                             |
| `headingBold`                                  | Bold headings                                                                                                 |
| `numberedHeadings`                             | Number headings 1, 1.1, 1.1.1                                                                                 |
| `titleSize`, `titleColor`, `titleAlign`        | Title block; align is `left`, `center` or `right`                                                             |
| `titleRule`                                    | Hairline in `accentColor` under the title and byline                                                          |
| `captionSize`, `captionColor`, `captionItalic` | Figure and table captions                                                                                     |
| `accentColor`                                  | Rules and table borders                                                                                       |
| `tableHeaderFill`                              | Table header background; `""` for none                                                                        |
| `pageNumbers`                                  | Page numbers centered in the footer                                                                           |
| `bullet`                                       | Every list level's bullet (`•`, `◦`, `▪`, `■`, `●`, `–`, `➤`, `✓` or `★`); leave out for • ◦ ▪                |
| `headingIcon`                                  | A mark before each heading (`§`, `❧`, `◆`, `▸`, `★` or `✦`); `none` or leave out for none                     |
| `headingNumbers`                               | With `numberedHeadings`, the numbering: `1.1`, `I.1`, `I.A.1` or `A.1`                                        |

## Sharing

Design → Manage Templates → **Share** saves a `.zip` holding `template.typ` and `template.json`. Whoever receives it
uses **Import…** to add it as a new template. The two files can be at the top of the zip or in one folder inside it.
