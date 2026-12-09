package main

import (
	"os"
	"path/filepath"
	"slices"
	"testing"
)

// A picture counts as used if the editor's (unsaved) text, another document
// or a version shows it; a backup alone doesn't keep it.
func TestUnusedImages(t *testing.T) {
	dir := t.TempDir()
	write := func(p, s string) {
		p = filepath.Join(dir, p)
		if err := os.MkdirAll(filepath.Dir(p), 0o755); err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(p, []byte(s), 0o644); err != nil {
			t.Fatal(err)
		}
	}
	for _, f := range []string{"shown.png", "case.png", "saved-only.png", "other.png", "version.png", "backup.png", "orphan.png", "orphan.svg"} {
		write("images/"+f, "x")
	}
	write("images/notes.txt", "not a picture")
	write("Doc.md", "![](images/saved-only.png)\n")
	write("Other.md", "![](images/other.png)\n")
	write("versions/Sent/Doc.md", "![](images/version.png)\n")
	write("backups/2026-01-01/Doc.md", "![](images/backup.png)\n")

	s := &DocService{dir: dir, path: filepath.Join(dir, "Doc.md")}
	got, err := s.UnusedImages("![](images/shown.png)\n\n![](images/CASE.png)\n")
	if err != nil {
		t.Fatal(err)
	}
	want := []string{"images/backup.png", "images/orphan.png", "images/orphan.svg", "images/saved-only.png"}
	if !slices.Equal(got, want) {
		t.Errorf("unused = %v, want %v", got, want)
	}

	if err := s.TrashImages([]string{"Doc.md"}); err == nil {
		t.Error("TrashImages took a file outside the images folder")
	}
}
