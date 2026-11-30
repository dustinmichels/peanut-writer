// Package zotero reaches Zotero through Better BibTeX's JSON-RPC endpoint,
// which Zotero serves while it runs (with the Better BibTeX add-on): to
// search the library and to export sources as BibLaTeX.
package zotero

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net/http"
	"slices"
	"strconv"
	"strings"
	"time"
)

// Endpoint is Better BibTeX's JSON-RPC URL; Connector, the base of Zotero's
// own connector endpoints (the browser extension's), which can add items.
const (
	Endpoint  = "http://127.0.0.1:23119/better-bibtex/json-rpc"
	Connector = "http://127.0.0.1:23119/connector/"
)

// Errors a caller tells the user about.
var (
	ErrNotRunning = errors.New("Zotero isn't open. Open Zotero, then try again")
	ErrNoBBT      = errors.New("Zotero is open, but without the Better BibTeX add-on. Install it, then try again")
)

// Client calls the endpoints.
type Client struct {
	URL       string
	Connector string
	HTTP      *http.Client
}

// New is a client of the local Zotero.
func New() *Client {
	return &Client{URL: Endpoint, Connector: Connector, HTTP: &http.Client{Timeout: 20 * time.Second}}
}

// Status is what's ready for citing.
type Status struct {
	Zotero       bool   `json:"zotero"`       // Zotero is open
	BetterBibTeX bool   `json:"betterBibTeX"` // ...with the Better BibTeX add-on
	Version      string `json:"version"`      // Better BibTeX's, when it is
	Error        string `json:"error"`        // why neither answered, if not one of the above
}

// Status asks Zotero, briefly, whether it's open with Better BibTeX.
func (c *Client) Status(ctx context.Context) Status {
	ctx, cancel := context.WithTimeout(ctx, 3*time.Second)
	defer cancel()
	var ready struct {
		BetterBibTeX string `json:"betterbibtex"`
	}
	switch err := c.call(ctx, "api.ready", []any{}, &ready); {
	case err == nil:
		return Status{Zotero: true, BetterBibTeX: true, Version: ready.BetterBibTeX}
	case errors.Is(err, ErrNoBBT):
		return Status{Zotero: true}
	case errors.Is(err, ErrNotRunning), errors.Is(err, context.DeadlineExceeded):
		return Status{}
	default:
		return Status{Zotero: true, Error: err.Error()}
	}
}

// Source is a library item, as the citation dialog lists it.
type Source struct {
	Key     string `json:"key"` // the citation key
	Title   string `json:"title"`
	Authors string `json:"authors"` // "Smith, Doe & Lee"
	Year    string `json:"year"`
	Type    string `json:"type"`      // CSL type: "article-journal", "book"…
	In      string `json:"container"` // the journal or book it's in
	Library string `json:"library"`   // the library it's in: "My Library", or a group's
}

// maxResults caps a search: the dialog shows the first few hundred.
const maxResults = 200

// Collection is a collection in a library.
type Collection struct {
	Library string `json:"library"` // the library it's in: "My Library", or a group's
	Key     string `json:"key"`
	Name    string `json:"name"` // with the collections it's in: "Thesis / Chapter 1"
	Path    string `json:"path"` // with its library too, as a document's front matter names it: "My Library / Thesis / Chapter 1"
}

// Collections are every library's collections, each library's sorted by
// name.
func (c *Client) Collections(ctx context.Context) ([]Collection, error) {
	var libs []struct {
		Name        string `json:"name"`
		Collections []struct {
			Key    string `json:"key"`
			Name   string `json:"name"`
			Parent any    `json:"parentCollection"` // a key, or false
		} `json:"collections"`
	}
	if err := c.call(ctx, "user.groups", []any{true}, &libs); err != nil {
		return nil, err
	}
	out := []Collection{}
	for _, lib := range libs {
		names, parents := map[string]string{}, map[string]string{}
		for _, col := range lib.Collections {
			names[col.Key] = col.Name
			parents[col.Key], _ = col.Parent.(string)
		}
		start := len(out)
		for _, col := range lib.Collections {
			path := col.Name
			for p := parents[col.Key]; p != ""; p = parents[p] {
				path = names[p] + " / " + path
			}
			out = append(out, Collection{Library: lib.Name, Key: col.Key, Name: path, Path: lib.Name + " / " + path})
		}
		slices.SortFunc(out[start:], func(a, b Collection) int {
			return strings.Compare(strings.ToLower(a.Name), strings.ToLower(b.Name))
		})
	}
	return out, nil
}

// Collection is the collection path names (as Collection.Path), or nil for
// "all": the whole library.
func (c *Client) Collection(ctx context.Context, path string) (*Collection, error) {
	if strings.EqualFold(path, "all") {
		return nil, nil
	}
	all, err := c.Collections(ctx)
	if err != nil {
		return nil, err
	}
	if i := slices.IndexFunc(all, func(x Collection) bool { return x.Path == path }); i >= 0 {
		return &all[i], nil
	}
	return nil, fmt.Errorf("Zotero has no collection “%s”", path)
}

// Placement is, for each of keys that Zotero has a source for, the keys of
// the collections it's in and of those they're in. Keys Zotero lacks are
// left out.
func (c *Client) Placement(ctx context.Context, keys []string) (map[string][]string, error) {
	type col struct {
		Key    string          `json:"key"`
		Parent json.RawMessage `json:"parentCollection"` // a col, or false
	}
	var res map[string][]*col
	if err := c.call(ctx, "item.collections", []any{keys, true}, &res); err != nil {
		var rpc *rpcError
		if errors.As(err, &rpc) && strings.Contains(rpc.msg, "zero matches") {
			return map[string][]string{}, nil
		}
		return nil, err
	}
	out := map[string][]string{}
	for key, cols := range res {
		in := []string{}
		for _, x := range cols {
			for x != nil {
				in = append(in, x.Key)
				var p *col
				if json.Unmarshal(x.Parent, &p) != nil {
					p = nil // false: a top-level collection
				}
				x = p
			}
		}
		out[key] = in
	}
	return out, nil
}

// Import adds the entries of bibtex to Zotero as new items, as the browser
// extension saves, and puts them in collection in; with nil they stay where
// Zotero's window has selected. Zotero's BibTeX import keeps their keys.
func (c *Client) Import(ctx context.Context, bibtex []byte, in *Collection) error {
	session := strconv.FormatInt(time.Now().UnixNano(), 36)
	if err := c.connector(ctx, "import?session="+session, "text/plain", bibtex, nil); err != nil {
		return err
	}
	if in == nil {
		return nil
	}
	var sel struct {
		Targets []struct {
			ID    string `json:"id"`
			Name  string `json:"name"`
			Level int    `json:"level"`
		} `json:"targets"`
	}
	if err := c.connector(ctx, "getSelectedCollection", "application/json", []byte("{}"), &sel); err != nil {
		return err
	}
	// Targets are each library, then its collections depth first, with
	// their depth: the path to one is the names above it.
	var path []string
	for _, t := range sel.Targets {
		path = append(path[:min(t.Level, len(path))], t.Name)
		if t.Level > 0 && strings.Join(path, " / ") == in.Path {
			body, _ := json.Marshal(map[string]any{"sessionID": session, "target": t.ID})
			return c.connector(ctx, "updateSession", "application/json", body, nil)
		}
	}
	return fmt.Errorf("imported, but Zotero has no collection “%s” to put them in: they're in the one its window has selected", in.Path)
}

// connector posts body to one of Zotero's connector endpoints and reads its
// JSON answer into out, unless out is nil.
func (c *Client) connector(ctx context.Context, endpoint, typ string, body []byte, out any) error {
	req, err := http.NewRequestWithContext(ctx, http.MethodPost, c.Connector+endpoint, bytes.NewReader(body))
	if err != nil {
		return err
	}
	req.Header.Set("Content-Type", typ)
	req.Header.Set("X-Zotero-Connector-API-Version", "3")
	res, err := c.HTTP.Do(req)
	if err != nil {
		if ctx.Err() != nil {
			return ctx.Err()
		}
		return ErrNotRunning
	}
	defer res.Body.Close()
	b, err := io.ReadAll(io.LimitReader(res.Body, 64<<20))
	if err != nil {
		return err
	}
	if res.StatusCode >= 300 {
		return fmt.Errorf("Zotero answered %s: %s", res.Status, strings.TrimSpace(string(b)))
	}
	if out == nil {
		return nil
	}
	return json.Unmarshal(b, out)
}

// Search finds the library's sources whose title, authors or year contain
// query (Zotero's "Title, Creator, Year" search), in collection in (and its
// subcollections) unless in is nil; an empty query finds every source there
// is (in a collection only: the whole library is too many to list). Sources
// without a citation key are left out.
func (c *Client) Search(ctx context.Context, query string, in *Collection) ([]Source, error) {
	terms := [][]any{
		{"ignore_feeds"},
		{"itemType", "isNot", "attachment"},
		{"itemType", "isNot", "note"},
		{"itemType", "isNot", "annotation"},
	}
	if in != nil {
		// recursive must come before the collection it applies to.
		terms = append(terms, []any{"libraryID", "is", in.Library}, []any{"recursive", "true", ""}, []any{"collection", "is", in.Key})
	} else if query == "" {
		return []Source{}, nil
	}
	if query != "" {
		terms = append(terms, []any{"quicksearch-titleCreatorYear", "contains", query})
	}
	var items []cslItem
	if err := c.call(ctx, "item.search", []any{terms}, &items); err != nil {
		return nil, err
	}
	out := []Source{}
	for _, it := range items {
		if it.Citekey == "" {
			continue
		}
		out = append(out, it.source())
		if len(out) == maxResults {
			break
		}
	}
	return out, nil
}

// Export is the sources of keys in library (a group's name; "" for My
// Library), as BibLaTeX. Keys the library lacks are a *NotFoundError.
func (c *Client) Export(ctx context.Context, keys []string, library string) ([]byte, error) {
	params := []any{keys, "Better BibLaTeX"}
	if library != "" {
		params = append(params, library)
	}
	var s string
	if err := c.call(ctx, "item.export", params, &s); err != nil {
		var rpc *rpcError
		if errors.As(err, &rpc) {
			for _, line := range strings.Split(rpc.msg, "\n") {
				if list, ok := strings.CutPrefix(line, "not found: "); ok {
					return nil, &NotFoundError{Keys: strings.Split(list, ", ")}
				}
			}
		}
		return nil, err
	}
	return []byte(s), nil
}

// NotFoundError names keys the library has no source for.
type NotFoundError struct{ Keys []string }

func (e *NotFoundError) Error() string {
	return "Zotero has no source with the citation key " + strings.Join(e.Keys, ", ")
}

// rpcError is an error Better BibTeX answered with.
type rpcError struct{ msg string }

func (e *rpcError) Error() string { return "Better BibTeX: " + e.msg }

// cslItem is an item as item.search returns it: CSL-JSON, with its key and
// library.
type cslItem struct {
	Citekey   string `json:"citekey"`
	Library   string `json:"library"`
	Type      string `json:"type"`
	Title     string `json:"title"`
	Container string `json:"container-title"`
	Author    []struct {
		Family  string `json:"family"`
		Given   string `json:"given"`
		Literal string `json:"literal"`
	} `json:"author"`
	Editor []struct {
		Family  string `json:"family"`
		Literal string `json:"literal"`
	} `json:"editor"`
	Issued struct {
		DateParts [][]any `json:"date-parts"`
		Literal   string  `json:"literal"`
	} `json:"issued"`
}

func (it cslItem) source() Source {
	var names []string
	for _, a := range it.Author {
		names = append(names, firstOf(a.Family, a.Literal, a.Given))
	}
	if len(names) == 0 {
		for _, e := range it.Editor {
			names = append(names, firstOf(e.Family, e.Literal))
		}
	}
	authors := strings.Join(names, ", ")
	if len(names) > 3 {
		authors = names[0] + " et al."
	} else if len(names) > 1 {
		authors = strings.Join(names[:len(names)-1], ", ") + " & " + names[len(names)-1]
	}
	year := it.Issued.Literal
	if len(it.Issued.DateParts) > 0 && len(it.Issued.DateParts[0]) > 0 {
		switch y := it.Issued.DateParts[0][0].(type) {
		case float64:
			year = strconv.Itoa(int(y))
		case string:
			year = y
		}
	}
	return Source{Key: it.Citekey, Title: it.Title, Authors: authors, Year: year, Type: it.Type, In: it.Container, Library: it.Library}
}

func firstOf(xs ...string) string {
	for _, x := range xs {
		if x = strings.TrimSpace(x); x != "" {
			return x
		}
	}
	return ""
}

// call calls method with params and reads its result into out.
func (c *Client) call(ctx context.Context, method string, params []any, out any) error {
	body, err := json.Marshal(map[string]any{"jsonrpc": "2.0", "id": 1, "method": method, "params": params})
	if err != nil {
		return err
	}
	req, err := http.NewRequestWithContext(ctx, http.MethodPost, c.URL, bytes.NewReader(body))
	if err != nil {
		return err
	}
	req.Header.Set("Content-Type", "application/json")
	req.Header.Set("Accept", "application/json")
	res, err := c.HTTP.Do(req)
	if err != nil {
		if ctx.Err() != nil {
			return ctx.Err()
		}
		return ErrNotRunning
	}
	defer res.Body.Close()
	b, err := io.ReadAll(io.LimitReader(res.Body, 64<<20))
	if err != nil {
		return err
	}
	// Zotero answers paths no add-on serves with 404 "No endpoint found".
	if res.StatusCode == http.StatusNotFound {
		return ErrNoBBT
	}
	var reply struct {
		Result json.RawMessage `json:"result"`
		Error  *struct {
			Message string `json:"message"`
		} `json:"error"`
	}
	if err := json.Unmarshal(b, &reply); err != nil {
		return fmt.Errorf("Better BibTeX answered %s: %s", res.Status, strings.TrimSpace(string(b)))
	}
	if reply.Error != nil {
		return &rpcError{reply.Error.Message}
	}
	return json.Unmarshal(reply.Result, out)
}
