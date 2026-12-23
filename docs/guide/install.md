# Install

Peanut Writer needs macOS 13 (Ventura) or later, on Apple Silicon or Intel.

## Download

1. Download [**Peanut-Writer.dmg**](https://github.com/dustinmichels/peanut-writer/releases/latest/download/Peanut-Writer.dmg).
2. Open it and drag **Peanut Writer** to **Applications**.

Older versions are on the [releases page](https://github.com/dustinmichels/peanut-writer/releases).

## Homebrew

Peanut Writer is in the [`dustinmichels/tap`](https://github.com/dustinmichels/homebrew-tap) tap. With
[Homebrew](https://brew.sh), one command adds the tap and installs the app:

```sh
brew install --cask dustinmichels/tap/peanut-writer
```

To remove it, `brew uninstall --cask peanut-writer`; add `--zap` to delete your settings and templates too.

## The `pw` command

Homebrew installs a `pw` command. With the disk image, add it from the command palette: **Install ‘pw’ Command in
PATH** links `/usr/local/bin/pw` to the app (macOS may ask for your password), and **Uninstall ‘pw’ Command** removes
it. Then, in Terminal:

- `pw Essay.peanut` or `pw notes.md` opens a document.
- `pw .` (or any folder) lists the folder's documents to open, or creates a new one there: type its name and press ⌘↩.
- `pbpaste | pw` (or any command piped into `pw`) starts a new untitled document with that text.
- `pw --convert notes.md` makes `notes.peanut` beside it, bringing along its pictures, `.bib` and settings. `notes.md`
  stays as it was.

## Updates

Peanut Writer checks for a new version when it opens and daily after, and stays quiet unless there is one (**Peanut
Writer → Check for Updates…** checks now). **Update** downloads it and **Restart & Apply** installs it; your documents
aren't touched. A copy run straight from the disk image offers to **Download** the new disk image instead.

The app updates itself, so `brew upgrade` leaves it alone.
