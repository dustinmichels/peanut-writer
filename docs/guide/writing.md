# Writing

You type on the left; the typeset pages appear on the right, updating as you go.

## The ribbon

| Tab                  | What's there                                                                                                        |
| -------------------- | ------------------------------------------------------------------------------------------------------------------- |
| **File**             | New, open, save, recent documents, export, sync files, show in Finder, and help (welcome guide, cheat sheet, about) |
| **Home**             | Bold, italic, strikethrough, highlight, code, headings, lists, quotes, find, document properties, settings          |
| **Insert**           | Picture, picture grid, table, link, footnote, equation, contents, code, divider, page break                         |
| **Figures & Tables** | Picture, picture grid, table, equation, cross-reference, and figure and table previews                              |
| **References**       | Citation, all sources, import, style, reference list, footnote, all notes, and Zotero (Sync Zotero, Update, Set Up) |
| **Design**           | Templates, Customize, Template Studio, Save as Template, Manage Templates, document properties                      |
| **Versions**         | Newest versions and backups, new version, all versions, word stats                                                  |
| **Cleanup**          | Unused pictures, unused sources                                                                                     |
| **View**             | Markdown view, outline, preview, versions, focus, hide panes                                                        |

## The command palette

**⇧⌘P** (View → Command Palette…) searches every command by name. Each word you type matches the start of a word, so "ex
wo" finds _Export as Word_ and "acad" switches to the _Academic_ template. ↑ and ↓ choose, Return runs, Esc closes.
Commands that wouldn't do anything right now are dimmed. The palette also lists each top-level heading as _Goto: …_;
**⌘P** (View → Go to Heading…) opens it showing just those, like Zed's ⌘P.

![The command palette, finding the export commands from "ex"](/screenshots/command-palette.png)

_Lorem Ipsum_ (also on Insert) inserts sample headings, text, footnotes, math, figures and tables, handy for trying a
template. _Increase All Heading Levels_ and _Decrease All Heading Levels_ (also in the Format menu) move every heading
down or up a level (`#` → `##`), and do nothing if one would go past `#` or `######`.

## The slash menu

Type `/` at the start of a line or after a space to list what you can insert: picture, picture grid, table, paste
table, link, footnote, citation, equation, code block, divider, page break, table of contents, cross-reference, Lorem
Ipsum, quote, and the callouts (note, tip, important, warning, caution). Keep typing to narrow the list (`/tab` finds
the tables), then Enter or Tab inserts it at the cursor and the `/word` goes. A `/` inside a word (`and/or`, `1/2`, a
URL), in code or in the front matter doesn't open it; Esc closes it and leaves the `/` as typed.

Typing `\` at the start of a line offers `\pagebreak` in the same way.

## Text that looks like itself

Headings, bold, lists, quotes, figures, tables and references show as what they are, not as symbols. The ribbon does
everything; if you know Markdown, typing it works too ([syntax](../reference/syntax)).

**View → Markdown** (⌃⌘M) shows the Markdown marks everywhere, to read or edit the plain text directly. ⌃⌘M again goes
back.

![View → Markdown: the plain text behind the document, beside the typeset page](/screenshots/markdown-view.png)

## Title, author and abstract

Title, subtitle, author, topic, date, header/footer and abstract are the document's **properties** (Design →
Properties); the template decides where they appear. The topic (an assignment, a subject) shows beside the author and
date. The date is fixed text or `today`. The header/footer is who the document is for (a class like `HIST 101`, a
team, a company), shown in the page header or footer. Saving fills in an empty title (the file's name), author (the
default author from [Settings](./settings)) and date (today). The eye beside each property hides it without deleting
it. Clicking the front matter at the top of the editor opens the properties too.

## Outline and scrolling

**View → Outline** (⇧⌘B) lists your headings left of the editor and highlights the section you're in; click one to
jump there in both panes. **Focus on section** (⇧⌘F), at the top of the outline, shows one section alone in the
editor: the one you're in, then whichever heading (or place in the preview) you click.

![The outline beside the editor](/screenshots/outline.png)

The editor and preview scroll together, lined up paragraph by paragraph (and at each heading, figure, table and
equation). To look elsewhere in one pane alone, click the link
button at the top of the preview to break the link; click it again, or a heading in the outline, to relink. While
they're unlinked, clicking a page in the preview puts the cursor there in the editor.

**View → Preview** (⌘R) hides the preview so the editor fills the window; it always shows while you customize a
template.

## Footnotes, contents and page breaks

- **References → Footnote** (⌥⌘F) asks for the note, then adds a numbered mark at the cursor. In the text the mark
  shows as its number: point at it to read the note, click it to edit. Notes are numbered in order and renumber as you
  add or delete them; deleting a mark deletes its note (cutting it doesn't). The notes are kept together at the end of
  the Markdown, and the template places each at the foot of its page.
- A mark with no note, or a note nothing points to, shows a red **?** and is listed in the status bar. Unused notes
  aren't printed.
- **References → All Notes** lists every note beside its sentence; click either to go there.
- **Insert → Contents** inserts a table of contents that updates itself. In the editor it's a **TOC** bar: drag its
  grip (⠿) to move it, pick how many heading levels it lists (1–3 unless you choose otherwise), rename or remove its
  heading, or backspace into it to delete it. In the preview, click an entry to go to its heading.
- **Insert → Page Break** (⌘↩) starts a new page; **Insert → Divider** draws a line.
