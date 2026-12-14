package render

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"os"
	"os/exec"
	"path/filepath"
	"regexp"
	"runtime"
	"strconv"
	"strings"
	"time"

	"peanut-writer/internal/doc"
	"peanut-writer/internal/templates"
)

// The live preview keeps one `typst watch` running over a workspace that
// lives as long as it does. An edit rewrites what changed, and Typst
// recompiles only what that touches: milliseconds, where starting Typst over
// (scanning every font, reading the renderer, mitex and the template again)
// takes hundreds.
//
// Each edit writes doc.json and then its revision, a count, to rev.json,
// which main.typ reads first and draws as an invisible link on the first page
// (taken out again by readPage). The files Typst reads stay the same, which
// matters: the watch drops events while it changes the files it watches.
// After each compile Typst writes the pages it wrote (--deps, as JSON) to a
// named pipe: exactly those (watch leaves a shorter document's last pages
// behind), and an edit's are those with its revision. Typst's output, its
// diagnostics, goes to a file, all of it written before the deps.

// liveTimeout is how long a compile may stay silent before the watch is
// taken as stuck: started over, with the preview compiled the cold way.
// Every liveNudge until then, rev.json is written again, for the rare edit
// the watch didn't see (one made while it changed the files it watches, an
// image added, say).
const (
	liveTimeout = 15 * time.Second
	liveNudge   = 300 * time.Millisecond
)

// liveMain is main.typ, its revision drawn where the body starts.
var liveMain = "#let rev = json(\"rev.json\")\n" + strings.Replace(mainTyp("doc.json"), "#render(doc)",
	"#place(link(\""+revHref+"\" + str(rev), box(width: 0.01pt, height: 0.01pt)))\n#render(doc)", 1)

// errCompiled is a compile the live preview can't show: it failed, so the
// cold way, which finds what failed, takes over.
var errCompiled = errors.New("compile failed")

// watchScript runs typst ("$0") with the arguments, stopping it when its
// standard input closes: when the app closes it, or quits, crashed or not.
// (An asynchronous command's input is /dev/null unless redirected.)
const watchScript = `exec 3<&0
"$0" "$@" </dev/null &
p=$!
(read -r _ <&3; kill $p) 2>/dev/null &
wait $p
`

// compiled is what a compile wrote to the deps pipe, and Typst's output from
// it.
type compiled struct {
	Outputs []string `json:"outputs"` // nil when it failed
	log     string
}

// live is a `typst watch` and its workspace.
type live struct {
	bin     string
	dir     string
	fonts   string    // fontStamp when it started
	stdin   io.Closer // nil until the watch starts, with the first preview
	exited  chan struct{}
	deps    *os.File
	log     *os.File // Typst's output, read from where the last compile's ended
	results chan compiled

	rev     int
	written map[string][]byte // the workspace's files as last written
	linked  map[string]linked // its images (by name in img/) as last placed
	pages   map[string]readPageAt

	shown    []byte // the doc.json last shown, nil if what's shown is older than the files
	shownAt  []Page
	warnings []string
}

type linked struct {
	src  string
	size int64
	mod  time.Time
}

type readPageAt struct {
	size int64
	mod  time.Time
	page Page
}

// LivePreview is Preview, kept fast across edits by a `typst watch` (see
// live.go), started on first use. What it can't show (a failed compile, a
// watch that died) is compiled the cold way, by Preview. For one document at
// a time: other previews (template galleries) use Preview.
func (t *Typst) LivePreview(ctx context.Context, d *doc.Document, tpl templates.Template) ([]Page, []string, error) {
	t.liveMu.Lock()
	defer t.liveMu.Unlock()
	if t.live != nil && (t.live.dead() || t.live.fonts != fontStamp()) {
		t.live.stop()
		t.live = nil
	}
	if t.live == nil {
		l, err := t.startLive()
		if err != nil {
			return t.Preview(ctx, d, tpl)
		}
		t.live = l
	}
	pages, warnings, err := t.live.preview(ctx, d, tpl, t.knownBad(doc.ReadableMath(d.Blocks)))
	switch {
	case err == nil:
		return pages, warnings, nil
	case ctx.Err() != nil:
		return nil, nil, ctx.Err()
	case !errors.Is(err, errCompiled):
		t.live.stop()
		t.live = nil
	}
	return t.Preview(ctx, d, tpl)
}

// Close stops the live preview, if one is running.
func (t *Typst) Close() {
	t.liveMu.Lock()
	defer t.liveMu.Unlock()
	if t.live != nil {
		t.live.stop()
		t.live = nil
	}
}

// startLive makes a workspace for a `typst watch`, which the first preview
// starts once it has written the document.
func (t *Typst) startLive() (*live, error) {
	dir, err := os.MkdirTemp("", "peanut-live-*")
	if err != nil {
		return nil, err
	}
	l := &live{bin: t.Bin, dir: dir, fonts: fontStamp(), exited: make(chan struct{}), results: make(chan compiled, 16),
		written: map[string][]byte{}, linked: map[string]linked{}, pages: map[string]readPageAt{}}
	if err := writeMitex(dir); err != nil {
		l.stop()
		return nil, err
	}
	fifo := filepath.Join(dir, "deps.fifo")
	if err := mkfifo(fifo); err != nil {
		l.stop()
		return nil, err
	}
	return l, nil
}

// start starts the watch over the workspace, main.typ written.
func (l *live) start() error {
	// Opened to read and write, so opening it doesn't wait for Typst, nor
	// Typst's opening it for us.
	deps, err := os.OpenFile(filepath.Join(l.dir, "deps.fifo"), os.O_RDWR, 0)
	if err != nil {
		return err
	}
	l.deps = deps
	logPath := filepath.Join(l.dir, "typst.log")
	logW, err := os.OpenFile(logPath, os.O_WRONLY|os.O_CREATE|os.O_APPEND, 0o600)
	if err != nil {
		return err
	}
	defer logW.Close()
	if l.log, err = os.Open(logPath); err != nil {
		return err
	}
	cmd := exec.Command("/bin/sh", "-c", watchScript, l.bin, "watch",
		"--diagnostic-format", "short", "--root", ".", "--input", "peanut-preview=1",
		"--deps", "deps.fifo", "--deps-format", "json", "main.typ", "page-{p}.svg")
	cmd.Dir = l.dir
	cmd.Stdout, cmd.Stderr = logW, logW
	stdin, err := cmd.StdinPipe()
	if err != nil {
		return err
	}
	if err := cmd.Start(); err != nil {
		return err
	}
	l.stdin = stdin
	go func() {
		cmd.Wait()
		close(l.exited)
	}()
	go func() {
		dec := json.NewDecoder(deps)
		for {
			var c compiled
			if dec.Decode(&c) != nil {
				return // closed by stop
			}
			// Typst wrote its output before the deps.
			out, _ := io.ReadAll(l.log)
			c.log = string(out)
			select {
			case l.results <- c:
			case <-l.exited:
				return
			}
		}
	}()
	return nil
}

func (l *live) dead() bool {
	select {
	case <-l.exited:
		return true
	default:
		return false
	}
}

// stop stops the watch and removes its workspace.
func (l *live) stop() {
	if l.stdin != nil {
		l.stdin.Close()
		select {
		case <-l.exited:
		case <-time.After(2 * time.Second):
		}
	}
	if l.deps != nil {
		l.deps.Close()
	}
	if l.log != nil {
		l.log.Close()
	}
	os.RemoveAll(l.dir)
}

// write writes a file of the workspace. In place, not renamed over: a watch
// on the file may follow it rather than its name. Typst compiles a beat
// after the last change it sees, so it doesn't read a file half written.
func (l *live) write(name string, b []byte) error {
	return os.WriteFile(filepath.Join(l.dir, name), b, 0o600)
}

// preview writes what changed of d with tpl to the workspace, the math in
// bad shown as its source, and waits for its compile.
func (l *live) preview(ctx context.Context, d *doc.Document, tpl templates.Template, bad []problem) ([]Page, []string, error) {
	files, images, err := inputs(d, tpl, unreadable{math: bad})
	if err != nil {
		return nil, nil, err
	}
	data := files["doc.json"]
	delete(files, "doc.json")
	changed := false
	for name, b := range files {
		if !bytes.Equal(l.written[name], b) {
			if err := l.write(name, b); err != nil {
				return nil, nil, err
			}
			l.written[name] = b
			changed = true
		}
	}
	for name := range l.written {
		if _, ok := files[name]; !ok { // refs.bib, the bibliography gone
			os.Remove(filepath.Join(l.dir, name))
			delete(l.written, name)
			changed = true
		}
	}
	if c, err := l.place(images); err != nil {
		return nil, nil, err
	} else if c {
		changed = true
	}
	if !changed && bytes.Equal(data, l.shown) {
		return l.shownAt, l.warnings, nil
	}

	l.shown = nil
	l.rev++
	if err := l.write("doc.json", data); err != nil {
		return nil, nil, err
	}
	if err := l.write("rev.json", []byte(strconv.Itoa(l.rev))); err != nil {
		return nil, nil, err
	}
	if l.stdin == nil {
		if err := l.write("main.typ", []byte(liveMain)); err != nil {
			return nil, nil, err
		}
		if err := l.start(); err != nil {
			return nil, nil, err
		}
	}

	pages, log, err := l.wait(ctx)
	if err != nil {
		return nil, nil, err
	}
	warnings := watchDiagnostics(log)
	for _, m := range bad {
		warnings = append(warnings, fmt.Sprintf("math can't be read (%s): %s", m.why, m.what))
	}
	l.shown, l.shownAt, l.warnings = data, pages, warnings
	return pages, warnings, nil
}

// place puts images (paths to their names in img/) in the workspace,
// linking again those whose file changed, and reports whether any did.
func (l *live) place(images map[string]string) (bool, error) {
	changed := false
	want := map[string]bool{}
	for src, name := range images {
		want[name] = true
		fi, err := os.Stat(src)
		if err != nil {
			return false, err
		}
		now := linked{src, fi.Size(), fi.ModTime()}
		if l.linked[name] == now {
			continue
		}
		os.Remove(filepath.Join(l.dir, filepath.FromSlash(name)))
		if err := placeImage(l.dir, src, name); err != nil {
			return false, err
		}
		l.linked[name] = now
		changed = true
	}
	for name := range l.linked {
		if !want[name] {
			os.Remove(filepath.Join(l.dir, filepath.FromSlash(name)))
			delete(l.linked, name)
			changed = true
		}
	}
	return changed, nil
}

// wait waits for the compile of the current revision, passing over older
// ones, and returns its pages and Typst's output. A compile that failed is
// taken as the current one's (which revision failed can't be read): at worst
// the cold way compiles the edit once more.
func (l *live) wait(ctx context.Context) ([]Page, string, error) {
	timeout := time.NewTimer(liveTimeout)
	defer timeout.Stop()
	nudge := time.NewTicker(liveNudge)
	defer nudge.Stop()
	for {
		select {
		case c := <-l.results:
			if c.Outputs == nil {
				return nil, "", errCompiled
			}
			pages, err := l.read(c.Outputs)
			if err != nil {
				return nil, "", err
			}
			for _, p := range pages {
				if p.rev == l.rev {
					return pages, c.log, nil
				}
			}
		case <-nudge.C:
			if err := l.write("rev.json", []byte(strconv.Itoa(l.rev))); err != nil {
				return nil, "", err
			}
		case <-ctx.Done():
			return nil, "", ctx.Err()
		case <-l.exited:
			return nil, "", errors.New("typst watch stopped")
		case <-timeout.C:
			return nil, "", errors.New("typst watch stopped answering")
		}
	}
}

// read reads the pages at paths, again only those whose file changed.
func (l *live) read(paths []string) ([]Page, error) {
	pages := make([]Page, len(paths))
	seen := make(map[string]bool, len(paths))
	for i, p := range paths {
		seen[p] = true
		fi, err := os.Stat(filepath.Join(l.dir, p))
		if err != nil {
			return nil, err
		}
		if r, ok := l.pages[p]; ok && r.size == fi.Size() && r.mod.Equal(fi.ModTime()) {
			pages[i] = r.page
			continue
		}
		b, err := os.ReadFile(filepath.Join(l.dir, p))
		if err != nil {
			return nil, err
		}
		pages[i] = readPage(string(b))
		l.pages[p] = readPageAt{fi.Size(), fi.ModTime(), pages[i]}
	}
	for p := range l.pages {
		if !seen[p] {
			delete(l.pages, p)
		}
	}
	return pages, nil
}

// watchStatus is a line typst watch prints about itself, not the document.
var watchStatus = regexp.MustCompile(`^(watching |writing to |\[\d\d:\d\d:\d\d\] )`)

// watchDiagnostics are the diagnostics in a compile's output from typst
// watch, as diagnostics finds them in typst compile's.
func watchDiagnostics(out string) []string {
	var lines []string
	for _, l := range diagnostics(out) {
		if !watchStatus.MatchString(l) {
			lines = append(lines, l)
		}
	}
	return lines
}

// fontStamp changes when fonts are installed or removed: typst watch reads
// the fonts once, when it starts.
func fontStamp() string {
	var dirs []string
	home, _ := os.UserHomeDir()
	switch runtime.GOOS {
	case "darwin":
		dirs = []string{"/Library/Fonts", filepath.Join(home, "Library/Fonts")}
	default:
		dirs = []string{"/usr/share/fonts", "/usr/local/share/fonts", filepath.Join(home, ".local/share/fonts"), filepath.Join(home, ".fonts")}
	}
	var b strings.Builder
	for _, d := range dirs {
		if fi, err := os.Stat(d); err == nil {
			b.WriteString(fi.ModTime().String())
		}
		b.WriteByte(';')
	}
	return b.String()
}
