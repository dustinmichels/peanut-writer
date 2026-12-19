package render

import (
	"bytes"
	"context"
	"fmt"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"

	"peanut-writer/internal/doc"
	"peanut-writer/internal/templates"
)

// everything uses every block and inline the renderer knows.
const everything = `---
title: Everything
subtitle: All of it
author: Ann
topic: Essay 1
date: today
header: Course 101
abstract: Short.
---
[TOC]

# One

Text with **bold**, *emph*, ~~strike~~, ==highlight==, ` + "`code`" + `, a [link](https://example.com),
a hard  
break, an inline ![x](images/p.svg) image, a note[^n] and an untyped one.[^e] See @fig:a, @tbl:b, @eq:e, @fig:noted and @fig:nope.

Math: $\frac{a}{b}$, $$\sum_{i=1}^n i$$ in a line, and $x}$ that can't be read.

$$ E = mc^2 $$ {#eq:e}

$$
\begin{aligned} a &= b \\ c &= d \end{aligned}
$$

![Caption *here*](images/p.svg){#fig:a width=30% align=right border=shadow}

![Wrapped](images/p.svg){#fig:w width=40% align=left wrap=true}

Beside it: **bold words**, ==highlight==, a [link](https://example.com), $x^2$, a note[^n], @fig:a and ` + "`code`" + `. Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor incididunt ut labore et dolore magna aliqua. Ut enim ad minim veniam, quis nostrud exercitation ullamco laboris nisi ut aliquip ex ea commodo consequat.

And on below.

![Framed](images/p.svg){border=rounded}

![Missing](images/gone.png)

![Left](images/p.svg)
![Right](images/p.svg)
![](images/gone.png)
Figure: A grid of *three* {#fig:grid columns=2 width=70% align=left wrap=true border=matted}

| A | B |
|:--|--:|
| 1 | 2 |

Table: Numbers {#tbl:b}

1. First
2. Second
   - nested

> Quoted
> text.

` + "```go\nfunc main() {}\n```" + `

---

\pagebreak

## Two[^h]

[^n]: The *note*, with a figure.

    ![In a note](images/p.svg){#fig:noted border=line}

[^h]: A heading's note.
[^e]:
`

func TestEveryTemplateRendersEverything(t *testing.T) {
	ty, err := Find()
	if err != nil {
		t.Skip(err)
	}
	dir := t.TempDir()
	svg := `<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10"><rect width="20" height="10" fill="red"/></svg>`
	if err := os.MkdirAll(filepath.Join(dir, "images"), 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(dir, "images", "p.svg"), []byte(svg), 0o644); err != nil {
		t.Fatal(err)
	}
	d := doc.Parse(everything, dir)
	ctx := context.Background()
	var all []templates.Template
	for i, tpl := range templates.List() {
		if !tpl.Builtin {
			continue
		}
		// And Template Studio's template, drawing each built-in's look as a
		// theme with its choices varied, so every choice is drawn.
		th := templates.ThemeOf(tpl)
		pick := func(opts []string) string { return opts[i%len(opts)] }
		th.Columns, th.ChapterBreak, th.HeaderRule, th.LinkUnderline = 1+i%3, i%2 == 0, i%2 == 1, i%2 == 0
		th.HeaderAlign, th.PageNumberAlign, th.TitleAlign = pick(templates.Aligns), pick(templates.Aligns), pick(templates.Aligns)
		th.TitleCase, th.BylineCase, th.PageNumbers = pick(templates.Cases), pick(templates.Cases), pick(templates.PageNumberStyles)
		th.QuoteStyle, th.TableStyle, th.CaptionLabel = pick(templates.QuoteStyles), pick(templates.TableStyles), pick(templates.CaptionLabels)
		th.HeadingNumbers, th.HeadingIcon = pick(templates.HeadingNumbers), pick(templates.HeadingIcons)
		th.TableHeaderBold, th.TableCaptionTop, th.Justify, th.TitleRule = i%2 == 0, i%2 == 1, i%2 == 1, i%2 == 0
		if i%2 == 0 {
			th.CodeFill, th.TableStripeFill, th.BulletColor, th.LinkColor, th.TableHeaderColor = "", "EEEEEE", "AA3300", "", "FFFFFF"
		}
		for l := range th.Headings {
			h := &th.Headings[l]
			h.Weight, h.Case, h.Rule, h.Align, h.Italic = pick(templates.Weights), pick(templates.Cases), pick(templates.HeadingRules), pick(templates.Aligns), (i+l)%2 == 0
		}
		c := templates.Custom{Base: tpl.ID, Theme: &th}
		if err := c.Check(); err != nil {
			t.Fatalf("%s as a theme: %v", tpl.ID, err)
		}
		themed := c.Template()
		themed.ID = tpl.ID + " as a theme"
		all = append(all, tpl, themed)
	}
	for _, tpl := range all {
		pages, _, err := ty.Preview(ctx, d, tpl)
		if err != nil {
			t.Fatalf("%s preview: %v", tpl.ID, err)
		}
		if len(pages) < 2 || !strings.HasPrefix(pages[0].SVG, "<svg") {
			t.Errorf("%s: %d pages, want a page break to make two or more", tpl.ID, len(pages))
		}
		pdf, err := ty.PDF(ctx, d, tpl)
		if err != nil {
			t.Fatalf("%s pdf: %v", tpl.ID, err)
		}
		if !bytes.HasPrefix(pdf, []byte("%PDF")) {
			t.Errorf("%s: not a PDF", tpl.ID)
		}
	}

	png, err := ty.PNG(ctx, filepath.Join(dir, "images", "p.svg"), 40)
	if err != nil {
		t.Fatal(err)
	}
	if !bytes.HasPrefix(png, []byte("\x89PNG")) {
		t.Error("PNG: not a PNG")
	}
	// Math mitex can't read gets no picture; the rest keep their places.
	ms := []doc.Math{{TeX: `\frac{a}{b}`}, {TeX: `\left( x`}, {TeX: `\frac{a}{b}`, Display: true}}
	pics, err := ty.Equations(ctx, ms, 11, "png")
	if err != nil {
		t.Fatal(err)
	}
	if len(pics) != 3 || pics[1] != nil || !bytes.HasPrefix(pics[0], []byte("\x89PNG")) || !bytes.HasPrefix(pics[2], []byte("\x89PNG")) {
		t.Fatalf("Equations: want PNG, nil, PNG; got %d pictures", len(pics))
	}
	if bytes.Equal(pics[0], pics[2]) {
		t.Error("Equations: inline and display math drawn the same")
	}
}

func TestWrapBorrowsOnlyWhenNeeded(t *testing.T) {
	ty, err := Find()
	if err != nil {
		t.Skip(err)
	}
	dir := t.TempDir()
	svg := `<svg xmlns="http://www.w3.org/2000/svg" width="160" height="140"><circle cx="80" cy="70" r="68" fill="teal"/></svg>`
	if err := os.WriteFile(filepath.Join(dir, "p.svg"), []byte(svg), 0o644); err != nil {
		t.Fatal(err)
	}
	const prose = "At low tide, the path across the bay appears again. By noon the waves will cover every trace of our footprints."
	const figure = "\n\n![The bay](p.svg){width=40% align=left wrap=true}\n\n"
	for _, tc := range []struct {
		before, after string
		borrow        bool
	}{
		{prose, "We set off.", true},
		{prose, strings.Repeat(prose+" ", 8), false},
		{strings.Repeat(prose+" ", 9), "We set off.", false}, // Only the end moves beside the figure.
	} {
		pages, _, err := ty.Preview(context.Background(), doc.Parse(tc.before+figure+tc.after, dir), templates.List()[0])
		if err != nil {
			t.Fatal(err)
		}
		marks := map[int]Mark{}
		for _, m := range pages[0].Marks {
			marks[m.Line] = m
		}
		if len(marks) != 3 || (marks[1].X > marks[3].X) != tc.borrow || marks[5].X <= marks[3].X {
			t.Errorf("unexpected paragraph positions: %v (borrow start: %v)", marks, tc.borrow)
		}
	}
}

// Front matter can switch every template's paragraphs to the other way
// (indented or spaced apart), and the switch shows.
func TestParagraphsSwitch(t *testing.T) {
	ty, err := Find()
	if err != nil {
		t.Skip(err)
	}
	text := "# One\n\nFirst paragraph, long enough to matter.\n\nSecond paragraph.\n\nThird paragraph.\n"
	d := doc.Parse(text, t.TempDir())
	ctx := context.Background()
	for _, tpl := range templates.List() {
		if !tpl.Builtin {
			continue
		}
		way := "indented"
		if tpl.Docx.FirstLineIndent > 0 {
			way = "spaced"
		}
		before, _, err := ty.Preview(ctx, d, tpl)
		if err != nil {
			t.Fatalf("%s: %v", tpl.ID, err)
		}
		after, _, err := ty.Preview(ctx, doc.Parse("---\nparagraphs: "+way+"\n---\n"+text, t.TempDir()), tpl)
		if err != nil {
			t.Fatalf("%s %s: %v", tpl.ID, way, err)
		}
		if before[0].SVG == after[0].SVG {
			t.Errorf("%s: %s paragraphs look the same as the template's", tpl.ID, way)
		}
	}
}

// A custom template's line spacing, bullets, heading icon and heading numbers
// work over every built-in template, and show.
func TestCustomLook(t *testing.T) {
	ty, err := Find()
	if err != nil {
		t.Skip(err)
	}
	d := doc.Parse("# One\n\nFirst paragraph, long enough to wrap onto a second line of the page, so its spacing shows.\n\n- a\n  - b\n\n## Two\n", t.TempDir())
	ctx := context.Background()
	for _, tpl := range templates.List() {
		if !tpl.Builtin {
			continue
		}
		before, _, err := ty.Preview(ctx, d, tpl)
		if err != nil {
			t.Fatalf("%s: %v", tpl.ID, err)
		}
		looks := []templates.Style{{LineSpacing: 2}, {Bullet: "★"}, {HeadingIcon: "peanut"}, {HeadingIcon: "❧"}, {HeadingNumbers: "I.A.1"}}
		if tpl.ID == "peanut" { // None drops the peanut's own icon; the footer's goes too
			looks = append(looks, templates.Style{HeadingIcon: "none"}, templates.Style{Footer: "page"}, templates.Style{Footer: "none"})
		}
		for _, st := range looks {
			after, _, err := ty.Preview(ctx, d, templates.Custom{Base: tpl.ID, Style: st}.Template())
			if err != nil {
				t.Fatalf("%s %+v: %v", tpl.ID, st, err)
			}
			if before[0].SVG == after[0].SVG {
				t.Errorf("%s %+v: looks the same as the template", tpl.ID, st)
			}
		}
	}
}

// Template Studio's columns work in every template that draws itself, read
// by its Typst or laid out around its body.
func TestStudioColumns(t *testing.T) {
	ty, err := Find()
	if err != nil {
		t.Skip(err)
	}
	d := doc.Parse("---\ntitle: Title\n---\n"+strings.Repeat("A paragraph long enough to wrap across a line or two of the page. ", 40), t.TempDir())
	ctx := context.Background()
	for _, tpl := range templates.List() {
		if !tpl.Builtin || tpl.Studio == nil {
			continue
		}
		var svgs []string
		for _, n := range []int{1, 2} {
			th := templates.ThemeOf(tpl)
			th.Columns = n
			pages, _, err := ty.Preview(ctx, d, templates.Custom{Base: tpl.ID, Theme: &th}.Template())
			if err != nil {
				t.Fatalf("%s, %d columns: %v", tpl.ID, n, err)
			}
			svgs = append(svgs, pages[0].SVG)
		}
		if svgs[0] == svgs[1] {
			t.Errorf("%s: two columns look the same as one", tpl.ID)
		}
	}
}

// A custom footer is set with the template's page, not after its title,
// where it would push the body onto a new page.
func TestCustomFooterKeepsPages(t *testing.T) {
	ty, err := Find()
	if err != nil {
		t.Skip(err)
	}
	d := doc.Parse("---\ntitle: T\nauthor: A\n---\n\nText.\n", t.TempDir())
	ctx := context.Background()
	for _, tpl := range templates.List() {
		if !tpl.Builtin {
			continue
		}
		before, _, err := ty.Preview(ctx, d, tpl)
		if err != nil {
			t.Fatalf("%s: %v", tpl.ID, err)
		}
		for _, footer := range []string{"page", "none"} {
			after, _, err := ty.Preview(ctx, d, templates.Custom{Base: tpl.ID, Style: templates.Style{Footer: footer}}.Template())
			if err != nil {
				t.Fatalf("%s %s: %v", tpl.ID, footer, err)
			}
			if len(after) != len(before) {
				t.Errorf("%s footer %s: %d pages, the template has %d", tpl.ID, footer, len(after), len(before))
			}
		}
	}
}

// Math mitex can't read shows as LaTeX, with a warning naming it, rather
// than stopping the preview or PDF; the rest of the math is still drawn,
// and a reference to the unreadable equation still has its number.
func TestUnreadableMathFallsBack(t *testing.T) {
	ty, err := Find()
	if err != nil {
		t.Skip(err)
	}
	bad1, bad2 := `\text{a $ b}`, `\left( x`
	d := doc.Parse("See @eq:a and $x^2$ and $"+bad2+"$.\n\n$$ "+bad1+" $$ {#eq:a}\n\n$$ \\frac{1}{2} $$\n", "")
	pages, warnings, err := ty.Preview(context.Background(), d, templates.List()[0])
	if err != nil {
		t.Fatal(err)
	}
	var unreadable []string
	for _, w := range warnings {
		if strings.HasPrefix(w, "math can't be read") {
			unreadable = append(unreadable, w)
		}
	}
	if len(pages) == 0 || len(unreadable) != 2 || !strings.HasSuffix(unreadable[0], bad2) || !strings.HasSuffix(unreadable[1], bad1) {
		t.Fatalf("%d pages, warnings %q", len(pages), warnings)
	}
	if _, err := ty.PDF(context.Background(), d, templates.List()[0]); err != nil {
		t.Errorf("PDF: %v", err)
	}
}

// Half-typed Markdown (`#` or `$$` just typed, a link or code block begun)
// has empty headings, math, links and code in doc.json; the preview must
// still render.
func TestHalfTypedRenders(t *testing.T) {
	ty, err := Find()
	if err != nil {
		t.Skip(err)
	}
	for _, src := range []string{"#", "## ", "- #", "> #", ">", "$$", "$$\n$$ {#eq:a}", "a $$$$ b", "[]()", "[a]()", "[](https://a.b)", "```\n```"} {
		d := doc.Parse(src, t.TempDir())
		if _, _, err := ty.Preview(context.Background(), d, templates.List()[0]); err != nil {
			t.Errorf("%q: %v", src, err)
		}
	}
}

// A page the editor already has keeps its key when lines are added above
// it, so it isn't drawn again; only its marks, which hold the source lines
// and are taken out of the SVG, move.
func TestPageKeyIgnoresLinesAbove(t *testing.T) {
	ty, err := Find()
	if err != nil {
		t.Skip(err)
	}
	preview := func(src string) []Page {
		pages, _, err := ty.Preview(context.Background(), doc.Parse(src, t.TempDir()), templates.List()[0])
		if err != nil || len(pages) != 2 {
			t.Fatalf("%d pages, %v", len(pages), err)
		}
		return pages
	}
	rest := "\\pagebreak\n\n# Two\n\nMore.\n"
	a := preview("# One\n\nText.\n\n" + rest)
	b := preview("# One\n\nText.\n\nAdded.\n\n" + rest)
	if a[0].Key == b[0].Key || a[1].Key != b[1].Key {
		t.Errorf("keys %q, %q; want only the first page's changed", a[0].Key, a[1].Key)
	}
	if strings.Contains(a[1].SVG, "peanut:") {
		t.Error("marks left in the SVG")
	}
	ma, mb := a[1].Marks, b[1].Marks
	if len(ma) == 0 || ma[0].Line != 7 || len(mb) == 0 || mb[0].Line != 9 {
		t.Fatalf("marks %v and %v; want the heading's, at lines 7 and 9", ma, mb)
	}
	if m := ma[0]; m.X <= 0 || m.X > a[1].Width/2 || m.Y <= 0 || m.Y > a[1].Height/2 {
		t.Errorf("heading mark at (%g, %g); want it in the page's top left", m.X, m.Y)
	}
}

func TestStudioRegions(t *testing.T) {
	ty, err := Find()
	if err != nil {
		t.Skip(err)
	}
	th := templates.ThemeOf(templates.List()[0])
	th.PageNumbers = "page"
	tpl := templates.Custom{Base: templates.List()[0].ID, Theme: &th}.Template()
	src := "---\ntitle: Title\nsubtitle: Subtitle\nauthor: Author\nheader: Header\n---\n\n[TOC]\n\n# Heading\n\nBody with `code` and [web](https://example.com) and a note[^n].\n\n- Item\n\n> Quoted text\n\n```go\nvar x = 1\n```\n\n![Caption](missing.png)\n\n| A | B |\n|---|---|\n" + strings.Repeat("| 1 | 2 |\n", 65) + "\nTable: Table caption\n\n$$ x = 1 $$\n\n[^n]: Footnote text.\n\n" + strings.Repeat("Long paragraph continues across pages. ", 240)
	d := doc.Parse(src, t.TempDir())
	pages, _, err := ty.Preview(context.Background(), d, tpl)
	if err != nil {
		t.Fatal(err)
	}
	kinds := map[string]bool{}
	bodyPages, tablePages := 0, 0
	for _, p := range pages {
		bodyHere, tableHere := false, false
		for _, r := range p.Regions {
			kinds[r.Kind] = true
			bodyHere = bodyHere || r.Kind == "text"
			tableHere = tableHere || r.Kind == "table"
			if r.W <= 0 || r.H <= 0 || r.X < 0 || r.Y < 0 || r.X+r.W > p.Width+0.1 || r.Y+r.H > p.Height+0.1 {
				t.Errorf("region outside page: %+v (%g x %g)", r, p.Width, p.Height)
			}
			if r.Kind == "heading" && r.Level != 1 {
				t.Errorf("heading level: %+v", r)
			}
		}
		if bodyHere {
			bodyPages++
		}
		if tableHere {
			tablePages++
		}
		if strings.Contains(p.SVG, regionHref) {
			t.Error("style metadata remains in SVG")
		}
	}
	for _, kind := range []string{"text", "heading", "title", "subtitle", "byline", "header", "footer", "list", "quote", "link", "code", "table", "caption", "footnote", "figure", "equation", "toc"} {
		if !kinds[kind] {
			t.Errorf("missing %s regions; got %v", kind, kinds)
		}
	}
	if bodyPages < 2 {
		t.Errorf("multipage paragraph has fragments on only %d pages", bodyPages)
	}
	if tablePages < 2 {
		t.Errorf("multipage table has fragments on only %d pages", tablePages)
	}

	// Removing annotations must not change any ink, layout, or scroll marks.
	dir, _, err := ty.workspace(d, tpl, unreadable{})
	if err != nil {
		t.Fatal(err)
	}
	defer os.RemoveAll(dir)
	templatePath := filepath.Join(dir, "template.typ")
	studio, err := os.ReadFile(templatePath)
	if err != nil {
		t.Fatal(err)
	}
	unannotated := bytes.Replace(studio, []byte(`#import "peanut.typ": region`), []byte(`#let region(kind, body, level: 0, line: 0) = body`), 1)
	if err := os.WriteFile(templatePath, unannotated, 0o600); err != nil {
		t.Fatal(err)
	}
	stylePath := filepath.Join(dir, "style.json")
	style, err := os.ReadFile(stylePath)
	if err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(stylePath, bytes.Replace(style, []byte(`"inspector":true`), []byte(`"inspector":false`), 1), 0o600); err != nil {
		t.Fatal(err)
	}
	if _, err := ty.compile(context.Background(), dir, "main.typ", "plain-{0p}.svg", "--input", "peanut-preview=1"); err != nil {
		t.Fatal(err)
	}
	paths, err := filepath.Glob(filepath.Join(dir, "plain-*.svg"))
	if err != nil || len(paths) != len(pages) {
		t.Fatalf("unannotated pages: %d, want %d: %v", len(paths), len(pages), err)
	}
	for i, path := range paths {
		b, err := os.ReadFile(path)
		if err != nil {
			t.Fatal(err)
		}
		plain := readPage(string(b))
		if !slices.Equal(plain.Marks, pages[i].Marks) {
			t.Errorf("annotations changed scroll marks on page %d", i+1)
		}
		if plain.Key != pages[i].Key {
			t.Errorf("annotations changed visible SVG on page %d", i+1)
		}
	}
	// The export path does not emit preview-only regions.
	if err := os.WriteFile(templatePath, studio, 0o600); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(stylePath, style, 0o600); err != nil {
		t.Fatal(err)
	}
	if _, err := ty.compile(context.Background(), dir, "main.typ", "export-{0p}.svg"); err != nil {
		t.Fatal(err)
	}
	exported, err := os.ReadFile(filepath.Join(dir, "export-1.svg"))
	if err != nil {
		t.Fatal(err)
	}
	if strings.Contains(string(exported), "peanut") {
		t.Error("preview metadata leaked into export")
	}
}

func TestRegionMetadata(t *testing.T) {
	wrap := func(href, rect string) string {
		return `<svg viewBox="0 0 100 100"><g transform="translate(10 20) scale(2 3)"><a href="` + href + `" transform="translate(1 2)">` + rect + `</a></g><path d="M0 0"/></svg>`
	}
	rect := `<rect x="2" y="3" width="4" height="5"/>`
	a := readPage(wrap("peanut-region:heading:2:10", rect))
	b := readPage(wrap("peanut-region:heading:2:99", rect))
	want := Region{Kind: "heading", Level: 2, Line: 10, X: 16, Y: 35, W: 8, H: 15}
	if len(a.Regions) != 1 || a.Regions[0] != want {
		t.Fatalf("regions %v, want %v", a.Regions, want)
	}
	if a.Key != b.Key || strings.Contains(a.SVG, "peanut-region") || b.Regions[0].Line != 99 {
		t.Error("source-only region changes invalidate SVG cache or leak metadata")
	}
	reflected := readPage(`<svg><g transform="matrix(0 -1 -1 0 80 90)"><a href="peanut-region:figure:0:3">` + rect + `</a></g></svg>`)
	if got := reflected.Regions[0]; got.X != 72 || got.Y != 84 || got.W != 5 || got.H != 4 {
		t.Errorf("transformed region: %+v", got)
	}
	for _, href := range []string{"peanut-region:unknown:0:1", "peanut-region:text:0:-1", "peanut-region:heading:no:1", "peanut-region:text:0"} {
		p := readPage(wrap(href, rect))
		if len(p.Regions) != 0 || strings.Contains(p.SVG, "peanut-region") {
			t.Errorf("invalid metadata not discarded: %q", href)
		}
	}
	web := `<a href="https://example.com"><rect width="12" height="8"/></a>`
	p := readPage(strings.Replace(wrap("peanut-region:text:0:1", rect), "</svg>", web+"</svg>", 1))
	if !strings.Contains(p.SVG, web) || len(p.Regions) != 2 || p.Regions[1].Kind != "link" {
		t.Error("real hyperlink lost its action or link-style hit region")
	}
}

// Each entry of a table of contents in the preview links to its heading's
// source line, down to the depth asked for, and the links are out of the SVG.
func TestTOCLinks(t *testing.T) {
	ty, err := Find()
	if err != nil {
		t.Skip(err)
	}
	src := "[TOC]{depth=2}\n\n# One\n\n## Two\n\n### Three\n"
	pages, _, err := ty.Preview(context.Background(), doc.Parse(src, t.TempDir()), templates.List()[0])
	if err != nil {
		t.Fatal(err)
	}
	var lines []int
	for _, l := range pages[0].Links {
		if l.W <= 0 || l.H <= 0 {
			t.Errorf("link %+v has no size", l)
		}
		lines = append(lines, l.Line)
	}
	if !slices.Equal(lines, []int{3, 5}) {
		t.Errorf("links to lines %v; want [3 5]", lines)
	}
	if strings.Contains(pages[0].SVG, "peanut-goto:") {
		t.Error("links left in the SVG")
	}
}

// A page break where Typst can't break pages (in a quote, a list item or a
// note), ours or a template's before chapters, is left out instead of
// stopping the whole document. One at the top level still breaks.
func TestPageBreaksInContainers(t *testing.T) {
	ty, err := Find()
	if err != nil {
		t.Skip(err)
	}
	src := "# One\n\n\\pagebreak\n\n> # Quoted\n>\n> \\pagebreak\n\n- # Listed\n\n  \\pagebreak\n\nText[^1]\n\n[^1]: Note.\n\n    \\pagebreak\n"
	d := doc.Parse(src, t.TempDir())
	for _, tpl := range templates.List() {
		pages, _, err := ty.Preview(context.Background(), d, tpl)
		if err != nil {
			t.Errorf("%s: %v", tpl.ID, err)
		} else if len(pages) < 2 {
			t.Errorf("%s: %d pages, want the top-level break", tpl.ID, len(pages))
		}
	}
}

// Quotes, lists, notes marking notes and styled text nested deeper than
// Typst can read or evaluate (about 20 levels) are flattened, keeping their
// text, rather than stopping the whole preview.
func TestDeepNestingRenders(t *testing.T) {
	ty, err := Find()
	if err != nil {
		t.Skip(err)
	}
	var list, notes strings.Builder
	notes.WriteString("Text[^0]\n\n")
	for i := range 100 {
		list.WriteString(strings.Repeat("  ", i) + "- item\n")
		fmt.Fprintf(&notes, "[^%d]: Note %d[^%d]\n\n", i, i, i+1)
	}
	list.WriteString(strings.Repeat("  ", 100) + "- deep text\n")
	notes.WriteString("[^100]: deep text\n")
	for name, src := range map[string]string{
		"quotes":      strings.Repeat("> ", 100) + "deep text",
		"loose lists": strings.ReplaceAll(list.String(), "\n", "\n\n"),
		"tight lists": list.String(),
		"mixed":       strings.Repeat("> 1. ", 50) + "deep text",
		"notes":       notes.String(),
		"styled":      strings.Repeat("*a **b ", 30) + "deep text" + strings.Repeat("** b* a", 30),
	} {
		d := doc.Parse(src, "")
		if data, _, err := docJSON(d, unreadable{}); err != nil || !bytes.Contains(data, []byte(`deep text"`)) {
			t.Errorf("%s: deepest text lost (%v)", name, err)
		}
		if _, _, err := ty.Preview(context.Background(), d, templates.List()[0]); err != nil {
			t.Errorf("%s: %v", name, err)
		}
	}
}

// A word too wide for the line breaks where it must instead of running off
// the page: one of 30 000 letters fills pages rather than one line.
func TestOverlongWordsBreak(t *testing.T) {
	ty, err := Find()
	if err != nil {
		t.Skip(err)
	}
	d := doc.Parse("Before "+strings.Repeat("Supercalifragilistic", 1500)+" after.", "")
	pages, _, err := ty.Preview(context.Background(), d, templates.List()[0])
	if err != nil {
		t.Fatal(err)
	}
	if len(pages) < 3 {
		t.Errorf("%d pages; want the word broken over several", len(pages))
	}
}

// An image Typst can't read (a HEIC photo, a damaged file) shows as a
// missing picture, with a warning naming it, rather than stopping the
// preview or PDF; the document's other images are still drawn.
func TestUnreadableImageFallsBack(t *testing.T) {
	ty, err := Find()
	if err != nil {
		t.Skip(err)
	}
	dir := t.TempDir()
	svg := `<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10"/>`
	for name, b := range map[string]string{"ok.svg": svg, "photo.heic": "ftypheic", "broken.png": "not a png", "broken.svg": "<svg"} {
		if err := os.WriteFile(filepath.Join(dir, name), []byte(b), 0o644); err != nil {
			t.Fatal(err)
		}
	}
	d := doc.Parse("Inline ![](broken.png) and ![](ok.svg).\n\n![A photo](photo.heic)\n\n![](ok.svg) ![](broken.svg)\n", dir)
	pages, warnings, err := ty.Preview(context.Background(), d, templates.List()[0])
	if err != nil {
		t.Fatal(err)
	}
	var unreadable []string
	for _, w := range warnings {
		if strings.HasPrefix(w, "image can't be read") {
			unreadable = append(unreadable, w)
		}
	}
	if len(pages) == 0 || len(unreadable) != 3 {
		t.Fatalf("%d pages, warnings %q", len(pages), warnings)
	}
	if _, err := ty.PDF(context.Background(), d, templates.List()[0]); err != nil {
		t.Errorf("PDF: %v", err)
	}
}

// Typst reads nothing outside its workspace (a template could otherwise
// put any file into the PDF), and a document's math runs no code: mitex's
// \hspace, \vspace and \raisebox once ran their argument as Typst.
func TestTypstCantReadOtherFiles(t *testing.T) {
	ty, err := Find()
	if err != nil {
		t.Skip(err)
	}
	secret := filepath.Join(t.TempDir(), "secret.txt")
	if err := os.WriteFile(secret, []byte("TOPSECRET"), 0o644); err != nil {
		t.Fatal(err)
	}
	ctx := context.Background()

	dir := t.TempDir()
	src := "#read(" + typstString(secret) + ")\n"
	if err := os.WriteFile(filepath.Join(dir, "main.typ"), []byte(src), 0o600); err != nil {
		t.Fatal(err)
	}
	if _, err := ty.compile(ctx, dir, "main.typ", "out.pdf"); err == nil || !strings.Contains(err.Error(), "not found") {
		t.Errorf("template read: err = %v", err)
	}

	// Code mitex keeps as written (a path's "_" or "-" it doesn't).
	for _, tex := range []string{
		`x \hspace{panic("ran")} y`,
		`x \vspace{1pt + 1pt} y`,
		`\raisebox{2pt * 2}{x}`,
	} {
		d := doc.Parse("$"+tex+"$", "")
		_, warnings, err := ty.Preview(ctx, d, templates.List()[0])
		if err != nil || !strings.Contains(strings.Join(warnings, "\n"), "not a length") {
			t.Errorf("%s: err = %v, warnings %q", tex, err, warnings)
		}
	}
	d := doc.Parse(`$a \hspace{-1.5em} b \raisebox{2pt}{c}$`, "")
	if _, _, err := ty.Preview(ctx, d, templates.List()[0]); err != nil {
		t.Errorf("lengths: %v", err)
	}
}
