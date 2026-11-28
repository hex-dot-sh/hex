package main

import (
	"fmt"
	"os"
	"strconv"
	"sync"
)

func main() {
	mode := os.Args[1]
	n, _ := strconv.Atoi(os.Args[2])
	total := 0
	switch mode {
	case "both":
		for i := 0; i < n; i++ {
			var wg sync.WaitGroup
			var a, b int
			wg.Add(2)
			go func() { a = i % 3; wg.Done() }()
			go func() { b = i % 5; wg.Done() }()
			wg.Wait()
			total += a + b
		}
	case "one":
		for i := 0; i < n; i++ {
			var wg sync.WaitGroup
			wg.Add(1)
			go func() { wg.Done() }()
			wg.Wait()
			total += i % 3
		}
	}
	fmt.Println(total)
}
