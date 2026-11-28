package main

import (
	"cmp"
	"fmt"
	"os"
	"slices"
	"strconv"
)

type user struct {
	id    int
	name  string
	score int
}

func rng(s int) int { return (s*1103515245 + 12345) % 2147483648 }
func randoms(n int) []int {
	xs := []int{}
	s := 42
	for i := 0; i < n; i++ {
		s = rng(s)
		xs = append(xs, s)
	}
	return xs
}

func mapI(xs []int, f func(int) int) []int {
	out := make([]int, 0, len(xs))
	for _, x := range xs {
		out = append(out, f(x))
	}
	return out
}
func filterI(xs []int, f func(int) bool) []int {
	out := []int{}
	for _, x := range xs {
		if f(x) {
			out = append(out, x)
		}
	}
	return out
}
func reduceI(xs []int, init int, f func(int, int) int) int {
	acc := init
	for _, x := range xs {
		acc = f(acc, x)
	}
	return acc
}

func main() {
	mode := os.Args[1]
	n, _ := strconv.Atoi(os.Args[2])
	total := 0
	switch mode {
	case "push":
		for round := 0; round < 10; round++ {
			xs := []int{}
			for i := 0; i < n; i++ {
				xs = append(xs, i+round)
			}
			total += len(xs) + xs[n/2]
		}
	case "chain":
		xs := randoms(n)
		for round := 0; round < 20; round++ {
			total += reduceI(filterI(mapI(xs, func(x int) int { return x%1000 + round }), func(x int) bool { return x%3 != 0 }), 0, func(a, x int) int { return a + x })
		}
	case "forEach", "forIn":
		xs := randoms(n)
		for k := 0; k < 50; k++ {
			for _, x := range xs {
				total += x % 7
			}
		}
	case "index":
		xs := make([]int, n)
		for round := 0; round < 50; round++ {
			for i := 0; i < n; i++ {
				xs[i] = xs[i] + i%5 + round
			}
			for i := 0; i < n; i++ {
				total += xs[(i*7)%n] % 3
			}
		}
	case "sortInt", "sortInPlace":
		xs := randoms(n)
		slices.SortStableFunc(xs, func(a, b int) int { return cmp.Compare(a, b) })
		total = xs[0]%1000 + xs[n/2]%1000 + xs[n-1]%1000
	case "sortStr":
		r := randoms(n)
		xs := make([]string, n)
		for i, x := range r {
			xs[i] = "key-" + strconv.Itoa(x%100000)
		}
		slices.SortStableFunc(xs, func(a, b string) int { return cmp.Compare(a, b) })
		total = len(xs[0]) + len(xs[n/2]) + len(xs[n-1])
	case "sortRec":
		r := randoms(n)
		xs := make([]user, n)
		for i, x := range r {
			xs[i] = user{i, "user" + strconv.Itoa(i%100), x % 10000}
		}
		slices.SortStableFunc(xs, func(a, b user) int { return cmp.Compare(a.score, b.score) })
		total = xs[0].id + xs[n/2].id + xs[n-1].id
	case "concat":
		xs := randoms(n)
		ys := randoms(n)
		for k := 0; k < 20; k++ {
			zs := slices.Concat(xs, ys)
			total += len(zs) + zs[n]%10
		}
	case "includes":
		xs := make([]int, 1000)
		for i := range xs {
			xs[i] = i * 3
		}
		for i := 0; i < n; i++ {
			if slices.Contains(xs, i%3000) {
				total++
			}
			j := slices.Index(xs, i%2500)
			if j >= 0 {
				total += j
			}
		}
	case "includesStr":
		xs := make([]string, 100)
		for i := range xs {
			xs[i] = "name-" + strconv.Itoa(i*3)
		}
		for i := 0; i < n; i++ {
			if slices.Contains(xs, xs[(i*7)%100]) {
				total++
			}
			if slices.Contains(xs, "name-zzzz") {
				total++
			}
		}
	case "grid":
		g := make([][]int, n)
		for i := range g {
			g[i] = make([]int, n)
		}
		for round := 0; round < 20; round++ {
			for y := 0; y < n; y++ {
				for x := 0; x < n; x++ {
					g[y][x] = g[y][x] + x + y + round
				}
			}
		}
		for y := 0; y < n; y++ {
			total += g[y][(y*3)%n]
		}
	case "slice":
		xs := randoms(1000)
		for i := 0; i < n; i++ {
			part := slices.Clone(xs[i%500 : i%500+100])
			total += part[50] % 10
		}
	case "find":
		xs := make([]user, 1000)
		for i := range xs {
			xs[i] = user{i, "u", i * 2}
		}
		for i := 0; i < n; i++ {
			want := i % 1000
			j := slices.IndexFunc(xs, func(u user) bool { return u.id == want })
			if j >= 0 {
				total += xs[j].score
			}
		}
	}
	fmt.Println(total)
}
