const mode = process.argv[2], n = +process.argv[3];
const keysOf = n => Array.from({length: n}, (_, i) => `key-${i * 31}`);
let total = 0;
switch (mode) {
  case "intInsert": { const m = new Map(); for (let i = 0; i < n; i++) m.set(i * 7, i); total = m.size; break; }
  case "intLookup": { const m = new Map(); for (let i = 0; i < n; i++) m.set(i * 7, i);
    for (let round = 0; round < 5; round++) for (let i = 0; i < n; i++) { const v = m.get(i * 7 + round % 2); if (v !== undefined) total += v % 3; else total++; } break; }
  case "intHas": { const m = new Map(); for (let i = 0; i < n; i++) m.set(i * 7, i);
    for (let round = 0; round < 5; round++) for (let i = 0; i < n; i++) { if (m.has(i * 7 + round % 2)) total++; } break; }
  case "intDelete": { const m = new Map(); for (let i = 0; i < n; i++) m.set(i, i); for (let i = 0; i < n; i++) if (i % 2 == 0 && m.delete(i)) total++; total += m.size; break; }
  case "counter": { const m = new Map(); for (let i = 0; i < n; i++) { const k = (i * 7919) % 1000; m.set(k, (m.get(k) ?? 0) + 1); } total = m.get(7) + m.size; break; }
  case "strInsert": { const keys = keysOf(n); const m = new Map(); for (let i = 0; i < n; i++) m.set(keys[i], i); total = m.size; break; }
  case "strLookup": { const keys = keysOf(n); const m = new Map(); for (let i = 0; i < n; i++) m.set(keys[i], i);
    for (let round = 0; round < 5; round++) for (let i = 0; i < n; i++) { const v = m.get(keys[i]); if (v !== undefined) total += v % 3; else total++; } break; }
  case "strCounter": { const keys = keysOf(1000); const m = new Map(); for (let i = 0; i < n; i++) { const k = keys[(i * 7919) % 1000]; m.set(k, (m.get(k) ?? 0) + 1); } total = m.get("key-217") + m.size; break; }
  case "iterate": { const m = new Map(); for (let i = 0; i < n; i++) m.set(i, i * 2); for (let r = 0; r < 10; r++) for (const [k, v] of m) total += (k + v) % 5; break; }
  case "forEach": { const m = new Map(); for (let i = 0; i < n; i++) m.set(i, i * 2); for (let r = 0; r < 10; r++) m.forEach((v, k) => { total += (k + v) % 5; }); break; }
  case "setAdd": { const s = new Set(); for (let i = 0; i < n; i++) s.add(i * 3); for (let i = 0; i < n; i++) if (s.has(i)) total++; total += s.size; break; }
  case "setStr": { const keys = keysOf(n); const s = new Set(); for (let i = 0; i < n; i++) s.add(keys[i]); for (let i = 0; i < n; i++) if (s.has(keys[(i * 3) % n])) total++; total += s.size; break; }
}
console.log(total);
