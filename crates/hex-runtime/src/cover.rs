//! The coverage report of `hex test -cover` (stdlib §7, T164, D167).
//!
//! A test program built with `-cover` hands its counters to the runtime
//! as it starts ([`hex_test_cover`]), with what the compiler knows of each
//! (`hex_codegen::cover::Plan::describe`): its function and place, and how
//! many statements its block holds. Once the tests are done, the runner
//! prints a line for each function and file and the total, puts the share
//! of statements run on the package line, as `go test -cover` does, and
//! writes the counters with `-coverprofile` in Go's profile format.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;

use crate::object::Header;
use crate::string::bytes;

struct Registered {
    /// The address of the counters, an array of `u32`.
    counters: usize,
    described: String,
}

static COVER: Mutex<Option<Registered>> = Mutex::new(None);

/// Hands the runtime the coverage counters at `counters`, described by
/// `described`. Borrows the string.
///
/// # Safety
///
/// `counters` must be the address of as many `u32`s as `described` has
/// blocks, for as long as the program runs; `described` a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_test_cover(counters: u64, described: *const Header) {
    // SAFETY: a live string.
    let described = String::from_utf8_lossy(unsafe { bytes(&described) }).into_owned();
    *COVER.lock().unwrap_or_else(|e| e.into_inner()) = Some(Registered {
        counters: counters as usize,
        described,
    });
}

/// What the program measured, read once the tests are done: `None` when it
/// was built without `-cover`.
pub(crate) fn measured() -> Option<Coverage> {
    let cover = COVER.lock().unwrap_or_else(|e| e.into_inner());
    let registered = cover.as_ref()?;
    let mut coverage = Coverage::parse(&registered.described);
    for (i, block) in coverage.blocks.iter_mut().enumerate() {
        // SAFETY: the counters `hex_test_cover` was given, one per block.
        let counter = unsafe { &*(registered.counters as *const AtomicU32).add(i) };
        block.count = counter.load(Ordering::Relaxed);
    }
    Some(coverage)
}

#[derive(Debug, Default)]
pub(crate) struct Coverage {
    mode: String,
    functions: Vec<Function>,
    blocks: Vec<Block>,
}

#[derive(Debug)]
struct Function {
    file: String,
    line: u32,
    name: String,
}

#[derive(Debug)]
struct Block {
    func: usize,
    /// As Go's profile writes it: `3.24,5.2`.
    place: String,
    stmts: u64,
    count: u32,
}

/// Statements run, and in all.
#[derive(Clone, Copy, Default)]
struct Tally {
    run: u64,
    all: u64,
}

impl Tally {
    fn add(&mut self, other: Tally) {
        self.run += other.run;
        self.all += other.all;
    }

    fn percent(self) -> String {
        format!("{:.1}%", 100.0 * self.run as f64 / self.all.max(1) as f64)
    }
}

impl Coverage {
    fn parse(text: &str) -> Coverage {
        let mut coverage = Coverage::default();
        for line in text.lines() {
            let fields: Vec<&str> = line.split('\t').collect();
            match fields.as_slice() {
                ["mode", mode] => coverage.mode = mode.to_string(),
                ["f", file, line, name] => coverage.functions.push(Function {
                    file: file.to_string(),
                    line: line.parse().unwrap_or(0),
                    name: name.to_string(),
                }),
                ["b", func, place, stmts] => coverage.blocks.push(Block {
                    func: func.parse().unwrap_or(0),
                    place: place.to_string(),
                    stmts: stmts.parse().unwrap_or(0),
                    count: 0,
                }),
                _ => {}
            }
        }
        coverage
    }

    fn total(&self) -> Tally {
        let mut total = Tally::default();
        for tally in self.by_function() {
            total.add(tally);
        }
        total
    }

    fn by_function(&self) -> Vec<Tally> {
        let mut tallies = vec![Tally::default(); self.functions.len()];
        for block in &self.blocks {
            if let Some(tally) = tallies.get_mut(block.func) {
                tally.all += block.stmts;
                if block.count > 0 {
                    tally.run += block.stmts;
                }
            }
        }
        tallies
    }

    /// What the package line ends with: `coverage: 75.0% of statements`.
    pub(crate) fn summary(&self) -> String {
        let total = self.total();
        if total.all == 0 {
            "coverage: [no statements]".to_string()
        } else {
            format!("coverage: {} of statements", total.percent())
        }
    }

    /// A line for each function with statements, as `go tool cover -func`
    /// prints it, then one for its file, and the total at the end; the
    /// columns lined up.
    pub(crate) fn report(&self) -> String {
        let tallies = self.by_function();
        let mut order: Vec<usize> = (0..self.functions.len())
            .filter(|&i| tallies[i].all > 0)
            .collect();
        order.sort_by(|&a, &b| {
            let (a, b) = (&self.functions[a], &self.functions[b]);
            (&a.file, a.line).cmp(&(&b.file, b.line))
        });
        let mut rows: Vec<[String; 3]> = Vec::new();
        let mut file = Tally::default();
        for (n, &i) in order.iter().enumerate() {
            let f = &self.functions[i];
            rows.push([
                format!("{}:{}:", f.file, f.line),
                f.name.clone(),
                tallies[i].percent(),
            ]);
            file.add(tallies[i]);
            let last = order
                .get(n + 1)
                .is_none_or(|&next| self.functions[next].file != f.file);
            if last {
                rows.push([f.file.clone(), "(file)".to_string(), file.percent()]);
                file = Tally::default();
            }
        }
        rows.push([
            "total:".to_string(),
            "(statements)".to_string(),
            self.total().percent(),
        ]);
        let width = |c: usize| rows.iter().map(|r| r[c].chars().count()).max().unwrap_or(0);
        let (first, second) = (width(0), width(1));
        let mut out = String::new();
        for [place, name, percent] in &rows {
            out.push_str(&format!("{place:first$}  {name:second$}  {percent:>6}\n"));
        }
        out
    }

    /// The counters in Go's profile format, read by `go tool cover`.
    pub(crate) fn profile(&self) -> String {
        let mut out = format!("mode: {}\n", self.mode);
        for block in &self.blocks {
            let file = self.functions.get(block.func).map_or("", |f| &f.file);
            out.push_str(&format!(
                "{file}:{} {} {}\n",
                block.place, block.stmts, block.count
            ));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Coverage {
        let mut coverage = Coverage::parse(
            "mode\tset\n\
             f\tsrc/b.hex\t3\tzero\n\
             f\tsrc/a.hex\t9\tlater\n\
             f\tsrc/a.hex\t1\tfirst\n\
             f\tsrc/a.hex\t20\tvalue\n\
             b\t2\t2.3,3.10\t2\n\
             b\t2\t4.5,4.9\t1\n\
             b\t1\t10.3,10.8\t1\n\
             b\t0\t4.3,4.9\t3\n",
        );
        coverage.blocks[0].count = 1;
        coverage.blocks[2].count = 1;
        coverage
    }

    #[test]
    fn report_per_function_and_file() {
        let coverage = sample();
        assert_eq!(
            coverage.report(),
            "src/a.hex:1:  first          66.7%\n\
             src/a.hex:9:  later         100.0%\n\
             src/a.hex     (file)         75.0%\n\
             src/b.hex:3:  zero            0.0%\n\
             src/b.hex     (file)          0.0%\n\
             total:        (statements)   42.9%\n"
        );
        assert_eq!(coverage.summary(), "coverage: 42.9% of statements");
        assert_eq!(
            coverage.profile(),
            "mode: set\n\
             src/a.hex:2.3,3.10 2 1\n\
             src/a.hex:4.5,4.9 1 0\n\
             src/a.hex:10.3,10.8 1 1\n\
             src/b.hex:4.3,4.9 3 0\n"
        );
    }

    #[test]
    fn nothing_to_measure() {
        let coverage = Coverage::parse("mode\tcount\nf\tsrc/a.hex\t1\tvalue\n");
        assert_eq!(coverage.summary(), "coverage: [no statements]");
        assert_eq!(coverage.report(), "total:  (statements)    0.0%\n");
        assert_eq!(coverage.profile(), "mode: count\n");
    }
}
