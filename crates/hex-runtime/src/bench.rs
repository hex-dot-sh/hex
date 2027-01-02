//! The benchmarks of `hex test -bench` (stdlib §7, T137), as Go's.
//!
//! The runner runs each benchmark on a task of its own, one after another.
//! Its `Bench.loop(f)` asks [`hex_bench_next`] how many times to run `f`
//! in the next round: 1 at first, then as many as the round before
//! predicts for `-benchtime` (1 s), at most 100 times more, until a round
//! lasts that long. With `-benchtime 100x`, one round of 100. The last
//! round is the measure: its time, and the heap allocations and bytes all
//! threads made in it (the counts of `HEX_STATS`, which the runner turns
//! on), each per iteration.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::value::abi;

/// How long, or how many times, a benchmark runs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BenchTime {
    Time(Duration),
    Count(u64),
}

impl Default for BenchTime {
    fn default() -> Self {
        BenchTime::Time(Duration::from_secs(1))
    }
}

/// `1s`, `500ms`, `1.5s`, `2m`, or `100x`.
pub fn parse_benchtime(text: &str) -> Option<BenchTime> {
    if let Some(count) = text.strip_suffix('x') {
        return count
            .parse::<u64>()
            .ok()
            // `Bench.loop` counts in an `int`.
            .filter(|n| *n > 0 && i64::try_from(*n).is_ok())
            .map(BenchTime::Count);
    }
    let units = [
        ("ns", 1e-9),
        ("us", 1e-6),
        ("µs", 1e-6),
        ("ms", 1e-3),
        ("s", 1.0),
        ("m", 60.0),
    ];
    units.iter().find_map(|(unit, seconds)| {
        let number = text.strip_suffix(unit)?;
        let value = number.parse::<f64>().ok()?;
        // No more than thirty years: a `Duration`, and a moment that far
        // ahead, have an end.
        (value > 0.0 && value * seconds < 1e9)
            .then(|| BenchTime::Time(Duration::from_secs_f64(value * seconds)))
    })
}

/// What one round measured.
#[derive(Clone, Copy, Debug)]
pub struct Measure {
    pub n: u64,
    pub elapsed: Duration,
    pub allocs: u64,
    pub bytes: u64,
}

struct Round {
    target: BenchTime,
    /// The iterations of the round running now; 0 before the first.
    n: u64,
    started: Instant,
    at_start: (u64, u64),
    /// The last round, once it is the measure.
    done: Option<Measure>,
}

static ROUND: Mutex<Option<Round>> = Mutex::new(None);

/// Starts measuring a benchmark.
pub(crate) fn begin(target: BenchTime) {
    *ROUND.lock().unwrap_or_else(|e| e.into_inner()) = Some(Round {
        target,
        n: 0,
        started: Instant::now(),
        at_start: (0, 0),
        done: None,
    });
}

/// The measure of the benchmark that ran, if its `Bench.loop` finished.
pub(crate) fn end() -> Option<Measure> {
    ROUND
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take()
        .and_then(|round| round.done)
}

/// The iterations of the round after one of `n` that took `elapsed`, for
/// `goal`: Go's prediction, with a fifth more, at least one more and at
/// most a hundred times more.
fn predict(n: u64, elapsed: Duration, goal: Duration) -> u64 {
    let per = (elapsed.as_nanos() as f64 / n as f64).max(1.0);
    let wanted = goal.as_nanos() as f64 / per * 1.2;
    let most = n.saturating_mul(100) as f64;
    (wanted.min(most) as u64).max(n + 1).min(1_000_000_000)
}

/// `Bench.loop`'s question: how many iterations the next round runs. 0
/// when the round that just ended is the measure, -1 outside a benchmark.
#[abi]
pub fn hex_bench_next() -> i64 {
    let mut round = ROUND.lock().unwrap_or_else(|e| e.into_inner());
    let Some(round) = round.as_mut() else {
        return -1;
    };
    if round.done.is_some() {
        return 0;
    }
    let now = Instant::now();
    let next = if round.n == 0 {
        match round.target {
            BenchTime::Count(n) => n,
            BenchTime::Time(_) => 1,
        }
    } else {
        let elapsed = now - round.started;
        let (allocs, bytes) = crate::stats::allocations();
        let measure = Measure {
            n: round.n,
            elapsed,
            allocs: allocs - round.at_start.0,
            bytes: bytes - round.at_start.1,
        };
        match round.target {
            BenchTime::Time(goal) if elapsed < goal && round.n < 1_000_000_000 => {
                predict(round.n, elapsed, goal)
            }
            _ => {
                round.done = Some(measure);
                return 0;
            }
        }
    };
    round.n = next;
    round.at_start = crate::stats::allocations();
    round.started = Instant::now();
    next as i64
}

/// A line of the report, as `go test -bench` writes it.
pub(crate) fn line(name: &str, width: usize, m: &Measure) -> String {
    let n = m.n.max(1);
    let per = m.elapsed.as_nanos() as f64 / n as f64;
    let time = if per >= 100.0 {
        format!("{per:.0}")
    } else {
        format!("{per:.2}")
    };
    format!(
        "{name:<width$}  {:>10}  {time:>12} ns/op  {:>8} B/op  {:>6} allocs/op\n",
        m.n,
        m.bytes / n,
        m.allocs / n,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn benchtimes() {
        assert_eq!(parse_benchtime("100x"), Some(BenchTime::Count(100)));
        // Attack round 40: a backtrace of Rust in place of a message.
        for text in ["1e30s", "1e300m", "inf s", "NaNs", "-1s"] {
            assert_eq!(parse_benchtime(text), None, "{text}");
        }
        assert_eq!(
            parse_benchtime("1s"),
            Some(BenchTime::Time(Duration::from_secs(1)))
        );
        assert_eq!(
            parse_benchtime("250ms"),
            Some(BenchTime::Time(Duration::from_millis(250)))
        );
        assert_eq!(
            parse_benchtime("1.5s"),
            Some(BenchTime::Time(Duration::from_millis(1500)))
        );
        assert_eq!(parse_benchtime("0x"), None);
        assert_eq!(parse_benchtime("fast"), None);
        assert_eq!(parse_benchtime("-1s"), None);
    }

    #[test]
    fn rounds_grow_toward_the_goal() {
        let goal = Duration::from_secs(1);
        // 1 iteration in 1 µs: at most a hundred times more.
        assert_eq!(predict(1, Duration::from_micros(1), goal), 100);
        // 1000 in 10 ms: about 1.2 s worth.
        assert_eq!(predict(1000, Duration::from_millis(10), goal), 100_000);
        assert_eq!(predict(100_000, Duration::from_millis(500), goal), 240_000);
        // Never fewer than one more.
        assert_eq!(predict(5, Duration::from_secs(10), goal), 6);
    }

    #[test]
    fn report_lines() {
        let m = Measure {
            n: 2000,
            elapsed: Duration::from_micros(3000),
            allocs: 4000,
            bytes: 192_000,
        };
        assert_eq!(
            line("benchSplit", 12, &m),
            "benchSplit          2000          1500 ns/op        96 B/op       2 allocs/op\n"
        );
        let fast = Measure {
            n: 1_000_000,
            elapsed: Duration::from_millis(12),
            allocs: 0,
            bytes: 0,
        };
        assert!(line("benchAdd", 8, &fast).contains("12.00 ns/op"));
    }
}
