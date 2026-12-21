package templates

import (
	"cmp"
	_ "embed"
	"encoding/json"
	"fmt"
	"maps"
	"slices"
	"strings"
	"unicode"
)

// studioTyp draws a template that has a Theme, reading it as theme.json.
//
//go:embed studio.typ
var studioTyp []byte

// Theme is a whole look, every part of it set: what Template Studio edits. A
// template with one is drawn by studio.typ, which reads it as theme.json, and
// its Word styles come from it (see Docx). Colors are RRGGBB; one that may be
// "" is none (or, where noted, another's).
type Theme struct {
	// Page. Margins and the gap are in inches.
	Paper        string  `json:"paper"` // "letter" or "a4"
	MarginTop    float64 `json:"marginTop"`
	MarginBottom float64 `json:"marginBottom"`
	MarginLeft   float64 `json:"marginLeft"`
	MarginRight  float64 `json:"marginRight"`
	Columns      int     `json:"columns"` // below the title block: 1–3
	ColumnGap    float64 `json:"columnGap"`

	// The header (front matter's header) and the page numbers in the footer.
	HeaderAlign     string  `json:"headerAlign"` // one of Aligns
	HeaderSize      float64 `json:"headerSize"`  // points; the page numbers' too
	HeaderColor     string  `json:"headerColor"` // the page numbers' too
	HeaderItalic    bool    `json:"headerItalic"`
	HeaderRule      bool    `json:"headerRule"`      // a hairline under the header
	PageNumbers     string  `json:"pageNumbers"`     // one of PageNumberStyles
	PageNumberAlign string  `json:"pageNumberAlign"` // one of Aligns

	// Body text.
	BodyFont         string  `json:"bodyFont"`
	HeadingFont      string  `json:"headingFont"` // headings and the title
	MonoFont         string  `json:"monoFont"`    // code
	FontSize         float64 `json:"fontSize"`    // points
	TextColor        string  `json:"textColor"`
	AccentColor      string  `json:"accentColor"`      // rules, quote bars, heading rules
	LineSpacing      float64 `json:"lineSpacing"`      // multiple of single spacing
	ParagraphSpacing float64 `json:"paragraphSpacing"` // points between paragraphs
	FirstLineIndent  float64 `json:"firstLineIndent"`  // em; 0 for none
	Justify          bool    `json:"justify"`
	Hyphenate        bool    `json:"hyphenate"`

	// The title block. Sizes in points.
	TitleSize       float64 `json:"titleSize"`
	TitleColor      string  `json:"titleColor"`
	TitleBold       bool    `json:"titleBold"`
	TitleCase       string  `json:"titleCase"`  // one of Cases
	TitleAlign      string  `json:"titleAlign"` // one of Aligns
	TitleRule       bool    `json:"titleRule"`  // a rule under the title block
	SubtitleSize    float64 `json:"subtitleSize"`
	SubtitleColor   string  `json:"subtitleColor"`
	SubtitleItalic  bool    `json:"subtitleItalic"`
	BylineSize      float64 `json:"bylineSize"` // author, topic and date
	BylineColor     string  `json:"bylineColor"`
	BylineCase      string  `json:"bylineCase"`      // one of Cases
	TitleSpaceBelow float64 `json:"titleSpaceBelow"` // points between the title block and the text

	// Headings: levels 1–3, deeper ones as the last.
	Headings       []HeadingStyle `json:"headings"`
	HeadingNumbers string         `json:"headingNumbers"` // one of HeadingNumbers
	HeadingIcon    string         `json:"headingIcon"`    // one of HeadingIcons
	ChapterBreak   bool           `json:"chapterBreak"`   // each level-1 heading starts a page

	// Lists.
	Bullets     []string `json:"bullets"`     // each level's marker, cycling, one of Bullets
	BulletColor string   `json:"bulletColor"` // "" for the text's
	ListIndent  float64  `json:"listIndent"`  // em

	// Links.
	LinkColor     string `json:"linkColor"` // "" for the text's
	LinkUnderline bool   `json:"linkUnderline"`

	// Block quotes.
	QuoteStyle  string `json:"quoteStyle"` // one of QuoteStyles
	QuoteColor  string `json:"quoteColor"` // the quote's text
	QuoteItalic bool   `json:"quoteItalic"`

	// Code.
	CodeFill   string  `json:"codeFill"`   // behind code; "" for none
	CodeSize   float64 `json:"codeSize"`   // em of the text around it
	CodeRadius float64 `json:"codeRadius"` // points: a code block's corners

	// Tables.
	TableStyle       string  `json:"tableStyle"` // one of TableStyles
	TableRuleColor   string  `json:"tableRuleColor"`
	TableHeaderFill  string  `json:"tableHeaderFill"`
	TableHeaderColor string  `json:"tableHeaderColor"` // "" for the text's
	TableHeaderBold  bool    `json:"tableHeaderBold"`
	TableStripeFill  string  `json:"tableStripeFill"` // every other row; "" for none
	TableSize        float64 `json:"tableSize"`       // em of the text

	// Captions.
	CaptionSize     float64 `json:"captionSize"` // points
	CaptionColor    string  `json:"captionColor"`
	CaptionItalic   bool    `json:"captionItalic"`
	CaptionLabel    string  `json:"captionLabel"` // "Figure 1" as one of CaptionLabels
	CaptionAlign    string  `json:"captionAlign"` // one of Aligns
	TableCaptionTop bool    `json:"tableCaptionTop"`

	// Footnotes.
	FootnoteSize float64 `json:"footnoteSize"` // points
}

// HeadingStyle is one heading level's look. Sizes and spaces in points.
type HeadingStyle struct {
	Size       float64 `json:"size"`
	Weight     string  `json:"weight"` // one of Weights
	Italic     bool    `json:"italic"`
	Color      string  `json:"color"`
	Case       string  `json:"case"`  // one of Cases
	Align      string  `json:"align"` // one of Aligns
	SpaceAbove float64 `json:"spaceAbove"`
	SpaceBelow float64 `json:"spaceBelow"`
	Rule       string  `json:"rule"` // one of HeadingRules, in the accent color
}

// The choices a Theme has (Template Studio offers the same).
var (
	Aligns           = []string{"left", "center", "right"}
	Cases            = []string{"none", "upper", "smallcaps"}
	Weights          = []string{"regular", "medium", "bold"}
	HeadingRules     = []string{"none", "below", "above"}
	PageNumberStyles = []string{"none", "1", "page", "of", "dash"} // 1, Page 1, 1 of 9, – 1 –
	QuoteStyles      = []string{"bar", "indent", "box"}
	TableStyles      = []string{"ruled", "grid", "lines", "minimal"} // booktabs, every cell boxed, rows ruled, a rule under the header
	CaptionLabels    = []string{"plain", "bold", "smallcaps", "accent"}
)

// DefaultTheme is a plain, readable look: what a theme's settings are
// before they're read (an older theme lacks newer ones).
func DefaultTheme() Theme {
	h := func(size, above, below float64) HeadingStyle {
		return HeadingStyle{Size: size, Weight: "bold", Color: "1F2933", Case: "none", Align: "left", SpaceAbove: above, SpaceBelow: below, Rule: "none"}
	}
	return Theme{
		Paper: "letter", MarginTop: 1, MarginBottom: 1, MarginLeft: 1, MarginRight: 1, Columns: 1, ColumnGap: 0.3,
		HeaderAlign: "right", HeaderSize: 9, HeaderColor: "6B7280", HeaderItalic: true, PageNumbers: "1", PageNumberAlign: "center",
		BodyFont: "Georgia", HeadingFont: "Helvetica Neue", MonoFont: "Menlo", FontSize: 11,
		TextColor: "1F2933", AccentColor: "2F6F8F", LineSpacing: 1.3, ParagraphSpacing: 8, Hyphenate: true,
		TitleSize: 26, TitleColor: "1F2933", TitleBold: true, TitleCase: "none", TitleAlign: "left",
		SubtitleSize: 14, SubtitleColor: "6B7280", SubtitleItalic: true,
		BylineSize: 10, BylineColor: "6B7280", BylineCase: "none", TitleSpaceBelow: 24,
		Headings:       []HeadingStyle{h(18, 22, 8), h(14, 18, 6), h(11.5, 14, 4)},
		HeadingNumbers: "none", HeadingIcon: "none",
		Bullets: []string{"•", "◦", "▪"}, ListIndent: 0.5,
		LinkColor:  "2F6F8F",
		QuoteStyle: "bar", QuoteColor: "4B5563", QuoteItalic: true,
		CodeFill: "F3F4F6", CodeSize: 0.86, CodeRadius: 3,
		TableStyle: "ruled", TableRuleColor: "1F2933", TableHeaderBold: true, TableSize: 0.95,
		CaptionSize: 9.5, CaptionColor: "4B5563", CaptionItalic: true, CaptionLabel: "bold", CaptionAlign: "center",
		TableCaptionTop: true, FootnoteSize: 8.5,
	}
}

// UnmarshalJSON reads a theme over DefaultTheme, so what it leaves out is
// set.
func (t *Theme) UnmarshalJSON(b []byte) error {
	type plain Theme
	p := plain(DefaultTheme())
	p.Headings, p.Bullets = nil, nil // as read, not merged into the defaults'
	if err := json.Unmarshal(b, &p); err != nil {
		return err
	}
	d := DefaultTheme()
	if len(p.Headings) == 0 {
		p.Headings = d.Headings
	}
	if len(p.Bullets) == 0 {
		p.Bullets = d.Bullets
	}
	*t = Theme(p)
	return nil
}

func (t Theme) clone() *Theme {
	t.Headings, t.Bullets = slices.Clone(t.Headings), slices.Clone(t.Bullets)
	return &t
}

// Check tidies t (colors upper case, without "#"; fonts on one line) and
// reports what's wrong with it.
func (t *Theme) Check() error {
	var errs []string
	font := func(f *string) {
		*f = strings.Join(strings.FieldsFunc(*f, func(r rune) bool { return unicode.IsSpace(r) || unicode.IsControl(r) }), " ")
	}
	color := func(name string, c *string, optional bool) {
		*c = strings.ToUpper(strings.TrimPrefix(strings.TrimSpace(*c), "#"))
		if (*c != "" || !optional) && !hexColor.MatchString(*c) {
			errs = append(errs, fmt.Sprintf("%s: %q isn't a color, use RRGGBB", name, *c))
		}
	}
	num := func(name string, v, lo, hi float64) {
		if v < lo || v > hi {
			errs = append(errs, fmt.Sprintf("%s: %g is out of range (%g–%g)", name, v, lo, hi))
		}
	}
	oneOf := func(name, v string, opts []string) {
		if !slices.Contains(opts, v) {
			errs = append(errs, fmt.Sprintf("%s: %q isn't one of %s", name, v, strings.Join(opts, ", ")))
		}
	}

	oneOf("paper", t.Paper, []string{"letter", "a4"})
	for name, m := range map[string]float64{"top margin": t.MarginTop, "bottom margin": t.MarginBottom, "left margin": t.MarginLeft, "right margin": t.MarginRight} {
		num(name, m, 0.25, 3)
	}
	num("columns", float64(t.Columns), 1, 3)
	num("column gap", t.ColumnGap, 0, 1.5)
	oneOf("header alignment", t.HeaderAlign, Aligns)
	num("header size", t.HeaderSize, 6, 24)
	color("header color", &t.HeaderColor, false)
	oneOf("page numbers", t.PageNumbers, PageNumberStyles)
	oneOf("page number alignment", t.PageNumberAlign, Aligns)

	for _, f := range []*string{&t.BodyFont, &t.HeadingFont, &t.MonoFont} {
		font(f)
	}
	if t.BodyFont == "" || t.HeadingFont == "" || t.MonoFont == "" {
		errs = append(errs, "every font needs a name")
	}
	num("font size", t.FontSize, 6, 72)
	color("text color", &t.TextColor, false)
	color("accent color", &t.AccentColor, false)
	num("line spacing", t.LineSpacing, 0.8, 3)
	num("paragraph spacing", t.ParagraphSpacing, 0, 48)
	num("first-line indent", t.FirstLineIndent, 0, 6)

	num("title size", t.TitleSize, 8, 96)
	color("title color", &t.TitleColor, false)
	oneOf("title case", t.TitleCase, Cases)
	oneOf("title alignment", t.TitleAlign, Aligns)
	num("subtitle size", t.SubtitleSize, 6, 72)
	color("subtitle color", &t.SubtitleColor, false)
	num("byline size", t.BylineSize, 6, 36)
	color("byline color", &t.BylineColor, false)
	oneOf("byline case", t.BylineCase, Cases)
	num("space below the title", t.TitleSpaceBelow, 0, 144)

	if len(t.Headings) == 0 || len(t.Headings) > 6 {
		errs = append(errs, "headings: give 1 to 6 levels")
	}
	for i := range t.Headings {
		h, l := &t.Headings[i], fmt.Sprintf("heading %d ", i+1)
		num(l+"size", h.Size, 6, 96)
		oneOf(l+"weight", h.Weight, Weights)
		color(l+"color", &h.Color, false)
		oneOf(l+"case", h.Case, Cases)
		oneOf(l+"alignment", h.Align, Aligns)
		num(l+"space above", h.SpaceAbove, 0, 96)
		num(l+"space below", h.SpaceBelow, 0, 96)
		oneOf(l+"rule", h.Rule, HeadingRules)
	}
	oneOf("heading numbers", t.HeadingNumbers, HeadingNumbers)
	oneOf("heading icon", t.HeadingIcon, HeadingIcons)

	if len(t.Bullets) == 0 || len(t.Bullets) > 6 {
		errs = append(errs, "bullets: give 1 to 6 levels")
	}
	for _, b := range t.Bullets {
		oneOf("bullet", b, Bullets)
	}
	color("bullet color", &t.BulletColor, true)
	num("list indent", t.ListIndent, 0, 6)
	color("link color", &t.LinkColor, true)
	oneOf("quote style", t.QuoteStyle, QuoteStyles)
	color("quote color", &t.QuoteColor, false)
	color("code background", &t.CodeFill, true)
	num("code size", t.CodeSize, 0.5, 1.5)
	num("code corners", t.CodeRadius, 0, 12)
	oneOf("table style", t.TableStyle, TableStyles)
	color("table rule color", &t.TableRuleColor, false)
	color("table header fill", &t.TableHeaderFill, true)
	color("table header color", &t.TableHeaderColor, true)
	color("table stripe fill", &t.TableStripeFill, true)
	num("table text size", t.TableSize, 0.5, 1.5)
	num("caption size", t.CaptionSize, 6, 36)
	color("caption color", &t.CaptionColor, false)
	oneOf("caption label", t.CaptionLabel, CaptionLabels)
	oneOf("caption alignment", t.CaptionAlign, Aligns)
	num("footnote size", t.FootnoteSize, 5, 24)

	if len(errs) > 0 {
		return fmt.Errorf("theme: %s", strings.Join(errs, "; "))
	}
	return nil
}

// ThemeOf is t's look as a theme: its own, or one made from its Word styles
// (which a custom template's changes are in), close to how it looks.
func ThemeOf(t Template) Theme {
	if t.Theme != nil {
		return *t.Theme.clone()
	}
	if t.Studio != nil {
		return studioTheme(t.Studio, t.TypstStyle())
	}
	d, th := t.Docx, DefaultTheme()
	if d.Paper == "a4" {
		th.Paper = "a4"
	}
	m := min(max(cmp.Or(d.Margin, 1), 0.25), 3)
	th.MarginTop, th.MarginBottom, th.MarginLeft, th.MarginRight = m, m, m, m
	th.Columns = min(max(d.Columns, 1), 3)
	th.BodyFont = cmp.Or(d.BodyFont, th.BodyFont)
	th.HeadingFont = cmp.Or(d.HeadingFont, th.HeadingFont)
	th.MonoFont = cmp.Or(d.MonoFont, th.MonoFont)
	th.FontSize = cmp.Or(d.FontSize, th.FontSize)
	th.TextColor = cmp.Or(d.TextColor, th.TextColor)
	th.AccentColor = cmp.Or(d.AccentColor, th.AccentColor)
	th.LinkColor = th.AccentColor
	th.TableRuleColor = th.TextColor
	th.LineSpacing = min(max(cmp.Or(d.LineSpacing, th.LineSpacing), 0.8), 3)
	th.ParagraphSpacing = min(d.SpaceAfter, 48)
	th.FirstLineIndent = min(d.FirstLineIndent*72/th.FontSize, 6)
	th.Justify = d.Justify
	th.TitleSize = cmp.Or(d.TitleSize, th.TitleSize)
	th.TitleColor = cmp.Or(d.TitleColor, th.TitleColor)
	th.TitleBold = d.HeadingBold
	if slices.Contains(Aligns, d.TitleAlign) {
		th.TitleAlign = d.TitleAlign
	}
	th.TitleRule = d.TitleRule
	for i := range th.Headings {
		h := &th.Headings[i]
		if len(d.HeadingSizes) > 0 {
			h.Size = d.HeadingSizes[min(i, len(d.HeadingSizes)-1)]
		}
		h.Color = cmp.Or(d.HeadingColor, h.Color)
		if !d.HeadingBold {
			h.Weight = "regular"
		}
	}
	if d.NumberedHeadings {
		th.HeadingNumbers = cmp.Or(d.HeadingNumbers, "1.1")
	}
	th.HeadingIcon = cmp.Or(d.HeadingIcon, "none")
	if d.Bullet != "" {
		th.Bullets = []string{d.Bullet}
	}
	th.CaptionSize = cmp.Or(d.CaptionSize, th.CaptionSize)
	th.CaptionColor = cmp.Or(d.CaptionColor, th.CaptionColor)
	th.CaptionItalic = d.CaptionItalic
	th.TableHeaderFill = d.TableHeaderFill
	if !d.PageNumbers {
		th.PageNumbers = "none"
	}
	return th
}

// studioTheme is a template that draws itself as a theme: its Studio values
// (headings merged level by level) over DefaultTheme, with the changes s
// (Customize's) made, which its Typst reads through the theme too.
func studioTheme(studio map[string]any, s Style) Theme {
	var base map[string]any
	b, _ := json.Marshal(DefaultTheme())
	_ = json.Unmarshal(b, &base)
	b, _ = json.Marshal(merge(base, studio))
	var th Theme
	_ = json.Unmarshal(b, &th) // decode checks it reads (see Check)
	th.BodyFont = cmp.Or(s.BodyFont, th.BodyFont)
	th.HeadingFont = cmp.Or(s.HeadingFont, th.HeadingFont)
	th.MonoFont = cmp.Or(s.MonoFont, th.MonoFont)
	th.FontSize = cmp.Or(s.FontSize, th.FontSize)
	th.TextColor = cmp.Or(s.TextColor, th.TextColor)
	th.TitleColor = cmp.Or(s.TitleColor, th.TitleColor)
	th.CaptionColor = cmp.Or(s.CaptionColor, th.CaptionColor)
	th.AccentColor = cmp.Or(s.AccentColor, th.AccentColor)
	th.TableHeaderFill = cmp.Or(s.TableHeaderFill, th.TableHeaderFill)
	th.LineSpacing = cmp.Or(s.LineSpacing, th.LineSpacing)
	th.HeadingIcon = cmp.Or(s.HeadingIcon, th.HeadingIcon)
	th.HeadingNumbers = cmp.Or(s.HeadingNumbers, th.HeadingNumbers)
	if s.HeadingColor != "" {
		for i := range th.Headings {
			th.Headings[i].Color = s.HeadingColor
		}
	}
	if s.Bullet != "" {
		th.Bullets = []string{s.Bullet}
	}
	if s.Footer == "none" {
		th.PageNumbers = "none"
	}
	return th
}

// merge is over's values over base's, objects and arrays merged entry by
// entry (an array entry over has no base for is over's).
func merge(base, over any) any {
	switch o := over.(type) {
	case map[string]any:
		b, _ := base.(map[string]any)
		m := make(map[string]any, len(b)+len(o))
		maps.Copy(m, b)
		for k, v := range o {
			m[k] = merge(b[k], v)
		}
		return m
	case []any:
		b, _ := base.([]any)
		a := make([]any, len(o))
		for i, v := range o {
			var bi any // a level base lacks starts as its last
			if len(b) > 0 {
				bi = b[min(i, len(b)-1)]
			}
			a[i] = merge(bi, v)
		}
		return a
	}
	return over
}

// Docx is t as Word styles: as close as Word's one margin, heading color
// and weight, and bullet come.
func (t Theme) Docx() DocxStyle {
	sizes := make([]float64, len(t.Headings))
	for i, h := range t.Headings {
		sizes[i] = h.Size
	}
	icon, numbers, align, bullet := t.HeadingIcon, t.HeadingNumbers, t.TitleAlign, t.Bullets[0]
	if icon == "none" {
		icon = ""
	}
	if numbers == "none" {
		numbers = ""
	}
	if align == "right" { // Word's title is left or centered
		align = "left"
	}
	if slices.Equal(t.Bullets, DefaultTheme().Bullets) {
		bullet = "" // Word's own • ◦ ▪
	}
	return DocxStyle{
		Paper:            t.Paper,
		Margin:           (t.MarginLeft + t.MarginRight) / 2, // the same text width
		Columns:          t.Columns,
		BodyFont:         t.BodyFont,
		HeadingFont:      t.HeadingFont,
		MonoFont:         t.MonoFont,
		FontSize:         t.FontSize,
		LineSpacing:      t.LineSpacing,
		SpaceAfter:       t.ParagraphSpacing,
		FirstLineIndent:  t.FirstLineIndent * t.FontSize / 72,
		Justify:          t.Justify,
		TextColor:        t.TextColor,
		HeadingColor:     t.Headings[0].Color,
		HeadingSizes:     sizes,
		HeadingBold:      t.Headings[0].Weight == "bold",
		NumberedHeadings: t.HeadingNumbers != "none",
		TitleSize:        t.TitleSize,
		TitleColor:       t.TitleColor,
		TitleAlign:       align,
		TitleRule:        t.TitleRule,
		CaptionSize:      t.CaptionSize,
		CaptionColor:     t.CaptionColor,
		CaptionItalic:    t.CaptionItalic,
		AccentColor:      t.AccentColor,
		TableHeaderFill:  t.TableHeaderFill,
		PageNumbers:      t.PageNumbers != "none",
		Bullet:           bullet,
		HeadingIcon:      icon,
		HeadingNumbers:   numbers,
	}
}
