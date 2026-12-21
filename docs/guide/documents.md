# Documents, saving and export

## Creating and opening

**New** (⌘N), **Save As** and the first save of an untitled document ask for a name and a place, then make a
[`.peanut` package](./peanut-format) of that name there. Move, copy or send it like any file; double-click it to open
it. Save As starts beside the current document and brings its pictures along, and asks before replacing a document.

**File → New Window** (⇧⌘N) opens another window, so you can have several documents open side by side; double-clicking
a document in Finder opens it in a window of its own. A document is open in one window at a time: opening it again
brings its window forward.

**Open** (⌘O) takes a package or any Markdown file. Peanut Writer remembers your last 30 documents. The start dialog,
**File → Open Recent…** (⇧⌘O), the **File → Open Recent** submenu and the ribbon's File → Recent list the newest 8;
**File → Browse Recent Documents…** (or **Browse All** in those dialogs) shows all 30 as a table, with each one's
folder, when it last changed and its size; filter it by name or folder, or click a column to sort by it. The × beside
one takes it off.

## Saving

A document with a file **saves itself** 2 seconds after you stop typing, and before you open another or quit. An
untitled document needs ⌘S the first time, and asks before its changes are lost.

## Finding it in Finder

Two folder buttons in the title bar (also in the command palette) open the document in Finder. Both wait until an
untitled document is saved.

| Button                                  | Opens                                                                                                                     |
| --------------------------------------- | ------------------------------------------------------------------------------------------------------------------------- |
| **Show in Finder** (closed folder)      | The folder holding `Name.peanut`, with the package selected, next to its [synced](#sync-files) `Name.pdf` and `Name.docx` |
| **Show Package Contents** (open folder) | Inside the package, with `Name.md` selected. Unavailable for a Markdown file outside a package                            |

## Backups

The document is copied into a timestamped folder in `backups/` when it's opened, every 10 minutes, and when it's closed
or replaced, each time only if its text or references changed. A backup holds the text, the references (`Name.bib`)
and the pictures the text shows, in its own `images/`, so it still works after a picture is deleted. Opening one puts
back its references and any of its pictures that are gone. The newest 4 are kept, plus the last one of each of the 3
days before.

Backups take little space: a picture that hasn't changed since the last backup is the same file on disk (a hard link),
and on a Mac's own disk (APFS) a new copy is a clone that takes no space until one of them changes.

## Versions

A version is a snapshot you name, kept until you delete it, with Word and PDF copies:

```text
versions/Sent to Ana/
├── Quarterly Update.md              the text
├── Quarterly Update.bib             its references, if any
├── Quarterly Update.settings.json   its settings, if any
├── Quarterly Update.template.json   its customized template, if any
├── Quarterly Update.docx            a Word copy
└── Quarterly Update.pdf             a PDF copy
```

**View → Versions** opens the Versions pane: type a name and choose **Save Version** (it saves the document first; each
name is used once). The pane lists versions newest first, then the backups; one button opens a version and the folder
button shows its files. The ribbon's **Versions** tab lists the 5 newest versions and the 5 newest backups: **New
Version** saves one, **All Versions** opens the pane, and **Word Stats** counts the words and how they grew across
backups.

Opening a version replaces the document's text, references, customized template and settings; opening a backup
replaces its text and references. Both ask first, and the text they replace goes into backups.

## Cleaning up

The ribbon's **Cleanup** tab finds what the document no longer uses, and lists it to pick from before anything goes:

- **Unused Pictures**: files in `images/` that neither the document (as it is in the editor, saved or not) nor any
  other document or version in its folder shows. Backups don't count, since a recent one nearly always still shows a
  picture you just took out. They're moved to the Trash, so you can put them back.
- **Unused Sources**: references in `Name.bib` the document doesn't cite. They're deleted from `Name.bib`; Zotero keeps
  its own copies.

## Export

The **Export** button saves a copy wherever you choose (the web page goes straight into the `peanOUT` folder):

- **PDF** (⌘E) is exactly the preview.
- **Word** (⇧⌘E) uses real Word styles (Title, Heading 1–6, Caption, Quote…), numbered captions and live
  cross-reference fields, so whoever opens it can keep editing. Word isn't needed to make it.
- **Web page** (⌥⌘E) is a single `.html` file with its pictures and equations inside, in the template's fonts and
  colors. The contents, cross-references and footnotes are links. It has no columns or page numbers; page breaks apply
  only when printed. It's written as `peanOUT/Name.html` beside the document without asking (an unsaved document asks
  where), and the message that follows offers **Show in Finder** and **Open in Browser**.

## Sync files

**Sync files** (⇧⌘Y, File → Sync Files) saves the document and writes `Name.pdf` and `Name.docx` into a `peanOUT`
folder beside it (created if needed), replacing the previous copies without asking. With **Sync files on quit** (off by
default) they're also refreshed when you quit or close the window, and with **Sync files on save** (also off) each time
you save with ⌘S or Save As (not when it saves itself), whenever the document changed since they were written. Both
are in [Settings](./settings).
