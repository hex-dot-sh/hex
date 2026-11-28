// WebSockets in Go (bench/ws): net/http with gorilla/websocket, Go's
// usual WebSocket library. `/echo` sends each message back; `/room` sends
// each message to every connection, each written by a goroutine of its
// own from a buffered channel, as gorilla's chat example does.
package main

import (
	"net/http"
	"os"
	"sync"

	"github.com/gorilla/websocket"
)

var upgrader = websocket.Upgrader{
	ReadBufferSize:  4096,
	WriteBufferSize: 4096,
	CheckOrigin:     func(*http.Request) bool { return true },
}

type message struct {
	kind int
	data []byte
}

type room struct {
	mu      sync.Mutex
	members map[chan message]struct{}
}

func echo(w http.ResponseWriter, r *http.Request) {
	c, err := upgrader.Upgrade(w, r, nil)
	if err != nil {
		return
	}
	defer c.Close()
	for {
		kind, data, err := c.ReadMessage()
		if err != nil {
			return
		}
		if err := c.WriteMessage(kind, data); err != nil {
			return
		}
	}
}

func (rm *room) join(w http.ResponseWriter, r *http.Request) {
	c, err := upgrader.Upgrade(w, r, nil)
	if err != nil {
		return
	}
	send := make(chan message, 16)
	rm.mu.Lock()
	rm.members[send] = struct{}{}
	rm.mu.Unlock()
	done := make(chan struct{})
	go func() {
		defer close(done)
		for m := range send {
			if err := c.WriteMessage(m.kind, m.data); err != nil {
				return
			}
		}
	}()
	for {
		kind, data, err := c.ReadMessage()
		if err != nil {
			break
		}
		rm.mu.Lock()
		for member := range rm.members {
			select {
			case member <- message{kind, data}:
			default:
			}
		}
		rm.mu.Unlock()
	}
	rm.mu.Lock()
	delete(rm.members, send)
	rm.mu.Unlock()
	close(send)
	<-done
	c.Close()
}

func main() {
	port := "8080"
	if len(os.Args) > 1 {
		port = os.Args[1]
	}
	rm := &room{members: map[chan message]struct{}{}}
	http.HandleFunc("/echo", echo)
	http.HandleFunc("/room", rm.join)
	if err := http.ListenAndServe(":"+port, nil); err != nil {
		panic(err)
	}
}
