# The .peanut format

A `.peanut` document looks like one file in Finder, but it's an ordinary folder of plain text and standard files:

```text
Quarterly Update.peanut/
├── Quarterly Update.md              the content: your text, plain Markdown
├── Quarterly Update.bib             your references, BibLaTeX
├── images/                          its pictures, as PNG, JPEG, SVG…
├── Quarterly Update.template.json   the style, if you customized it
├── Quarterly Update.settings.json   its settings, if any
├── backups/                         automatic backups (text, references, pictures)
└── versions/                        named versions you saved
```

No zip, no database, no format of our own: every file is one that other software already reads.

| File            | Format                                                                      | Opens in                                     |
| --------------- | --------------------------------------------------------------------------- | -------------------------------------------- |
| `Name.md`       | [Markdown](https://commonmark.org), with a few [extras](../reference/syntax) | Any text editor or Markdown app              |
| `Name.bib`      | [BibLaTeX](https://ctan.org/pkg/biblatex) (BibTeX)                          | Zotero, JabRef, LaTeX, Pandoc, Typst         |
| `images/`       | PNG, JPEG, GIF, SVG, WebP                                                   | Any image viewer or editor                   |
| `*.json`        | JSON                                                                        | Any text editor                              |

## Why plain text

- **It lasts.** Plain text and standard image files have opened for decades and will keep opening long after any one
  app is gone. If Peanut Writer disappeared tomorrow, your writing, references and pictures would still be there,
  readable as they are.
- **It's simple.** Nothing is hidden: what's in the file is what you wrote. You can read it, search it, diff it, put it
  in git or Dropbox, and fix it by hand if you ever need to.
- **It's ready for AI agents.** Coding agents like Claude Code, Codex and Cursor already read and write Markdown,
  BibTeX and image files well. They can draft a section, add references, or make a chart in `images/`, straight into
  your document, and you watch the changes appear in Peanut Writer. See [Writing with AI agents](./agents).

## Why a package

Because [style lives apart from content](./style-and-content), one document is several files, and loose files get
separated: a text file emailed without its `images/` folder loses its pictures. The package keeps them together, so
moving, copying, renaming or sending the document takes all of it.

## Looking inside

Right-click the `.peanut` file in Finder and choose **Show Package Contents**, or use the
[same button](./documents#finding-it-in-finder) in Peanut Writer's title bar. `Name.md` opens in any text editor or
Markdown app ([how it reads there](../reference/markdown-flavor#in-other-markdown-apps)), and the rest are ordinary
files. Anywhere that doesn't know about packages (Terminal, Windows, Linux, cloud storage) a `.peanut` is simply a
folder, so your writing is never locked in.

Peanut Writer also opens a plain `.md` file outside a package; its pictures, references, settings and template then sit
beside it.
