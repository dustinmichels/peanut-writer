# PW for macOS

A native rewrite of [Peanut Writer](https://github.com/dustinmichels/peanut-writer) in Rust on
[GPUI](https://gpui.rs), Zed's GPU-accelerated UI framework. Same look, same documents, same Typst templates. There's no
web view and no `typst` subprocess: the editor is a custom GPUI text element, and Typst is compiled in-process with
its incremental caches kept warm between keystrokes.

```sh
mise install        # Rust and native oxfmt
mise run dev        # cargo run
mise run build      # target/release/pw
mise run install    # puts `pw` in ~/.cargo/bin (on PATH); `mise run uninstall` removes it
mise run install-app # installs /Applications/PW.app alongside Peanut Writer
mise run dmg         # creates target/release/bundle/PW.dmg locally
mise run test       # cargo test --workspace
mise run check      # clippy, warnings as errors
cargo run --example screenshot --features screenshot -- out.png [ToggleOutline|NextTab|CommandPalette|Find|ToggleMarkdown…]
```

Open PW from Applications, or use `open -a PW file.md`. The optional `pw` command also
opens `.md` files and `.peanut` packages. With no document, PW shows the Start dialog.

Local builds are ad hoc signed unless `CODESIGN_IDENTITY` is set. Neither local install
nor DMG creation submits anything for notarization. See [the checklist](todo.md) for release status.

## Layout

- `crates/render`: Markdown → the original's document model (`doc.json`) → Typst, in-process. It uses the original's
  `peanut.typ`, `style.typ`, mitex and all 23 built-in templates unchanged. It produces pages with scroll-sync marks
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
