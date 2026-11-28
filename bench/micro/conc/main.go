package main

import (
	"fmt"
	"os"
	"strconv"
	"sync"
	"sync/atomic"
)

func work(i int) int { return (i*31 + 7) % 1000 }

type counters struct {
	hits, misses int
	name         string
}

func main() {
	mode := os.Args[1]
	n, _ := strconv.Atoi(os.Args[2])
	r := 0
	switch mode {
	case "spawn":
		var total atomic.Int64
		for batch := 0; batch < n/1000; batch++ {
			var wg sync.WaitGroup
			for i := 0; i < 1000; i++ {
				wg.Add(1)
				go func() {
					total.Add(int64(work(batch + i)))
					wg.Done()
				}()
			}
			wg.Wait()
		}
		r = int(total.Load())
	case "taskMap":
		xs := make([]int, 1000)
		for i := range xs {
			xs[i] = i
		}
		for k := 0; k < n/1000; k++ {
			ys := make([]int, len(xs))
			var wg sync.WaitGroup
			for i, x := range xs {
				wg.Add(1)
				go func() {
					ys[i] = work(x)
					wg.Done()
				}()
			}
			wg.Wait()
			for _, y := range ys {
				r += y
			}
		}
	case "pingPong":
		ping := make(chan int, 1)
		pong := make(chan int, 1)
		var wg sync.WaitGroup
		wg.Add(2)
		go func() {
			for x := range ping {
				pong <- x + 1
			}
			wg.Done()
		}()
		go func() {
			acc := 0
			for i := 0; i < n; i++ {
				ping <- i
				acc += (<-pong) % 3
			}
			close(ping)
			r = acc
			wg.Done()
		}()
		wg.Wait()
	case "pipe":
		ch := make(chan int, 1024)
		var wg sync.WaitGroup
		wg.Add(2)
		go func() {
			for i := 0; i < n; i++ {
				ch <- i
			}
			close(ch)
			wg.Done()
		}()
		go func() {
			acc := 0
			for x := range ch {
				acc += x % 3
			}
			r = acc
			wg.Done()
		}()
		wg.Wait()
	case "sharedInt":
		var total atomic.Int64
		var wg sync.WaitGroup
		for w := 0; w < 8; w++ {
			wg.Add(1)
			go func() {
				for i := 0; i < n/8; i++ {
					total.Add(1)
				}
				wg.Done()
			}()
		}
		wg.Wait()
		r = int(total.Load())
	case "sharedOne":
		var total atomic.Int64
		for i := 0; i < n; i++ {
			total.Add(1)
		}
		r = int(total.Load())
	case "sharedRec":
		var mu sync.Mutex
		c := counters{name: "counters"}
		var wg sync.WaitGroup
		for w := 0; w < 8; w++ {
			wg.Add(1)
			go func() {
				for i := 0; i < n/8; i++ {
					mu.Lock()
					if (i+w)%2 == 0 {
						c.hits++
					} else {
						c.misses++
					}
					mu.Unlock()
				}
				wg.Done()
			}()
		}
		wg.Wait()
		r = c.hits + c.misses
	case "sharedMap":
		var mu sync.Mutex
		m := map[int]int{}
		var wg sync.WaitGroup
		for w := 0; w < 8; w++ {
			wg.Add(1)
			go func() {
				for i := 0; i < n/8; i++ {
					mu.Lock()
					m[(i*8+w)%1000] = i
					mu.Unlock()
				}
				wg.Done()
			}()
		}
		wg.Wait()
		r = len(m)
	case "sharedRead":
		var mu sync.RWMutex
		m := map[int]int{}
		for i := 0; i < 1000; i++ {
			m[i] = i * 2
		}
		var total atomic.Int64
		var wg sync.WaitGroup
		for w := 0; w < 8; w++ {
			wg.Add(1)
			go func() {
				acc := 0
				for i := 0; i < n/8; i++ {
					mu.RLock()
					acc += m[(i+w)%1000] % 3
					mu.RUnlock()
				}
				total.Add(int64(acc))
				wg.Done()
			}()
		}
		wg.Wait()
		r = int(total.Load())
	}
	fmt.Println(r)
}
