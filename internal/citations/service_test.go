package citations

import (
	"testing"

	"peanut-writer/internal/bib"
	"peanut-writer/internal/refs"
)

// Sources copied from Zotero read as Zotero's, once however often they're
// fetched again, keeping the file they link to; references entered by hand
// don't.
func TestFromZotero(t *testing.T) {
	export := []byte(`@article{smith2020,
  title = {T},
  file = {/Users/a/Zotero/storage/X/smith.pdf;/Users/a/Zotero/storage/X/smith.html}
}`)
	b := bib.Merge([]byte("@book{doe2019,\n  title = {D},\n}"), fromZotero(export, "Lab"), nil)
	b = bib.Merge(b, fromZotero(fromZotero(export, "Lab"), ""), nil)
	got := refs.List(b)
	if len(got) != 2 || got[0].Zotero != "" || got[1].Zotero != "My Library" || got[1].File != "/Users/a/Zotero/storage/X/smith.pdf" {
		t.Errorf("got %+v", got)
	}
	_, fields := bib.Fields(bib.Entries(b)[1])
	n := 0
	for _, f := range fields {
		if f.Name == refs.ZoteroField {
			n++
		}
	}
	if n != 1 {
		t.Errorf("%d %s fields, want 1:\n%s", n, refs.ZoteroField, b)
	}
}
