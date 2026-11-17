// HTTP/2 load generator for bench/http2. One TLS 1.3 connection per
// worker, ALPN h2 only, one request in flight at a time. A connection
// that negotiates anything else counts as a failure.
package main

import (
	"crypto/tls"
	"flag"
	"fmt"
	"io"
	"net/http"
	"os"
	"sort"
	"sync"
	"sync/atomic"
	"time"

	"golang.org/x/net/http2"
)

func main() {
	addr := flag.String("addr", "127.0.0.1:8443", "host:port")
	path := flag.String("path", "/plaintext", "the path to GET")
	conns := flag.Int("c", 64, "connections")
	duration := flag.Duration("d", 10*time.Second, "how long to run")
	warmup := flag.Duration("w", 2*time.Second, "warm-up, not counted")
	flag.Parse()

	url := "https://" + *addr + *path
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
			tlsConn, err := tls.Dial("tcp", *addr, &tls.Config{
				InsecureSkipVerify: true,
				MinVersion:         tls.VersionTLS13,
				MaxVersion:         tls.VersionTLS13,
				NextProtos:         []string{"h2"},
				ServerName:         "localhost",
			})
			if err != nil || tlsConn.ConnectionState().NegotiatedProtocol != "h2" {
				if tlsConn != nil {
					tlsConn.Close()
				}
				failed.Add(1)
				return
			}
			defer tlsConn.Close()
			cc, err := (&http2.Transport{}).NewClientConn(tlsConn)
			if err != nil {
				failed.Add(1)
				return
			}
			defer cc.Close()
			mine := make([]time.Duration, 0, 1<<16)
			for !stop.Load() {
				start := time.Now()
				req, err := http.NewRequest(http.MethodGet, url, nil)
				if err != nil {
					failed.Add(1)
					return
				}
				res, err := cc.RoundTrip(req)
				if err != nil || res.StatusCode != http.StatusOK {
					if res != nil {
						res.Body.Close()
					}
					failed.Add(1)
					return
				}
				_, err = io.Copy(io.Discard, res.Body)
				res.Body.Close()
				if err != nil {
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
