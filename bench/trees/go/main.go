// Binary trees in Go, single-threaded, as bench/trees/hex/trees.hex.
// Each node and each leaf is its own allocation, as Rust's Box, with no
// sync.Pool. Written for Go 1.19.
package main

import (
	"fmt"
	"os"
	"strconv"
)

type tree struct {
	leaf        bool
	left, right *tree
}

func makeTree(depth int) *tree {
	if depth == 0 {
		return &tree{left: &tree{leaf: true}, right: &tree{leaf: true}}
	}
	return &tree{left: makeTree(depth - 1), right: makeTree(depth - 1)}
}

func check(t *tree) int {
	if t.leaf {
		return 0
	}
	return 1 + check(t.left) + check(t.right)
}

func main() {
	n := 18
	if len(os.Args) > 1 {
		if v, err := strconv.Atoi(os.Args[1]); err == nil {
			n = v
		}
	}
	maxDepth := n
	if maxDepth < 6 {
		maxDepth = 6
	}
	stretch := maxDepth + 1
	fmt.Printf("stretch tree of depth %d\t check: %d\n", stretch, check(makeTree(stretch)))
	long := makeTree(maxDepth)
	for depth := 4; depth <= maxDepth; depth += 2 {
		iterations := 1 << (maxDepth - depth + 4)
		total := 0
		for i := 0; i < iterations; i++ {
			total += check(makeTree(depth))
		}
		fmt.Printf("%d\t trees of depth %d\t check: %d\n", iterations, depth, total)
	}
	fmt.Printf("long lived tree of depth %d\t check: %d\n", maxDepth, check(long))
}
