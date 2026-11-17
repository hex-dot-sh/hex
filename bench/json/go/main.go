// JSON parse and print in Go, as bench/json/hex/parse_print.hex: the file
// is read once, then parsed with encoding/json and printed compactly the
// given number of times. Prints the total length in bytes. Go's spelling
// of some floats differs from Hex and Rust. Written for Go 1.19.
package main

import (
	"encoding/json"
	"fmt"
	"os"
	"strconv"
)

func main() {
	path := "data.json"
	rounds := 20
	if len(os.Args) > 1 {
		path = os.Args[1]
	}
	if len(os.Args) > 2 {
		if n, err := strconv.Atoi(os.Args[2]); err == nil {
			rounds = n
		}
	}
	text, err := os.ReadFile(path)
	if err != nil {
		panic(err)
	}
	printed := 0
	for i := 0; i < rounds; i++ {
		var value any
		if err := json.Unmarshal(text, &value); err != nil {
			panic(err)
		}
		out, err := json.Marshal(value)
		if err != nil {
			panic(err)
		}
		printed += len(out)
	}
	fmt.Println(printed)
}
