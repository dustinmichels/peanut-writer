package render

import (
	"context"
	"fmt"
	"os"
	"slices"
	"strings"
	"testing"

	"peanut-writer/internal/doc"
	"peanut-writer/internal/templates"
)

// BenchmarkPreview times a preview after an edit (a word changed in the
// middle copy), for the welcome guide repeated 1, 10 and 40 times (4, 36 and
// 141 pages).
func BenchmarkPreview(b *testing.B) {
	ty, err := Find()
	if err != nil {
		b.Skip(err)
	}
	src, err := os.ReadFile("../../starter/welcome.md")
	if err != nil {
		b.Fatal(err)
	}
	front, body, _ := strings.Cut(string(src), "\n---\n")
	tpl := templates.List()[0]
	for _, n := range []int{1, 10, 40} {
		edit := func(word string) *doc.Document {
			copies := slices.Repeat([]string{body}, n)
			copies[n/2] = strings.Replace(body, "Paragraphs are", "Paragraphs "+word+" are", 1)
			return doc.Parse(front+"\n---\n"+strings.Join(copies, "\n\n"), "../../starter")
		}
		edits := [2]*doc.Document{edit("edited"), edit("changed")}
		b.Run(fmt.Sprintf("cold/x%d", n), func(b *testing.B) {
			for i := range b.N {
				if _, _, err := ty.Preview(context.Background(), edits[i%2], tpl); err != nil {
					b.Fatal(err)
				}
			}
		})
		b.Run(fmt.Sprintf("live/x%d", n), func(b *testing.B) {
			defer ty.Close()
			if _, _, err := ty.LivePreview(context.Background(), edits[1], tpl); err != nil {
				b.Fatal(err)
			}
			b.ResetTimer()
			for i := range b.N {
				if _, _, err := ty.LivePreview(context.Background(), edits[i%2], tpl); err != nil {
					b.Fatal(err)
				}
			}
		})
	}
}

// The live preview shows what the cold one does, edit after edit: the same
// pages (none left over when the document gets shorter), the same warnings,
// math mitex can't read shown as its source, a template switched, and a
// compile that fails reported as the cold one reports it.
func TestLivePreviewMatchesCold(t *testing.T) {
	ty, err := Find()
	if err != nil {
		t.Skip(err)
	}
	defer ty.Close()
	src, err := os.ReadFile("../../starter/welcome.md")
	if err != nil {
		t.Fatal(err)
	}
	front, body, _ := strings.Cut(string(src), "\n---\n")
	long := front + "\n---\n" + strings.Repeat(body+"\n\n", 3)
	all := templates.List()
	steps := []struct {
		src string
		tpl templates.Template
	}{
		{long, all[0]},
		{long + "\nOne more line.\n", all[0]},
		{long + "\nOne more line.\n", all[0]},         // unchanged
		{string(src), all[0]},                         // shorter
		{string(src) + "\n$$ \\left( x $$\n", all[0]}, // fails live, found unreadable cold
		{string(src), all[len(all)-1]},
		{"# Title\n\nShort.\n", all[0]},
	}
	for i, s := range steps {
		d := doc.Parse(s.src, "../../starter")
		got, gotWarn, gotErr := ty.LivePreview(context.Background(), d, s.tpl)
		want, wantWarn, wantErr := ty.Preview(context.Background(), d, s.tpl)
		if (gotErr == nil) != (wantErr == nil) {
			t.Fatalf("step %d: error %v, want %v", i, gotErr, wantErr)
		}
		if shown := ty.live != nil && ty.live.shown != nil; shown != (i != 4) {
			t.Errorf("step %d: shown live %t", i, shown)
		}
		if len(got) != len(want) {
			t.Fatalf("step %d: %d pages, want %d", i, len(got), len(want))
		}
		for j := range got {
			if got[j].Key != want[j].Key || len(got[j].Marks) != len(want[j].Marks) {
				t.Errorf("step %d: page %d differs", i, j+1)
			}
		}
		if strings.Join(gotWarn, "\n") != strings.Join(wantWarn, "\n") {
			t.Errorf("step %d: warnings\n%q\nwant\n%q", i, gotWarn, wantWarn)
		}
	}
}
