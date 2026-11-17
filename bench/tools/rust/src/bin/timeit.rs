//! Runs a command `-n` times and prints the median wall time in
//! milliseconds, for the benchmarks that are one program run (T80). The
//! command's standard output is discarded; its standard error is kept.
//!
//!     timeit -n 5 ./trees 18

use std::process::{Command, Stdio};
use std::time::Instant;

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut runs = 5;
    if args.first().map(String::as_str) == Some("-n") {
        runs = args[1].parse().expect("a number of runs");
        args.drain(..2);
    }
    let (program, rest) = args.split_first().expect("a command");
    let mut times = Vec::new();
    for _ in 0..runs {
        let start = Instant::now();
        let status = Command::new(program)
            .args(rest)
            .stdout(Stdio::null())
            .status()
            .expect("the command runs");
        let took = start.elapsed();
        assert!(status.success(), "`{program}` failed: {status}");
        times.push(took.as_secs_f64() * 1000.0);
    }
    times.sort_by(f64::total_cmp);
    println!("{:.1}", times[times.len() / 2]);
}
