// TechEmpower-style plaintext and JSON over HTTP/2 and TLS 1.3, as
// bench/http2/hex. ListenAndServeTLS advertises ALPN h2 then http/1.1.
// The JSON is encoded on every request. Written for Go 1.19.
package main

import (
	"crypto/tls"
	"encoding/json"
	"net/http"
	"os"
	"strconv"
)

type message struct {
	Message string `json:"message"`
}

func main() {
	port := "8443"
	cert := "cert.pem"
	key := "key.pem"
	if len(os.Args) > 1 {
		port = os.Args[1]
	}
	if len(os.Args) > 3 {
		cert = os.Args[2]
		key = os.Args[3]
	}
	mux := http.NewServeMux()
	mux.HandleFunc("/plaintext", func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Type", "text/plain; charset=utf-8")
		w.Header().Set("Content-Length", "13")
		w.Write([]byte("Hello, World!"))
	})
	mux.HandleFunc("/json", func(w http.ResponseWriter, r *http.Request) {
		body, _ := json.Marshal(message{Message: "Hello, World!"})
		w.Header().Set("Content-Type", "application/json")
		w.Header().Set("Content-Length", strconv.Itoa(len(body)))
		w.Write(body)
	})
	server := &http.Server{
		Addr:    ":" + port,
		Handler: mux,
		TLSConfig: &tls.Config{
			MinVersion: tls.VersionTLS13,
		},
	}
	if err := server.ListenAndServeTLS(cert, key); err != nil {
		panic(err)
	}
}
