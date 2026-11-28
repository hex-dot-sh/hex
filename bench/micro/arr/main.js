const mode = process.argv[2], n = +process.argv[3];
const rng = s => (s * 1103515245 + 12345) % 2147483648;
// exact integer math needs BigInt for the multiply; use Math.imul-free safe path
const rngSafe = s => (Math.imul(s, 1103515245) + 12345) & 0x7fffffff;
const randoms = n => { const xs = []; let s = 42; for (let i = 0; i < n; i++) { s = rngSafe(s); xs.push(s); } return xs; };
let total = 0;
switch (mode) {
  case "push": for (let round = 0; round < 10; round++) { const xs = []; for (let i = 0; i < n; i++) xs.push(i + round); total += xs.length + xs[n >> 1]; } break;
  case "chain": { const xs = randoms(n); for (let round = 0; round < 20; round++) total += xs.map(x => x % 1000 + round).filter(x => x % 3 != 0).reduce((a, x) => a + x, 0); break; }
  case "forEach": { const xs = randoms(n); for (let k = 0; k < 50; k++) xs.forEach(x => { total += x % 7; }); break; }
  case "forIn": { const xs = randoms(n); for (let k = 0; k < 50; k++) for (const x of xs) total += x % 7; break; }
  case "index": { const xs = new Array(n).fill(0); for (let round = 0; round < 50; round++) { for (let i = 0; i < n; i++) xs[i] = xs[i] + i % 5 + round; for (let i = 0; i < n; i++) total += xs[(i * 7) % n] % 3; } break; }
  case "sortInt": case "sortInPlace": { const xs = randoms(n); xs.sort((a, b) => a - b); total = xs[0] % 1000 + xs[n >> 1] % 1000 + xs[n - 1] % 1000; break; }
  case "sortStr": { const xs = randoms(n).map(x => `key-${x % 100000}`); xs.sort((a, b) => a < b ? -1 : a > b ? 1 : 0); total = xs[0].length + xs[n >> 1].length + xs[n - 1].length; break; }
  case "sortRec": { const xs = randoms(n).map((x, i) => ({id: i, name: `user${i % 100}`, score: x % 10000})); xs.sort((a, b) => a.score - b.score); total = xs[0].id + xs[n >> 1].id + xs[n - 1].id; break; }
  case "concat": { const xs = randoms(n), ys = randoms(n); for (let k = 0; k < 20; k++) { const zs = xs.concat(ys); total += zs.length + zs[n] % 10; } break; }
  case "includes": { const xs = Array.from({length: 1000}, (_, i) => i * 3); for (let i = 0; i < n; i++) { if (xs.includes(i % 3000)) total++; const j = xs.indexOf(i % 2500); if (j >= 0) total += j; } break; }
  case "includesStr": { const xs = Array.from({length: 100}, (_, i) => `name-${i * 3}`); for (let i = 0; i < n; i++) { if (xs.includes(xs[(i * 7) % 100])) total++; if (xs.includes("name-zzzz")) total++; } break; }
  case "grid": { const g = Array.from({length: n}, () => new Array(n).fill(0)); for (let round = 0; round < 20; round++) for (let y = 0; y < n; y++) for (let x = 0; x < n; x++) g[y][x] = g[y][x] + x + y + round; for (let y = 0; y < n; y++) total += g[y][(y * 3) % n]; break; }
  case "slice": { const xs = randoms(1000); for (let i = 0; i < n; i++) { const part = xs.slice(i % 500, i % 500 + 100); total += part[50] % 10; } break; }
  case "find": { const xs = Array.from({length: 1000}, (_, i) => ({id: i, name: "u", score: i * 2})); for (let i = 0; i < n; i++) { const want = i % 1000; const u = xs.find(u => u.id == want); if (u) total += u.score; } break; }
}
console.log(total);
