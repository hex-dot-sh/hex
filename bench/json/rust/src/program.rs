//! JSON parse and print in Rust, as bench/json/hex/parse_print.hex: the file
//! is read once, then parsed into a `serde_json::Value` and printed
//! compactly, the given number of times.
//!
//! `json` uses the system allocator. `json-mimalloc` is the same program
//! with mimalloc (T194). The regression guard keeps comparing Hex with `json`.

pub fn run() {
    let mut args = std::env::args().skip(1);
    let path = args.next().expect("a JSON file");
    let rounds: usize = args.next().and_then(|a| a.parse().ok()).unwrap_or(20);
    let text = std::fs::read_to_string(&path).expect("the file");
    let mut printed = 0;
    for _ in 0..rounds {
        let value: serde_json::Value = serde_json::from_str(&text).expect("valid JSON");
        printed += serde_json::to_string(&value).expect("printable").len();
    }
    println!("{printed}");
}
