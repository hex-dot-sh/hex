//! Binary trees in Rust, single-threaded, as bench/trees/hex/trees.hex: the
//! Benchmarks Game program with `Box`, no arena.
//!
//! `trees` uses the system allocator. `trees-mimalloc` is the same program
//! with mimalloc as the global allocator (T194). The regression guard keeps
//! comparing Hex with `trees`.

enum Tree {
    Leaf,
    Node(Box<Tree>, Box<Tree>),
}

fn make(depth: u32) -> Tree {
    if depth == 0 {
        Tree::Node(Box::new(Tree::Leaf), Box::new(Tree::Leaf))
    } else {
        Tree::Node(Box::new(make(depth - 1)), Box::new(make(depth - 1)))
    }
}

fn check(tree: &Tree) -> u64 {
    match tree {
        Tree::Leaf => 0,
        Tree::Node(left, right) => 1 + check(left) + check(right),
    }
}

pub fn run() {
    let n: u32 = std::env::args()
        .nth(1)
        .and_then(|a| a.parse().ok())
        .unwrap_or(18);
    let max_depth = n.max(6);
    let stretch = max_depth + 1;
    println!(
        "stretch tree of depth {stretch}\t check: {}",
        check(&make(stretch))
    );
    let long = make(max_depth);
    let mut depth = 4;
    while depth <= max_depth {
        let iterations = 1u64 << (max_depth - depth + 4);
        let mut total = 0;
        for _ in 0..iterations {
            total += check(&make(depth));
        }
        println!("{iterations}\t trees of depth {depth}\t check: {total}");
        depth += 2;
    }
    println!(
        "long lived tree of depth {max_depth}\t check: {}",
        check(&long)
    );
}
