# Features to add

> **Built but not wired into the window yet** (compiles, scoped tests pass, never seen on screen):
> `src/dialogs/` (figure, picture, table, equation, cross-reference, link, paste table, footnote, all notes,
> delete block), `src/citations/` (citation dialog, reference form, import, style, references pane),
> `src/templates/` (templates dialog, customize pane, manage templates, properties, Template Studio, gallery
> thumbnails), `src/cleanup.rs` (Cleanup dialog), `src/mascot*` (Peanut, controller, kraft texture, logo),
> `src/updater.rs`, and `packaging/` (`mise run bundle|dmg|release`, not yet run). The editor's widget events
> (`EditFigure`, `EditTable`, `EditEquation`, `EditCrossRef`, `EditFootnote`, `EditCitation`, `LinkClicked`) are
> emitted but the window ignores them until those dialogs are wired.

Features of the original [Peanut Writer](../peanut-writer) (Go + Wails + Vue) that `pw` doesn't have yet, from its
docs (`docs/guide`, `docs/reference`), `CHANGELOG.md` and `frontend/src`. Already in `pw`: Markdown → Typst preview
with scroll sync, PDF export, Sync Files (PDF only), open/save/save as, find, command palette, outline, Markdown view,
zoom, Home/Insert/Design/View ribbon basics, inline pictures and the properties card, citations from `Name.bib`,
File → Open Recent, ⌘L / ⇧⌘K / ⌘⌫ line commands and focus on section in the editor.

## Documents and files

- [x] `.peanut` packages: New/Save As make `Name.peanut/` holding `Name.md`, `Name.bib`, `images/`,
      `Name.template.json`, `Name.settings.json`, `backups/`, `versions/`
- [x] Plain `.md` outside a package keeps its sidecar files (bib, settings, template, images) beside it
- [x] Save As starts beside the current document, brings its pictures along, asks before replacing
- [x] Autosave 2 s after typing stops, and before opening another document or quitting (documents with a path only)
- [x] Untitled documents ask before their changes are lost (on close, open, quit)
- [x] Saving fills an empty title (file name), author (default author setting) and date (today)
- [x] Watch the open `Name.md` (and `Name.bib`) for outside edits (AI agents, other editors): reload within ~1 s; if
      there are unsaved edits, ask which version to keep
- [x] File → New Window (⇧⌘N); one document per window, opening it again focuses its window
- [x] Quitting asks about each window's unsaved changes
- [x] Open from Finder / "Open With" / double-click a `.peanut` (macOS `open-urls` / document types in the bundle)
- [x] Recent documents: remember the last 30 (also added to the Dock's recent documents)
  - [x] File → Open Recent submenu (newest 8, Clear Menu)
  - [x] Ribbon File → Recent (newest 8)
  - [x] Open Recent… dialog (⇧⌘O)
  - [x] Browse Recent Documents…: table of all 30 with folder, last changed, size; filter, sort by column, × removes
- [x] Start dialog: Create New, Open…, Open Sample, recent documents, links to docs and GitHub; skipped when opening
      from Finder
- [x] Title bar: Show in Finder (folder holding the package) and Show Package Contents (inside, `Name.md` selected),
      both disabled until an untitled document is saved
- [x] Open a `.peanut` package via File → Open (currently only Markdown files)

## Backups and versions

- [x] Backups in `backups/<timestamp>/` on open, every 10 min, and on close/replace, only when text or refs changed
  - [x] Each backup holds text, `Name.bib` and the pictures it shows (hard links for unchanged pictures, APFS clones)
  - [x] Retention: newest 4, plus the last of each of the 3 days before
  - [x] Opening a backup restores its text, references and missing pictures (asks first; replaced text is backed up)
- [x] Named versions in `versions/<name>/`: text, settings, customized template, plus `.docx` and `.pdf` copies
  - [x] Versions pane (View → Versions): name + Save Version (saves first, names unique), newest-first list, open and
        show-files buttons
  - [x] Opening a version replaces text, customized template and settings (asks first; replaced text is backed up)
- [x] Versions ribbon tab: 5 newest versions, 5 newest backups, New Version, All Versions, Word Stats

## Export

- [x] Word export (⇧⌘E): real Word styles (Title, Heading 1–6, Caption, Quote…), numbered captions, live
      cross-reference fields, math as images, template `docx` block (fonts, sizes, colors, margins, columns,
      entry tabs…), figure borders and wrap
- [x] Web page export (⌥⌘E): single self-contained `.html` (pictures and equations inline) in the template's fonts and
      colors; contents, cross-references and footnotes are links; print-only page breaks. Written straight to
      `peanOUT/Name.html`, then a message with Show in Finder / Open in Browser
- [x] Export button menu: PDF, Word, Web page (only PDF today)
- [x] Sync Files also writes `peanOUT/Name.docx`
- [x] Sync files on save / on quit settings (only when the document changed since last sync)

## Editor: writing

- [x] Heading 4 (⌥⌘4) and Heading 4 in the ribbon
- [x] Line commands: ⌘L select line (again: next line), ⇧⌘K delete line
- [x] Line commands: ⌥↑/⌥↓ move line, ⇧⌥↑/⇧⌥↓ copy line
- [x] ⌘← / ⌘→ jump by block (paragraph, heading, quote, list item, code block); ⌘↑ / ⌘↓ previous/next heading; ⇧
      to select
- [x] ⌘⌫ in a code block, quote or callout deletes the whole block
  - [x] Ask first, listing the cross-references that would break (today it relies on undo)
- [x] ⌘\ in a quote/callout with nothing to clear makes it normal text
- [x] ⌘↩ page break; `\` at line start offers `\pagebreak`; page break shown as one tag that Backspace deletes whole
- [x] Slash menu: `/` at line start or after a space lists inserts (picture, picture grid, table, paste table, link,
      footnote, citation, equation, code block, divider, page break, TOC, cross-reference, Lorem Ipsum, quote,
      note/tip/important/warning/caution); filters as you type; Enter/Tab inserts; not inside words, code or front
      matter; Esc keeps the `/`
- [x] Lorem Ipsum command: sample headings, text, footnotes, math, figures and tables
- [x] Increase / Decrease All Heading Levels (no-op if any would pass `#` or `######`)
- [x] Typing ` ``` ` makes a whole code block with a language field on its top line; × deletes it
- [x] Typing or pasting next to a figure/table/equation/page break/TOC starts a new paragraph instead of merging
- [x] Straight quotes stay straight in the source (no system smart quotes)
- [x] Spell check (macOS `NSSpellChecker`), off inside code
- [x] Focus on section (⇧⌘F): the editor shows only the current section (View tab, View menu, palette); outline clicks
      switch sections
  - [x] Preview shows only the section too; outline fades the others and boxes the focused section; outline pill
  - [x] Find while focused: matches outside the section (today the selection is pinned to the section's edge)
- [x] Drag & drop / paste pictures into the editor (copied into `images/`)
- [x] Paste a table (from a spreadsheet/HTML) → Markdown table, with a Paste Table dialog
- [x] Clicking a link opens a dialog to edit its address/text or remove it (⌘K adds or edits)
- [x] Tooltips with shortcuts on every editor widget

## Editor: rich widgets (WYSIWYG)

- [x] Figures: hover to align left/center/right, drag corner to resize (% of text width), grip (⠿) to move
- [x] Edit figure dialog: caption, reference name, width, align, border (line/rounded/shadow + template borders),
      wrap text, rename the picture's file (other figures follow), crop (saved as `-cropped` copy; not SVG),
      Footnote…/Citation… buttons in the caption, list of sentences that refer to it
- [x] Picture grids: Insert → Picture Grid; edit dialog adds/removes/reorders/replaces pictures, sets columns; adding a
      picture to a figure makes it a grid
- [x] Insert Picture dialog to drop or choose pictures (two or more make a grid)
- [x] Tables: Insert → Table with a size grid picker; table widget; Edit table dialog (add/remove rows and columns,
      align columns, caption, reference name); grip to move
- [x] Equations: drawn as typeset blocks in the editor; Equation dialog with LaTeX input, live render, buttons for
      fractions/roots/sums/Greek/symbols, reference name; double click edits; selected text in a line becomes inline
      math; grip to move; inline math stays as Markdown while the cursor is in it
- [x] Callouts: `> [!NOTE]` etc. as a tinted band with a title bar (pick kind, edit title, move, delete)
- [x] Quotes/callouts hover buttons: ¶ (make normal text), × (delete after confirm), ▾ fold to first line
- [x] Table of contents bar: grip to move, depth picker (`[TOC]{depth=2}`), rename/remove its heading
      (`{title="…"}`), backspace into it deletes it
- [x] Cross-reference pills show "Figure 1" etc., not `@fig:x`; click to retarget, Unlink (keep plain text), or Remove
      if broken
- [x] Footnote marks show as their number; hover reads the note, click edits it; deleting a mark deletes its note;
      notes kept together at the end of the Markdown; red **?** for a mark without note or note without mark
- [x] Citations show as "(Smith & Doe 2021, p. 4)"; missing keys red; click opens the Citation dialog; hover shows the
      reference with Edit / Add reference… / Find in Zotero…
- [x] Drag grips on figures, tables, equations, TOC, code blocks and page breaks

## Figures, tables and cross-references

- [x] Figures & Tables ribbon tab: picture, grid, table, equation, cross-reference, previews of every figure and table
      in order (click opens its dialog)
- [x] Cross-reference dialog and `@` autocompletion listing every figure/table/equation with its current number
- [x] Renaming a reference name (in a dialog or the Markdown) updates every reference to it, unless taken
- [x] Status bar notes list broken references (`??`), missing citations, unreadable math, pictures outside the folder

## Footnotes

- [x] Footnote dialog (asks for the note, then inserts the mark)
- [x] All Notes dialog: every note beside its sentence; click to go there
- [x] Footnote/citation editing from within captions

## Citations

- [x] Read `Name.bib` (BibLaTeX) and render citations + reference list via Typst
- [x] Citation styles via `citation-style`: APA (default), Chicago author-date, Harvard, IEEE, MLA, Nature, Vancouver;
      reference list at end or at `[References]`
- [x] Style dialog showing a sample of each style
- [x] A malformed `Name.bib` shows its error without stopping the preview
- [x] Citations & Footnotes ribbon tab: Citation, All Sources, Import, Style, Reference List, Footnote, All Notes,
      Zotero (Sync, Update, Set Up)
- [x] Citation dialog: search by author/title/year/key, multi-select, page/section locator, Insert (⌘↩), Change/Remove
      an existing citation, BibTeX (read-only view)
- [x] Reference form: type, authors ("Last, First" per line), title, year, journal/book, publisher, volume, issue,
      pages, DOI, URL; auto key (`smith2021dna`); edit keeps the key; delete; unknown BibTeX fields preserved
- [x] DOI (doi.org) / ISBN (Open Library) lookup fills the form
- [x] Import BibTeX or RIS (paste or `.bib`/`.ris`/`.txt` file): list with ticks, duplicates (same DOI or title+year)
      unticked, key collisions renamed
- [x] References pane: all references sorted by author with citation counts, filter box, New/Import, click to jump to
      next citation, pencil edits
- [x] `[@` autocompletion of keys with author, year, title
- [x] Source links: open URL or `file` field; Zotero attachments open in Zotero's reader at the cited page; non-document
      files reveal in Finder; Zotero / Manual badge
- [x] Zotero sync via Better BibTeX: `zotero:` front matter (collection or `all`), collection picker, search the
      collection, copy cited sources into `Name.bib`, Update, stop syncing, "Sources outside Zotero" dialog with
      Import into Zotero, Set Up checklist with Check again, re-check on app focus

## Templates and design

- [x] Template gallery with page previews (sample page per template; current one always shown) instead of names only
- [x] See More / Templates dialog: every template beside the document, tag filter + search across all tags, preview
      on click, Done / Cancel
- [x] One command-palette command per template (done); Change Template command
- [x] Customize pane (Design → Customize): based-on template, body/heading/code fonts (rendered in themselves,
      searchable, "No preview" marker), body size, line spacing, bullets per level, heading icon, heading numbering,
      footer, colors (text, headings, title, captions, accent, table headers); Done / Remove Customization / Save as
      Template; saved to `Name.template.json`, applied to PDF and Word
- [x] Template Studio: inspector-style editing on the page (click an element to see its settings), draggable
      margin/spacing guides, keyboard navigation, undo/redo, sample text toggle, Start from…, Save as Template /
      Update; all Page, Header & footer, Text, Title block, Headings, Lists, Links, Quotes, Code, Tables, Captions,
      Footnotes settings; illustrated templates show only the settings they read; columns for any template
- [x] User templates in `~/Library/Application Support/Peanut Writer/templates/<name>/` (`template.typ` +
      `template.json`), live reload on edit, template-provided figure borders
- [x] Manage Templates: Use, Rename/description, Show files, Share as `.zip`, Delete (documents fall back to Classic),
      Import…, Open Folder
- [x] Properties dialog (Design → Properties) with eye toggles to hide each property (`hide:`)
- [x] Paragraph style toggle (Home → Indent: `paragraphs: spaced|indented`)

## Settings

- [x] Settings dialog (⌘,): Global and This Document panes, reset (↺) for overridden values, filterable
- [x] Global `settings.json` in Application Support; per-document `Name.settings.json`
- [x] Auto format on save (oxfmt-equivalent: blank lines, list markers, table columns, trailing spaces) as one undoable
      edit; status bar indicator with spinner and failure reason
- [x] Auto format headings: None / Title Case / Sentence case (acronyms, brand names, code left alone)
- [x] Make `##` the top-level heading
- [x] Default author (defaults to the account's full name)
- [x] Appearance: System / Light / Dark (pages stay white)
- [x] Show Peanut / Peanut activity level (Chill, Busy)

## Views, panes and navigation

- [x] ⌘R show/hide preview; ⌥⌘Y hide all panes / restore
- [x] Scroll sync link button to unlink and relink the panes
- [x] Click a page in the preview to put the cursor there; click a TOC entry in the preview to jump to its heading
- [x] Outline: highlight current section, fold by heading level (⇕ buttons, ⌥⌘[ / ⌥⌘], remembered), focus (⌥⌘O / Esc)
      with j/k, ⇧⌘] / ⇧⌘[ top-level sections, ←/→ levels, Return back to editor; right-click to change a heading's
      level (Heading 1–4 / Text); click shows the section's word count in the status bar
- [x] ⌘P: palette showing only "Goto: <heading>" entries; palette also lists them
- [x] Palette: dim commands that wouldn't do anything right now
- [x] Keyboard Shortcuts dialog (⌥⌘/), grouped (General, File, Edit, Selection, Text, Paragraph, Insert, View, Outline)
- [x] Help → Markdown Cheat Sheet; Help → Welcome Guide; About dialog
- [x] Ribbon tabs that don't fit go under a More menu; title bar buttons drop their words at half-screen width
- [x] Toast messages (e.g. after export) with action buttons
- [x] Status bar: selection word count ("120 of 3,400 words"), heading-rules indicator opening Settings, template name
      opens the Templates dialogs

## Word Stats

- [x] Word Stats dialog: totals (words, sections, reading time, change since oldest backup)
- [x] Words per section (with subsections folding) and trend lines across backups
- [x] Chart of document growth across backups
- [x] Word cloud of the document or a section, saved as PNG
- [x] Counts exclude captions, footnotes, `\pagebreak`, `[TOC]`, `[References]`; option to exclude quotes/callouts

## Cleanup

- [x] Cleanup ribbon tab
- [x] Unused Pictures: files in `images/` not shown by the document (unsaved text included), other documents or
      versions in the folder; moved to the Trash after picking
- [x] Unused Sources: references in `Name.bib` not cited; deleted after picking

## Peanut and decoration

- [x] 3D Peanut mascot on the ribbon ledge: idle breathing/blinking, periodic tricks (walk, hats, headphones, jump,
      hang from window top, poke the Commands button), click for encouragement bubbles (no repeats)
- [x] Peanut Controller (command palette): floating handheld to trigger tricks, walk, or speak; draggable; Esc closes
- [x] Kraft-paper grain texture on title bar and side panes; folder-tab styling; title-bar logo idle animation

## Distribution

- [x] macOS `.app` bundle with icon and `.peanut` / `.md` document type registration
- [ ] Signed, notarized DMG release; Homebrew cask (`dustinmichels/tap`)
- [x] Auto-updater: check on launch and daily, Update → Restart & Apply; DMG-run copies offer Download
