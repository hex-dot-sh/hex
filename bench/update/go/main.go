// One request reads a JSON record, updates it, and sends it back, as
// bench/update/hex (T194). The decoded struct is changed in place, which
// is what a Go handler does. Written for Go 1.19.
package main

import (
	"encoding/json"
	"io"
	"net/http"
	"os"
	"strconv"
)

type item struct {
	ID    int      `json:"id"`
	Name  string   `json:"name"`
	Count int      `json:"count"`
	Note  string   `json:"note"`
	Tags  []string `json:"tags"`
}

func update(w http.ResponseWriter, r *http.Request) {
	raw, err := io.ReadAll(io.LimitReader(r.Body, 1<<20))
	if err != nil {
		http.Error(w, "bad body", http.StatusBadRequest)
		return
	}
	var got item
	if err := json.Unmarshal(raw, &got); err != nil {
		http.Error(w, "bad json", http.StatusBadRequest)
		return
	}
	got.Count++
	got.Name += "!"
	body, err := json.Marshal(got)
	if err != nil {
		http.Error(w, "bad json", http.StatusInternalServerError)
		return
	}
	w.Header().Set("Content-Type", "application/json")
	w.Header().Set("Content-Length", strconv.Itoa(len(body)))
	w.Write(body)
}

func main() {
	port := "8080"
	if len(os.Args) > 1 {
		port = os.Args[1]
	}
	mux := http.NewServeMux()
	mux.HandleFunc("/update", update)
	if err := http.ListenAndServe(":"+port, mux); err != nil {
		panic(err)
	}
}
