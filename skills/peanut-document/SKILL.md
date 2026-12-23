---
name: peanut-document
description: >
  Write or edit Peanut Writer documents (.peanut packages or their Markdown): front matter, figures and
  picture grids, tables, equations, cross-references, and academic citations backed by a BibLaTeX file.
  Use when asked to draft, convert, or revise a paper, report, or essay for Peanut Writer.
---

# Writing Peanut Writer documents

Peanut Writer is a Markdown word processor that typesets with Typst and exports PDF, Word and HTML. A document is
plain Markdown plus extras for figures, numbering and citations. Write the files directly; the app reads them on open
(and reloads the open document's Markdown when it changes on disk).

## Files

A `.peanut` document is a folder (a macOS package); `Name` is the same stem everywhere:

```text
Name.peanut/
├── Name.md                the text: front matter + Markdown
├── Name.bib               BibLaTeX references cited by [@key]
├── images/                pictures, referenced as images/…
├── Name.template.json     customized style      ┐
├── Name.settings.json     per-document settings ├ app-written; never touch
├── backups/  versions/    backups and versions  ┘
```

A plain `Name.md` outside a package works too, with `Name.bib` and `images/` beside it. A `peanOUT/` folder beside the
document holds synced PDF/Word copies; leave it alone. New document: make `Name.peanut/`, write `Name.md`, add
`images/` and `Name.bib` only if used. In a git repo, `.gitignore` should list `peanOUT/` and `backups/` (generated,
not source).

If the `pw` command is installed (`command -v pw`):

- `pw --convert Name.md` turns a plain Markdown file into `Name.peanut/` beside it, copying its pictures (those inside
  its folder), `Name.bib` and settings, and filling in title, author and date. `Name.md` stays; it refuses if the
  package exists. Prefer it to converting by hand, then fix the package's Markdown to the rules below.
- `pw Name.peanut` opens a document for the user; `cmd | pw` shows text as a new untitled document, unsaved.

## Front matter

Optional block at the very top. One `key: value` per line; **not YAML**: no lists, nesting or comments (`#` is part of
the value). Double quotes around a value are allowed. Put the title in `title:`; don't repeat it as a `#` heading.

```markdown
---
title: Soil Nitrogen and Peanut Yield
subtitle: A field study
author: Ann Lee
topic: AGRO 410 Final Paper
date: today
header: AGRO 410
abstract: One paragraph, on one line.
citation-style: apa
hide: subtitle, date
---
```

- `date`: `today` or any fixed text. `hide`: comma-separated properties to keep but not print.
- `citation-style`: `apa` (default), `chicago-author-date`, `harvard-cite-them-right`, `ieee`, `mla`, `nature`,
  `vancouver`. No footnote styles.
- Set only if asked: `template` (`classic` default, `field-guide`, `broadsheet`, `academic`, `concert-program`,
  `studio-resume`, `pelagic`, `perigee`, `wayfinder`, `bicycle`, `common-ground`, `wordy`, `basic`, `minimal`, `memo`, `report`,
  `technical`, `journal`, `manuscript`, `book`, `elegant`, `editorial`, `peanut`, `peanut-lite`, `custom`, or a user
  template's name); `paragraphs` (`spaced` or `indented`, overriding the template's paragraph style).
- `zotero`: the Zotero collection the sources sync with (`My Library / Thesis`, or `all`). The app sets it; keep it if
  present, never add it.

## Markdown rules that differ from GitHub/Obsidian

- Single newline = space; blank line between paragraphs. End a line with `\` to break it.
- Straight quotes and `...` are typeset automatically; type them plainly.
- Dashes: `-` is a hyphen (`low-income`) only. `--` is an en dash for ranges (`12--15 miles`, `pp. 309--313`,
  `1969--2013`); `---` an em dash for a break in a sentence. Never use `-` for a range.
- HTML is dropped (block HTML entirely; inline tags keep their text). `<br>` breaks a line; `<!-- … -->` is a note that
  never prints.
- Bare URLs and emails become links; `[text](https://…)` for link text.
- No sub/superscript syntax: use math (`$\mathrm{H_2O}$`, `$x^2$`).
- `==highlight==`, `~strike~`, footnotes `text[^1]` + `[^1]: Note.` (numbered by appearance; unreferenced notes don't
  print). `\pagebreak` alone on a line: new page.
- `[TOC]` alone on a line: table of contents; `[TOC]{depth=2 title="Outline"}` limits its levels (default 3) and
  renames its heading (`title=""` drops it).
- Heading levels count from the shallowest used: with no `#`, `##` is the top level.
- `{#…}` attributes work **only** on figures, `Table:` captions and `$$` equations. Headings can't be
  cross-referenced; `## Intro {#sec:intro}` prints the braces.
- Callouts: a quote whose first line is `[!NOTE]`, `[!TIP]`, `[!IMPORTANT]`, `[!WARNING]` or `[!CAUTION]`, optionally
  followed by a title (`> [!TIP] Key ideas`), is a colored panel. Every line of it starts with `>`.
- Task lists, wiki links, definition lists and emoji codes print literally. Don't use them.

## Images

A figure is a paragraph containing **only** an image (an image inside a sentence is drawn at text height). Bracket
text is the caption; the brace block names, sizes and places it:

```markdown
![Yield by nitrogen treatment, 2024 season.](images/yield.png){#fig:yield width=70%}
```

- The file **must be inside the document's folder**; copy or download it into `images/` first. Simple lowercase names
  without spaces.
- Formats: `.png`, `.jpg`/`.jpeg`, `.gif`, `.svg`, `.webp`. Generated charts: write `images/<name>.svg` (e.g.
  matplotlib `savefig(..., format="svg")`). PNG for screenshots.
- `width` is a percentage of the text width. `align=left|right`; omit to center. Ids start `fig:`; a captioned figure
  is numbered "Figure N".
- `wrap=true` (only with `align=left|right`) runs the following paragraphs beside the figure; without a `width` it
  takes at most half the text width. Use it for small pictures, not charts that need the full width.
- `border=line|rounded|shadow` frames the picture (in a grid, each picture); a template may add its own (Classic:
  `matted`). Set only if asked.

Picture grid: two or more images in one paragraph, one per line, ending with a `Figure:` line for the shared caption.
`columns` defaults to the image count (max 3); `columns=2,1` sets each row in turn (two side by side, then one full
width; the last number repeats); `width` is the whole grid's; each bracket text is alt text.

```markdown
![Control plot](images/control.png)
![Treated plot](images/treated.png)
Figure: Plots at harvest {#fig:plots columns=2 width=90%}
```

## Tables and equations

```markdown
| Treatment | Yield (t/ha) |
| :-------- | -----------: |
| Control   |          3.1 |
| 60 kg N   |          3.8 |

Table: Mean yield by treatment {#tbl:yield}

$$
Y = \beta_0 + \beta_1 N + \varepsilon
$$ {#eq:model}
$$
```

- The `Table:` caption paragraph comes right after the table; ids start `tbl:`. Long tables break across pages.
- Inline math `$…$`: no space inside the dollars. Literal dollar sign: `\$`.
- Only equations with an `{#eq:…}` id are numbered. One-line form: `$$ E = mc^2 $$ {#eq:e}`.

## Cross-references

`@fig:yield`, `@tbl:yield`, `@eq:model` render as "Figure 1", "Table 1", "Equation 1". Write "as @fig:yield shows",
not "Figure @fig:yield"; never type numbers yourself. An unknown id prints **??**.

## Citations

```markdown
Legumes fix nitrogen [@smith2021dna], though less in dry soils [@lee2019drought, p. 14].
Both effects are well documented [@lee2019drought; @smith2021dna, ch. 3].
```

- Locator after a comma (`p. 14`, `pp. 3--5`, `ch. 3`, `sec. 2`, `fig. 7`); sources separated by `;`.
- Author in the sentence: drop the brackets. `@smith2021dna` reads "Smith & Doe (2021)", `@smith2021dna [p. 4]`
  "Smith & Doe (2021, p. 4)"; `[-@smith2021dna]` is the year alone, "(2021)". Use the narrative form where the name
  is grammatically part of the text: "@lee2019drought found…", "Adapted from @smith2021dna [fig. 2]." in a caption.
- The same syntax works in figure/table captions (APA-style notes: `Adapted from @smith2021dna.`,
  `Data from @lee2019drought.`); footnotes work there too. `@fig:`, `@tbl:`, `@eq:` stay cross-references.
- Use these forms for every style; never hand-format "(Smith, 2021)", "Smith (2021)" or "[1]".
- The reference list (cited sources only) is appended under a **References** heading. To place it elsewhere, put
  `[References]` alone on a line under a heading you write.
- A key missing from `Name.bib` prints as bold `[key?]`.

### `Name.bib`

BibLaTeX, one entry per source, in the fields the app's citation form uses:

```bibtex
@article{smith2021dna,
  author = {Smith, Jane and Doe, John},
  title = {Nitrogen Fixation in Arachis hypogaea},
  journaltitle = {Journal of Legume Science},
  date = {2021},
  volume = {12},
  number = {3},
  pages = {101--118},
  doi = {10.1234/jls.2021.0042},
}
```

- Types: `article`, `book` (`publisher`, `isbn`), `incollection` / `inproceedings` (`booktitle`), `report` / `thesis`
  (`institution`), `online` (`url`, `urldate`), `misc`.
- Authors `Last, First` joined by `and`; corporate author in extra braces: `{{World Health Organization}}`.
- Keys: first author's last name + year + first significant title word, lowercase (`smith2021dna`), unique. Never
  rename existing keys.
- Appending: read the file first, reuse matching entries (same DOI, or same title and year), keep everything else.
- **Never invent sources or metadata.** Cite only works the user supplied or you verified (e.g. `https://doi.org/<doi>`
  with `Accept: application/x-bibtex`, or Crossref). Otherwise leave `<!-- TODO: source for … -->`.

### Zotero-synced documents (`zotero:` in front matter)

- `Name.bib` is still the document's own copy. Cite with the user's Better BibTeX keys and copy those entries in
  verbatim; if you can't read their Zotero library, ask for the keys or an export rather than guessing.
- **Update** overwrites entries Zotero has, so don't hand-edit their metadata (tell the user to fix it in Zotero).
  Keep `zotero-library` and `file` fields as they are; never add `zotero-library` yourself.
- Hand-added entries are fine (the app warns and offers to import them); prefer keys the collection already has.

## Checklist before finishing

1. Flat front matter; no title duplicated as a heading; an existing `zotero:` line kept.
2. Every image file exists under the document folder; figures alone in their paragraph.
3. Every `@fig:`/`@tbl:`/`@eq:` reference matches an id defined exactly once.
4. Every cited key (`[@key]`, `@key`, `[-@key]`) exists in `Name.bib`; parenthetical vs narrative form fits the
   sentence; entries are real and parse; ranges use `--`.
5. No HTML, task lists, heading ids, or hand-typed figure/table/citation numbers.
