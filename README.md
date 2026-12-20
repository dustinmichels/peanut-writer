# Peanut Writer (GPUI)

A native rewrite of [Peanut Writer](https://github.com/dustinmichels/peanut-writer) in Rust on
[GPUI](https://gpui.rs), Zed's GPU-accelerated UI framework. Same look, same documents, same Typst templates. There's no
web view and no `typst` subprocess: the editor is a custom GPUI text element, and Typst is compiled in-process with
its incremental caches kept warm between keystrokes.

```sh
mise install        # rust
mise run dev        # cargo run
mise run build      # target/release/pw
mise run install    # puts `pw` in ~/.cargo/bin (on PATH); `mise run uninstall` removes it
mise run test       # cargo test --workspace
mise run check      # clippy, warnings as errors
cargo run --example screenshot --features screenshot -- out.png [ToggleOutline|NextTab|CommandPalette|Find|ToggleMarkdown…]
```

`pw file.md` opens a document; with no arguments the welcome guide opens.

## Layout

- `crates/render`: Markdown → the original's document model (`doc.json`) → Typst, in-process. It uses the original's
  `peanut.typ`, `style.typ`, mitex and all 23 built-in templates unchanged. It produces pages with scroll-sync marks
  and content hashes, rasterizes them (typst-render) and exports PDF. The numbering samples in `testdata/numbering`
  are the original's.
- `crates/editor`: the writing pane. It's a GPUI element that shapes each source line separately, caches the result,
  and paints only the visible lines. Markdown marks are hidden except on the cursor's line, and the front matter is
  drawn as the properties card. Pictures are drawn inline.
- `crates/theme`: the roasted-peanut palette.
- `src/`: the window: title bar, ribbon, outline, preview, find bar, command palette, status bar, menus.

## Speed

- **Typing:** a keystroke re-shapes only the edited line. A 6,000-line document paints in under 1 ms per frame.
- **Typesetting:** the welcome guide compiles in about 270 ms the first time and about 10 ms after a one-character edit.
- **Preview:** a page is re-rasterized only when its content hash changes. Compiles run back to back on a background
  thread, and only the newest edit waits its turn, so there's no debounce delay.

## Not ported yet

These parts of the original aren't in this version:

- **Export:** Word (.docx) and web page (.html) export. Sync Files writes only the PDF to `peanOUT/`.
- **Citations:** the citation manager, Zotero, BibTeX/RIS import and DOI lookup. Citations do resolve against a
  `Name.bib` beside the document (edit it with another app).
- **Documents and templates:** backups, named versions, Browse Recent Documents, the Start dialog, `.peanut`
  packages, and auto-format on save (oxfmt). File → Open Recent works.
- **Templates:** Template Studio, the Customize pane, user templates and the template gallery's page previews. The
  Design tab lists the built-ins by name.
- **Settings:** the Settings dialog, dark mode and the auto-updater.
- **Ribbon tabs:** Figures & Tables, Citations & Footnotes, Versions and Cleanup. Insert covers pictures, tables,
  equations, footnotes, links and dividers.
- **Editor widgets:** the table, equation and properties widgets show as styled Markdown, and callouts look like
  quotes. Cross-reference pills show `@fig:x` rather than "Figure 1". Also missing:
  - cross-reference and citation autocompletion
  - spell check
  - the confirmation before ⌘⌫ deletes a code block or quote (undo brings it back)
- **Mascot and decoration:** the walking three.js Peanut, the kraft-paper grain texture and the idle animation of the
  title bar logo.
- **Scroll sync:** it's always on and can't be unlinked.
- **Files:** opening a file from Finder ("Open With"). Files given on the command line and in File → Open work.
