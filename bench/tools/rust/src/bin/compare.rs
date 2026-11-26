//! Compares a run of the benchmark suite with a baseline, for the
//! regression guard (T81, D61): `name<TAB>value<TAB>unit` files from
//! bench/suite.sh.
//!
//! - A time (`ms`) more than the tolerance above the baseline, or a rate
//!   (`req/s`) more than the tolerance below it, is a regression.
//! - A count (`HEX_STATS`, `count`) is compared exactly: more is a
//!   regression, fewer an improvement to record with `--update`.
//! - A name the baseline has but the run does not is an error; a new name
//!   is reported, to add with `--update`.
//! - The numbers of what Hex is compared with (`.rust.`, `.go.`) are
//!   shown, never judged. A Hex time or rate with such a reference, as
//!   `trees.hex.ms` has `trees.rust.ms`, is judged as its ratio to it: both
//!   are measured on the machine at about the same time, so a machine that
//!   is slower as a whole (heat, other work) does not look like a
//!   regression. A mimalloc row is named `trees.rust.mimalloc.ms` (T194):
//!   it is a reference, and it does not replace `trees.rust.ms` as the
//!   number `trees.hex.ms` is judged against.
//! - A `hexq` row is the database bench written with `Query` (T184). Its
//!   reference is the same row written with `Sql.execute`, `db.….hex.rps`,
//!   so it is judged as its ratio to that: the SQL of both is the same
//!   text, and the ratio is what must hold.
//!
//! Prints a table, then the names that regressed, one per line after
//! `regressed:`; exits with 1 when any did.
//!
//!     compare <baseline.tsv> <run.tsv> [tolerance percent, default 5]

use std::collections::BTreeMap;
use std::process::ExitCode;

#[derive(Debug, Clone, PartialEq)]
struct Value {
    value: f64,
    unit: String,
}

fn read(text: &str) -> BTreeMap<String, Value> {
    text.lines()
        .filter_map(|line| {
            let mut parts = line.split('\t');
            let name = parts.next()?.trim();
            let value = parts.next()?.trim().parse().ok()?;
            let unit = parts.next().unwrap_or("").trim().to_string();
            (!name.is_empty()).then(|| (name.to_string(), Value { value, unit }))
        })
        .collect()
}

#[derive(Debug, PartialEq, Eq)]
enum Verdict {
    Same,
    Better,
    Worse,
    Missing,
    New,
}

fn judge(base: Option<&Value>, now: Option<&Value>, tolerance: f64) -> Verdict {
    let (Some(base), Some(now)) = (base, now) else {
        return if base.is_some() {
            Verdict::Missing
        } else {
            Verdict::New
        };
    };
    let (b, n) = (base.value, now.value);
    match base.unit.as_str() {
        "count" => match n.partial_cmp(&b) {
            Some(std::cmp::Ordering::Greater) => Verdict::Worse,
            Some(std::cmp::Ordering::Less) => Verdict::Better,
            _ => Verdict::Same,
        },
        // Higher is better. `queries/s` is the database bench (bench/db).
        "req/s" | "queries/s" => {
            if n < b * (1.0 - tolerance / 100.0) {
                Verdict::Worse
            } else if n > b * (1.0 + tolerance / 100.0) {
                Verdict::Better
            } else {
                Verdict::Same
            }
        }
        // Times, and anything else: lower is better.
        _ => {
            if n > b * (1.0 + tolerance / 100.0) {
                Verdict::Worse
            } else if n < b * (1.0 - tolerance / 100.0) {
                Verdict::Better
            } else {
                Verdict::Same
            }
        }
    }
}

/// A `.rust.` or `.go.` row is a reference: shown, never judged. That
/// includes `trees.rust.mimalloc.ms` (T194).
fn is_reference(name: &str) -> bool {
    name.contains(".rust.") || name.contains(".go.")
}

/// The reference of a Hex number: `x.hex.u` has `x.rust.u`, or else `x.go.u`.
/// `trees.rust.ms` wins over `trees.rust.mimalloc.ms`, which is a different name.
fn reference_of(name: &str, table: &BTreeMap<String, Value>) -> Option<f64> {
    if name.contains(".hexq.") {
        return table
            .get(&name.replace(".hexq.", ".hex."))
            .map(|v| v.value)
            .filter(|v| *v > 0.0);
    }
    let (before, after) = name.split_once(".hex.")?;
    ["rust", "go"]
        .iter()
        .find_map(|lang| table.get(&format!("{before}.{lang}.{after}")))
        .map(|v| v.value)
        .filter(|v| *v > 0.0)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        eprintln!("usage: compare <baseline.tsv> <run.tsv> [tolerance percent]");
        return ExitCode::from(2);
    }
    let read_file = |path: &str| {
        std::fs::read_to_string(path).unwrap_or_else(|e| {
            eprintln!("compare: cannot read {path}: {e}");
            std::process::exit(2)
        })
    };
    let base = read(&read_file(&args[0]));
    let now = read(&read_file(&args[1]));
    let tolerance: f64 = args.get(2).and_then(|t| t.parse().ok()).unwrap_or(5.0);
    let mut names: Vec<&String> = base.keys().chain(now.keys()).collect();
    names.sort();
    names.dedup();
    let mut regressed = Vec::new();
    println!("| Benchmark | Baseline | Now | Change | |");
    println!("| --- | ---: | ---: | ---: | --- |");
    for name in names {
        let (b, n) = (base.get(name), now.get(name));
        let reference = is_reference(name);
        // A Hex number with a reference in both runs: judged as a ratio.
        let ratio = |v: Option<&Value>, table: &BTreeMap<String, Value>| {
            let v = v?;
            if v.unit == "count" {
                return None;
            }
            let r = reference_of(name, table)?;
            Some(Value {
                value: v.value / r,
                unit: v.unit.clone(),
            })
        };
        let (rb, rn) = (ratio(b, &base), ratio(n, &now));
        let judged = match (&rb, &rn) {
            (Some(rb), Some(rn)) => judge(Some(rb), Some(rn), tolerance),
            _ => judge(b, n, tolerance),
        };
        let verdict = match judged {
            Verdict::Worse | Verdict::Better if reference => Verdict::Same,
            verdict => verdict,
        };
        let percent =
            |b: &Value, n: &Value| format!("{:+.1}%", (n.value - b.value) / b.value * 100.0);
        let change = match (b, n) {
            (Some(b), Some(n)) if b.value != 0.0 => match (&rb, &rn) {
                (Some(rb), Some(rn)) => format!("{} (ratio {})", percent(b, n), percent(rb, rn)),
                _ => percent(b, n),
            },
            _ => "-".to_string(),
        };
        let shown =
            |v: Option<&Value>| v.map_or("-".to_string(), |v| format!("{} {}", v.value, v.unit));
        let mark = match verdict {
            Verdict::Same if reference => "reference",
            Verdict::Same => "",
            Verdict::Better => "better",
            Verdict::Worse => "WORSE",
            Verdict::Missing => "MISSING",
            Verdict::New => "new",
        };
        println!(
            "| {name} | {} | {} | {change} | {mark} |",
            shown(b),
            shown(n)
        );
        if matches!(verdict, Verdict::Worse | Verdict::Missing) {
            regressed.push(name.clone());
        }
    }
    println!();
    println!("regressed:");
    for name in &regressed {
        println!("{name}");
    }
    if regressed.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(value: f64, unit: &str) -> Value {
        Value {
            value,
            unit: unit.to_string(),
        }
    }

    #[test]
    fn verdicts() {
        let t = 5.0;
        assert_eq!(
            judge(Some(&v(100.0, "ms")), Some(&v(104.0, "ms")), t),
            Verdict::Same
        );
        assert_eq!(
            judge(Some(&v(100.0, "ms")), Some(&v(106.0, "ms")), t),
            Verdict::Worse
        );
        assert_eq!(
            judge(Some(&v(100.0, "ms")), Some(&v(90.0, "ms")), t),
            Verdict::Better
        );
        assert_eq!(
            judge(Some(&v(1000.0, "req/s")), Some(&v(940.0, "req/s")), t),
            Verdict::Worse
        );
        assert_eq!(
            judge(Some(&v(1000.0, "req/s")), Some(&v(1100.0, "req/s")), t),
            Verdict::Better
        );
        assert_eq!(
            judge(Some(&v(1000.0, "req/s")), Some(&v(960.0, "req/s")), t),
            Verdict::Same
        );
        assert_eq!(
            judge(
                Some(&v(1000.0, "queries/s")),
                Some(&v(940.0, "queries/s")),
                t
            ),
            Verdict::Worse
        );
        assert_eq!(
            judge(Some(&v(7.0, "count")), Some(&v(8.0, "count")), t),
            Verdict::Worse
        );
        assert_eq!(
            judge(Some(&v(7.0, "count")), Some(&v(6.0, "count")), t),
            Verdict::Better
        );
        assert_eq!(
            judge(Some(&v(7.0, "count")), Some(&v(7.0, "count")), t),
            Verdict::Same
        );
        assert_eq!(judge(Some(&v(7.0, "count")), None, t), Verdict::Missing);
        assert_eq!(judge(None, Some(&v(7.0, "count")), t), Verdict::New);
    }

    #[test]
    fn files() {
        let read = read("a.ms\t12.5\tms\n\nbad line\nb\t3\tcount\n");
        assert_eq!(read.len(), 2);
        assert_eq!(read["a.ms"], v(12.5, "ms"));
    }

    #[test]
    fn mimalloc_rows_stay_references_and_do_not_replace_system_malloc() {
        assert!(is_reference("trees.rust.mimalloc.ms"));
        assert!(is_reference("json.rust.mimalloc.ms"));
        assert!(is_reference("update.64.rust.rps"));
        assert!(is_reference("update.64.go.rps"));
        assert!(!is_reference("trees.hex.ms"));
        assert!(!is_reference("update.64.hex.rps"));
        let mut table = BTreeMap::new();
        table.insert("trees.rust.ms".into(), v(100.0, "ms"));
        table.insert("trees.rust.mimalloc.ms".into(), v(80.0, "ms"));
        table.insert("update.64.rust.rps".into(), v(50_000.0, "req/s"));
        table.insert("update.64.go.rps".into(), v(40_000.0, "req/s"));
        assert_eq!(reference_of("trees.hex.ms", &table), Some(100.0));
        assert_eq!(reference_of("update.64.hex.rps", &table), Some(50_000.0));
    }

    #[test]
    fn a_query_row_is_judged_against_the_sql_row() {
        let mut table = BTreeMap::new();
        table.insert(
            "db.sqlite.single.8.hex.rps".into(),
            v(800_000.0, "queries/s"),
        );
        table.insert(
            "db.sqlite.single.8.hexq.rps".into(),
            v(790_000.0, "queries/s"),
        );
        table.insert(
            "db.sqlite.single.8.go.rps".into(),
            v(900_000.0, "queries/s"),
        );
        assert_eq!(
            reference_of("db.sqlite.single.8.hexq.rps", &table),
            Some(800_000.0)
        );
        assert_eq!(
            reference_of("db.sqlite.single.8.hex.rps", &table),
            Some(900_000.0)
        );
        assert!(!is_reference("db.sqlite.single.8.hexq.rps"));
        let mut lone = BTreeMap::new();
        lone.insert(
            "db.sqlite.single.8.hexq.rps".into(),
            v(790_000.0, "queries/s"),
        );
        assert_eq!(reference_of("db.sqlite.single.8.hexq.rps", &lone), None);
    }
}
