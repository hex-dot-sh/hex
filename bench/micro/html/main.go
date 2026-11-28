package main

// Same shape as the Hex program: build a tree of nodes, then render it.
import (
	"fmt"
	"os"
	"strconv"
	"strings"
)

type product struct {
	id    int
	name  string
	price float64
	stock int
}
type attr struct{ name, value string }
type node struct {
	text     string
	isText   bool
	name     string
	attrs    []attr
	children []*node
}

func el(name string, attrs []attr, children []*node) *node {
	return &node{name: name, attrs: attrs, children: children}
}
func text(s string) *node { return &node{text: s, isText: true} }

var textEsc = strings.NewReplacer("&", "&amp;", "<", "&lt;", ">", "&gt;")
var attrEsc = strings.NewReplacer("&", "&amp;", "\"", "&quot;", "'", "&#39;", "<", "&lt;", ">", "&gt;")

func emit(sb *strings.Builder, n *node) {
	if n.isText {
		sb.WriteString(textEsc.Replace(n.text))
		return
	}
	sb.WriteString("<")
	sb.WriteString(n.name)
	for _, a := range n.attrs {
		sb.WriteString(" ")
		sb.WriteString(a.name)
		sb.WriteString("=\"")
		sb.WriteString(attrEsc.Replace(a.value))
		sb.WriteString("\"")
	}
	sb.WriteString(">")
	for _, c := range n.children {
		emit(sb, c)
	}
	sb.WriteString("</")
	sb.WriteString(n.name)
	sb.WriteString(">")
}

func page(items []product) *node {
	rows := make([]*node, 0, len(items))
	for _, p := range items {
		cls := "in"
		if p.stock == 0 {
			cls = "out"
		}
		rows = append(rows, el("tr", []attr{{"id", "row-" + strconv.Itoa(p.id)}, {"class", cls}}, []*node{
			el("td", nil, []*node{el("a", []attr{{"href", "/products/" + strconv.Itoa(p.id)}}, []*node{text(p.name)})}),
			el("td", []attr{{"class", "num"}}, []*node{text(strconv.FormatFloat(p.price, 'f', -1, 64))}),
			el("td", []attr{{"class", "num"}}, []*node{text(strconv.Itoa(p.stock))}),
		}))
	}
	return el("html", nil, []*node{
		el("head", nil, []*node{el("title", nil, []*node{text("Products")})}),
		el("body", []attr{{"class", "page"}}, []*node{
			el("h1", nil, []*node{text("Products")}),
			el("table", []attr{{"class", "table striped"}}, []*node{el("tbody", nil, rows)}),
		}),
	})
}

func main() {
	rounds, _ := strconv.Atoi(os.Args[1])
	rows, _ := strconv.Atoi(os.Args[2])
	items := make([]product, rows)
	for i := range items {
		name := "Widget number " + strconv.Itoa(i)
		if i%10 == 0 {
			name = "Widget <" + strconv.Itoa(i) + "> & co"
		}
		items[i] = product{i, name, 9.99 + float64(i), i % 17}
	}
	total := 0
	for r := 0; r < rounds; r++ {
		var sb strings.Builder
		sb.WriteString("<!DOCTYPE html>")
		emit(&sb, page(items))
		total += sb.Len()
	}
	fmt.Println(total)
}
