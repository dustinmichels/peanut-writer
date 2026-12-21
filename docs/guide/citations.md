# Citations

Peanut Writer cites sources and writes the reference list in the style you choose (APA, Chicago author-date, IEEE
and others), in the preview, the PDF, the Word file and the web page alike. Each document keeps its own references:
enter them in the app, or, if you use [Zotero](https://www.zotero.org), cite straight from your library.

## Adding references

**References → Citation** lists the document's references. **New reference** opens a form: the type
(journal article, book, chapter, conference paper, report, thesis, web page or other), the authors, one per line as
"Last, First", the title, year, journal or book, publisher, volume, issue, pages, DOI and URL. Leave the key empty and
one is made from the first author, the year and the title, such as `smith2021dna`. **Save** (⌘↩) and the new reference
is picked, ready to cite.

The pencil beside a reference edits it. Its key stays as it is, since citations use it. **Delete reference** takes
it out; citations of it then show as missing.

### Looking up a DOI or ISBN

At the top of the form, put a DOI or an ISBN in **Fill in from a DOI or ISBN** and click **Look up**. Peanut Writer
fetches the details from doi.org (for a DOI) or Open Library (for an ISBN) and fills in the form, so it needs the
internet. Check what it found, change anything you like, then **Save**. Leave the key empty and it's made from the
author, year and title as usual.

## Importing

**Import…** in the Citation dialog, or **References → Import**, brings in references you already have.
Paste BibTeX or RIS, or **Choose file…** to open a `.bib`, `.ris` or `.txt` file: another document's `Name.bib`, say,
or an export from Zotero, Mendeley, EndNote or Google Scholar.

It lists what it found, each ticked to import. Ones the document already has (the same DOI, or the same title and
year) are unticked and say "Already in the references as @key". A reference whose key is already taken gets a new
one. BibTeX entries keep all their fields, even ones the form doesn't show.

## The References pane

**References → All Sources** opens the References pane beside the editor, on the left like Versions, and
closes it again. It lists every reference, sorted by author, with how often it's cited: "Cited 3 times", or "Not
cited", dimmed. Type in the box at the top to filter the list. **New** and **Import** add references from there too.

Click a reference to jump to its next citation in the text; click again for the one after. The pencil edits it.

## Citing

In the Citation dialog, search the references by author, title, year or key. Pick one or more (Enter, or a click),
add a page or section if you like ("p. 4"), and **Insert** (⌘↩). The citation goes in the text as `[@key]`, and the
preview shows it as the style writes it: "(Smith and Doe 2021, p. 4)" in Chicago author-date, "[1, p. 4]" in IEEE.
**References → Style** sets the style for the whole document: APA, Chicago author-date, Harvard (Cite Them
Right), IEEE, MLA, Nature or Vancouver, each shown with how a citation reads in it. Footnote styles (Chicago notes and
bibliography) aren't offered.

You can also type citations: `[@smith2021dna]`, `[@smith2021dna, p. 4]`, or several together,
`[@lee2019; @smith2021dna]` (see [the syntax](../reference/syntax#citations)).

When the author's name is part of the sentence, as in "Smith and Doe (2021) found…" or a figure's
"Adapted from Smith and Doe (2021)", write the key without brackets: `@smith2021dna`, or `@smith2021dna [p. 4]` with a
page. `[-@smith2021dna]` gives the year alone, "(2021)", for a sentence that already names the authors. Clicking one of
these in the editor changes it like any other citation, and it keeps its form.

### In the editor

In the editor a citation reads as who and when it cites, "(Smith & Doe 2021, p. 4)", or "Smith & Doe (2021, p. 4)"
for one in a sentence, whatever the style (the preview has it as the style writes it); one of a key the document
doesn't have shows red, as its key. Click it to
change it: the Citation dialog opens with its sources picked and its page filled in, to pick others, change the page,
and **Change**, or **Remove** the citation. **View → Markdown** shows it as typed.

Type `[@` and the editor offers the document's reference keys, each with its author, year and title; keep typing to
narrow them, and Enter to pick one. Point at a citation to see its reference, with **Edit** to change it. A citation
of a key the document doesn't have says "Not in this document's references", with **Add reference…** to open the form
with that key filled in.

## The reference list

The list of works cited goes at the end of the document, under a **References** heading. **References →
Reference List** puts a `[References]` line at the cursor instead, to place the list before an appendix or under a
heading of your own. It lists the sources cited, not every reference the document keeps.

A citation of a key the references don't have shows as `[key?]` in bold, and is listed in the status bar's notes.

## Where references are kept

In `Name.bib`, a BibLaTeX file beside the document in its package. So the document renders, exports and opens on
another computer as it is, and named versions keep its references with it. Other programs can read the file; fields
the form doesn't show (an abstract, say) are kept when you edit a reference.

To see the file as it stands, click **BibTeX** in the Citation dialog or the References pane. It's read-only there.

Clicking a citation shows what it cites, each marked **Zotero** (copied from your Zotero library) or **Manual**
(entered by hand), with buttons to open the website (its URL) or the file (its `file` field, such as a PDF Zotero keeps)
it links to; hovering a citation says the same. A file that isn't a document (an app, say) is shown in Finder instead
of opened. Sources copied from Zotero carry a `zotero-library` field naming the library; ones copied before it was
added read as manual until **Update** fetches them again.

A PDF, EPUB or web snapshot that Zotero keeps for a source in **My Library** opens in Zotero's own reader, with your
annotations. Opened from a citation with a page ("p. 245", "p. ix"), it goes to the page printed with that number
(on macOS). Without Zotero, and for files of a group library, the file opens in its usual app.

## Syncing with Zotero

Every document keeps its own references in `Name.bib`; the question is whether they sync with
[Zotero](https://www.zotero.org). **References → Zotero → Sync Zotero** asks which collection to sync with,
or **All of Zotero**, and writes it in the front matter (`zotero: My Library / Thesis`). Then **Citation** searches that
collection (with its subcollections; with nothing typed, it lists all of it), much as Zotero's plugin for Word does, and
each source you cite is copied into `Name.bib`. **Update** fetches the cited ones again. **New reference** and **Import**
step aside while it syncs, and hovering a citation of a key the document doesn't have offers **Find in Zotero…**
instead of **Add reference…**. The Citation dialog's **Synced with** menu changes the collection.

Clicking **Sync Zotero** again stops syncing: the front matter line goes, and the references stay in `Name.bib` as they
are, to edit by hand. If the front matter names a collection Zotero doesn't have (renamed, say), the Citation dialog
asks for another.

Turning syncing on, and every **Update**, checks the sources the document cites against the collection. If some
aren't in it, a **Sources outside Zotero** dialog lists them: ones in Zotero but in another collection (add them to
this one in Zotero, if you like: they still cite fine), ones cited but in no reference, and ones entered by hand, which
Zotero doesn't have. **Import into Zotero** adds those to Zotero as new items, in the synced collection (with **All of
Zotero**, in the collection selected in Zotero's window), keeping their keys, and makes the document's copies Zotero's.
**Keep as they are** leaves everything alone.

The Zotero buttons are greyed out until Zotero is open with Better BibTeX (below); **Set Up** shows how.

### Why it needs Better BibTeX

Zotero keeps your library, but on its own it doesn't let other apps search it or copy sources out of it. **Better
BibTeX**, a free and widely used Zotero add-on, does both, and gives each source a short, stable **citation key** such
as `smith2020`. Peanut Writer writes that key in your text, `[@smith2020]`, and asks Better BibTeX for the source's
details. Both run on your computer: nothing goes over the internet.

### Setting it up

You do this once.

1. **Install Zotero 7**, free from [zotero.org/download](https://www.zotero.org/download/), and open it. If your
   library is already in Zotero, you're set.
2. **Install Better BibTeX** in Zotero:
   1. Download the `.xpi` file of the latest release from
      [Better BibTeX's releases](https://github.com/retorquere/zotero-better-bibtex/releases/latest) (under
      **Assets**). In Firefox, right-click it and choose **Save Link As**, or Firefox tries to install it itself.
   2. In Zotero, choose **Tools → Plugins**.
   3. Drag the `.xpi` file onto that window, or click the gear menu and choose **Install Plugin From File…**, then
      pick the file.
   4. Restart Zotero when it asks. The first time, Better BibTeX takes a moment to give every source a key.

   [Better BibTeX's own install guide](https://retorque.re/zotero-better-bibtex/installation/) has more detail.

3. **Turn it on** for the document: **References → Zotero → Sync Zotero**, and choose a collection.

Peanut Writer checks for Zotero and Better BibTeX whenever you come back to it. Until both answer, **Set Up** shows
these steps, ticking off what's done, with a **Check again** button. Zotero needs to be open while you cite from it.

### Keeping sources up to date

Changed a source in Zotero, say fixed a title? **References → Zotero → Update** fetches every cited source again. References
Zotero doesn't have (ones you entered yourself, or from a group library) and those not cited stay as they are.

Citations and the reference list are text in Word, written by the same typesetter as the PDF. They aren't Zotero
fields, so the Zotero plugin for Word can't edit them there.

### If something's wrong

- **"Zotero isn't open"**: open Zotero, then **Check again**.
- **"…without the Better BibTeX add-on"**: install it (above) and restart Zotero.
- **A source isn't listed**: sources without a citation key are left out. Check that it has one in Zotero (Better
  BibTeX shows it at the top of the item's info).
- **Update kept a source as it was**: Update fetches from **My Library**; a source from a group library keeps the
  copy it has. Cite it again to refresh it.
