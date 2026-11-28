use std::env;
enum Expr { Num(i64), Var(i64), Add(Box<Expr>, Box<Expr>), Mul(Box<Expr>, Box<Expr>), Neg(Box<Expr>), If(Box<Expr>, Box<Expr>, Box<Expr>) }
use Expr::*;
fn build(depth: i64, seed: i64) -> Expr {
    if depth == 0 { if seed % 2 == 0 { Num(seed % 10) } else { Var(seed % 4) } }
    else { match seed % 4 {
        0 => Add(Box::new(build(depth - 1, seed * 3 + 1)), Box::new(build(depth - 1, seed * 5 + 2))),
        1 => Mul(Box::new(build(depth - 1, seed * 7 + 3)), Box::new(build(depth - 1, seed + 1))),
        2 => Neg(Box::new(build(depth - 1, seed * 3 + 2))),
        _ => If(Box::new(build(depth - 1, seed + 3)), Box::new(build(depth - 1, seed * 2 + 1)), Box::new(build(depth - 1, seed * 3))),
    } }
}
fn eval(e: &Expr, env: &[i64]) -> i64 {
    match e {
        Num(n) => *n, Var(i) => env[*i as usize],
        Add(a, b) => (eval(a, env) + eval(b, env)) % 1000003,
        Mul(a, b) => eval(a, env) * eval(b, env) % 1000003,
        Neg(a) => 0 - eval(a, env),
        If(c, a, b) => if eval(c, env) % 2 == 0 { eval(a, env) } else { eval(b, env) },
    }
}
fn fib(n: i64) -> i64 { if n < 2 { n } else { fib(n - 1) + fib(n - 2) } }
fn main() {
    let args: Vec<String> = env::args().collect();
    let mode = args[1].as_str();
    let n: i64 = args[2].parse().unwrap();
    let mut total: i64 = 0;
    match mode {
        "interp" => { let e = build(16, 7); for i in 0..n { total += eval(&e, &vec![i, i + 1, i + 2, i + 3]) % 1000; } }
        "intLoop" | "intWrap" => { let (mut a, mut b) = (1i64, 0i64); for i in 0..n { a = (a * 31 + i) % 1000003; b = b + a / 3 - i % 5; } total = a + b; }
        "sumArr" => { let xs: Vec<i64> = (0..n).map(|i| i % 1000).collect(); for _ in 0..100 { for i in 0..n as usize { total += xs[i]; } } }
        "floatLoop" => { let (mut x, mut v) = (0.0f64, 1.0f64); for i in 0..n { let a = 0.0 - x * 0.5 - v * 0.01; v = v + a * 0.001; x = x + v * 0.001 + ((i % 3) as f64) * 0.000001; } total = (x * 1000000.0) as i64; }
        "mathLoop" => { let mut acc = 0.0f64; for i in 0..n { let t = i as f64 * 0.001; acc += t.sqrt() + t.sin() * t.cos(); } total = acc as i64; }
        "wide" => { let (mut a, mut b) = (1i128, 0i128); for i in 0..n { a = (a * 1000003 + i as i128) % 1000000000000000000000007i128; b = b + a / 3; } total = (b % 1000000007) as i64; }
        "fib" => { total = fib(n); }
        "collatz" => { for start in 1..=n { let (mut x, mut steps) = (start, 0); while x != 1 { x = if x % 2 == 0 { x / 2 } else { 3 * x + 1 }; steps += 1; } if steps > total { total = steps; } } }
        _ => {}
    }
    println!("{}", total);
}
