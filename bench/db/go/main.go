// TechEmpower-style single and multiple database queries with net/http
// and pgx v5, to compare with bench/db/hex (T136). As in Hex, the count of
// the multiple test is in the path, /queries/20.
package main

import (
	"context"
	"encoding/json"
	"math/rand/v2"
	"net/http"
	"os"
	"strconv"
	"strings"

	"github.com/jackc/pgx/v5/pgxpool"
)

type world struct {
	ID           int32 `json:"id"`
	RandomNumber int32 `json:"randomNumber"`
}

const query = "SELECT id, randomnumber FROM world WHERE id = $1"

func one(ctx context.Context, db *pgxpool.Pool) (world, error) {
	var w world
	err := db.QueryRow(ctx, query, rand.IntN(10000)+1).Scan(&w.ID, &w.RandomNumber)
	return w, err
}

func count(text string) int {
	n, err := strconv.Atoi(text)
	switch {
	case err != nil || n < 1:
		return 1
	case n > 500:
		return 500
	}
	return n
}

func main() {
	port := "8080"
	if len(os.Args) > 1 {
		port = os.Args[1]
	}
	db, err := pgxpool.New(context.Background(), os.Getenv("DATABASE_URL"))
	if err != nil {
		panic(err)
	}
	mux := http.NewServeMux()
	mux.HandleFunc("/db", func(w http.ResponseWriter, r *http.Request) {
		row, err := one(r.Context(), db)
		if err != nil {
			http.Error(w, err.Error(), 500)
			return
		}
		body, _ := json.Marshal(row)
		w.Header().Set("Content-Type", "application/json")
		w.Write(body)
	})
	mux.HandleFunc("/queries/", func(w http.ResponseWriter, r *http.Request) {
		n := count(strings.TrimPrefix(r.URL.Path, "/queries/"))
		rows := make([]world, n)
		for i := range rows {
			row, err := one(r.Context(), db)
			if err != nil {
				http.Error(w, err.Error(), 500)
				return
			}
			rows[i] = row
		}
		body, _ := json.Marshal(rows)
		w.Header().Set("Content-Type", "application/json")
		w.Write(body)
	})
	if err := http.ListenAndServe(":"+port, mux); err != nil {
		panic(err)
	}
}
