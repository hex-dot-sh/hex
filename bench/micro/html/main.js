// Same shape as the Hex program: build a tree of nodes, then render it into parts and join.
const rounds = +process.argv[2], rows = +process.argv[3];
const fmt = x => { const s = String(x); return s; };
const products = n => Array.from({length: n}, (_, i) => ({id: i, name: i % 10 == 0 ? `Widget <${i}> & co` : `Widget number ${i}`, price: 9.99 + i, stock: i % 17}));
const el = (name, attrs, children) => ({name, attrs, children});
const text = s => ({text: s});
const escText = s => /[&<>]/.test(s) ? s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;") : s;
const escAttr = s => /[&"'<>]/.test(s) ? s.replaceAll("&", "&amp;").replaceAll('"', "&quot;").replaceAll("'", "&#39;").replaceAll("<", "&lt;").replaceAll(">", "&gt;") : s;
const attrText = attrs => { let out = ""; for (const [n, v] of attrs) out += ` ${n}="${escAttr(v)}"`; return out; };
const emit = (parts, node) => {
  if (node.text !== undefined) { parts.push(escText(node.text)); return; }
  parts.push(`<${node.name}${attrText(node.attrs)}>`);
  for (const c of node.children) emit(parts, c);
  parts.push(`</${node.name}>`);
};
const page = items => el("html", [], [
  el("head", [], [el("title", [], [text("Products")])]),
  el("body", [["class", "page"]], [
    el("h1", [], [text("Products")]),
    el("table", [["class", "table striped"]], [
      el("tbody", [], items.map(p => el("tr", [["id", `row-${p.id}`], ["class", p.stock == 0 ? "out" : "in"]], [
        el("td", [], [el("a", [["href", `/products/${p.id}`]], [text(p.name)])]),
        el("td", [["class", "num"]], [text(`${p.price}`)]),
        el("td", [["class", "num"]], [text(`${p.stock}`)]),
      ]))),
    ]),
  ]),
]);
const items = products(rows);
let total = 0;
for (let r = 0; r < rounds; r++) { const parts = ["<!DOCTYPE html>"]; emit(parts, page(items)); total += Buffer.byteLength(parts.join("")); }
console.log(total);
