package render

import (
	"hash/maphash"
	"math"
	"regexp"
	"strconv"
	"strings"
)

// Page is a page of the preview: its SVG, without the marks Typst drew on
// it, and where they were.
type Page struct {
	// Key is the same for the same SVG, so the editor can keep a page it has.
	Key     string   `json:"key"`
	SVG     string   `json:"-"`     // served by key, not sent with the page
	Width   float64  `json:"width"` // points
	Height  float64  `json:"height"`
	Marks   []Mark   `json:"marks"` // in source order
	Links   []Link   `json:"links"`
	Regions []Region `json:"regions"`
	rev     int      // the live preview's revision drawn on it (see live.go), or 0
}

// Region is an actual rendered fragment of a Template Studio style, in page
// points. A style can have several fragments, across lines and pages.
// Line is zero for template content or when no source mark is available.
type Region struct {
	Kind  string  `json:"kind"`
	Level int     `json:"level"`
	Line  int     `json:"line"`
	X     float64 `json:"x"`
	Y     float64 `json:"y"`
	W     float64 `json:"w"`
	H     float64 `json:"h"`
}

// Link is a spot on a page that goes to a source line when clicked: a
// table of contents entry, to its heading. Its box is in points from the
// page's top left.
type Link struct {
	Line int     `json:"line"`
	X    float64 `json:"x"`
	Y    float64 `json:"y"`
	W    float64 `json:"w"`
	H    float64 `json:"h"`
}

// Mark is where a marked block (see peanut.typ's _mark) starts on its page:
// the top left of its first line, in points from the page's top left.
type Mark struct {
	Line int     `json:"line"` // its source line
	X    float64 `json:"x"`
	Y    float64 `json:"y"`
}

var (
	keySeed     = maphash.MakeSeed()
	viewBox     = regexp.MustCompile(`viewBox="0 0 ([\d.]+) ([\d.]+)"`)
	transformFn = regexp.MustCompile(`(\w+)\(([^)]*)\)`)
)

// Marks are invisible links to `peanut:<line>`, links `peanut-goto:<line>`;
// the live preview's revision is an invisible link to `peanut:rev<n>`.
const (
	markHref   = "peanut:"
	linkHref   = "peanut-goto:"
	revHref    = "peanut:rev"
	regionHref = "peanut-region:"
)

// readPage reads a page Typst drew for the preview. Its marks and links are
// taken out: they hold source line numbers, so with them a page would change
// whenever lines were added or removed above it, though it looks the same.
func readPage(svg string) Page {
	p := Page{Width: 612, Height: 792}
	if m := viewBox.FindStringSubmatch(svg[:min(len(svg), 300)]); m != nil {
		p.Width, _ = strconv.ParseFloat(m[1], 64)
		p.Height, _ = strconv.ParseFloat(m[2], 64)
	}
	if strings.Contains(svg, `href="peanut`) {
		svg, p.Marks, p.Links, p.Regions, p.rev = takeMarks(svg)
	}
	p.SVG = svg
	p.Key = strconv.FormatUint(maphash.String(keySeed, svg), 36)
	return p
}

// takeMarks returns svg without its marks, links and revision, where the
// marks and links were (each one's origin mapped through its transform and
// those of the elements around it) and the revision. Typst's SVG has no
// comments, text or CDATA, so its tags are all there is to read.
func takeMarks(svg string) (string, []Mark, []Link, []Region, int) {
	var b strings.Builder
	b.Grow(len(svg))
	var marks []Mark
	var links []Link
	var regions []Region
	var webLinks []Region
	rev := 0
	var transforms []string // the open elements'
	kept := 0               // svg[:kept] is in b, or left out
	for i := 0; i < len(svg); {
		lt := strings.IndexByte(svg[i:], '<')
		if lt < 0 {
			break
		}
		i += lt
		end := tagEnd(svg, i)
		tag := svg[i:end]
		switch {
		case strings.HasPrefix(tag, "</"):
			if len(transforms) > 0 {
				transforms = transforms[:len(transforms)-1]
			}
		case strings.HasPrefix(tag, "<a ") && !ourHref(attr(tag, "href")):
			// Real web links keep their SVG anchor and action. Their own
			// rectangles override an enclosing style link in Typst.
			if closeAt := strings.Index(svg[end:], "</a>"); closeAt >= 0 && !strings.HasPrefix(attr(tag, "href"), "#") {
				if x, y, w, h, ok := linkBounds(svg[end:end+closeAt], attr(tag, "transform"), transforms); ok {
					webLinks = append(webLinks, Region{Kind: "link", X: x, Y: y, W: w, H: h})
				}
			}
			transforms = append(transforms, attr(tag, "transform"))
		case strings.HasPrefix(tag, "<a ") && ourHref(attr(tag, "href")):
			closeAt := strings.Index(svg[end:], "</a>")
			if closeAt < 0 { // not closed: an element like any other
				transforms = append(transforms, attr(tag, "transform"))
				break
			}
			href := attr(tag, "href")
			x, y := applyTransform(attr(tag, "transform"), 0, 0)
			for j := len(transforms) - 1; j >= 0; j-- {
				x, y = applyTransform(transforms[j], x, y)
			}
			if style, ok := strings.CutPrefix(href, regionHref); ok {
				parts := strings.Split(style, ":")
				if len(parts) == 3 && regionKind(parts[0]) {
					level, levelErr := strconv.Atoi(parts[1])
					line, lineErr := strconv.Atoi(parts[2])
					if x, y, w, h, ok := linkBounds(svg[end:end+closeAt], attr(tag, "transform"), transforms); ok && levelErr == nil && lineErr == nil && level >= 0 && line >= 0 {
						regions = append(regions, Region{parts[0], level, line, x, y, w, h})
					}
				}
			} else if line, ok := strings.CutPrefix(href, linkHref); ok {
				n, _ := strconv.Atoi(line)
				if x, y, w, h, ok := linkBounds(svg[end:end+closeAt], attr(tag, "transform"), transforms); ok {
					links = append(links, Link{n, x, y, w, h})
				}
			} else if r, ok := strings.CutPrefix(href, revHref); ok {
				rev, _ = strconv.Atoi(r)
			} else if line, ok := strings.CutPrefix(href, markHref); ok {
				n, _ := strconv.Atoi(line)
				marks = append(marks, Mark{n, x, y})
			}
			cut := i
			end += closeAt + len("</a>")
			// The revision's group goes too, so the page is as the cold
			// preview draws it.
			if g := strings.LastIndexByte(svg[:i], '<'); strings.HasPrefix(href, revHref) && g >= kept &&
				strings.HasPrefix(svg[g:], "<g ") && strings.HasPrefix(svg[end:], "</g>") {
				cut = g
				end += len("</g>")
				transforms = transforms[:len(transforms)-1]
			}
			b.WriteString(svg[kept:cut])
			kept = end
		case strings.HasSuffix(tag, "/>"), strings.HasPrefix(tag, "<?"), strings.HasPrefix(tag, "<!"):
		default:
			transforms = append(transforms, attr(tag, "transform"))
		}
		i = end
	}
	b.WriteString(svg[kept:])
	if len(regions) > 0 {
		regions = append(regions, webLinks...)
	}
	return b.String(), marks, links, regions, rev
}

func ourHref(h string) bool {
	return strings.HasPrefix(h, markHref) || strings.HasPrefix(h, linkHref) || strings.HasPrefix(h, regionHref)
}

func regionKind(kind string) bool {
	switch kind {
	case "text", "heading", "title", "subtitle", "byline", "header", "footer", "list", "quote", "link", "code", "table", "caption", "footnote", "figure", "equation", "toc":
		return true
	}
	return false
}

// linkBounds maps all four corners, not just the origin: figures and
// equations may be scaled, and a transform can reflect or rotate a box.
func linkBounds(body, transform string, parents []string) (x, y, w, h float64, ok bool) {
	start := strings.Index(body, "<rect")
	if start < 0 {
		return
	}
	rect := body[start:tagEnd(body, start)]
	number := func(name string) float64 {
		n, _ := strconv.ParseFloat(attr(rect, name), 64)
		return n
	}
	rx, ry, rw, rh := number("x"), number("y"), number("width"), number("height")
	if rw <= 0 || rh <= 0 {
		return
	}
	minX, minY, maxX, maxY := math.Inf(1), math.Inf(1), math.Inf(-1), math.Inf(-1)
	for _, corner := range [4][2]float64{{rx, ry}, {rx + rw, ry}, {rx, ry + rh}, {rx + rw, ry + rh}} {
		px, py := applyTransform(attr(rect, "transform"), corner[0], corner[1])
		px, py = applyTransform(transform, px, py)
		for i := len(parents) - 1; i >= 0; i-- {
			px, py = applyTransform(parents[i], px, py)
		}
		minX, minY = math.Min(minX, px), math.Min(minY, py)
		maxX, maxY = math.Max(maxX, px), math.Max(maxY, py)
	}
	x, y, w, h = minX, minY, maxX-minX, maxY-minY
	ok = !math.IsNaN(x+y+w+h) && !math.IsInf(x+y+w+h, 0) && w > 0 && h > 0
	return
}

// tagEnd is where the tag starting at s[i] ends: past its '>', skipping any
// in quoted attribute values.
// Values are skipped by IndexByte: byte by byte through paths' long `d`, this
// was half the time of reading a page.
func tagEnd(s string, i int) int {
	for j := i + 1; j < len(s); j++ {
		switch c := s[j]; c {
		case '"', '\'':
			end := strings.IndexByte(s[j+1:], c)
			if end < 0 {
				return len(s)
			}
			j += end + 1
		case '>':
			return j + 1
		}
	}
	return len(s)
}

// attr is tag's attribute name, or "".
func attr(tag, name string) string {
	k := strings.Index(tag, " "+name+`="`)
	if k < 0 {
		return ""
	}
	v := tag[k+len(name)+3:]
	if end := strings.IndexByte(v, '"'); end >= 0 {
		return v[:end]
	}
	return ""
}

// applyTransform maps (x, y) through an SVG transform attribute.
func applyTransform(t string, x, y float64) (float64, float64) {
	if t == "" {
		return x, y
	}
	fns := transformFn.FindAllStringSubmatch(t, -1)
	for i := len(fns) - 1; i >= 0; i-- {
		var v []float64
		for _, f := range strings.FieldsFunc(fns[i][2], func(r rune) bool { return r == ' ' || r == ',' }) {
			n, _ := strconv.ParseFloat(f, 64)
			v = append(v, n)
		}
		switch {
		case fns[i][1] == "translate" && len(v) > 0:
			x += v[0]
			if len(v) > 1 {
				y += v[1]
			}
		case fns[i][1] == "scale" && len(v) > 0:
			sy := v[0]
			if len(v) > 1 {
				sy = v[1]
			}
			x, y = x*v[0], y*sy
		case fns[i][1] == "matrix" && len(v) == 6:
			x, y = v[0]*x+v[2]*y+v[4], v[1]*x+v[3]*y+v[5]
		}
	}
	return x, y
}
