// A WebSocket load generator for bench/ws, with only Go's standard
// library: frames are written masked and read as RFC 6455 has them.
//
//	-mode echo  -c 64 -d 5s -w 2s -size 32   messages per second and the
//	                                          round trip's p50 and p99
//	-mode idle  -n 10000 -pid PID            connections held open, and
//	                                          the server's memory (KB): its
//	                                          footprint on macOS, which
//	                                          counts compressed pages too,
//	                                          and its RSS elsewhere
//	-mode room  -n 1000 -k 200               one message to n members at a
//	                                          time: deliveries per second
//	                                          and the fan-out's p50 and p99
package main

import (
	"bufio"
	"crypto/rand"
	"encoding/base64"
	"encoding/binary"
	"errors"
	"flag"
	"fmt"
	"io"
	"net"
	"os"
	"os/exec"
	"runtime"
	"sort"
	"strconv"
	"strings"
	"sync"
	"sync/atomic"
	"time"
)

type conn struct {
	c net.Conn
	r *bufio.Reader
}

func dial(addr, path string) (*conn, error) {
	c, err := net.Dial("tcp", addr)
	if err != nil {
		return nil, err
	}
	key := make([]byte, 16)
	rand.Read(key)
	fmt.Fprintf(c, "GET %s HTTP/1.1\r\nHost: bench\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"+
		"Sec-WebSocket-Key: %s\r\nSec-WebSocket-Version: 13\r\n\r\n", path, base64.StdEncoding.EncodeToString(key))
	r := bufio.NewReaderSize(c, 64*1024)
	status, err := r.ReadString('\n')
	if err != nil {
		c.Close()
		return nil, err
	}
	if !strings.HasPrefix(status, "HTTP/1.1 101") {
		c.Close()
		return nil, fmt.Errorf("handshake: %q", status)
	}
	for {
		line, err := r.ReadString('\n')
		if err != nil {
			c.Close()
			return nil, err
		}
		if line == "\r\n" {
			return &conn{c, r}, nil
		}
	}
}

// frame is a masked frame with payload, as a client sends it: text, or
// binary for opcode 2.
func frame(opcode byte, payload []byte) []byte {
	out := []byte{0x80 | opcode}
	n := len(payload)
	switch {
	case n < 126:
		out = append(out, 0x80|byte(n))
	case n <= 0xffff:
		out = append(out, 0x80|126, byte(n>>8), byte(n))
	default:
		out = append(out, 0x80|127)
		out = binary.BigEndian.AppendUint64(out, uint64(n))
	}
	mask := []byte{1, 2, 3, 4}
	out = append(out, mask...)
	for i, b := range payload {
		out = append(out, b^mask[i&3])
	}
	return out
}

// read reads one frame from the server and gives its payload.
func (c *conn) read() ([]byte, error) {
	var head [2]byte
	if _, err := io.ReadFull(c.r, head[:]); err != nil {
		return nil, err
	}
	if head[0]&0x0f == 8 {
		return nil, errors.New("closed")
	}
	n := uint64(head[1] & 0x7f)
	switch n {
	case 126:
		var b [2]byte
		if _, err := io.ReadFull(c.r, b[:]); err != nil {
			return nil, err
		}
		n = uint64(binary.BigEndian.Uint16(b[:]))
	case 127:
		var b [8]byte
		if _, err := io.ReadFull(c.r, b[:]); err != nil {
			return nil, err
		}
		n = binary.BigEndian.Uint64(b[:])
	}
	payload := make([]byte, n)
	_, err := io.ReadFull(c.r, payload)
	return payload, err
}

// closeAll closes every connection as a client should: a close frame,
// then the server's close and its end of the TCP connection, so the
// TIME_WAIT that follows is the server's and the client's ports stay free.
func closeAll(conns []*conn) {
	bye := []byte{0x88, 0x82, 1, 2, 3, 4, 0x03 ^ 1, 0xe8 ^ 2}
	var wg sync.WaitGroup
	for _, c := range conns {
		wg.Add(1)
		go func(c *conn) {
			defer wg.Done()
			c.c.SetDeadline(time.Now().Add(5 * time.Second))
			c.c.Write(bye)
			io.Copy(io.Discard, c.r)
			c.c.Close()
		}(c)
	}
	wg.Wait()
}

func percentile(d []time.Duration, p float64) time.Duration {
	if len(d) == 0 {
		return 0
	}
	sort.Slice(d, func(i, j int) bool { return d[i] < d[j] })
	return d[int(float64(len(d)-1)*p)]
}

func ms(d time.Duration) string { return fmt.Sprintf("%.2fms", float64(d.Microseconds())/1000) }

func resident(pid int) int {
	// macOS compresses pages a process has not touched for a while, and
	// RSS leaves them out: held connections would seem to cost less the
	// longer they wait.
	if runtime.GOOS == "darwin" {
		out, err := exec.Command("footprint", "-p", strconv.Itoa(pid), "-f", "bytes", "--noCategories").Output()
		if err == nil {
			for _, line := range strings.Split(string(out), "\n") {
				if v, ok := strings.CutPrefix(strings.TrimSpace(line), "phys_footprint: "); ok {
					n, _ := strconv.Atoi(strings.TrimSuffix(v, " B"))
					return n / 1024
				}
			}
		}
	}
	out, err := exec.Command("ps", "-o", "rss=", "-p", strconv.Itoa(pid)).Output()
	if err != nil {
		return 0
	}
	n, _ := strconv.Atoi(strings.TrimSpace(string(out)))
	return n
}

func echo(addr string, conns int, duration, warmup time.Duration, size int) {
	payload := frame(1, []byte(strings.Repeat("x", size)))
	var done, failed atomic.Int64
	var counting, stop atomic.Bool
	var mu sync.Mutex
	var latencies []time.Duration
	var wg sync.WaitGroup
	for i := 0; i < conns; i++ {
		wg.Add(1)
		go func() {
			defer wg.Done()
			c, err := dial(addr, "/echo")
			if err != nil {
				failed.Add(1)
				return
			}
			defer closeAll([]*conn{c})
			var mine []time.Duration
			for !stop.Load() {
				start := time.Now()
				if _, err := c.c.Write(payload); err != nil {
					failed.Add(1)
					return
				}
				got, err := c.read()
				if err != nil || len(got) != size {
					failed.Add(1)
					return
				}
				if counting.Load() {
					done.Add(1)
					mine = append(mine, time.Since(start))
				}
			}
			mu.Lock()
			latencies = append(latencies, mine...)
			mu.Unlock()
		}()
	}
	time.Sleep(warmup)
	counting.Store(true)
	time.Sleep(duration)
	counting.Store(false)
	stop.Store(true)
	wg.Wait()
	fmt.Printf("%d %s %s %d\n", int(float64(done.Load())/duration.Seconds()),
		ms(percentile(latencies, 0.5)), ms(percentile(latencies, 0.99)), failed.Load())
}

func openMany(addr, path string, n int) ([]*conn, int) {
	conns := make([]*conn, n)
	var failed atomic.Int64
	var wg sync.WaitGroup
	gate := make(chan struct{}, 200)
	for i := 0; i < n; i++ {
		wg.Add(1)
		gate <- struct{}{}
		go func(i int) {
			defer wg.Done()
			defer func() { <-gate }()
			c, err := dial(addr, path)
			if err != nil {
				failed.Add(1)
				return
			}
			conns[i] = c
		}(i)
	}
	wg.Wait()
	var open []*conn
	for _, c := range conns {
		if c != nil {
			open = append(open, c)
		}
	}
	return open, int(failed.Load())
}

func idle(addr string, n, pid int) {
	before := resident(pid)
	open, failed := openMany(addr, "/echo", n)
	time.Sleep(2 * time.Second)
	held := resident(pid)
	closeAll(open)
	time.Sleep(2 * time.Second)
	after := resident(pid)
	per := 0.0
	if len(open) > 0 {
		per = float64(held-before) / float64(len(open))
	}
	fmt.Printf("%d %d %d %d %.1f %d\n", len(open), before, held, after, per, failed)
}

func room(addr string, n, k int) {
	members, failed := openMany(addr, "/room", n)
	if failed > 0 || len(members) == 0 {
		fmt.Printf("0 0ms 0ms failed-%d\n", failed)
		closeAll(members)
		return
	}
	n = len(members)
	counts := make([]atomic.Int64, k)
	whole := make(chan int, k)
	var bad atomic.Int64
	for _, m := range members {
		go func(m *conn) {
			for {
				got, err := m.read()
				if err != nil {
					return
				}
				if len(got) != 8 {
					bad.Add(1)
					continue
				}
				i := int(binary.BigEndian.Uint64(got))
				if i < k && counts[i].Add(1) == int64(n) {
					whole <- i
				}
			}
		}(m)
	}
	time.Sleep(500 * time.Millisecond)
	var fanouts []time.Duration
	start := time.Now()
	for i := 0; i < k; i++ {
		sent := time.Now()
		members[0].c.Write(frame(2, binary.BigEndian.AppendUint64(nil, uint64(i))))
		select {
		case <-whole:
			fanouts = append(fanouts, time.Since(sent))
		case <-time.After(10 * time.Second):
			fmt.Printf("0 0ms 0ms lost-at-%d\n", i)
			return
		}
	}
	elapsed := time.Since(start)
	fmt.Printf("%d %s %s %d\n", int(float64(n*k)/elapsed.Seconds()),
		ms(percentile(fanouts, 0.5)), ms(percentile(fanouts, 0.99)), bad.Load())
	closeAll(members)
}

func main() {
	addr := flag.String("addr", "127.0.0.1:8080", "host:port")
	mode := flag.String("mode", "echo", "echo, idle or room")
	conns := flag.Int("c", 64, "connections (echo)")
	duration := flag.Duration("d", 5*time.Second, "how long to run (echo)")
	warmup := flag.Duration("w", 2*time.Second, "warm-up, not counted (echo)")
	size := flag.Int("size", 32, "bytes per message (echo)")
	n := flag.Int("n", 1000, "connections (idle, room)")
	k := flag.Int("k", 200, "messages (room)")
	pid := flag.Int("pid", 0, "the server's process (idle)")
	flag.Parse()
	switch *mode {
	case "echo":
		echo(*addr, *conns, *duration, *warmup, *size)
	case "idle":
		idle(*addr, *n, *pid)
	case "room":
		room(*addr, *n, *k)
	default:
		fmt.Fprintln(os.Stderr, "-mode is echo, idle or room")
		os.Exit(2)
	}
}
