package main

import (
	"cmp"
	"fmt"
	"math"
	"math/big"
	"os"
	"strconv"
)

type expr struct {
	tag     int // 0 Num 1 Var 2 Add 3 Mul 4 Neg 5 If
	n       int
	a, b, c *expr
}

func build(depth, seed int) *expr {
	if depth == 0 {
		if seed%2 == 0 {
			return &expr{tag: 0, n: seed % 10}
		}
		return &expr{tag: 1, n: seed % 4}
	}
	switch seed % 4 {
	case 0:
		return &expr{tag: 2, a: build(depth-1, seed*3+1), b: build(depth-1, seed*5+2)}
	case 1:
		return &expr{tag: 3, a: build(depth-1, seed*7+3), b: build(depth-1, seed+1)}
	case 2:
		return &expr{tag: 4, a: build(depth-1, seed*3+2)}
	default:
		return &expr{tag: 5, a: build(depth-1, seed+3), b: build(depth-1, seed*2+1), c: build(depth-1, seed*3)}
	}
}

func eval(e *expr, env []int) int {
	switch e.tag {
	case 0:
		return e.n
	case 1:
		return env[e.n]
	case 2:
		return (eval(e.a, env) + eval(e.b, env)) % 1000003
	case 3:
		return eval(e.a, env) * eval(e.b, env) % 1000003
	case 4:
		return -eval(e.a, env)
	default:
		if eval(e.a, env)%2 == 0 {
			return eval(e.b, env)
		}
		return eval(e.c, env)
	}
}

func simplify(e *expr) *expr {
	switch e.tag {
	case 2:
		if e.a.tag == 0 && e.a.n == 0 {
			return simplify(e.b)
		}
		return &expr{tag: 2, a: simplify(e.a), b: simplify(e.b)}
	case 3:
		if e.a.tag == 0 && e.a.n == 1 {
			return simplify(e.b)
		}
		return &expr{tag: 3, a: simplify(e.a), b: simplify(e.b)}
	case 4:
		if e.a.tag == 4 {
			return simplify(e.a.a)
		}
		return &expr{tag: 4, a: simplify(e.a)}
	case 5:
		return &expr{tag: 5, a: simplify(e.a), b: simplify(e.b), c: simplify(e.c)}
	}
	return e
}

func size(e *expr) int {
	switch e.tag {
	case 0, 1:
		return 1
	case 2, 3:
		return 1 + size(e.a) + size(e.b)
	case 4:
		return 1 + size(e.a)
	default:
		return 1 + size(e.a) + size(e.b) + size(e.c)
	}
}

type perr struct {
	kind int
	v    int
}

func (p *perr) Error() string { return "e" }

//go:noinline
func checked(x int) (int, error) {
	if x < 0 {
		return 0, &perr{0, 0}
	} else if x > 1000000000 {
		return 0, &perr{1, x}
	}
	return x, nil
}

func step(x int) (int, error) {
	a, err := checked(x)
	if err != nil {
		return 0, err
	}
	b, err := checked(a + 1)
	if err != nil {
		return 0, err
	}
	c, err := checked(b * 2)
	if err != nil {
		return 0, err
	}
	return c % 1000, nil
}

func half(x int) (int, bool) {
	if x%2 == 0 {
		return x / 2, true
	}
	return 0, false
}

func makeAdder(k int) func(int) int { return func(x int) int { return x + k } }
func add3(a, b, c int) int          { return a + b*2 + c*3 }
func compose[A, B, C any](f func(A) B, g func(B) C) func(A) C {
	return func(x A) C { return g(f(x)) }
}

type pair struct{ a, b int }

func largest[T any](xs []T, fallback T, less func(a, b T) bool) T {
	best := fallback
	for _, x := range xs {
		if less(best, x) {
			best = x
		}
	}
	return best
}
func largestOrd[T cmp.Ordered](xs []T, fallback T) T {
	best := fallback
	for _, x := range xs {
		if x > best {
			best = x
		}
	}
	return best
}

func fib(n int) int {
	if n < 2 {
		return n
	}
	return fib(n-1) + fib(n-2)
}

func main() {
	mode := os.Args[1]
	n, _ := strconv.Atoi(os.Args[2])
	total := 0
	switch mode {
	case "interp":
		e := build(16, 7)
		for i := 0; i < n; i++ {
			total += eval(e, []int{i, i + 1, i + 2, i + 3}) % 1000
		}
	case "rewrite":
		e := build(16, 7)
		for i := 0; i < n; i++ {
			total += size(simplify(e))
		}
	case "results":
		for i := 0; i < n; i++ {
			v, err := step(i)
			if err == nil {
				total += v
			} else {
				total--
			}
		}
	case "options":
		for i := 0; i < n; i++ {
			r := 0
			if x, ok := half(i); ok {
				if y, ok := half(x + 1); ok {
					r = y
				}
			}
			total += r % 7
		}
	case "closureCall":
		fs := []func(int) int{makeAdder(1), makeAdder(2), makeAdder(3), func(x int) int { return x * 2 % 1000 }}
		for i := 0; i < n; i++ {
			total = fs[i%4](total) % 1000003
		}
	case "partial":
		for i := 0; i < n; i++ {
			a := i % 5
			f := func(b, c int) int { return add3(a, b, c) }
			total = (total + f(i%7, 3)) % 1000003
		}
	case "composed":
		f := compose(compose(func(x int) int { return x + 1 }, func(x int) int { return x * 3 }), func(x int) int { return x % 1000 })
		for i := 0; i < n; i++ {
			total += f(i)
		}
	case "generic":
		ints := make([]int, 1000)
		floats := make([]float64, 1000)
		strs := make([]string, 1000)
		pairs := make([]pair, 1000)
		for i := range ints {
			ints[i] = i * 7919 % 1009
			floats[i] = float64(i*7919%1009) / 3.0
			strs[i] = "s" + strconv.Itoa(i*7919%1009)
			pairs[i] = pair{i * 7919 % 13, i % 17}
		}
		for k := 0; k < n; k++ {
			total += largestOrd(ints, 0)
			if largestOrd(floats, 0.0) > 300.0 {
				total++
			}
			total += len(largestOrd(strs, ""))
			p := largest(pairs, pair{0, 0}, func(a, b pair) bool { return a.a < b.a || (a.a == b.a && a.b < b.b) })
			total += p.a + p.b
		}
	case "intLoop", "intWrap":
		a, b := 1, 0
		for i := 0; i < n; i++ {
			a = (a*31 + i) % 1000003
			b = b + a/3 - i%5
		}
		total = a + b
	case "sumArr":
		xs := make([]int, n)
		for i := range xs {
			xs[i] = i % 1000
		}
		for r := 0; r < 100; r++ {
			for i := 0; i < n; i++ {
				total += xs[i]
			}
		}
	case "floatLoop":
		x, v := 0.0, 1.0
		for i := 0; i < n; i++ {
			a := 0.0 - x*0.5 - v*0.01
			v = v + a*0.001
			x = x + v*0.001 + float64(i%3)*0.000001
		}
		total = int(x * 1000000.0)
	case "mathLoop":
		acc := 0.0
		for i := 0; i < n; i++ {
			t := float64(i) * 0.001
			acc += math.Sqrt(t) + math.Sin(t)*math.Cos(t)
		}
		total = int(acc)
	case "wide":
		a := big.NewInt(1)
		b := big.NewInt(0)
		k := big.NewInt(1000003)
		m, _ := new(big.Int).SetString("1000000000000000000000007", 10)
		three := big.NewInt(3)
		t := new(big.Int)
		for i := 0; i < n; i++ {
			a.Mul(a, k)
			a.Add(a, t.SetInt64(int64(i)))
			a.Mod(a, m)
			b.Add(b, t.Div(a, three))
		}
		total = int(t.Mod(b, big.NewInt(1000000007)).Int64())
	case "fib":
		total = fib(n)
	case "collatz":
		for start := 1; start <= n; start++ {
			x, steps := start, 0
			for x != 1 {
				if x%2 == 0 {
					x /= 2
				} else {
					x = 3*x + 1
				}
				steps++
			}
			if steps > total {
				total = steps
			}
		}
	}
	fmt.Println(total)
}
