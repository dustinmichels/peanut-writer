# Peanut Writer for macOS

A Markdown word processor in Rust on [GPUI](https://gpui.rs), Zed's GPU-accelerated UI framework. It replaces the
original Go + Wails app (archived in [`legacy/go`](legacy/README.md)): same look, same documents, same Typst templates. There's no
web view and no `typst` subprocess: the editor is a custom GPUI text element, and Typst is compiled in-process with
its incremental caches kept warm between keystrokes.

```sh
mise install        # Rust, native oxfmt, Bun (docs)
mise run dev        # cargo run
mise run build      # target/release/pw
mise run install    # puts `pw` in ~/.cargo/bin (on PATH); `mise run uninstall` removes it
mise run install-app # installs /Applications/Peanut Writer.app, replacing an installed one
mise run dmg         # creates target/release/bundle/Peanut-Writer.dmg locally
mise run test       # cargo test --workspace
mise run check      # clippy, warnings as errors
cargo run --example screenshot --features screenshot -- out.png [ToggleOutline|NextTab|CommandPalette|Find|ToggleMarkdown…]
```

Open Peanut Writer from Applications, or use `open -a "Peanut Writer" file.md`. The `pw` command (installed by the
Homebrew cask, the command palette's Install ‘pw’ Command in PATH, or `mise run install`) also opens `.md` files and
`.peanut` packages; `pw .` lists a folder's documents, or creates one there; `cmd | pw` starts an untitled document
with the piped text; `pw --convert notes.md` makes `notes.peanut` beside it. With no document, Peanut Writer shows the
Start dialog.

Local builds are ad hoc signed unless `CODESIGN_IDENTITY` is set. Neither local install
nor DMG creation submits anything for notarization.

## Releasing

`mise run release` (`-- minor`, `-- major` or `-- X.Y.Z` to choose the version) tests, builds a universal app signed
with the Developer ID identity in the Keychain, notarizes it, tags, publishes `Peanut-Writer.dmg`, `Peanut-Writer.zip`
and `checksums.txt` as a GitHub release, and updates the `peanut-writer` cask in `dustinmichels/homebrew-tap`. Installed
copies, including Go-era ones, offer the update. `packaging/release.sh` documents the details.

## Layout

More in [Architecture](docs/reference/architecture.md) and [Development](docs/reference/development.md).

- `crates/render`: Markdown → the original's document model (`doc.json`) → Typst, in-process. It uses the original's
  `peanut.typ`, `style.typ`, mitex and all 24 built-in templates unchanged. It produces pages with scroll-sync marks
  and content hashes, rasterizes them (typst-render) and exports PDF, Word and HTML. The numbering samples in `testdata/numbering`
  are the original's.
- `crates/editor`: the writing pane. It's a GPUI element that shapes each source line separately, caches the result,
  and paints only the visible lines. Markdown marks are hidden except on the cursor's line, and the front matter is
  drawn as the properties card. Pictures are drawn inline.
- `crates/theme`: the roasted-peanut palette.
- `src/`: the window: title bar, ribbon, outline, preview, find bar, command palette, status bar, menus.

## Responsiveness

The editor caches shaped lines. Word counts run in the background after a pause in typing.
The preview keeps the newest pending edit while Typst is busy. It rasterizes the viewport
and neighboring pages, and reuses the compiled document when zooming.
