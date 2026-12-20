# Demo videos

Two tours of the app, each recorded by a script. They write here, gitignored; `-- <name>` names the files `<name>`
instead, so a new take doesn't replace an earlier one.

| Task                    | Script                          | Writes                                                        |
| ----------------------- | ------------------------------- | ------------------------------------------------------------- |
| `mise run docs:demo`    | `docs/scripts/demo-video-v2.ts` | `peanut-writer-demo-v2.mp4` (the overview, about 4 min)       |
| `mise run docs:demo:v1` | `docs/scripts/demo-video-v1.ts` | `peanut-writer-demo.mp4` (the first video, the basics, 3 min) |

Each video is 1920×1080, 30 fps, H.264 + AAC, with its music on its own beside it as `<name>-soundtrack.wav` (48 kHz
stereo, original and royalty-free). Nothing in them is edited by hand. Re-run a task whenever the UI changes; it
takes a few minutes.

## The overview (v2)

Before recording, the app's home folder gets `Peanut Field Guide`, already written: a title block, four sections, a
picture of a peanut field (an SVG drawn by the script) and a table. Its backups go back three days, each a few
paragraphs shorter, so Word Stats has a history to chart.

A title card, then numbered captions, then the end card:

1. **Type on the left, see the page on the right**: a new section typed at the end, then a zoom into the preview.
2. **Already in a spreadsheet? Paste it**: Insert → Paste Table, a stand-in spreadsheet window whose cells are
   selected, ⌘C, ⌘V into the dialog, and a caption.
3. **Cross-references keep up**: type `@`, narrowed to the new table.
4. **Write math in LaTeX**: Insert → Equation, with its live drawing and a reference name.
5. **Type / to insert anything**: the `/` menu narrowed to `tip`, a callout typed out and given a title.
6. **Frame a figure and wrap text around it**: Edit figure, right, Wrap text around it, a Shadow border; a zoom into
   the preview.
7. **Focus on one section**: the outline's Focus pill, ⇧⌘] twice, the section's word count in the status bar.
8. **Pick a look**: Design → See More, Academic and Report, then the Illustrated tag: Field Guide, Wayfinder,
   Bicycle and Pelagic.
9. **Make it yours in Template Studio**: two columns, a click on the first heading to inspect it, a new color.
10. **Versions and backups keep themselves**: New Version, named “Ready for review”, then the backup cards.
11. **Watch your document grow**: Word Stats' sections, history and word cloud.
12. **It's plain Markdown underneath**: View → Markdown on and off.
13. **Export to PDF, Word or a web page**: the Export menu and Sync files.
14. **Easy on the eyes after dark**: Appearance: Dark from the command palette.
15. **Peanut, your writing buddy**: a click for “You can do it!”, then Peanut: Controller and Jump for joy, zoomed
    in on him.

## The basics (v1)

Before recording, the app's home folder gets a saved, empty document, `Peanut Field Guide`, with three backups from
earlier in the day and a place on the recent list, so versions and backups have something to show. It's opened behind
the title card, so the tour starts from a blank page. Saving fills in a title, author and date a document lacks; until
the header step, the tour hands the editor back what it saved (a Playwright route on `DocService.Save`), so no title
shows before it's added.

A title card, then numbered captions, then the end card:

1. **Type on the left, see the page on the right**: a heading and a paragraph typed out, then a zoom into the preview.
2. **Click Peanut for a pep talk**: Peanut is clicked once, zoomed in so “You can do it!” can be read.
3. **Insert a table**: Insert → Table, the grid picker, two header cells typed into the table dialog...
4. **Already in a spreadsheet? Paste it**: ...then Cancel, Insert → Paste Table, and a stand-in spreadsheet window
   slides in; its cells are selected, ⌘C, ⌘V into the dialog, Continue, a caption, and it becomes Table 1.
5. **Cross-references keep up**: type `@`, pick the table from the suggestions.
6. **Write math in LaTeX**: Insert → Equation, with its live drawing and a reference name.
7. **Add a title, author and abstract**: Edit header, then a zoom into the title block.
8. **Find any command in the palette**: Lorem Ipsum fills the document with figures and tables.
9. **Pick a look on the Design tab**: Academic, Report, Elegant, Peanut, back to Classic.
10. **Name a version**: Versions → New Version, named “First full draft”, saved with Word and PDF copies.
11. **Backups keep themselves**: the backup cards, then All Versions lists named versions and backups.
12. **It's plain Markdown underneath**: View → Markdown on and off.
13. **Export to PDF, Word or a web page**: the Export menu and Sync files.

Both end cards have the Homebrew command and the docs URL.

## How it's made

```mermaid
flowchart LR
  A[peanut-writer-server] --> B[WebKit via Playwright]
  B -->|timestamped JPEG screenshots| C[frames/ + frames.txt]
  D[demo-music.ts] -->|sized to the recording| E[soundtrack.wav]
  C --> F[ffmpeg]
  E --> F
  F --> G[name.mp4]
```

### Recording: `docs/scripts/demo-kit.ts`

- **The app** runs in Wails server mode (`bin/peanut-writer-server`, built by the task) with a fresh, empty home folder,
  started by `docs/scripts/app.ts`, which the screenshot script shares. It's driven in headless WebKit, the engine the
  macOS app renders with.
- **The window** is 1536×864 CSS pixels at 1.25× scale, which is exactly 1920×1080, close to the app's default window.
- **The overlay** is injected into the page, outside `#app`: a drawn cursor that glides to each target (CSS transitions)
  with a ripple on clicks, the caption pill, keycaps for shortcuts pressed off screen, the stand-in spreadsheet window,
  and the title and end cards. Zooms are a CSS transform on `#app`, so the overlay stays put while the app eases in and
  out. Because it's all in the page, it's in every frame; there is no compositing afterwards.
- **Human pacing**: text is typed a character at a time with random gaps, longer after spaces, punctuation and new
  lines. After each new line the editor scrolls so the cursor stays clear of the caption.
- **Frames** are screenshots taken in a loop alongside the actions (about 30 per second), each with the time it was
  taken. `frames.txt` gives each frame its real duration for ffmpeg's concat demuxer, so the video plays back in real
  time even though the frame rate wobbles. Playwright's own video recorder was too soft and its screencast only gives
  CSS-pixel frames, so screenshots it is.
- **Encoding**: `fps=30`, `libx264 -preset slow -crf 18 -tune animation`, AAC 192k, `+faststart`. The frames are deleted
  afterwards.

A tour is a script that calls `record(name, prepare, perform)` from the kit: `prepare` writes the document (and its
backups, with the kit's `backup`) into the throwaway home folder, and `perform` plays the tour. To change one, edit its
`perform`. The helpers on `Demo` are `caption`, `click`, `point`, `type`, `zoom`, `card`, `keys`, `sheet`,
`selectCells` and `wait`. Hovered buttons lose their `title` to the app's tooltip (it moves to `data-tip`), so find
buttons by either.

Limits of server mode: native menus and keyboard shortcuts handled by them (⌘/, ⇧⌘P) don't exist, so the tour uses
the ribbon and toolbar buttons instead. Export and Create New open native save dialogs, so the tour only shows the
Export menu and opens a document saved beforehand. There's no real clipboard either: the spreadsheet is drawn in the
overlay and its cells are typed into Paste Table as one insertion, under a ⌘V keycap. Opening a version or backup asks
in a native dialog, so the tour only points at them.

### Soundtrack: `docs/scripts/demo-music.ts`

`bun docs/scripts/demo-music.ts <seconds> <out.wav>` synthesizes the music from scratch, with no samples or
dependencies:

- **Style**: a mellow lo-fi groove in F, around 92 BPM, with swung eighths.
- **Chords**: Fmaj9 · Dm9 · B♭maj9 · C11, repeating every four bars.
- **Instruments**: an FM electric piano (sine carrier with a decaying 1:1 modulator and a high "tine" for the attack),
  a soft additive pad, a round sine bass with a passing note into each chord, a kick with a pitch sweep, a noise-burst
  brush snare and hats, and a marimba-like bell for the melody.
- **Arrangement**: piano and pad alone under the title card, then hats and bass, then the full kit. The bell melody
  plays in alternate phrases and answers itself on the way out. The video ends on a held Fmaj9.
- **Fitting the video**: the tempo is nudged so that whole four-bar phrases fill the recording, leaving five seconds for
  the last chord to ring.
- **Mix**: kick sidechain ducking on the piano and pad, a Freeverb reverb send, a gentle low-pass, tanh soft clip,
  fades, normalized to −1 dBFS peak. That comes out at about −15 LUFS, a normal level for web video.

Timing jitter uses a seeded random generator, so the same length always gives the same music.

## Tools

- Playwright (WebKit), from `docs/package.json`
- Bun, for both scripts
- ffmpeg (`brew install ffmpeg`)

The ArtCraft apps were looked at and not used. SoundCraft's control server has an undocumented protocol, and FilmCraft
and EffectCraft have no headless render. A script keeps the video reproducible from the repo alone.
