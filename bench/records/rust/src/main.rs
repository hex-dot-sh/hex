//! Arrays of records (T229), as bench/records/hex/records.hex: a
//! `Vec<Point>` stores the records flat. Strings are `Rc<str>`, shared
//! when a record is copied, as Hex and Go share them. Written as Rust is
//! usually written: iterators, `sort_by_key`, one allocation per `Vec`.
//!
//!     records <part> <n> <rounds>

use std::rc::Rc;

#[derive(Clone, Copy)]
struct Point {
    id: i64,
    x: i64,
    y: i64,
    key: i64,
}

#[derive(Clone)]
struct User {
    #[allow(dead_code)]
    id: i64,
    name: Rc<str>,
    score: i64,
}

fn make(i: i64, n: i64) -> Point {
    Point {
        id: i,
        x: i * 3 % 1000,
        y: i * 7 % 1000,
        key: i * 7919 % n,
    }
}

fn points(n: i64) -> Vec<Point> {
    let mut xs = Vec::new();
    for i in 0..n {
        xs.push(make(i, n));
    }
    xs
}

fn build(n: i64, rounds: i64) -> i64 {
    let mut total = 0;
    for _ in 0..rounds {
        let xs = std::hint::black_box(points(n));
        total += xs.len() as i64 + xs[n as usize - 1].x;
    }
    total
}

fn read(n: i64, rounds: i64) -> i64 {
    let xs = points(n);
    let mut total = 0;
    for _ in 0..rounds {
        let xs = std::hint::black_box(&xs);
        total += xs.iter().map(|p| p.x).sum::<i64>();
    }
    total
}

fn update(n: i64, rounds: i64) -> i64 {
    let mut xs = points(n);
    for _ in 0..rounds {
        for p in std::hint::black_box(&mut xs).iter_mut() {
            p.y = (p.y + p.x) % 1000;
        }
    }
    xs.iter().map(|p| p.y).sum()
}

fn mapfilter(n: i64, rounds: i64) -> i64 {
    let xs = points(n);
    let mut total = 0;
    for round in 1..=rounds {
        let ys: Vec<Point> = xs
            .iter()
            .map(|p| Point {
                x: p.x + round,
                ..*p
            })
            .filter(|p| p.x % 2 == 0)
            .collect();
        total += ys.len() as i64 + ys[0].x;
    }
    total
}

fn sort(n: i64, rounds: i64) -> i64 {
    let xs = points(n);
    let mut total = 0;
    let n = n as usize;
    for _ in 0..rounds {
        let mut ys = xs.clone();
        ys.sort_by_key(|p| p.key);
        total += ys[0].id + ys[n / 2].id + ys[n - 1].id;
    }
    total
}

fn strings(n: i64, rounds: i64) -> i64 {
    let xs: Vec<User> = (0..n)
        .map(|i| User {
            id: i,
            name: format!("user number {i}").into(),
            score: 0,
        })
        .collect();
    let mut total = 0;
    for round in 1..=rounds {
        let ys: Vec<User> = xs
            .iter()
            .map(|u| User {
                score: u.score + round,
                ..u.clone()
            })
            .collect();
        for u in &ys {
            total += u.name.len() as i64 + u.score % 7;
        }
    }
    total
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let part = args.get(1).map_or("read", String::as_str);
    let n = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(100_000);
    let rounds = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(10);
    let total = match part {
        "build" => build(n, rounds),
        "read" => read(n, rounds),
        "update" => update(n, rounds),
        "mapfilter" => mapfilter(n, rounds),
        "sort" => sort(n, rounds),
        "strings" => strings(n, rounds),
        _ => {
            eprintln!("unknown part {part}");
            std::process::exit(1);
        }
    };
    println!("{total}");
}
