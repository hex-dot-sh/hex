package main

import (
	"fmt"
	"os"
	"strconv"
)

func keysOf(n int) []string {
	xs := make([]string, n)
	for i := range xs {
		xs[i] = "key-" + strconv.Itoa(i*31)
	}
	return xs
}

func main() {
	mode := os.Args[1]
	n, _ := strconv.Atoi(os.Args[2])
	total := 0
	switch mode {
	case "intInsert":
		m := map[int]int{}
		for i := 0; i < n; i++ {
			m[i*7] = i
		}
		total = len(m)
	case "intLookup":
		m := map[int]int{}
		for i := 0; i < n; i++ {
			m[i*7] = i
		}
		for round := 0; round < 5; round++ {
			for i := 0; i < n; i++ {
				if v, ok := m[i*7+round%2]; ok {
					total += v % 3
				} else {
					total++
				}
			}
		}
	case "intHas":
		m := map[int]int{}
		for i := 0; i < n; i++ {
			m[i*7] = i
		}
		for round := 0; round < 5; round++ {
			for i := 0; i < n; i++ {
				if _, ok := m[i*7+round%2]; ok {
					total++
				}
			}
		}
	case "intDelete":
		m := map[int]int{}
		for i := 0; i < n; i++ {
			m[i] = i
		}
		for i := 0; i < n; i++ {
			if i%2 == 0 {
				if _, ok := m[i]; ok {
					delete(m, i)
					total++
				}
			}
		}
		total += len(m)
	case "counter":
		m := map[int]int{}
		for i := 0; i < n; i++ {
			m[(i*7919)%1000]++
		}
		total = m[7] + len(m)
	case "strInsert":
		keys := keysOf(n)
		m := map[string]int{}
		for i := 0; i < n; i++ {
			m[keys[i]] = i
		}
		total = len(m)
	case "strLookup":
		keys := keysOf(n)
		m := map[string]int{}
		for i := 0; i < n; i++ {
			m[keys[i]] = i
		}
		for round := 0; round < 5; round++ {
			for i := 0; i < n; i++ {
				if v, ok := m[keys[i]]; ok {
					total += v % 3
				} else {
					total++
				}
			}
		}
	case "strCounter":
		keys := keysOf(1000)
		m := map[string]int{}
		for i := 0; i < n; i++ {
			m[keys[(i*7919)%1000]]++
		}
		total = m["key-217"] + len(m)
	case "iterate", "forEach":
		m := map[int]int{}
		for i := 0; i < n; i++ {
			m[i] = i * 2
		}
		for r := 0; r < 10; r++ {
			for k, v := range m {
				total += (k + v) % 5
			}
		}
	case "setAdd":
		s := map[int]struct{}{}
		for i := 0; i < n; i++ {
			s[i*3] = struct{}{}
		}
		for i := 0; i < n; i++ {
			if _, ok := s[i]; ok {
				total++
			}
		}
		total += len(s)
	case "setStr":
		keys := keysOf(n)
		s := map[string]struct{}{}
		for i := 0; i < n; i++ {
			s[keys[i]] = struct{}{}
		}
		for i := 0; i < n; i++ {
			if _, ok := s[keys[(i*3)%n]]; ok {
				total++
			}
		}
		total += len(s)
	}
	fmt.Println(total)
}
