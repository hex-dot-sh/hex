const mode = process.argv[2], n = +process.argv[3];
let r = 0;
switch (mode) {
  case "field": { const p = {x: 0, y: 0, label: "origin point"}; for (let i = 0; i < n; i++) { p.x += i % 3; p.y++; } r = p.x + p.y; break; }
  case "spread": { let p = {x: 0, y: 0, label: "origin point"}; for (let i = 0; i < n; i++) { p = {...p, x: p.x + i % 3, y: p.y + 1}; } r = p.x + p.y; break; }
  case "arrRec": { const ps = Array.from({length: 1000}, (_, i) => ({x: i, y: 0, label: "p"})); for (let i = 0; i < n; i++) { const k = i % 1000; ps[k].y = ps[k].y + 1; } r = ps[7].y + ps[999].y; break; }
  case "arrRecSpread": { const ps = Array.from({length: 1000}, (_, i) => ({x: i, y: 0, label: "p"})); for (let i = 0; i < n; i++) { const k = i % 1000; ps[k] = {...ps[k], y: ps[k].y + 1}; } r = ps[7].y + ps[999].y; break; }
  case "nested": { const st = {items: Array.from({length: 1000}, (_, i) => ({id: i, count: 0, tags: []})), total: 0, name: "state"};
    for (let i = 0; i < n; i++) { const k = i % 1000; st.items[k].count = st.items[k].count + 1; st.total++; } r = st.items[7].count + st.total; break; }
  case "nestedPush": { const st = {items: Array.from({length: 100}, (_, i) => ({id: i, count: 0, tags: []})), total: 0, name: "state"};
    for (let i = 0; i < n; i++) { st.items[i % 100].tags.push("t"); } r = st.items[7].tags.length; break; }
  case "passReturn": { let xs = new Array(100000).fill(0); const bump = (xs, i) => { xs[i]++; return xs; }; for (let i = 0; i < n; i++) xs = bump(xs, i % 100000); r = xs[5] + xs[99999]; break; }
  case "passRead": { const xs = Array.from({length: 100000}, (_, i) => i); const peek = (xs, i) => xs[i]; for (let i = 0; i < n; i++) r += peek(xs, i % 100000) % 3; break; }
  case "closure": { const counts = new Array(16).fill(0); const idx = Array.from({length: 1000}, (_, i) => i % 16); for (let j = 0; j < n / 1000; j++) idx.forEach(k => { counts[k]++; }); r = counts[3] + counts[15]; break; }
  case "snapshot": { const xs = new Array(10000).fill(1); for (let i = 0; i < n; i++) { const before = xs.slice(); xs[i % 10000] = i; r += before[i % 10000] % 2; } r += xs[0]; break; }
  case "mapOfArrays": { const m = new Map(); for (let k = 0; k < 100; k++) m.set(k, []); for (let i = 0; i < n; i++) { m.get(i % 100).push(i); } r = m.get(7).length; break; }
}
console.log(r);
