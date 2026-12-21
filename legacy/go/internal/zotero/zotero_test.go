package zotero

import (
	"context"
	"encoding/json"
	"io"
	"net/http"
	"net/http/httptest"
	"slices"
	"testing"
)

// Subcollections are named with the collections they're in; a top-level
// one's parentCollection is false.
func TestCollections(t *testing.T) {
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		w.Write([]byte(`{"jsonrpc":"2.0","id":1,"result":[
			{"id":1,"name":"My Library","collections":[
				{"key":"C","name":"ch1","parentCollection":"B"},
				{"key":"B","name":"Thesis","parentCollection":false},
				{"key":"A","name":"articles","parentCollection":false}]},
			{"id":2,"name":"Lab","collections":[]}]}`))
	}))
	defer srv.Close()
	got, err := (&Client{URL: srv.URL, HTTP: srv.Client()}).Collections(context.Background())
	if err != nil {
		t.Fatal(err)
	}
	want := []Collection{
		{Library: "My Library", Key: "A", Name: "articles", Path: "My Library / articles"},
		{Library: "My Library", Key: "B", Name: "Thesis", Path: "My Library / Thesis"},
		{Library: "My Library", Key: "C", Name: "Thesis / ch1", Path: "My Library / Thesis / ch1"},
	}
	if !slices.Equal(got, want) {
		t.Errorf("got %v, want %v", got, want)
	}
}

// A source is placed in its collections and every one they're in.
func TestPlacement(t *testing.T) {
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		w.Write([]byte(`{"jsonrpc":"2.0","id":1,"result":{"smith2020":[
			{"key":"C","name":"ch1","parentCollection":{"key":"B","name":"Thesis","parentCollection":false}},
			{"key":"A","name":"articles","parentCollection":false}]}}`))
	}))
	defer srv.Close()
	got, err := (&Client{URL: srv.URL, HTTP: srv.Client()}).Placement(context.Background(), []string{"smith2020", "doe2019"})
	if err != nil {
		t.Fatal(err)
	}
	if _, ok := got["doe2019"]; ok || !slices.Equal(got["smith2020"], []string{"C", "B", "A"}) {
		t.Errorf("got %v", got)
	}
}

// Imported sources are moved into the collection whose path the connector's
// depth-first targets spell out, not a same-named one elsewhere.
func TestImportTarget(t *testing.T) {
	var moved map[string]string
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		switch r.URL.Path {
		case "/import":
			w.WriteHeader(http.StatusCreated)
			w.Write([]byte(`[]`))
		case "/getSelectedCollection":
			w.Write([]byte(`{"targets":[
				{"id":"L1","name":"My Library","level":0},
				{"id":"C1","name":"Thesis","level":1},
				{"id":"C2","name":"ch1","level":2},
				{"id":"C3","name":"Other","level":1},
				{"id":"C4","name":"ch1","level":2}]}`))
		case "/updateSession":
			b, _ := io.ReadAll(r.Body)
			json.Unmarshal(b, &moved)
			w.Write([]byte(`{}`))
		}
	}))
	defer srv.Close()
	c := &Client{Connector: srv.URL + "/", HTTP: srv.Client()}
	if err := c.Import(context.Background(), []byte("@book{a,}"), &Collection{Path: "My Library / Other / ch1"}); err != nil {
		t.Fatal(err)
	}
	if moved["target"] != "C4" || moved["sessionID"] == "" {
		t.Errorf("moved %v, want target C4", moved)
	}
}
