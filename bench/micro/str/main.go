package main

import (
	"fmt"
	"os"
	"strconv"
	"strings"
)

func pieces(n int) []string {
	xs := []string{}
	for i := 0; i < n; i++ {
		xs = append(xs, "item"+strconv.Itoa(i))
	}
	return xs
}

func main() {
	mode := os.Args[1]
	n, _ := strconv.Atoi(os.Args[2])
	total := 0
	switch mode {
	case "interp":
		for i := 0; i < n; i++ {
			s := fmt.Sprintf("user-%d:%d", i, i*2)
			total += len(s)
		}
	case "interp2":
		for i := 0; i < n; i++ {
			s := "user-" + strconv.Itoa(i) + ":" + strconv.Itoa(i*2)
			total += len(s)
		}
	case "join":
		xs := pieces(n)
		for k := 0; k < 10; k++ {
			total += len(strings.Join(xs, ","))
		}
	case "split":
		text := strings.Join(pieces(n), ",")
		for k := 0; k < 10; k++ {
			total += len(strings.Split(text, ","))
		}
	case "slice":
		text := "the quick brown fox jumps over the lazy dog, again and again and again"
		for i := 0; i < n; i++ {
			a := i % 20
			s := text[a : a+5+i%30]
			total += len(s)
		}
	case "indexOf":
		text := strings.Repeat("abcdefghij", 100) + "needle" + strings.Repeat("xyz", 10)
		for i := 0; i < n; i++ {
			needle := "zzzz"
			if i%2 == 0 {
				needle = "needle"
			}
			total += strings.Index(text, needle)
		}
	case "cmp":
		xs := pieces(1000)
		for i := 0; i < n; i++ {
			a := xs[i%1000]
			b := xs[(i*7+1)%1000]
			if a == b {
				total += 1
			}
			if a < b {
				total += 2
			}
		}
	case "build":
		acc := ""
		for i := 0; i < n; i++ {
			acc = acc + "row " + strconv.Itoa(i) + ";"
		}
		total = len(acc)
	case "buildJoin":
		var sb strings.Builder
		for i := 0; i < n; i++ {
			sb.WriteString("row ")
			sb.WriteString(strconv.Itoa(i))
			sb.WriteString(";")
		}
		total = len(sb.String())
	case "upper":
		for i := 0; i < n; i++ {
			s := strings.ToUpper("Hello World " + strconv.Itoa(i%10))
			if strings.HasPrefix(s, "HELLO") {
				total += len(strings.TrimSpace(s))
			}
		}
	case "replace":
		text := "a-b-c-d-e-f-g-h-i-j-k-l-m-n-o-p"
		for i := 0; i < n; i++ {
			total += len(strings.ReplaceAll(text, "-", "+"))
		}
	case "chars":
		text := strings.Repeat("hello, world ", 100)
		for i := 0; i < n; i++ {
			for _, c := range text {
				if c == 'o' {
					total++
				}
			}
		}
	case "toStr":
		for i := 0; i < n; i++ {
			total += len(strconv.Itoa(i * 7919))
		}
	case "parse":
		xs := make([]string, 1000)
		for i := range xs {
			xs[i] = strconv.Itoa(i * 7919)
		}
		for i := 0; i < n; i++ {
			v, _ := strconv.Atoi(xs[i%1000])
			total += v
		}
	}
	fmt.Println(total)
}
