# Development

Peanut Writer is a Rust app built on [GPUI](https://gpui.rs), the GPU-accelerated UI framework of the Zed editor, with
[Typst](https://typst.app) compiled into it for typesetting. How the pieces fit is in [Architecture](./architecture).
Tools are pinned with [mise](https://mise.jdx.dev).

```sh
mise install          # Rust, oxfmt, Bun (for this site)
mise run dev          # cargo run: the app, debug build
mise run build        # target/release/pw
mise run install      # puts `pw` in ~/.cargo/bin; `mise run uninstall` removes it
mise run install-app  # /Applications/Peanut Writer.app, replacing an installed one
mise run dmg          # target/release/bundle/Peanut-Writer.dmg
mise run test         # cargo test --workspace
mise run check        # clippy, warnings as errors
mise run fmt          # cargo fmt
mise run docs         # this site, with hot reload
mise run docs:build   # this site, built into docs/.vitepress/dist
```

`mise run bundle` builds `target/release/bundle/Peanut Writer.app` for this Mac (`-- --universal` for arm64 and
x86_64): the `pw` binary, the oxfmt binary that Auto format runs, `packaging/Info.plist` (macOS 13 or later, the
`.peanut` and `.md` document types), the icon, and `Contents/Resources/pw` (`packaging/pw.sh`), the script the `pw`
command links to: it hands paths and piped text to the running app with `open -a`, and runs the binary directly for
`--convert`. Local builds are signed ad hoc unless `CODESIGN_IDENTITY` is set:
they run on the Mac that built them, but Gatekeeper blocks them elsewhere.

The original Go and Wails app is archived in `legacy/go`. It is no longer built, but the Peanut sprites are rendered
from its three.js model (`bun tools/peanut3d/render.ts`, into `assets/peanut3d/`).

## Screenshots

`cargo run --example screenshot --features screenshot -- out.png [actions…]` draws a window off screen, runs the named
actions (`ToggleOutline`, `NextTab`, `CommandPalette`, `Find`, `ToggleMarkdown`…), and saves it as a PNG. It uses a
temporary settings folder, so your own settings don't show. The pictures these pages use are in
`docs/public/screenshots/`.

## Releasing

```sh
mise run release          # Cargo.toml's version if it has no tag yet, else a patch bump
mise run release minor    # or major, or an exact X.Y.Z
```

`mise run release` (`packaging/release.sh`) cuts a release on a Mac, from a clean `main` that's level with
`origin/main`. Before anything is published it checks that signing, notarization and the Homebrew tap will work, and
runs the tests. Then it builds the universal app, signs and notarizes it, writes the version to `Cargo.toml`, tags
`vX.Y.Z`, publishes a GitHub release, and points the Homebrew cask at it (`packaging/update-cask.sh`, which writes
`Casks/peanut-writer.rb` in [dustinmichels/homebrew-tap](https://github.com/dustinmichels/homebrew-tap) from
`packaging/peanut-writer.rb.in`). If the cask step fails, the release is already out: rerun `mise run cask`.

| Asset               | Holds                                                                         |
| ------------------- | ----------------------------------------------------------------------------- |
| `Peanut-Writer.dmg` | `Peanut Writer.app`, universal (arm64 + x86_64): to install, and to update to |
| `Peanut-Writer.zip` | The same app alone, which installs of the original Go app update from         |
| `checksums.txt`     | SHA-256 of both, which both updaters check                                    |

The updater (`src/updater.rs`) checks the latest release at launch, daily, and on **Peanut Writer → Check for
Updates…**. **Update** downloads the disk image, checks it against `checksums.txt`, and copies the app out beside the
running one; **Restart & Apply** swaps it in. Keep those asset names and the `vX.Y.Z` tags.

Once per Mac, set up signing:

1. A **Developer ID Application** certificate in the Keychain (developer.apple.com → Certificates, or Xcode → Settings
   → Accounts → Manage Certificates). `security find-identity -v -p codesigning` lists it.
2. A notarytool profile: a Keychain entry holding your Apple ID, an
   [app-specific password](https://support.apple.com/102654) and your team ID, saved under a name of your choosing.
   The scripts use `peanut-writer`:

   ```sh
   xcrun notarytool store-credentials peanut-writer --apple-id <apple id> --team-id LLM5F36KYW
   ```

`CODESIGN_IDENTITY` and `NOTARY_PROFILE` override either (or set `APPLE_ID`, `APPLE_TEAM_ID` and
`APPLE_APP_PASSWORD` instead of a profile).

## Tests

`mise run test` runs every crate's tests. The ones that guard the document format:

- `crates/render/src/doc.rs`: the Markdown dialect, numbering and front matter.
- `crates/render/testdata/numbering/`: sample documents with the numbers they must get, shared with the original app.
- `crates/render/src/lib.rs`: the welcome guide (`crates/render/tests/fixtures/`) typeset and exported as a web page,
  citations, and every built-in template compiled.
- `crates/render/src/docx/tests.rs`: the Word file's styles, fields and pictures.
