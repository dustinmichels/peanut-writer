# Changelog

## 2026-12-20

- **Long documents show their first pages about three times sooner** (0.9s instead of 2.6s for 350 pages): the
  preview typesets the start first, then the whole.
- **Less background work while writing long documents**: the check for changes made in other apps no longer reads
  the whole file every second, changed preview pages are read side by side, and the editor re-measures only what an
  edit touched.
- **The editor's scrollbar holds still on long documents**: offscreen paragraphs, references, equations and notes
  are measured as shown, so scrolling no longer resizes the scrollbar (fixes a CodeMirror height bug, patched).
- **Typing stays smooth while the preview updates**: new pages are drawn in pauses in typing, and the next render
  starts without waiting for them.
- **Typing in a footnote of a long document no longer lags** (about twice as fast on 1 MB), and long documents open
  with a shorter first pause.
- **Enter in a long document is quicker and keeps the scrollbar still**: tables are no longer re-read on each new
  paragraph, and measured figure and table heights survive it.
- **Very long documents preview again**: documents of more than 10,000 blocks (about 3 MB) failed to typeset, and a
  compile longer than 15 seconds was mistaken for a stuck one; a 1 MB document's preview also catches up about twice
  as fast.
- **Long documents settle sooner and count words in the background**: the editor finishes measuring a 1 MB document
  in under 4 seconds instead of 11 (the scrollbar stops resizing sooner), and the word count no longer pauses
  typing.
- **Table captions stay with their table** in the preview and PDF: a caption is no longer left alone at the foot of a
  page or carried over to the next one.
- `mise run perf` times opening, typing and scrolling long documents in WebKit (see Development → Performance).

## 2026-12-19

- **Editor clicks** place the caret without selecting text when the pointer shifts slightly across a line break or
  the document scrolls under it.
- **Several documents at once**: File → New Window (⇧⌘N) opens another window, and a document double-clicked in
  Finder opens in a window of its own. ⌘W closes a window; quitting asks about each window's unsaved changes.
- **Figure borders**: the figure dialog's **Border** puts a line, rounded frame or drop shadow around each picture
  (`border=shadow`), in the PDF, Word file and web page. Templates can add their own (Classic has **Matted**).
- **Text wrapping around figures**: **Wrap text around it** in the figure dialog (`wrap=true`, for a left or right
  figure) flows text beside it in PDF, Word and web pages. The preview and PDF can move a figure up into the
  preceding paragraph to fill empty space and keep short paragraph endings beside the picture.
- **Straight quotes in the Markdown**: the system's smart quotes no longer turn typed `"` and `'` into curly ones in
  the editor; the PDF, Word file and web page still curl them.
- **Word counts**: Counts and the word cloud exclude figure captions and footnotes. Word Stats can also leave out
  block quotes and callouts. Click an outline heading to see its section's word count in the status bar.
- **Columns in any template**: Template Studio's Page section offers one, two or three columns for every template,
  including illustrated ones that don't lay out columns themselves. The columns start below the title block.
- **Collapsible quotes and callouts**: a ▾ beside a quote's or callout's buttons folds it down to its first line (a
  callout's title bar) in the editor; click it, or a quote's `…`, to open it again. Folds aren't saved.
- **Templates search** looks through every tag, not just the one picked.
- **Step through sections**: with the outline focused, ⇧⌘] and ⇧⌘[ move to the next and previous top-level section
  (switching the focused section when Focus on Section is on).
- **A new overview demo video**: `mise run docs:demo` now records one tour of old and new features together (typing
  with a live page, pasted tables, cross-references, math, the `/` menu and callouts, wrapped figures, section focus,
  templates, Template Studio, versions, Word Stats, Markdown, export, dark mode and Peanut) into
  `demo/peanut-writer-demo-v2.mp4`; the first video is `mise run docs:demo:v1`.

## 2026-12-18

- **Callouts**: a quote starting `> [!NOTE]`, `[!TIP]`, `[!IMPORTANT]`, `[!WARNING]` or `[!CAUTION]` (with an optional
  title after it) is a colored panel in the PDF, Word file and web page. In the editor it's a tinted band headed by a
  title bar, like a code block's, to pick the kind, type the title, move or delete it.
- **Quotes and callouts** show two buttons on hover: ¶ makes the block normal text again (a callout's title stays as
  a paragraph), × deletes it after a confirm. ⌘⌫ with the cursor in a code block, quote or callout does the same as
  its ×.
- **`/` menu quotes and callouts**: `/quote` toggles a quote, and `/note`, `/tip`, `/important`, `/warning` or
  `/caution` turns the line (or the quote it's in) into that callout, or switches an existing callout's kind (also in
  the command palette).
- **⌘← / ⌘→ jump block by block**: to the start or end of the paragraph, heading, quote, callout, list item or code
  block the cursor is in, or the previous or next one when already there; ⌘↑ / ⌘↓ go to the previous or next
  heading. With ⇧ they select.
- **Scroll sync no longer gets stuck** after a failed render of a focused section, and clicking the link button off
  and on again fully restarts it.

## 2026-12-17

- **One word for a document's look: template.** Theme Studio is now **Template Studio**, the Designs dialog is
  **Templates**, and Remove Theme is **Reset to Template**.
- **Design → See More** now filters templates by tag and adds three illustrated templates: Pelagic, Perigee and Wayfinder.
  Everyday templates now come first, and the command palette's **Change Template** opens the full list.
- **Template Studio** keeps every illustrated template's own artwork, showing the settings each one reads, and clicking
  its title, headings, quotes or footer inspects them; a large title no longer overlaps its subtitle.
- **Bicycle** is now a playful general document (a road bike on the title's road, wheels for bullets, a
  bike riding the footer) instead of a résumé, and **Nutrition Facts** and **Letterhead** are gone.

## 2026-12-16

- **Design** adds Field Guide, Broadsheet, Concert Program, Studio Résumé, Bicycle and Letterhead.
- Documents open without waiting for offscreen layout. The editor measures nearby content first, pauses during scrolling and remembers heights for reopening.
- **Browse Recent Documents…** (File menu) shows the last 30 documents as a sortable, filterable table with when each
  last changed; the Open Recent lists show the newest 8.
- **Go to heading**: the command palette lists each top-level heading ("Goto: Week 8"), and ⌘P opens it on just
  those, as in Zed.
- **Template Studio is a design workspace**: the writing panes tuck away while you inspect styles on the document itself,
  drag margin and spacing guides, and undo or redo theme changes; Done restores your writing layout. Sample text
  shows the theme on lorem ipsum with one of everything.
- The table of contents' heading can be renamed or removed from its editor bar (`[TOC]{title="Outline"}`,
  `{title=""}` for none).
- Typing or pasting right next to a figure, table, equation, page break or table of contents starts a new paragraph
  instead of merging into it and undoing the block.
- **Focus on section** (⇧⌘F, now a pill in the outline) also limits the preview to the section, and fades the outline's
  other headings.
- Right-clicking a heading in the outline changes its level (Heading 1–4 or Text).
- **The outline folds by heading level**, like Zed: its header's ⇕ buttons, ⌥⌘[ / ⌥⌘] (or ← / → in the outline)
  show fewer or more levels, remembered across launches.

- **Sync files on quit is now off by default**: PDF and Word copies are only written when you click Sync files or
  export (turn it back on in Settings).
- **Export as Web Page** writes `Name.html` straight into the `peanOUT` folder, no dialog, and offers Show in Finder or
  Open in Browser.
- **Status bar**: the template name opens the Designs dialog, which now has Customize and Create New (Template Studio)
  buttons; "Format on save" shows while auto format is on, spins while it runs, and shows why it failed; beside
  it, the heading rules ("Title Case, ## top level") open Settings filtered to them.
- **Code blocks**: typing ` ``` ` makes a whole block with a language field on its top line, so the fence can't be
  broken one backtick at a time, and a red × on hover deletes the block after a confirm; inside code, spelling,
  autocorrect and auto-capitals are off.
- **Drag grips**: figures, tables, equations, the table of contents, code blocks and page breaks each show a grip on
  hover, like the ×, to drag them elsewhere; a figure's sits at its top left.
- **`/` menu**: dialogs it opens (Equation, Paste Table, …) no longer close straight away, and `/Picture…` opens an
  Insert Picture dialog to drop pictures on or choose them (two or more make a grid).
- Peanut lifts his cowboy hat over his head instead of pulling it through his body.
- Opening or creating a document puts the cursor on the first line under its properties, not beside the properties card.
- **Word Stats** (Versions ribbon or command palette, ⌃Tab between tabs): totals, words per section (counting its
  subsections, which fold away as in the outline) with trend lines since the oldest
  backup, a chart of the document's growth across backups, and a word cloud of the document or one section that
  saves as a PNG. Word counts no longer count `\pagebreak`, `[TOC]` or `[References]` lines.
- **Increase / Decrease All Heading Levels** (command palette) shift every heading in the document by one level.
- **Peanut controller** (command palette → "Peanut: Controller"): a small floating handheld, with a nod to the Game Boy,
  that tells Peanut which trick to do now, cutting short whatever he's doing; a bar on its screen counts down the trick.

- **Pane shortcuts borrowed from Zed**: ⇧⌘B shows or hides the outline, ⌘R the preview, and ⌥⌘Y hides every side
  pane (outline, versions, references, preview) and brings them back.
- **Page breaks are one piece in the editor**: typing `\` at the start of a line offers `\pagebreak` (Tab or Enter
  fills it in), and the break shows as a small tag that deletes whole with one Backspace.
- **Slash menu**: typing `/` at the start of a line or after a space lists what you can insert (picture, picture
  grid, table, paste table, link, footnote, citation, equation, code block, divider, page break, table of contents,
  cross-reference, Lorem Ipsum); keep typing to narrow it, Enter or Tab to insert.
- **More writing shortcuts**: ⇧⌘7 numbering, ⇧⌘8 bullets, ⇧⌘9 quote, ⌘\ clear formatting, ⌥⌘F footnote, ⌘↩ page
  break, ⇧⌘F focus on section; ⌥⌘/ (or the keyboard button by the command palette's) lists them all.
- **Line editing from VS Code and Zed**: ⌘L selects the line (again for the next), ⌥↑/⌥↓ move it, ⇧⌥↑/⇧⌥↓ copy it,
  ⇧⌘K deletes it, ⌘G/⇧⌘G find next/previous and ⌘]/⌘[ nest list items; the Keyboard Shortcuts dialog is sorted
  into General, File, Edit, Selection, Text, Paragraph, Insert, View and Outline.
- **Tooltips everywhere**: hovering any button, toggle, tab or editor widget shows what it does and its keyboard
  shortcut, in the app's own style instead of the system's.
- **Dark mode**: Settings → Appearance or the command palette ("Appearance: …") picks System (follows macOS), Light or
  Dark; document pages stay white paper.

## 2026-12-15

- **Template Studio** (Design → Template Studio) designs every part of a document's look (page, margins and columns, header
  and page numbers, fonts and spacing, the title block, each heading level, lists, links, quotes, code, tables,
  captions and footnotes) with a live preview, starting from any template, and saves it as a reusable template.

## 2026-12-14

- **The preview keeps up with typing**: Typst stays running between edits and recompiles only what changed, so a
  keystroke shows in the preview in about 0.3s, down from 0.6s (and in 0.4s on a 144-page document, down from 1.8s).
- **Long documents stay smooth while the preview updates**: the outline is redrawn only when its headings change, so
  handling a render on a 540-page document takes ~15ms instead of ~300ms.
- The preview's pages are served by the app as images instead of being sent with each render, so long documents no
  longer push megabytes through the editor on every edit.
- **No more freezes while typing in long documents**: the preview loads only the pages near what it shows, so typing
  in a 144-page document no longer stalls the editor for 1–3 seconds at a time.
- **The preview stays lined up with the editor between headings**: scroll sync anchors on every paragraph, figure,
  table and equation, not just headings, so long sections and tall figures no longer pull the panes apart. Jumping to a
  heading from the outline puts it, whole, at the top of both panes, even right after a page break.
- **Half a screen fits neatly**: tabs that don't fit go under a More menu, the title bar buttons drop their words, the
  outline folds away, and Peanut keeps his spot on the ledge.
- The figure dialog can **crop a picture**: drag over it to keep a part, saved as a new `-cropped` file so other
  figures showing the original keep it whole.
- **The app looks like a stack of folders**: the toolbar's tabs and each pane's name sit on folder tabs, the side panes
  and title bar are finely grained kraft card, and the editor is a flat cream sheet.

## 2026-12-13

- A document with no `#` heading treats `##` as its top level: the contents, heading sizes, section numbers and Word
  styles all start there. A new setting, **Make ## the top-level heading**, has auto format turn `#` into `##` (and
  each deeper heading one level down).
- **⌘K adds or edits a link**, and clicking a link opens it to change its address or text, or remove it.
- Selecting text shows its word count in the status bar ("120 of 3,400 words").
- The table of contents' editor bar picks how many heading levels it lists (`[TOC]{depth=2}`), and clicking an entry
  in the preview goes to its heading.
- **Faster typing in long documents**: the editor no longer redraws every figure, table, reference and footnote on
  each keystroke, Peanut idles without keeping the window redrawing, and preview pages take less memory.
- New docs page **Writing with AI agents**: why plain-text documents suit agents, and how to install the
  peanut-document skill in Claude Code, Codex, Cursor and others.

## 2026-12-09

- New built-in template **Peanut Lite**: Peanut's look without the peanut icons.
- The figure dialog can **rename a picture's file**; other figures showing the same file follow.
- New **Cleanup** ribbon tab: moves pictures nothing uses to the Trash, and deletes references the document doesn't cite.
- **Backups keep their own references and pictures**, so deleting a picture no longer breaks them, and opening one
  restores both. Fewer are kept (the newest 4, plus the last of each of the 3 days before), and unchanged pictures
  cost no extra space.
- A bare web address or email anywhere in the text becomes a clickable link in the PDF, Word file and web page.

## 2026-12-02

- Editing the open document's Markdown in another app shows up in the editor within a second. If you also have
  unsaved edits in Peanut Writer, it asks which version to keep.

## 2026-12-01

- **Long tables continue onto the next page** with their header row repeated. Before, the templates that rule tables
  above and below (Classic, Academic, Basic, Book, Elegant, Journal, Manuscript) ran them off the bottom of the page,
  over the page number.
- **Customize** starts from the template selected in the Design gallery, and adds **Layout** choices: line spacing
  (single, 1.5, double), list bullets, an icon before headings (such as Peanut's peanut, or None), heading numbers
  (none, 1.1, I.A.1…) and the footer (page number alone, or none), in the preview, PDF, Word and web page. Bullets
  and icons show the template's own; Word and web exports now use each template's bullet (and Peanut's peanut) too.
- In the editor, citations and cross-references ("Figure 2") sit tighter, with a faint underline, and a comma or
  full stop after one no longer wraps onto the next line by itself.
- Hovering a figure or table in the editor shows a red **×** to delete it; it asks first, listing the
  cross-references in the text that would be left pointing to nothing (click one to go there, its sentence
  briefly highlighted).
- The **Designs** dialog (Design → See More) lists built-in and custom templates apart, with icons on your own to
  show one in Finder or delete it.
- A cited PDF (or EPUB, snapshot) stored in Zotero's My Library opens in Zotero's reader, at the page the citation
  names as printed (`p. 245`, `p. ix`; macOS); without Zotero it opens in its usual app, as group libraries' files do.

## 2026-11-30

- **Sync with Zotero** per document (Citations & Footnotes → Zotero → Sync Zotero): choose a collection, or all of
  Zotero, kept in the front matter (`zotero: My Library / Thesis`); Citation then searches it and copies each source
  cited into the document's own `Name.bib`, which Update keeps in sync. The Zotero buttons show greyed out until Zotero
  is open with Better BibTeX, with **Set Up** to get there. It replaces Settings → Zotero citations.
- Turning Zotero sync on, and **Update**, warn of cited sources outside the collection, and offer to import the ones
  entered by hand into Zotero (through Zotero's connector, into the synced collection).
- **BibTeX** in the Citation dialog and References pane shows the document's `Name.bib` as it stands.
- Clicking a citation shows whether each source came from **Zotero** or was entered by hand (**Manual**), with buttons
  to open the website or file it links to.
- **Home → Indent** (¶) indents each paragraph's first line instead of leaving a gap (or the reverse, for a
  template that indents), saved as `paragraphs:` in the front matter and applied to the preview, PDF and Word file.
- The **Design** gallery shows six templates (always including the one in use) and **See More**, a Designs dialog
  listing every template beside the document as it looks in the one picked; Done keeps it as one undo step, Cancel
  goes back.
- **Footnotes and citations in captions**: Footnote… and Citation… beside a figure's or table's caption add one at
  its cursor, and clicking one in the editor changes it; editing a figure no longer breaks the ones a caption has.
- **Drag pictures onto the figure dialog's preview** to add them to the figure (as a grid); the preview says so.

## 2026-11-27

- **Agent skill** `skills/peanut-document/SKILL.md` teaches AI agents to write Peanut documents: package layout, front
  matter, figures and picture grids from `images/`, cross-references, and `[@key]` citations backed by real
  BibLaTeX entries in `Name.bib`.

## 2026-11-22

- **Sync files** writes `Name.pdf` and `Name.docx` into a `peanOUT` folder beside the document (made if missing)
  instead of loose beside it.

## 2026-11-15

- New built-in template **Basic**: plain and compact, Times New Roman 11 pt single spaced, headings set off by bold
  rather than size, all black.
- **Citations & Footnotes → Style** opens a References dialog: pick the citation style (APA, Chicago author-date,
  Harvard, IEEE, MLA, Nature, Vancouver, each with a sample) and put the reference list at the end or at the cursor.
  The style picker left the Citation dialog.
- Citations in the editor read like cross-references: `[@smith2020, p. 4]` shows as a "(Smith 2020, p. 4)" chip
  (red when the key isn't in the references); click it to change its sources or page, or remove it.
- The Design gallery's template previews are cached on disk (`~/Library/Caches/Peanut Writer/previews`) and load
  together: drawn by Typst once (~2 s for all 14), then instant on every launch until the template, Typst or the app
  changes. `mise run previews:clear` forces a redraw.

## 2026-11-14

- **Auto format works out of the box**: the app carries the native oxfmt (0.78.0, ~6 MB per architecture, no Node),
  as it does Typst; `mise run release` warns when either has a newer version to bundle.

## 2026-11-13

- **Citations**: `[@key]`, `[@key, p. 4]` and `[@a; @b]` cite sources kept in `Name.bib` beside the document, in the
  `citation-style` front matter names (APA, Chicago author-date and others), with the reference list at the end or at
  a `[References]` line; Typst writes them for the PDF, Word and web page alike.

- **Citation manager**, without Zotero (Citations & Footnotes → Citation): add or edit references in a form, filled
  from a DOI or ISBN if you like; import BibTeX or RIS (duplicates spotted); **All Sources** lists every reference
  beside the editor with how often it's cited; typing `[@` offers keys, and hovering a citation shows its reference.
  Optional **Zotero** group on the ribbon (Settings → Zotero citations) cites from your library and copies the sources you cite into the same file. It's a
  self-contained module (`internal/citations`, `frontend/src/features/citations`). New guide page: Citations.

- The References tab is now two: **Figures & Tables** (pictures, tables, equations, cross-references, previews) and
  **Citations & Footnotes**.

## 2026-11-12

- **Smoother on long documents**: adding or removing lines no longer redraws every later page of the preview (on a
  19-page document, each update froze the editor for about half a second); only pages that look different are sent
  and redrawn. Peanut is drawn a third as often while he only breathes, without real-time shadows, and not at all
  while the window is hidden.

## 2026-11-11

- **Peanut** has new tricks: he jams in headphones (notes floating up), jumps for joy, walks a few steps to show off
  his back, pulls his cowboy hat out from behind his back, hangs from the top of the window kicking his feet, and
  pokes the Commands button crooked and back. Arms sprout only for the moves that need them. A new **Peanut's
  activity level** setting picks **Chill** (the default, every half minute or so) or **Busy** (every few seconds,
  never the same thing twice running).
- Three new built-in templates: **Technical** (docs and specs: numbered headings, code panels, note callouts),
  **Memo** (From / Date / Re / Subject block, summary bar) and **Book** (title page, "Chapter n" openings on new
  pages, running heads).
- **Equations are blocks** in the editor, like figures and tables: drawn by Typst, numbered when named, moved by their
  grip, and edited (LaTeX and reference name, with a live drawing and buttons for fractions, roots, sums, Greek
  letters and symbols) in a dialog from **Edit equation** or a double click. **Insert → Equation** opens that dialog
  for a new one; selected text in a line still becomes inline math.
- Command palette: **Toggle Focus on Section** (View), dimmed while the document has no headings.
- View ribbon: the Markdown toggle gets its own **Markdown** group; Outline, Preview and Versions sit under **Panes**.
  **Restore Defaults** (also in the command palette) hides the Markdown and versions, shows the outline and preview
  at an even split, leaves section focus and fits the preview's zoom.
- **Auto format** on save is on by default. Figure dialog: **Go to** puts the cursor on the figure in the text.
  Settings are grouped under **Auto format**, **Sync files**, **Peanut** and **Other**.
- The preview gets a header with a hide button, like the outline's. A hidden outline or preview leaves a thin
  labelled rail at its edge; click it to show the pane again.
- **Highlight** (`==text==`, ⇧⌘H, Home tab): yellow in the editor, preview, PDF, Word and web page. Quote lines show
  their `>` in the editor. **Tab / ⇧Tab on a list item** (bulleted or numbered) nests it under the item above or lifts
  it out, with its sub-items, numbering the sub-list from 1.
- Refine passes: fixed a crash on self-marking footnotes, an editor crash loop on links split
  across lines, `javascript:` links in web pages, and data-loss paths (New Document over the open file, saving with a
  dialog open, failed backups before restores, backups pruned after the clock went back, concurrent `state.json`
  writes, silent export overwrites, Save As under another case, a Customize change landing in the next document,
  non-UTF-8 and BOM files). Auto format no longer rewrites code samples or changes what a document says. Styling a
  Select All no longer copies or breaks the front matter; Bold across paragraphs styles each one; Clear Formatting
  leaves code and math alone; heading styles convert underlined headings. Properties with emoji or escapes save and
  read back the same in the app and the PDF, and the editor numbers figures and notes as the PDF does.
- The preview and PDF no longer fail on one unreadable picture, an empty link, code fence or quote, a page break (or
  Book chapter heading) in a quote, list or note, or deeply nested quotes and lists; overlong words and URLs break
  instead of running off the page. Word keeps figure numbers in notes within notes on Update Fields.
- Faster on long documents: Markdown parsing (13×), typing (the editor rereads only around each edit: 15× less work
  per keystroke) and cursor moves, and the preview reuses unchanged pages instead of reloading them.
- Go 1.27.4 and `golang.org/x/mod` v0.42.0.
- Docs rewritten around keeping content apart from style, each fact in one place: the Markdown and LaTeX page is gone,
  built-in templates live under **Templates**, equations under **Figures, tables and references**, and new pages cover
  **Install** (disk image, Homebrew tap), **Peanut**, **The .peanut format** and **Coming from other Markdown apps**.
- `mise run docs:demo` records a captioned demo video of the app (server mode in WebKit, drawn cursor, title cards)
  with a generated soundtrack into `demo/` (gitignored; how it's made in `demo/README.md`). The tour starts from a
  blank saved document, gets a pep talk from Peanut, pastes a table from a spreadsheet, adds the title block late and
  names a version; `-- <name>` writes `demo/<name>.mp4` beside earlier takes.

## 2026-11-10

- **Focus on section**, a toggle at the top of the outline: the editor shows only the selected top-level section.
  Clicking a heading, or a place in the preview, picks the top-level section holding it, which the
  outline boxes in blue while its usual highlight follows the heading scrolled to inside it; Select All and typing stay
  inside it; the preview keeps scrolling in step. Remembered across launches.
- Frontend reorganized into modules: `lib/editor/`, `lib/markdown/`, `lib/actions/` and `lib/store/` folders (each
  with an `index.ts` API), components grouped into `layout/`, `ribbon/`, `panes/`, `dialogs/` and `ui/`, App logic
  in `composables/`, global CSS in `styles/`, `@/` and `@bindings/` import aliases. No behavior change.
- Clicking a footnote's number in the editor opens its note in the Footnote dialog to edit, instead of jumping to it.
