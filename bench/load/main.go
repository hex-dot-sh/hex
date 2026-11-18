// A small HTTP/1.1 load generator for bench/ (T78): -c connections, each
// kept alive, each sending one request at a time for -d, then the
// requests per second and the latency percentiles. Every answer is
// checked for its status and read to its content-length. The method is
// GET with no body unless -method and -body say otherwise (T194).
package main

import (
	"bufio"
	"flag"
	"fmt"
	"net"
	"os"
	"sort"
	"strconv"
	"strings"
	"sync"
	"sync/atomic"
	"time"
)

func buildRequest(method, path, body string) []byte {
	var b strings.Builder
	fmt.Fprintf(&b, "%s %s HTTP/1.1\r\nHost: bench\r\n", method, path)
	if body != "" {
		fmt.Fprintf(&b, "Content-Type: application/json\r\nContent-Length: %d\r\n", len(body))
	}
	b.WriteString("\r\n")
	b.WriteString(body)
	return []byte(b.String())
}

func main() {
	addr := flag.String("addr", "127.0.0.1:8080", "host:port")
	path := flag.String("path", "/plaintext", "the path to request")
	method := flag.String("method", "GET", "HTTP method")
	body := flag.String("body", "", "request body; empty sends none")
	conns := flag.Int("c", 64, "connections")
	duration := flag.Duration("d", 10*time.Second, "how long to run")
	warmup := flag.Duration("w", 2*time.Second, "warm-up, not counted")
	flag.Parse()

	request := buildRequest(*method, *path, *body)
	var done atomic.Int64
	var failed atomic.Int64
	var counting atomic.Bool
	var stop atomic.Bool
	var mu sync.Mutex
	var latencies []time.Duration
	var wg sync.WaitGroup
	for i := 0; i < *conns; i++ {
		wg.Add(1)
		go func() {
			defer wg.Done()
			conn, err := net.Dial("tcp", *addr)
			if err != nil {
				failed.Add(1)
				return
			}
			defer conn.Close()
			reader := bufio.NewReaderSize(conn, 16*1024)
			mine := make([]time.Duration, 0, 1<<16)
			for !stop.Load() {
				start := time.Now()
				if _, err := conn.Write(request); err != nil {
					failed.Add(1)
					return
				}
				if err := readAnswer(reader); err != nil {
					failed.Add(1)
					return
				}
				if counting.Load() {
					done.Add(1)
					if len(mine) < cap(mine) {
						mine = append(mine, time.Since(start))
					}
				}
			}
			mu.Lock()
			latencies = append(latencies, mine...)
			mu.Unlock()
		}()
	}
	time.Sleep(*warmup)
	counting.Store(true)
	start := time.Now()
	time.Sleep(*duration)
	counting.Store(false)
	elapsed := time.Since(start)
	stop.Store(true)
	wg.Wait()

	sort.Slice(latencies, func(i, j int) bool { return latencies[i] < latencies[j] })
	pct := func(p float64) time.Duration {
		if len(latencies) == 0 {
			return 0
		}
		return latencies[int(float64(len(latencies)-1)*p)]
	}
	fmt.Printf("%.0f req/s  p50 %s  p99 %s  failed %d\n",
		float64(done.Load())/elapsed.Seconds(), pct(0.50), pct(0.99), failed.Load())
	if failed.Load() > 0 {
		os.Exit(1)
	}
}

// readAnswer reads one answer: a 200, then its content-length of body.
func readAnswer(r *bufio.Reader) error {
	status, err := r.ReadString('\n')
	if err != nil {
		return err
	}
	if !strings.HasPrefix(status, "HTTP/1.1 200") {
		return fmt.Errorf("status %q", status)
	}
	length := -1
	for {
		line, err := r.ReadString('\n')
		if err != nil {
			return err
		}
		line = strings.TrimRight(line, "\r\n")
		if line == "" {
			break
		}
		name, value, ok := strings.Cut(line, ":")
		if ok && strings.EqualFold(strings.TrimSpace(name), "content-length") {
			length, _ = strconv.Atoi(strings.TrimSpace(value))
		}
	}
	if length < 0 {
		return fmt.Errorf("no content-length")
	}
	_, err = r.Discard(length)
	return err
}
