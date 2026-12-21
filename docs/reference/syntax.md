# Markdown syntax

Everything on the ribbon is plain text underneath. You never have to type it, but you can whenever that's quicker, and
it's what you'll see in **View → Markdown** (⌃⌘M). Help → Markdown Cheat Sheet has the short version.

## Everyday formatting

| Type this                          | To get                                                   |
| ---------------------------------- | -------------------------------------------------------- |
| `**bold**` `*italic*` `~~strike~~` | Bold (⌘B), italic (⌘I), strikethrough                    |
| `==highlight==`                    | Highlighted text (⇧⌘H)                                   |
| `` `code` ``                       | Code in a sentence                                       |
| `# Heading 1` `## Heading 2`       | Headings (⌥⌘1 – ⌥⌘4); with no `#`, `##` is the top level |
| `- item` `1. item`                 | Bulleted and numbered lists; Tab nests                   |
| `> quoted`                         | A quotation                                              |
| `[text](https://…)`                | A link                                                   |
| `Text[^1]` … `[^1]: The note.`     | A footnote                                               |
| `[TOC]`                            | Table of contents                                        |
| `[TOC]{depth=2}`                   | Table of contents of levels 1–2                          |
| `[TOC]{title="Outline"}`           | Table of contents headed "Outline"                       |
| `[TOC]{title=""}`                  | Table of contents with no heading                        |
| `\pagebreak`                       | Start a new page                                         |
| `---`                              | A divider line                                           |

## Figures

A figure is a paragraph holding only a picture. The text in the brackets is its caption, and the optional part in
braces gives it a reference name, a size and a position:

```markdown
![Sales over time](images/chart.png){#fig:chart width=70% align=left}
```

- `#fig:chart` is the name you refer to it by.
- `width` is a percentage of the text width.
- `align` is `left` or `right`; leave it out to center the figure.
- `wrap=true` (with `align`) sets the paragraphs after the figure beside it, running on below it. A figure without a
  `width` takes at most half the text width. In the preview and PDF, a figure with little text after it can move
  up alongside the end of the preceding paragraph. If the text column would be too narrow, the figure stands alone.
- `border` frames the picture: `line`, `rounded` or `shadow`, or one the template adds (Classic has `matted`). In a
  grid, each picture gets it. Word and web pages draw a template's own border as `line`.

A picture's path is relative to the document, and the picture must be in the document's folder (its `.peanut`
package, or the folder holding its Markdown file). Pictures elsewhere on your computer or on the web aren't shown; the
status bar says so. Pictures you paste, drop or insert are copied into `images/` for you.

## Picture grids

Two or more pictures in one paragraph, with a last line starting `Figure:` that holds the shared caption:

```markdown
![](images/before.png)
![](images/after.png)
Figure: Before and after {#fig:pair columns=2 width=90%}
```

`columns` defaults to the number of pictures, up to 3; `width` is the whole grid's, full width when left out. Each
picture's own bracket text is its alt text.

Rows can differ: `columns=2,1` puts the first two pictures side by side, each half the width, then the third full
width. The numbers apply to each row in turn, the last repeating for any rows after.

## Tables

Tables are written with pipes. A colon in the line under the header aligns a column. The caption is the paragraph right
after the table, starting `Table:`:

```markdown
| Snack    | Crunch | Rating |
| :------- | :----: | -----: |
| Peanuts  |  High  |     10 |
| Pretzels | Medium |      7 |

Table: Snacks, ranked very scientifically {#tbl:snacks}
```

## Cross-references

`@fig:name`, `@tbl:name` and `@eq:name` become "Figure 1", "Table 1" and "Equation 1". One with no matching name shows
as **??** and is listed in the status bar's notes.

```markdown
As @fig:chart shows, sales went up (@tbl:sales).
```

## Citations

`[@key]` cites a source from the document's references, by its citation key. A page or section goes after a comma,
and several sources go together, apart by semicolons:

```markdown
Peanuts are legumes [@smith2020, p. 4], not nuts [@lee2019; @smith2020].
```

When the author is part of the sentence, leave out the brackets: `@key` reads "Smith (2020)" in APA, and a page goes
in brackets after it, `@key [p. 4]` for "Smith (2020, p. 4)". `[-@key]` leaves the author out, "(2020)", for when the
sentence has already named them. These forms are Pandoc's:

```markdown
@smith2020 [p. 4] found that peanuts are legumes. Lee agreed [-@lee2019].
Figure: Peanut yields by region. Adapted from @smith2020.
```

- Keys are those of the document's references, kept in `Name.bib` beside it: add them with **References →
  Citation**, by importing BibTeX or RIS, or from Zotero (Better BibTeX's keys). See [Citations](../guide/citations).
- The reference list goes at the end under a **References** heading, or where a line holds just `[References]` (then
  under whatever heading you write above it).
- A key `Name.bib` doesn't have shows as `[key?]` in bold, and is listed in the status bar's notes.
- `@fig:a`, `@tbl:a` and `@eq:a` are cross-references, not citations. An `@` inside a word (an email address) or
  after `/` (a URL) is plain text.

## Math

Math is written in [LaTeX](https://en.wikibooks.org/wiki/LaTeX/Mathematics) between dollar signs. `$…$` puts it in a
sentence; an equation goes on lines of its own between `$$` lines, and a name in braces after the closing `$$` numbers
it, "(1)", so you can refer to it:

```markdown
The area of a circle is $\pi r^2$, and Euler's identity is @eq:euler:

$$
e^{i\pi} + 1 = 0
$$ {#eq:euler}
$$
```

- Only named equations are numbered. A name must start `eq:`.
- A short equation can be one line: `$$ E = mc^2 $$`.
- An equation being typed stays as its Markdown until the cursor leaves it. To insert one with a dialog, see
  [Equations](../guide/figures-and-tables#equations).
- Dollar signs in ordinary text stay as they are: math must start right after its `$` (no space) and end right before
  a `$` (no space). So "$5 or $10" is text, but "from $5–$10" is math. To be sure, write `\$`.
- Math that can't be read shows as its LaTeX, in red, with a note in the status bar.

## Properties

The block between `---` lines at the very top holds the document's properties and its template:

```markdown
---
title: My Report
subtitle: Third quarter
author: Ann
topic: Essay 2
date: today
header: HIST 101
abstract: One paragraph.
template: report
hide: subtitle, date
citation-style: ieee
zotero: My Library / Thesis
paragraphs: indented
---
```

The block is read one `key: value` line at a time, not as full YAML: no lists, nested values or comments (a `#` is part
of the value). Double quotes are allowed around a value. Unknown keys are kept but ignored. `date` is `today` or any
fixed text.

`template` is a [built-in template](../guide/templates#built-in-templates)'s name in lowercase (`classic` is the
default), `custom` for a [customized document](../guide/templates#customizing-one-document), or the name of one of
[your own templates](./custom-templates).

`hide` lists properties (`title`, `subtitle`, `author`, `topic`, `date`, `header`, `abstract`), separated by commas, that
the document keeps but doesn't show.

`citation-style` is how citations and the reference list are written: `apa` (the default), `chicago-author-date`,
`harvard-cite-them-right`, `ieee`, `mla`, `nature` or `vancouver`.

`zotero` syncs the document's sources with a Zotero collection, named with its library and the collections it's in
(`My Library / Thesis / Chapter 1`), or `all` for the whole library; **References → Zotero → Sync Zotero** sets it. See
[Citations](../guide/citations#syncing-with-zotero).

`paragraphs` sets paragraphs apart with a gap (`spaced`) or an indented first line (`indented`) instead of the
template's way. **Home → Indent Paragraphs** sets it.

## Everything else

Standard Markdown, as in any other Markdown app. What differs is in
[Coming from other Markdown apps](./markdown-flavor).
