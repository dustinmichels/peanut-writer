# Architecture

Peanut Writer is one native macOS program, `pw`, written in Rust. The window is drawn by
[GPUI](https://gpui.rs) on the GPU, and [Typst](https://typst.app) runs inside the program as a library. There is no
web view, no JavaScript, and no Typst command running beside it. The one outside program is oxfmt, which
[Auto format](../guide/settings) runs on save.

It replaced the first Peanut Writer (Go and Wails, with a Vue and CodeMirror editor in a web view), archived in
`legacy/go`. Documents, templates and the Typst renderer carried over unchanged, so a document looks the same in
both.

## Crates

```text
pw (src/)            the app: windows, ribbon, dialogs, panes, files
├── editor           the writing pane
│   ├── blocks       Markdown block structure (quotes, lists, footnotes)
│   └── theme        colors and fonts
└── render           Markdown → document model → Typst pages, PDF, Word, web page
    └── blocks
```

| Crate           | Does                                                                                                                                                                                                                                                |
| --------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `crates/render` | Reads the Markdown dialect (`doc.rs`) into the document model, typesets it with Typst, and exports PDF, Word (`docx/`, written directly) and a web page (`html.rs`). Also templates, citations as text, footnotes, tables and Auto format.          |
| `crates/editor` | The writing pane: a custom GPUI element. It shapes each source line on its own, caches the result, and paints only the visible lines.                                                                                                               |
| `crates/blocks` | Finds the block structure (what belongs to a quote, a list item, a footnote) the way the original's Markdown reader did, so the editor and the pages agree.                                                                                         |
| `crates/theme`  | The roasted-peanut palette and fonts.                                                                                                                                                                                                               |
| `src/`          | The app around them: `workspace.rs` is a document window (title bar, ribbon, outline, editor, preview, status bar), with its ribbon tabs in `workspace/`. Dialogs, citations, templates, settings, backups, versions and the updater are beside it. |

## From Markdown to pages

```text
Name.md ──► render::doc ──► document model ──┬──► Typst ──► preview pages and PDF
                                             │    (peanut.typ lays out, template.typ styles, Name.bib cited)
                                             ├──► render::docx ──► Word file
                                             └──► render::html ──► web page
```

1. `render::doc` reads `Name.md`: front matter, figures, captions, numbering, cross-references, citations. The result
   is the document model, which Typst reads as `doc.json`.
2. Typst compiles `peanut.typ` (`crates/render/typst/`), which lays out the model, with the template's `template.typ`
   styling it and `style.typ` carrying Customize's fonts and colors. LaTeX math is converted by mitex. Citations and
   the reference list come from `Name.bib` through Typst's own bibliography.
3. Word and the web page are written from the same model, styled from the template's `docx` settings. Typst draws
   their equations as pictures, and `render::cite` writes their citations as text.

The document model is the one place figures, tables and equations get their numbers, which is why the preview, the
PDF and the Word file always agree. The editor numbers them too, as you type, for its labels and cross-reference
pills; `crates/render/testdata/numbering/` holds samples that both must number alike.

## Staying fast

- **One Typst world per window.** `render::Engine` keeps a Typst world alive between compiles: the renderer, fonts,
  pictures and template stay loaded, and Typst's caches reuse every part of the layout an edit didn't touch.
- **Compiling off the main thread.** The preview (`src/preview.rs`) compiles on a background thread. While a compile
  runs, only the newest edit waits; the ones in between are skipped.
- **Drawing only what changed.** Each page comes with a key: the same key means the same pixels. The preview
  rasterizes a page again only when its key or the zoom changes, and only for the pages in view and their neighbors.
- **An editor that paints the visible lines.** The editor caches each line's shaped text and paints what's on screen,
  so a long document types as quickly as a short one.
- **Counting later.** Word counts run in the background after a short pause in typing.

Each page also carries invisible marks giving the source line drawn at each height. They keep the editor and
preview scrolled together, and put the cursor where you click a page.

## Files and folders

| Where                                               | What                                                              |
| --------------------------------------------------- | ----------------------------------------------------------------- |
| `Name.peanut/`                                      | The document; see [The .peanut format](../guide/peanut-format)    |
| `~/Library/Application Support/Peanut Writer GPUI/` | `settings.json`, recent documents (`state.json`) and `templates/` |
| `~/Library/Caches/Peanut Writer GPUI/previews/`     | The Design gallery's template pictures                            |

The window watches the open `Name.md` and `Name.bib` and reloads them when another program (an AI agent, a text
editor) changes them, asking first if you have unsaved changes. Files are written whole or not at all
(`src/atomicfile.rs`), so a crash never leaves half a document.

## Template previews

The Design gallery shows each template's first page of a sample document (`crates/render/samples/<id>.md`, else its
base template's, else Classic's). Each is a PNG in the cache folder above, named by a hash of the template's id and of
everything that drew it: the template's source and style, the sample, and the app's own binary, which holds Typst and
the renderer. Edit a template or install a new version and its picture is drawn again on the gallery's next opening.
Delete the folder to redraw them all, for example after installing a font a template uses.
