// Direct query benchmark for bench/db/run.sh. No HTTP. Each goroutine
// keeps its own connection for the whole run. Postgres is pgx; SQLite is
// the C library through go-sqlite3, the same engine hex/sqlite bundles.
package main

import (
	"context"
	"database/sql"
	"fmt"
	"os"
	"strconv"
	"sync"
	"sync/atomic"
	"time"

	"github.com/jackc/pgx/v5"
	_ "github.com/mattn/go-sqlite3"
)

func next(state int) int { return (state * 48271) % 2147483647 }

type query func(id int) error

func loop(q query, per, seconds, seed int) int64 {
	state := seed
	for i := 0; i < 20; i++ {
		for j := 0; j < per; j++ {
			state = next(state)
			if err := q(1 + state%10000); err != nil {
				panic(err)
			}
		}
	}
	var n int64
	deadline := time.Now().Add(time.Duration(seconds) * time.Second)
	for time.Now().Before(deadline) {
		for j := 0; j < per; j++ {
			state = next(state)
			if err := q(1 + state%10000); err != nil {
				panic(err)
			}
		}
		n += int64(per)
	}
	return n
}

func postgres(per, seconds, workers int) int64 {
	ctx := context.Background()
	var wg sync.WaitGroup
	var total atomic.Int64
	errc := make(chan error, workers)
	for w := 1; w <= workers; w++ {
		wg.Add(1)
		go func(seed int) {
			defer wg.Done()
			conn, err := pgx.Connect(ctx, os.Getenv("DATABASE_URL"))
			if err != nil {
				errc <- err
				return
			}
			defer conn.Close(ctx)
			const sql = "SELECT id, randomnumber FROM world WHERE id = $1"
			n := loop(func(id int) error {
				var a, b int32
				return conn.QueryRow(ctx, sql, id).Scan(&a, &b)
			}, per, seconds, seed)
			total.Add(n)
		}(w*997 + 1)
	}
	wg.Wait()
	select {
	case err := <-errc:
		panic(err)
	default:
		return total.Load()
	}
}

func sqlite(per, seconds, workers int) int64 {
	path := os.Getenv("SQLITE_PATH")
	var wg sync.WaitGroup
	var total atomic.Int64
	errc := make(chan error, workers)
	for w := 1; w <= workers; w++ {
		wg.Add(1)
		go func(seed int) {
			defer wg.Done()
			db, err := sql.Open("sqlite3", path+"?_busy_timeout=5000")
			if err != nil {
				errc <- err
				return
			}
			defer db.Close()
			db.SetMaxOpenConns(1)
			stmt, err := db.Prepare("SELECT id, randomnumber FROM world WHERE id = ?")
			if err != nil {
				errc <- err
				return
			}
			defer stmt.Close()
			n := loop(func(id int) error {
				var a, b int
				return stmt.QueryRow(id).Scan(&a, &b)
			}, per, seconds, seed)
			total.Add(n)
		}(w*997 + 1)
	}
	wg.Wait()
	select {
	case err := <-errc:
		panic(err)
	default:
		return total.Load()
	}
}

func main() {
	if len(os.Args) != 5 {
		fmt.Fprintln(os.Stderr, "usage: db-go <postgres|sqlite> <single|queries20> <seconds> <workers>")
		os.Exit(2)
	}
	engine, test := os.Args[1], os.Args[2]
	seconds, err1 := strconv.Atoi(os.Args[3])
	workers, err2 := strconv.Atoi(os.Args[4])
	if err1 != nil || err2 != nil || seconds < 1 || workers < 1 {
		fmt.Fprintln(os.Stderr, "seconds and workers must be positive integers")
		os.Exit(2)
	}
	per := 1
	if test == "queries20" {
		per = 20
	}
	var n int64
	switch engine {
	case "postgres":
		n = postgres(per, seconds, workers)
	case "sqlite":
		n = sqlite(per, seconds, workers)
	default:
		fmt.Fprintf(os.Stderr, "unknown engine %s\n", engine)
		os.Exit(2)
	}
	fmt.Println(n)
}
