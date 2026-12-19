// Package citations is the citation manager, bound to the editor as its own
// service: the open document's references (its BibLaTeX file, Name.bib)
// listed, edited, imported and looked up (see internal/refs), and sources
// cited from Zotero (see internal/zotero). Rendering citations is the
// document's own (internal/doc, internal/render) and works without it.
package citations

import (
	"bytes"
	"context"
	"errors"
	"fmt"
	"io/fs"
	"os"
	"os/exec"
	"path/filepath"
	"regexp"
	"runtime"
	"slices"
	"strconv"
	"strings"
	"time"

	"peanut-writer/internal/atomicfile"
	"peanut-writer/internal/bib"
	"peanut-writer/internal/doc"
	"peanut-writer/internal/refs"
	"peanut-writer/internal/zotero"
)

// Service is the citation manager of the open document, whose BibLaTeX file
// bibFile names.
type Service struct {
	bibFile func(context.Context) string
}

// New is the citation manager of the document whose BibLaTeX file bibFile
// names, asked each call (the open document changes).
func New(bibFile func(context.Context) string) *Service { return &Service{bibFile: bibFile} }

// read is the open document's BibLaTeX file and its path; empty when it has
// none yet.
func (s *Service) read(ctx context.Context) ([]byte, string, error) {
	p := s.bibFile(ctx)
	b, err := os.ReadFile(p)
	if err != nil && !errors.Is(err, fs.ErrNotExist) {
		return nil, p, err
	}
	return b, p, nil
}

// write writes b to the BibLaTeX file at p, or removes it when b holds no
// reference.
func write(p string, b []byte) error {
	if len(bib.Entries(b)) == 0 {
		if err := os.Remove(p); err != nil && !errors.Is(err, fs.ErrNotExist) {
			return err
		}
		return nil
	}
	return atomicfile.Write(p, b, 0o644)
}

// CitationStyles are the styles front matter can name (`citation-style`),
// the default first.
func (s *Service) CitationStyles() []string { return doc.Styles }

// References are the open document's references, in order.
func (s *Service) References(ctx context.Context) ([]refs.Reference, error) {
	b, _, err := s.read(ctx)
	if err != nil {
		return nil, err
	}
	return refs.List(b), nil
}

// BibTeX is the open document's BibLaTeX file as it stands; "" when it has
// no references yet.
func (s *Service) BibTeX(ctx context.Context) (string, error) {
	b, _, err := s.read(ctx)
	return string(b), err
}

// viewable are the kinds of file a reference's link opens in their app.
// Others (an app, a script) are only shown in Finder: a document from
// someone else could link to anything.
var viewable = map[string]bool{
	".pdf": true, ".epub": true, ".djvu": true, ".html": true, ".htm": true, ".txt": true, ".md": true, ".rtf": true,
	".doc": true, ".docx": true, ".odt": true, ".ppt": true, ".pptx": true, ".xls": true, ".xlsx": true, ".csv": true,
	".png": true, ".jpg": true, ".jpeg": true, ".gif": true, ".webp": true, ".tif": true, ".tiff": true,
	".mp3": true, ".m4a": true, ".wav": true, ".mp4": true, ".mov": true,
}

// OpenFile opens the file the reference of key links to (its `file` field;
// a relative path is from the document's folder) in its app, or shows it in
// Finder if it isn't a kind of document. A file in My Library's Zotero
// storage opens in Zotero's reader, at the page labelled page ("245", "ix")
// if it has one, unless Zotero can't take it.
func (s *Service) OpenFile(ctx context.Context, key, page string) error {
	b, p, err := s.read(ctx)
	if err != nil {
		return err
	}
	list := refs.List(b)
	i := slices.IndexFunc(list, func(r refs.Reference) bool { return r.Key == key })
	if i < 0 || list[i].File == "" {
		return fmt.Errorf("@%s links to no file", key)
	}
	f := list[i].File
	if !filepath.IsAbs(f) {
		f = filepath.Join(filepath.Dir(p), f)
	}
	info, err := os.Stat(f)
	if errors.Is(err, fs.ErrNotExist) {
		return fmt.Errorf("%s isn't there any more", f)
	}
	if err != nil {
		return err
	}
	open := !info.IsDir() && viewable[strings.ToLower(filepath.Ext(f))]
	if u := zoteroLink(list[i], f); u != "" && runtime.GOOS != "windows" {
		if n := labelledPage(f, page); n > 0 {
			u += "?page=" + strconv.Itoa(n)
		}
		opener := "xdg-open"
		if runtime.GOOS == "darwin" {
			opener = "open"
		}
		// Fails when no app takes zotero:// links; the file opens as any other then.
		if exec.Command(opener, u).Run() == nil {
			return nil
		}
	}
	var cmd *exec.Cmd
	switch {
	case runtime.GOOS == "darwin" && open:
		cmd = exec.Command("open", f)
	case runtime.GOOS == "darwin":
		cmd = exec.Command("open", "-R", f)
	case runtime.GOOS == "windows" && open:
		cmd = exec.Command("explorer", f)
	case runtime.GOOS == "windows":
		cmd = exec.Command("explorer", "/select,", f)
	case open:
		cmd = exec.Command("xdg-open", f)
	default:
		cmd = exec.Command("xdg-open", filepath.Dir(f))
	}
	if err := cmd.Start(); err != nil {
		return err
	}
	go cmd.Wait()
	return nil
}

// zoteroReads are the kinds of file Zotero's reader opens.
var zoteroReads = map[string]bool{".pdf": true, ".epub": true, ".html": true, ".htm": true}

// zoteroLink is the zotero:// link opening f, the file of r, in Zotero's
// reader; "" if f isn't an attachment in My Library's storage
// (Zotero/storage/<attachment key>/name). A group's link needs its group ID,
// which Better BibTeX's export doesn't give.
func zoteroLink(r refs.Reference, f string) string {
	dir := filepath.Dir(f)
	key := filepath.Base(dir)
	if r.Zotero != "My Library" || !zoteroReads[strings.ToLower(filepath.Ext(f))] ||
		filepath.Base(filepath.Dir(dir)) != "storage" || !attachmentKey.MatchString(key) {
		return ""
	}
	return "zotero://open-pdf/library/items/" + key
}

var attachmentKey = regexp.MustCompile(`^[A-Z0-9]{8}$`)

// labelledPage is where in the PDF f (from 1) the page labelled label stands:
// Zotero's link takes that, while a citation gives the page as printed
// ("245" of an article starting at 240 is the file's 6th). 0 if none is.
// shortcut: macOS only (PDFKit reads the labels); elsewhere opens at the start.
func labelledPage(f, label string) int {
	if label == "" || runtime.GOOS != "darwin" || strings.ToLower(filepath.Ext(f)) != ".pdf" {
		return 0
	}
	out, err := exec.Command("osascript", "-l", "JavaScript", "-e", pageScript, f, label).Output()
	if err != nil {
		return 0
	}
	n, _ := strconv.Atoi(strings.TrimSpace(string(out)))
	return n
}

// pageScript prints where (from 1) the PDF argv[0] has the page labelled
// argv[1]; a PDF without labels numbers its pages from 1.
const pageScript = `ObjC.import("PDFKit");
function run(argv) {
  const d = $.PDFDocument.alloc.initWithURL($.NSURL.fileURLWithPath(argv[0]));
  if (d.isNil()) return "0";
  for (let i = 0; i < d.pageCount; i++) if (d.pageAtIndex(i).label.js === argv[1]) return String(i + 1);
  return "0";
}`

// fromZotero is b, entries exported from Zotero's library (its name; ""
// for My Library), each marked as copied from it.
func fromZotero(b []byte, library string) []byte {
	if library == "" {
		library = "My Library"
	}
	var out bytes.Buffer
	for _, e := range bib.Entries(b) {
		typ, fields := bib.Fields(e)
		fields = slices.DeleteFunc(fields, func(f bib.Field) bool { return f.Name == refs.ZoteroField })
		out.Write(bib.Format(typ, e.Key, append(fields, bib.Field{Name: refs.ZoteroField, Value: library})))
		out.WriteString("\n\n")
	}
	return out.Bytes()
}

// SaveReference writes r into the open document's references and returns it
// as saved. With old "", r is new: its key is made up if it has none. A
// saved reference keeps its key (citations use it), and the fields the
// dialog doesn't show.
func (s *Service) SaveReference(ctx context.Context, old string, r refs.Reference) (refs.Reference, error) {
	b, p, err := s.read(ctx)
	if err != nil {
		return refs.Reference{}, err
	}
	b, saved, err := refs.Save(b, old, r)
	if err != nil {
		return refs.Reference{}, err
	}
	return saved, write(p, b)
}

// DeleteReference takes the reference of key out of the open document's
// references. Citations of it then show as missing.
func (s *Service) DeleteReference(ctx context.Context, key string) error {
	b, p, err := s.read(ctx)
	if err != nil {
		return err
	}
	return write(p, refs.Delete(b, key))
}

// UnusedReferences are the open document's references content doesn't
// cite, in order.
func (s *Service) UnusedReferences(ctx context.Context, content string) ([]refs.Reference, error) {
	b, _, err := s.read(ctx)
	if err != nil {
		return nil, err
	}
	cited := citedKeys(content)
	return slices.DeleteFunc(refs.List(b), func(r refs.Reference) bool {
		_, ok := slices.BinarySearch(cited, r.Key)
		return ok
	}), nil
}

// DeleteReferences takes the references of keys out of the open document's
// references.
func (s *Service) DeleteReferences(ctx context.Context, keys []string) error {
	b, p, err := s.read(ctx)
	if err != nil {
		return err
	}
	keep := bib.Keys(b)
	for _, k := range keys {
		delete(keep, k)
	}
	return write(p, bib.Merge(b, nil, keep))
}

// Lookup fetches the details of the source a DOI or ISBN names, as a new
// reference to review before saving. It needs the internet.
func (s *Service) Lookup(id string) (refs.Reference, error) {
	return refs.Lookup(context.Background(), id)
}

// PreviewImport lists the references in text (BibTeX or RIS) as Import
// would add them, saying which the document has already.
func (s *Service) PreviewImport(ctx context.Context, text string) ([]refs.Candidate, error) {
	b, _, err := s.read(ctx)
	if err != nil {
		return nil, err
	}
	return refs.Preview(b, text)
}

// Import adds the references of text at the indexes pick (as PreviewImport
// lists them) to the open document's references.
func (s *Service) Import(ctx context.Context, text string, pick []int) error {
	b, p, err := s.read(ctx)
	if err != nil {
		return err
	}
	b, err = refs.Import(b, text, pick)
	if err != nil {
		return err
	}
	return write(p, b)
}

// ZoteroStatus says whether Zotero is open with Better BibTeX, which citing
// from it needs.
func (s *Service) ZoteroStatus() zotero.Status {
	return zotero.New().Status(context.Background())
}

// SearchSources searches the Zotero library, or only collection in, for
// sources whose title, authors or year contain query; with in, an empty
// query lists all of its sources.
func (s *Service) SearchSources(query string, in *zotero.Collection) ([]zotero.Source, error) {
	return zotero.New().Search(context.Background(), query, in)
}

// ZoteroCollections are the collections of every Zotero library, to search
// one only.
func (s *Service) ZoteroCollections() ([]zotero.Collection, error) {
	return zotero.New().Collections(context.Background())
}

// AddSources fetches sources from Zotero into the open document's
// references, replacing older copies of them.
func (s *Service) AddSources(ctx context.Context, sources []zotero.Source) error {
	byLibrary := map[string][]string{}
	for _, src := range sources {
		byLibrary[src.Library] = append(byLibrary[src.Library], src.Key)
	}
	b, p, err := s.read(ctx)
	if err != nil {
		return err
	}
	z := zotero.New()
	for library, keys := range byLibrary {
		add, err := z.Export(context.Background(), keys, library)
		if err != nil {
			return err
		}
		b = bib.Merge(b, fromZotero(add, library), nil)
	}
	return write(p, b)
}

// SourcesUpdate is what UpdateSources did.
type SourcesUpdate struct {
	Sources int `json:"sources"` // how many the document's references hold
}

// UpdateSources fetches every source content cites from Zotero afresh into
// the open document's references, so changes made in Zotero show. Other
// references keep the copy they have: those not cited (entered to cite
// later), and those Zotero's library lacks (entered in the dialog, deleted,
// or in a group library).
func (s *Service) UpdateSources(ctx context.Context, content string) (SourcesUpdate, error) {
	old, p, err := s.read(ctx)
	if err != nil {
		return SourcesUpdate{}, err
	}
	var res SourcesUpdate
	var fresh []byte
	if want := citedKeys(content); len(want) > 0 {
		z := zotero.New()
		fresh, err = z.Export(context.Background(), want, "")
		var nf *zotero.NotFoundError
		if errors.As(err, &nf) {
			want = slices.DeleteFunc(want, func(k string) bool { return slices.Contains(nf.Keys, k) })
			fresh, err = nil, nil
			if len(want) > 0 {
				fresh, err = z.Export(context.Background(), want, "")
			}
		}
		if err != nil {
			return SourcesUpdate{}, err
		}
	}
	merged := bib.Merge(old, fromZotero(fresh, ""), nil)
	res.Sources = len(bib.Entries(merged))
	return res, write(p, merged)
}

// citedKeys are the keys content cites, sorted.
func citedKeys(content string) []string {
	keys := map[string]bool{}
	doc.Walk(doc.Parse(content, "").Blocks, func(*doc.Block) {}, func(x *doc.Inline) {
		for _, c := range x.Cites {
			keys[c.Key] = true
		}
	})
	return bib.Sorted(keys)
}

// Audit is how the sources content cites stand against the Zotero
// collection the document syncs with. Those in it aren't listed.
type Audit struct {
	Elsewhere   []string `json:"elsewhere"`   // in Zotero, but not in the collection
	HandEntered []string `json:"handEntered"` // only in the document's references: Zotero has none
	Missing     []string `json:"missing"`     // in neither
}

// AuditSources says which sources content cites aren't in collection (a
// path, as front matter names it, or "all" for the whole library).
func (s *Service) AuditSources(ctx context.Context, content, collection string) (Audit, error) {
	var a Audit
	z := zotero.New()
	in, err := z.Collection(ctx, collection)
	if err != nil {
		return a, err
	}
	keys := citedKeys(content)
	if len(keys) == 0 {
		return a, nil
	}
	placed, err := z.Placement(ctx, keys)
	if err != nil {
		return a, err
	}
	b, _, err := s.read(ctx)
	if err != nil {
		return a, err
	}
	have := bib.Keys(b)
	for _, k := range keys {
		cols, inZotero := placed[k]
		switch {
		case inZotero && (in == nil || slices.Contains(cols, in.Key)):
		case inZotero:
			a.Elsewhere = append(a.Elsewhere, k)
		case have[k]:
			a.HandEntered = append(a.HandEntered, k)
		default:
			a.Missing = append(a.Missing, k)
		}
	}
	return a, nil
}

// SourcesImport is what ImportToZotero did.
type SourcesImport struct {
	Imported int      `json:"imported"` // how many are now copies of Zotero's
	Rekeyed  []string `json:"rekeyed"`  // keys Zotero didn't keep: those references stay as entered
}

// ImportToZotero adds the document's references of keys to Zotero as new
// items, in collection (a path, or "all": where Zotero's window has
// selected), then copies them back from it, so they read as Zotero's.
func (s *Service) ImportToZotero(ctx context.Context, keys []string, collection string) (SourcesImport, error) {
	var res SourcesImport
	z := zotero.New()
	in, err := z.Collection(ctx, collection)
	if err != nil {
		return res, err
	}
	b, p, err := s.read(ctx)
	if err != nil {
		return res, err
	}
	want := map[string]bool{}
	for _, k := range keys {
		want[k] = true
	}
	add := bib.Merge(b, nil, want)
	if len(add) == 0 {
		return res, errors.New("the document's references have none of those")
	}
	if err := z.Import(ctx, add, in); err != nil {
		return res, err
	}
	// shortcut: with "all", sources Zotero's window put in a group library read as rekeyed; look there too if that comes up.
	library := ""
	if in != nil {
		library = in.Library
	}
	// Better BibTeX keys new items a moment after Zotero saves them.
	var fresh []byte
	var nf *zotero.NotFoundError
	for try := 0; ; try++ {
		fresh, err = z.Export(ctx, keys, library)
		if !errors.As(err, &nf) || try == 6 {
			break
		}
		time.Sleep(500 * time.Millisecond)
	}
	if errors.As(err, &nf) {
		res.Rekeyed = nf.Keys
		found := slices.DeleteFunc(slices.Clone(keys), func(k string) bool { return slices.Contains(nf.Keys, k) })
		fresh, err = nil, nil
		if len(found) > 0 {
			fresh, err = z.Export(ctx, found, library)
		}
	}
	if err != nil {
		return res, err
	}
	res.Imported = len(bib.Entries(fresh))
	return res, write(p, bib.Merge(b, fromZotero(fresh, library), nil))
}
