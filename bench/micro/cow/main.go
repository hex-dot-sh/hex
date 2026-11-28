package main

import (
	"fmt"
	"os"
	"slices"
	"strconv"
)

type point struct {
	x, y  int
	label string
}
type item struct {
	id, count int
	tags      []string
}
type state struct {
	items []item
	total int
	name  string
}

//go:noinline
func bump(xs []int, i int) []int { xs[i]++; return xs }

//go:noinline
func peek(xs []int, i int) int { return xs[i] }

func main() {
	mode := os.Args[1]
	n, _ := strconv.Atoi(os.Args[2])
	r := 0
	switch mode {
	case "field", "spread":
		p := point{0, 0, "origin point"}
		for i := 0; i < n; i++ {
			p.x += i % 3
			p.y++
		}
		r = p.x + p.y
	case "arrRec", "arrRecSpread":
		ps := make([]point, 1000)
		for i := range ps {
			ps[i] = point{i, 0, "p"}
		}
		for i := 0; i < n; i++ {
			k := i % 1000
			ps[k].y = ps[k].y + 1
		}
		r = ps[7].y + ps[999].y
	case "nested":
		st := state{items: make([]item, 1000), name: "state"}
		for i := range st.items {
			st.items[i] = item{id: i}
		}
		for i := 0; i < n; i++ {
			k := i % 1000
			st.items[k].count = st.items[k].count + 1
			st.total++
		}
		r = st.items[7].count + st.total
	case "nestedPush":
		st := state{items: make([]item, 100), name: "state"}
		for i := 0; i < n; i++ {
			k := i % 100
			st.items[k].tags = append(st.items[k].tags, "t")
		}
		r = len(st.items[7].tags)
	case "passReturn":
		xs := make([]int, 100000)
		for i := 0; i < n; i++ {
			xs = bump(xs, i%100000)
		}
		r = xs[5] + xs[99999]
	case "passRead":
		xs := make([]int, 100000)
		for i := range xs {
			xs[i] = i
		}
		for i := 0; i < n; i++ {
			r += peek(xs, i%100000) % 3
		}
	case "closure":
		counts := make([]int, 16)
		idx := make([]int, 1000)
		for i := range idx {
			idx[i] = i % 16
		}
		for j := 0; j < n/1000; j++ {
			for _, k := range idx {
				counts[k]++
			}
		}
		r = counts[3] + counts[15]
	case "snapshot":
		xs := make([]int, 10000)
		for i := range xs {
			xs[i] = 1
		}
		for i := 0; i < n; i++ {
			before := slices.Clone(xs)
			xs[i%10000] = i
			r += before[i%10000] % 2
		}
		r += xs[0]
	case "mapOfArrays":
		m := map[int][]int{}
		for k := 0; k < 100; k++ {
			m[k] = []int{}
		}
		for i := 0; i < n; i++ {
			k := i % 100
			m[k] = append(m[k], i)
		}
		r = len(m[7])
	}
	fmt.Println(r)
}
