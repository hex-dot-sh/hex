// Arrays of records in Go (T229), as bench/records/hex/records.hex: a
// []point stores the records flat. Strings are shared when a record is
// copied. Written as Go is usually written: append, slices.SortFunc.
//
//	records <part> <n> <rounds>
package main

import (
	"cmp"
	"fmt"
	"os"
	"slices"
	"strconv"
)

type point struct{ id, x, y, key int }

type user struct {
	id    int
	name  string
	score int
}

func makePoint(i, n int) point { return point{i, i * 3 % 1000, i * 7 % 1000, i * 7919 % n} }

func points(n int) []point {
	var xs []point
	for i := 0; i < n; i++ {
		xs = append(xs, makePoint(i, n))
	}
	return xs
}

func build(n, rounds int) int {
	total := 0
	for r := 0; r < rounds; r++ {
		xs := points(n)
		total += len(xs) + xs[n-1].x
	}
	return total
}

func read(n, rounds int) int {
	xs := points(n)
	total := 0
	for r := 0; r < rounds; r++ {
		for i := range xs {
			total += xs[i].x
		}
	}
	return total
}

func update(n, rounds int) int {
	xs := points(n)
	for r := 0; r < rounds; r++ {
		for i := range xs {
			xs[i].y = (xs[i].y + xs[i].x) % 1000
		}
	}
	total := 0
	for i := range xs {
		total += xs[i].y
	}
	return total
}

func mapfilter(n, rounds int) int {
	xs := points(n)
	total := 0
	for round := 1; round <= rounds; round++ {
		var ys []point
		for _, p := range xs {
			p.x += round
			if p.x%2 == 0 {
				ys = append(ys, p)
			}
		}
		total += len(ys) + ys[0].x
	}
	return total
}

func sortPart(n, rounds int) int {
	xs := points(n)
	total := 0
	for r := 0; r < rounds; r++ {
		ys := slices.Clone(xs)
		slices.SortFunc(ys, func(a, b point) int { return cmp.Compare(a.key, b.key) })
		total += ys[0].id + ys[n/2].id + ys[n-1].id
	}
	return total
}

func stringsPart(n, rounds int) int {
	xs := make([]user, 0, n)
	for i := 0; i < n; i++ {
		xs = append(xs, user{i, "user number " + strconv.Itoa(i), 0})
	}
	total := 0
	for round := 1; round <= rounds; round++ {
		ys := make([]user, len(xs))
		for i, u := range xs {
			u.score += round
			ys[i] = u
		}
		for i := range ys {
			total += len(ys[i].name) + ys[i].score%7
		}
	}
	return total
}

func arg(i int, def int) int {
	if len(os.Args) > i {
		if v, err := strconv.Atoi(os.Args[i]); err == nil {
			return v
		}
	}
	return def
}

func main() {
	part := "read"
	if len(os.Args) > 1 {
		part = os.Args[1]
	}
	n, rounds := arg(2, 100000), arg(3, 10)
	var total int
	switch part {
	case "build":
		total = build(n, rounds)
	case "read":
		total = read(n, rounds)
	case "update":
		total = update(n, rounds)
	case "mapfilter":
		total = mapfilter(n, rounds)
	case "sort":
		total = sortPart(n, rounds)
	case "strings":
		total = stringsPart(n, rounds)
	default:
		fmt.Fprintln(os.Stderr, "unknown part", part)
		os.Exit(1)
	}
	fmt.Println(total)
}
