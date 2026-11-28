package main

import (
	"encoding/json"
	"fmt"
	"os"
	"strconv"
)

type Address struct {
	Street  string `json:"street"`
	City    string `json:"city"`
	Zip     string `json:"zip"`
	Country string `json:"country"`
}
type Line struct {
	Sku       string   `json:"sku"`
	Title     string   `json:"title"`
	Quantity  int      `json:"quantity"`
	UnitPrice float64  `json:"unitPrice"`
	Tags      []string `json:"tags"`
}
type Order struct {
	Id       int     `json:"id"`
	Customer string  `json:"customer"`
	Email    string  `json:"email"`
	Status   string  `json:"status"`
	Address  Address `json:"address"`
	Lines    []Line  `json:"lines"`
	Note     *string `json:"note"`
	Total    float64 `json:"total"`
	Paid     bool    `json:"paid"`
}
type Page struct {
	Orders []Order `json:"orders"`
	Next   *string `json:"next"`
	Count  int     `json:"count"`
}

func main() {
	mode := os.Args[1]
	rounds, _ := strconv.Atoi(os.Args[2])
	text, _ := os.ReadFile("doc.json")
	var doc Page
	if err := json.Unmarshal(text, &doc); err != nil {
		panic(err)
	}
	total := 0
	for r := 0; r < rounds; r++ {
		switch mode {
		case "decode":
			var p Page
			json.Unmarshal(text, &p)
			total += len(p.Orders) + p.Count
		case "encode":
			out, _ := json.Marshal(&doc)
			total += len(out)
		default:
			var p Page
			json.Unmarshal(text, &p)
			out, _ := json.Marshal(&p)
			total += len(out)
		}
	}
	fmt.Println(total)
}
