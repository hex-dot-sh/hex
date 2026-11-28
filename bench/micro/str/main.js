const mode = process.argv[2], n = +process.argv[3];
const pieces = n => { const xs = []; for (let i = 0; i < n; i++) xs.push(`item${i}`); return xs; };
let total = 0;
switch (mode) {
  case "interp": for (let i = 0; i < n; i++) { const s = `user-${i}:${i * 2}`; total += s.length; } break;
  case "join": { const xs = pieces(n); for (let k = 0; k < 10; k++) total += xs.join(",").length; break; }
  case "split": { const text = pieces(n).join(","); for (let k = 0; k < 10; k++) total += text.split(",").length; break; }
  case "slice": { const text = "the quick brown fox jumps over the lazy dog, again and again and again";
    for (let i = 0; i < n; i++) { const a = i % 20; const s = text.slice(a, a + 5 + i % 30); total += s.length; } break; }
  case "indexOf": { const text = "abcdefghij".repeat(100) + "needle" + "xyz".repeat(10);
    for (let i = 0; i < n; i++) { const needle = i % 2 == 0 ? "needle" : "zzzz"; total += text.indexOf(needle); } break; }
  case "cmp": { const xs = pieces(1000);
    for (let i = 0; i < n; i++) { const a = xs[i % 1000], b = xs[(i * 7 + 1) % 1000]; if (a === b) total += 1; if (a < b) total += 2; } break; }
  case "build": { let acc = ""; for (let i = 0; i < n; i++) acc = `${acc}row ${i};`; total = Buffer.byteLength(acc); break; }
  case "buildJoin": { const parts = []; for (let i = 0; i < n; i++) parts.push(`row ${i};`); total = parts.join("").length; break; }
  case "upper": for (let i = 0; i < n; i++) { const s = `Hello World ${i % 10}`.toUpperCase(); if (s.startsWith("HELLO")) total += s.trim().length; } break;
  case "replace": { const text = "a-b-c-d-e-f-g-h-i-j-k-l-m-n-o-p"; for (let i = 0; i < n; i++) total += text.replaceAll("-", "+").length; break; }
  case "chars": { const text = "hello, world ".repeat(100); for (let i = 0; i < n; i++) for (const c of text) if (c === 'o') total++; break; }
  case "toStr": for (let i = 0; i < n; i++) total += String(i * 7919).length; break;
  case "parse": { const xs = Array.from({length: 1000}, (_, i) => String(i * 7919)); for (let i = 0; i < n; i++) total += parseInt(xs[i % 1000], 10); break; }
}
console.log(total);
