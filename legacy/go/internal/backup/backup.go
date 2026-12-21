// Package backup keeps timestamped copies of a document in
// "backups/<datetime>/" folders beside it: its text, its references
// (Name.bib) and the pictures it shows, in images/ as beside the document.
package backup

import (
	"bytes"
	"cmp"
	"errors"
	"io"
	"io/fs"
	"os"
	"path/filepath"
	"regexp"
	"slices"
	"strings"
	"time"

	"peanut-writer/internal/atomicfile"
)

// The backups kept of each document: the newest Recent, and of older ones
// the newest of each day, for Days days.
const (
	Recent = 4
	Days   = 3
)

// Folder is the backups folder's name, inside the document's folder.
const Folder = "backups"

// stampLayout names backup folders in local time with its UTC offset, so
// the repeated hour when clocks go back still sorts in order. Folders named
// before the offset was added (oldStampLayout) are read in local time.
const (
	stampLayout    = "2006-01-02T15-04-05-0700"
	oldStampLayout = "2006-01-02T15-04-05"
)

// Backup is one backup of a document.
type Backup struct {
	Saved int64  `json:"saved"` // when it was made, in Unix milliseconds
	Path  string `json:"path"`  // its Markdown copy
}

// Snapshot is what a backup keeps of a document.
type Snapshot struct {
	Text     string
	Bib      []byte   // its references; nil if it has none
	Pictures []string // absolute paths of the pictures it shows, in its folder
}

// List returns the document's backups, newest first.
func List(docPath string) []Backup {
	stamps := list(docPath)
	bs := make([]Backup, 0, len(stamps))
	for _, s := range slices.Backward(stamps) {
		bs = append(bs, Backup{Saved: s.saved.UnixMilli(), Path: s.path})
	}
	return bs
}

// Changed reports whether snap's text or references differ from the newest
// backup of the document at docPath (true if it has none).
func Changed(docPath string, snap Snapshot) bool {
	stamps := list(docPath)
	if len(stamps) == 0 {
		return true
	}
	newest := stamps[len(stamps)-1]
	b, err := os.ReadFile(newest.path)
	if err != nil || !bytes.Equal(b, []byte(snap.Text)) {
		return true
	}
	bib, err := os.ReadFile(filepath.Join(stampDir(docPath, newest.name), stem(docPath)+".bib"))
	if err != nil && !errors.Is(err, fs.ErrNotExist) {
		return true
	}
	return !bytes.Equal(bib, snap.Bib)
}

// Write saves snap as a backup of the document at docPath in a folder
// stamped with at, or just after its newest backup if that's later, then
// prunes its backups to those kept (see Recent). Once the backup is
// written, a backup that can't be removed (locked in Finder, say) is left:
// the new one is still made.
func Write(docPath string, snap Snapshot, at time.Time) error {
	// Always the newest: one listed before others would be pruned as soon as
	// it's made, once the clock has gone back past them (or they were made
	// on a computer whose clock was ahead). A backup in the same second as
	// the last takes the next rather than replace it.
	prev := ""
	if stamps := list(docPath); len(stamps) > 0 {
		last := stamps[len(stamps)-1]
		prev = stampDir(docPath, last.name)
		if next := last.at.Add(time.Second); at.Before(next) {
			at = next.In(at.Location())
		}
	}
	dir := stampDir(docPath, at.Format(stampLayout))
	_, err := os.Stat(dir)
	fresh := errors.Is(err, fs.ErrNotExist) // else another document's backup shares it
	if err := os.MkdirAll(dir, 0o755); err != nil {
		return err
	}
	// The text goes last, whole or not at all: it's what lists the backup,
	// so a part one (on a full disk, say) isn't listed.
	var written []string
	fail := func(err error) error {
		if fresh {
			_ = os.RemoveAll(dir)
		}
		for _, p := range written {
			_ = os.Remove(p)
		}
		return err
	}
	base := filepath.Dir(docPath)
	for _, p := range snap.Pictures {
		rel, err := filepath.Rel(base, p)
		if err != nil || !filepath.IsLocal(rel) {
			continue
		}
		dst := filepath.Join(dir, rel)
		if _, err := os.Lstat(dst); err == nil {
			continue // shown twice, or a backup sharing the folder has it
		}
		if err := os.MkdirAll(filepath.Dir(dst), 0o755); err != nil {
			return fail(err)
		}
		if err := keepPicture(p, dst, prev, rel); err != nil {
			return fail(err)
		}
		written = append(written, dst)
	}
	if snap.Bib != nil {
		p := filepath.Join(dir, stem(docPath)+".bib")
		if err := atomicfile.Write(p, snap.Bib, 0o644); err != nil {
			return fail(err)
		}
		written = append(written, p)
	}
	if err := atomicfile.Write(filepath.Join(dir, filepath.Base(docPath)), []byte(snap.Text), 0o644); err != nil {
		return fail(err)
	}
	for _, old := range stale(list(docPath)) {
		remove(docPath, old)
	}
	return nil
}

// keepPicture copies the picture at src to dst at the least cost in space:
// a hard link to the previous backup's copy (in prev, at rel) if the picture
// hasn't changed since (backups are never changed), else a copy-on-write
// clone where the disk can make one (APFS), else a copy.
func keepPicture(src, dst, prev, rel string) error {
	info, err := os.Stat(src)
	if err != nil {
		return err
	}
	if prev != "" {
		old := filepath.Join(prev, rel)
		if o, err := os.Lstat(old); err == nil && o.Mode().IsRegular() && o.Size() == info.Size() && o.ModTime().Equal(info.ModTime()) && os.Link(old, dst) == nil {
			return nil
		}
	}
	return copyFile(src, dst, info.ModTime())
}

// copyFile clones src to dst, or copies it, keeping its modification time
// (which keepPicture compares).
func copyFile(src, dst string, mod time.Time) error {
	if clone(src, dst) == nil {
		return nil // a clone keeps it
	}
	in, err := os.Open(src)
	if err != nil {
		return err
	}
	defer in.Close()
	out, err := os.OpenFile(dst, os.O_WRONLY|os.O_CREATE|os.O_EXCL, 0o644)
	if err != nil {
		return err
	}
	_, err = io.Copy(out, in)
	if cerr := out.Close(); err == nil {
		err = cerr
	}
	if err == nil {
		err = os.Chtimes(dst, time.Time{}, mod)
	}
	if err != nil {
		_ = os.Remove(dst)
	}
	return err
}

// stale are the backups of stamps (oldest first) not kept: all but the
// newest Recent and, before them, the newest of each of Days days.
func stale(stamps []stamp) []stamp {
	var old []stamp
	days := 0
	for i := len(stamps) - 1 - Recent; i >= 0; i-- {
		day := stamps[i].at.Local().Format(time.DateOnly)
		if day != stamps[i+1].at.Local().Format(time.DateOnly) && days < Days {
			days++
			continue
		}
		old = append(old, stamps[i])
	}
	return old
}

// remove deletes the backup old of the document at docPath, and its folder
// unless another document's backup shares it.
func remove(docPath string, old stamp) {
	dir := stampDir(docPath, old.name)
	_ = os.Remove(old.path)
	_ = os.Remove(filepath.Join(dir, stem(docPath)+".bib"))
	if filepath.Base(old.path) == stem(docPath)+".md" {
		// Older backups also hold a Word copy.
		_ = os.Remove(filepath.Join(dir, stem(docPath)+".docx"))
	}
	entries, err := os.ReadDir(dir)
	if err == nil && (len(entries) == 0 || len(entries) == 1 && entries[0].Name() == "images") {
		_ = os.RemoveAll(dir)
	}
}

// Restore puts back the pictures of the backup at path (a Backup's Path) of
// the document at docPath that its folder lacks, and returns the backup's
// text and references (nil if it holds none).
func Restore(docPath, path string) (text, bib []byte, err error) {
	if text, err = os.ReadFile(path); err != nil {
		return nil, nil, err
	}
	dir := filepath.Dir(path)
	bib, err = os.ReadFile(filepath.Join(dir, stem(docPath)+".bib"))
	if err != nil && !errors.Is(err, fs.ErrNotExist) {
		return nil, nil, err
	}
	images := filepath.Join(dir, "images")
	err = filepath.WalkDir(images, func(p string, d fs.DirEntry, err error) error {
		if err != nil || !d.Type().IsRegular() {
			return err
		}
		rel, _ := filepath.Rel(dir, p)
		dst := filepath.Join(filepath.Dir(docPath), rel)
		if _, err := os.Lstat(dst); err == nil {
			return nil // never over the document's own
		}
		info, err := d.Info()
		if err != nil {
			return err
		}
		if err := os.MkdirAll(filepath.Dir(dst), 0o755); err != nil {
			return err
		}
		return copyFile(p, dst, info.ModTime())
	})
	if errors.Is(err, fs.ErrNotExist) {
		err = nil // a backup without pictures
	}
	return text, bib, err
}

func stem(docPath string) string {
	base := filepath.Base(docPath)
	return strings.TrimSuffix(base, filepath.Ext(base))
}

func stampDir(docPath, stamp string) string {
	return filepath.Join(filepath.Dir(docPath), Folder, stamp)
}

var stampRe = regexp.MustCompile(`^\d{4}-\d{2}-\d{2}T\d{2}-\d{2}-\d{2}([+-]\d{4})?$`)

// stamp is a backup: its folder's name, the time that stands for, its copy
// of the document and when the copy was made.
type stamp struct {
	name  string
	at    time.Time
	path  string
	saved time.Time
}

// parseStamp reads a backup folder's name.
func parseStamp(name string) (time.Time, error) {
	if len(name) == len(oldStampLayout) {
		return time.ParseInLocation(oldStampLayout, name, time.Local)
	}
	return time.Parse(stampLayout, name)
}

// list returns the stamps of the document's backups, oldest first: the
// stamped folders holding a copy of it, so "notes.md" doesn't claim
// "notes-draft.md"'s backups.
//
// A copy is named after the document ("notes.txt"). Before, every copy was
// named Name.md, so "notes.md" and "notes.txt" shared them: such a copy
// counts as a "notes.txt" backup only while there's no "notes.md" beside it.
func list(docPath string) []stamp {
	entries, err := os.ReadDir(filepath.Join(filepath.Dir(docPath), Folder))
	if err != nil {
		return nil
	}
	names := []string{filepath.Base(docPath)}
	if legacy := stem(docPath) + ".md"; legacy != names[0] && !ownsLegacy(docPath, filepath.Join(filepath.Dir(docPath), legacy)) {
		names = append(names, legacy)
	}
	var stamps []stamp
	for _, e := range entries {
		if !e.IsDir() || !stampRe.MatchString(e.Name()) {
			continue
		}
		at, err := parseStamp(e.Name())
		if err != nil {
			continue
		}
		for _, n := range names {
			p := filepath.Join(stampDir(docPath, e.Name()), n)
			if info, err := os.Stat(p); err == nil {
				// The folder's time, unless the copy was made before it: a
				// backup stamped after future-dated ones (see Write) shows
				// when it was made.
				saved := at
				if info.ModTime().Before(at) {
					saved = info.ModTime()
				}
				stamps = append(stamps, stamp{e.Name(), at, p, saved})
				break
			}
		}
	}
	slices.SortFunc(stamps, func(a, b stamp) int {
		return cmp.Or(a.at.Compare(b.at), strings.Compare(a.name, b.name))
	})
	return stamps
}

// ownsLegacy reports whether md, the Name.md beside the document at docPath,
// is another document, which Name.md backup copies belong to.
func ownsLegacy(docPath, md string) bool {
	a, err := os.Stat(md)
	if err != nil {
		return false
	}
	b, err := os.Stat(docPath)
	return err != nil || !os.SameFile(a, b)
}
