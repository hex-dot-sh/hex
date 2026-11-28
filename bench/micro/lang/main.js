const mode = process.argv[2], n = +process.argv[3];
const build = (depth, seed) => {
  if (depth == 0) return seed % 2 == 0 ? {t: 0, n: seed % 10} : {t: 1, n: seed % 4};
  switch (seed % 4) {
    case 0: return {t: 2, a: build(depth - 1, seed * 3 + 1), b: build(depth - 1, seed * 5 + 2)};
    case 1: return {t: 3, a: build(depth - 1, seed * 7 + 3), b: build(depth - 1, seed + 1)};
    case 2: return {t: 4, a: build(depth - 1, seed * 3 + 2)};
    default: return {t: 5, a: build(depth - 1, seed + 3), b: build(depth - 1, seed * 2 + 1), c: build(depth - 1, seed * 3)};
  }
};
const ev = (e, env) => {
  switch (e.t) {
    case 0: return e.n; case 1: return env[e.n];
    case 2: return (ev(e.a, env) + ev(e.b, env)) % 1000003;
    case 3: return ev(e.a, env) * ev(e.b, env) % 1000003;
    case 4: return -ev(e.a, env);
    default: return ev(e.a, env) % 2 == 0 ? ev(e.b, env) : ev(e.c, env);
  }
};
const simplify = e => {
  switch (e.t) {
    case 2: if (e.a.t == 0 && e.a.n == 0) return simplify(e.b); return {t: 2, a: simplify(e.a), b: simplify(e.b)};
    case 3: if (e.a.t == 0 && e.a.n == 1) return simplify(e.b); return {t: 3, a: simplify(e.a), b: simplify(e.b)};
    case 4: if (e.a.t == 4) return simplify(e.a.a); return {t: 4, a: simplify(e.a)};
    case 5: return {t: 5, a: simplify(e.a), b: simplify(e.b), c: simplify(e.c)};
  }
  return e;
};
const size = e => { switch (e.t) { case 0: case 1: return 1; case 2: case 3: return 1 + size(e.a) + size(e.b); case 4: return 1 + size(e.a); default: return 1 + size(e.a) + size(e.b) + size(e.c); } };
const half = x => x % 2 == 0 ? x / 2 : undefined;
const makeAdder = k => x => x + k;
const add3 = (a, b, c) => a + b * 2 + c * 3;
const compose = (f, g) => x => g(f(x));
const fib = n => n < 2 ? n : fib(n - 1) + fib(n - 2);
let total = 0;
switch (mode) {
  case "interp": { const e = build(16, 7); for (let i = 0; i < n; i++) total += ev(e, [i, i + 1, i + 2, i + 3]) % 1000; break; }
  case "rewrite": { const e = build(16, 7); for (let i = 0; i < n; i++) total += size(simplify(e)); break; }
  case "results": { const checked = x => { if (x < 0) throw new Error("empty"); if (x > 1000000000) throw new Error("big"); return x; };
    const step = x => { const a = checked(x); const b = checked(a + 1); const c = checked(b * 2); return c % 1000; };
    for (let i = 0; i < n; i++) { try { total += step(i); } catch (e) { total--; } } break; }
  case "options": for (let i = 0; i < n; i++) { let r = half(i); if (r !== undefined) r = half(r + 1); total += (r ?? 0) % 7; } break;
  case "closureCall": { const fs = [makeAdder(1), makeAdder(2), makeAdder(3), x => x * 2 % 1000]; for (let i = 0; i < n; i++) total = fs[i % 4](total) % 1000003; break; }
  case "partial": for (let i = 0; i < n; i++) { const f = add3.bind(null, i % 5); total = (total + f(i % 7, 3)) % 1000003; } break;
  case "composed": { const f = compose(compose(x => x + 1, x => x * 3), x => x % 1000); for (let i = 0; i < n; i++) total += f(i); break; }
  case "intLoop": case "intWrap": { let a = 1, b = 0; for (let i = 0; i < n; i++) { a = (a * 31 + i) % 1000003; b = b + Math.trunc(a / 3) - i % 5; } total = a + b; break; }
  case "sumArr": { const xs = Array.from({length: n}, (_, i) => i % 1000); for (let r = 0; r < 100; r++) for (let i = 0; i < n; i++) total += xs[i]; break; }
  case "floatLoop": { let x = 0.0, v = 1.0; for (let i = 0; i < n; i++) { const a = 0.0 - x * 0.5 - v * 0.01; v = v + a * 0.001; x = x + v * 0.001 + (i % 3) * 0.000001; } total = Math.trunc(x * 1000000.0); break; }
  case "mathLoop": { let acc = 0; for (let i = 0; i < n; i++) { const t = i * 0.001; acc += Math.sqrt(t) + Math.sin(t) * Math.cos(t); } total = Math.trunc(acc); break; }
  case "fib": total = fib(n); break;
  case "collatz": for (let start = 1; start <= n; start++) { let x = start, steps = 0; while (x != 1) { x = x % 2 == 0 ? x / 2 : 3 * x + 1; steps++; } if (steps > total) total = steps; } break;
}
console.log(total);
