//! `hex prof`: builds a program, runs it while the runtime samples it, and
//! writes what it found as a pprof profile and a summary (overview,
//! Performance plan; D125, T139).
//!
//! The runtime (`hex-runtime/src/prof.rs`) writes the addresses it sampled
//! to the file named by `HEX_PROF`. Here they are named from the binary's
//! symbol table: a Hex function's symbol is `hx<index>_...`, and the index
//! gives its Hex name (`fib`, `Array.map<int>`); the runtime's are its own
//! symbols. The binary may be loaded anywhere, so the runtime also writes
//! where `hex_start` is, which gives the distance from the file's
//! addresses.
//!
//! The summary charges the runtime's frames to the Hex function that
//! called them; the pprof file keeps every frame.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use hex_codegen::backend::Opt;

use crate::cli::{self, FAILED};
use crate::package;

const USAGE: &str = "hex prof [--release] [-o <file>] [<file.hex>] [-- program arguments...]";

pub const HELP: &str = "\
hex prof - profile a program

Usage: hex prof [--release] [-o <file>] [<file.hex>] [-- program arguments...]

Builds the program, runs it with the arguments after `--` until it ends,
and samples it 1000 times a second while it runs. Then it writes the
profile to `hex.pprof`, in pprof's format, and prints a summary:

  - the Hex functions where the time went: `self` counts the samples
    taken in the function itself, `total` those taken in it or in what
    it called;
  - where the program allocates on the heap, estimated from one sample
    every 512 KiB allocated;
  - where copy-on-write copies an `array` or `bytes`, with the bytes
    copied.

Open the profile with `go tool pprof -http=: hex.pprof`, or in speedscope.
In a `--release` build LLVM puts small functions inside their callers, so
their time counts in the caller; `hex_main` is the one that runs `main`.

With no file, in a directory that has `hex.toml`, the program is
`src/main.hex`.

Options:
  --release    Profile an optimized build, made with LLVM
  -o <file>    Write the profile to <file> instead of `hex.pprof`

Environment:
  HEX_PROF_HZ  Samples a second, from 1 to 10000 (default 1000)
";

/// How many rows each part of the summary shows.
const TOP: usize = 10;

pub fn run(args: &[String]) -> ExitCode {
    if cli::wants_help(args) {
        return cli::help(HELP);
    }
    let (ours, program_args) = match args.iter().position(|a| a == "--") {
        Some(i) => (&args[..i], &args[i + 1..]),
        None => (args, &[][..]),
    };
    let mut release = false;
    let mut out = PathBuf::from("hex.pprof");
    let mut files = Vec::new();
    let mut rest = ours.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--release" => release = true,
            "-o" => match rest.next() {
                Some(file) => out = PathBuf::from(file),
                None => return usage("`-o` needs a file, as in `-o cpu.pprof`"),
            },
            _ if arg.starts_with("-o=") => out = PathBuf::from(&arg[3..]),
            _ if arg.starts_with('-') => return usage(&format!("unknown option `{arg}`")),
            _ => files.push(arg),
        }
    }
    if release && !cfg!(feature = "llvm") {
        eprintln!(
            "hex: `--release` builds with LLVM 19, which this `hex` was built without; \
             leave out `--release` to profile a Cranelift build"
        );
        return ExitCode::from(FAILED);
    }
    let opt = if release { Opt::Speed } else { Opt::None };
    let temp = match cli::TempDir::new("hex-prof") {
        Ok(temp) => temp,
        Err(e) => {
            eprintln!(
                "hex prof: cannot create a temporary directory: {}",
                cli::io_text(&e)
            );
            return ExitCode::from(FAILED);
        }
    };
    let dir = temp.path().to_path_buf();
    let built = match files.as_slice() {
        [] => match package::load(Path::new(".")) {
            Ok(Some(pkg)) => {
                crate::build::build_listed(&pkg.main, opt, &dir, &pkg.name, &pkg.mounts)
            }
            Ok(None) => {
                return usage(
                    "give one file to profile, as in `hex prof main.hex`, \
                     or run it in a directory with `hex.toml`",
                );
            }
            Err(status) => Err(status),
        },
        [file] => crate::build::build_into_listed(Path::new(file), opt, &dir),
        _ => {
            return usage("give one file to profile, as in `hex prof main.hex`");
        }
    };
    match built {
        Ok((binary, functions)) => profile(&binary, &functions, program_args, &dir, &out),
        Err(status) => ExitCode::from(status),
    }
}

fn usage(message: &str) -> ExitCode {
    cli::usage_error("prof", message, USAGE)
}

/// Runs `binary`, then writes the profile to `out` and prints the summary.
fn profile(
    binary: &Path,
    functions: &HashMap<String, String>,
    args: &[String],
    dir: &Path,
    out: &Path,
) -> ExitCode {
    let raw_path = dir.join("samples");
    keep_running_on_interrupt();
    let ran = Command::new(binary)
        .args(args)
        .env("HEX_PROF", &raw_path)
        .status();
    let ran = match ran {
        Ok(status) => status,
        Err(e) => {
            eprintln!("hex prof: cannot run the program: {}", cli::io_text(&e));
            return ExitCode::from(FAILED);
        }
    };
    let Ok(text) = std::fs::read_to_string(&raw_path) else {
        eprintln!(
            "hex prof: the program ended without writing its profile; \
             a program stopped by a signal, or that exits from a panic \
             while it unwinds, writes none"
        );
        return ExitCode::from(FAILED);
    };
    let raw = match Raw::parse(&text) {
        Ok(raw) => raw,
        Err(e) => {
            eprintln!("hex prof: cannot read the samples: {e}");
            return ExitCode::from(FAILED);
        }
    };
    let symbols = match Symbols::read(binary, functions) {
        Ok(symbols) => symbols,
        Err(e) => {
            eprintln!("hex prof: cannot read the symbols of the program: {e}");
            return ExitCode::from(FAILED);
        }
    };
    let profile = Profile::resolve(&raw, &symbols, binary);
    if let Err(e) = std::fs::write(out, profile.pprof()) {
        eprintln!(
            "hex prof: cannot write `{}`: {}",
            out.display(),
            cli::io_text(&e)
        );
        return ExitCode::from(FAILED);
    }
    eprint!("{}", profile.summary(&out.display().to_string()));
    match ran.code() {
        Some(0) => ExitCode::SUCCESS,
        Some(code) => ExitCode::from(code.clamp(1, 255) as u8),
        None => ExitCode::from(FAILED),
    }
}

/// Ctrl-C goes to the program and to `hex prof` alike: a server shuts down
/// gracefully and writes its profile, which `hex prof` must still be
/// there to read. A handler that does nothing, unlike ignoring the signal,
/// is not passed on to the program, which gets the default action back.
fn keep_running_on_interrupt() {
    extern "C" fn nothing(_: libc::c_int) {}
    // SAFETY: a handler that does nothing.
    unsafe {
        let mut action: libc::sigaction = std::mem::zeroed();
        action.sa_sigaction = nothing as *const () as usize;
        action.sa_flags = libc::SA_RESTART;
        libc::sigemptyset(&mut action.sa_mask);
        libc::sigaction(libc::SIGINT, &action, std::ptr::null_mut());
    }
}

/// What the runtime wrote.
#[derive(Debug, Default)]
struct Raw {
    hz: u64,
    anchor: u64,
    duration: u64,
    lost: u64,
    samples: Vec<RawSample>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Cpu,
    Alloc,
    Copy,
}

#[derive(Debug)]
struct RawSample {
    kind: Kind,
    count: u64,
    bytes: u64,
    /// The innermost first: for time, the interrupted instruction, then
    /// return addresses.
    frames: Vec<u64>,
}

impl Raw {
    fn parse(text: &str) -> Result<Raw, String> {
        let mut lines = text.lines();
        if lines.next() != Some("hex prof v1") {
            return Err("it does not start with `hex prof v1`".to_string());
        }
        let mut raw = Raw::default();
        for (n, line) in lines.enumerate() {
            let bad = || format!("line {} is `{line}`", n + 2);
            let mut words = line.split_ascii_whitespace();
            let key = words.next().unwrap_or("");
            let mut number = |hex: bool| -> Result<u64, String> {
                let word = words.next().ok_or_else(bad)?;
                let parsed = if hex {
                    u64::from_str_radix(word, 16)
                } else {
                    word.parse()
                };
                parsed.map_err(|_| bad())
            };
            match key {
                "hz" => raw.hz = number(false)?,
                "anchor" => raw.anchor = number(true)?,
                "duration" => raw.duration = number(false)?,
                "lost" => raw.lost = number(false)?,
                "cpu" | "alloc" | "copy" => {
                    let kind = match key {
                        "cpu" => Kind::Cpu,
                        "alloc" => Kind::Alloc,
                        _ => Kind::Copy,
                    };
                    let count = number(false)?;
                    let bytes = if kind == Kind::Cpu { 0 } else { number(false)? };
                    let frames = words
                        .map(|w| u64::from_str_radix(w, 16).map_err(|_| bad()))
                        .collect::<Result<_, _>>()?;
                    raw.samples.push(RawSample {
                        kind,
                        count,
                        bytes,
                        frames,
                    });
                }
                "" => {}
                _ => return Err(bad()),
            }
        }
        if raw.hz == 0 {
            return Err("it gives no `hz`".to_string());
        }
        Ok(raw)
    }
}

/// The functions of a binary, by the address of their first instruction.
struct Symbols {
    /// Sorted by address: each function's start, name, whether it is a Hex
    /// function, and its symbol.
    starts: Vec<(u64, String, bool, String)>,
    /// The ranges of the binary's code.
    text: Vec<(u64, u64)>,
    /// Where `hex_start` is in the file.
    anchor: u64,
}

/// The functions the compiler writes under fixed names; in a `--release`
/// build `main` and what it calls may all be inside `hex_main`.
const ENTRIES: [&str; 2] = ["hex_main", "hex_release_globals"];

/// The symbol `hx<number>_...` that `hex` gave the function of `symbol`,
/// which LLVM may have added to, as in `hx0_Main_fib.cold`.
fn hex_function(symbol: &str) -> Option<&str> {
    let symbol = symbol.split('.').next()?;
    let digits = symbol.strip_prefix("hx")?;
    let end = digits.find('_')?;
    digits[..end].parse::<usize>().ok().map(|_| symbol)
}

impl Symbols {
    fn read(binary: &Path, functions: &HashMap<String, String>) -> Result<Symbols, String> {
        use object::{Object, ObjectSection, ObjectSymbol, SectionKind, SymbolKind};
        let data = std::fs::read(binary).map_err(|e| cli::io_text(&e))?;
        let file = object::File::parse(&*data).map_err(|e| e.to_string())?;
        let macho = file.format() == object::BinaryFormat::MachO;
        let text = file
            .sections()
            .filter(|s| s.kind() == SectionKind::Text)
            .map(|s| (s.address(), s.address() + s.size()))
            .collect();
        let mut by_address: BTreeMap<u64, (String, bool, String)> = BTreeMap::new();
        let mut anchor = None;
        for symbol in file.symbols() {
            if symbol.kind() != SymbolKind::Text || symbol.address() == 0 {
                continue;
            }
            let Ok(name) = symbol.name() else { continue };
            let name = if macho {
                name.strip_prefix('_').unwrap_or(name)
            } else {
                name
            };
            // Labels the assembler leaves at the start of sections.
            if name.is_empty() || name.starts_with("ltmp") || name.starts_with('$') {
                continue;
            }
            if name == "hex_start" {
                anchor = Some(symbol.address());
            }
            let named = match hex_function(name).and_then(|symbol| functions.get(symbol)) {
                Some(hex) => (hex.clone(), true, name.to_string()),
                // The compiled entry, which runs `main`.
                None if ENTRIES.contains(&name) => (name.to_string(), true, name.to_string()),
                None => (demangle(name), false, name.to_string()),
            };
            // Of two names for one address, a Hex function's wins.
            match by_address.get(&symbol.address()) {
                Some((_, true, _)) => {}
                _ => {
                    by_address.insert(symbol.address(), named);
                }
            }
        }
        let anchor = anchor.ok_or("it has no `hex_start`; was it built by `hex`?")?;
        Ok(Symbols {
            starts: by_address
                .into_iter()
                .map(|(address, (name, hex, symbol))| (address, name, hex, symbol))
                .collect(),
            text,
            anchor,
        })
    }

    /// The function `address` is in: its name, whether it is Hex's, and
    /// its symbol; `None` outside the code.
    fn function(&self, address: u64) -> Option<(&str, bool, &str)> {
        if !self
            .text
            .iter()
            .any(|(start, end)| (*start..*end).contains(&address))
        {
            return None;
        }
        let index = self.starts.partition_point(|(start, ..)| *start <= address);
        let (_, name, hex, symbol) = self.starts.get(index.checked_sub(1)?)?;
        Some((name, *hex, symbol))
    }
}

/// A Rust symbol in the legacy mangling (`_ZN...E`) as a path, without its
/// hash; any other symbol as it is.
fn demangle(symbol: &str) -> String {
    let Some(mut rest) = symbol.strip_prefix("_ZN") else {
        return symbol.to_string();
    };
    let mut parts = Vec::new();
    while !rest.starts_with('E') {
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        let Ok(len) = rest[..digits].parse::<usize>() else {
            return symbol.to_string();
        };
        let Some(part) = rest.get(digits..digits + len) else {
            return symbol.to_string();
        };
        parts.push(part);
        rest = &rest[digits + len..];
    }
    if parts
        .last()
        .is_some_and(|p| p.len() == 17 && p.starts_with('h'))
    {
        parts.pop();
    }
    let path = parts
        .iter()
        .map(|p| {
            p.strip_prefix('_')
                .filter(|q| q.starts_with('$'))
                .unwrap_or(p)
        })
        .collect::<Vec<_>>()
        .join("::");
    let mut out = path;
    for (from, to) in [
        ("$LT$", "<"),
        ("$GT$", ">"),
        ("$RF$", "&"),
        ("$BP$", "*"),
        ("$C$", ","),
        ("$SP$", "@"),
        ("$u20$", " "),
        ("$u27$", "'"),
        ("$u5b$", "["),
        ("$u5d$", "]"),
        ("$u7b$", "{"),
        ("$u7d$", "}"),
        ("$u7e$", "~"),
        ("..", "::"),
    ] {
        out = out.replace(from, to);
    }
    out
}

/// One frame of a stack.
#[derive(Clone, PartialEq, Eq, Hash)]
struct Frame {
    /// In the file, not in memory.
    address: u64,
    name: String,
    hex: bool,
    symbol: String,
}

struct Sample {
    kind: Kind,
    count: u64,
    bytes: u64,
    frames: Vec<usize>,
}

/// The samples, with every frame named.
struct Profile {
    hz: u64,
    duration: u64,
    lost: u64,
    frames: Vec<Frame>,
    samples: Vec<Sample>,
    binary: String,
}

impl Profile {
    fn resolve(raw: &Raw, symbols: &Symbols, binary: &Path) -> Profile {
        let slide = raw.anchor.wrapping_sub(symbols.anchor);
        let mut frames: Vec<Frame> = Vec::new();
        let mut index: HashMap<Frame, usize> = HashMap::new();
        let mut samples = Vec::new();
        for sample in &raw.samples {
            let mut stack = Vec::new();
            for (i, address) in sample.frames.iter().enumerate() {
                // A return address is just past its call: look up the call.
                let returns = sample.kind != Kind::Cpu || i > 0;
                let address = address.wrapping_sub(slide) - u64::from(returns);
                let frame = match symbols.function(address) {
                    Some((name, hex, symbol)) => Frame {
                        address,
                        name: name.to_string(),
                        hex,
                        symbol: symbol.to_string(),
                    },
                    None => Frame {
                        address,
                        name: "[unknown]".to_string(),
                        hex: false,
                        symbol: String::new(),
                    },
                };
                let at = *index.entry(frame.clone()).or_insert_with(|| {
                    frames.push(frame);
                    frames.len() - 1
                });
                stack.push(at);
            }
            samples.push(Sample {
                kind: sample.kind,
                count: sample.count,
                bytes: sample.bytes,
                frames: stack,
            });
        }
        Profile {
            hz: raw.hz,
            duration: raw.duration,
            lost: raw.lost,
            frames,
            samples,
            binary: binary.display().to_string(),
        }
    }

    /// The Hex functions of a stack, the innermost first.
    fn hex_frames<'a>(&'a self, sample: &'a Sample) -> impl Iterator<Item = &'a str> + 'a {
        sample
            .frames
            .iter()
            .map(|f| &self.frames[*f])
            .filter(|f| f.hex)
            .map(|f| f.name.as_str())
    }

    /// Where an allocation or copy happened: up to three Hex functions,
    /// the outermost first.
    fn place(&self, sample: &Sample) -> String {
        let mut names: Vec<&str> = Vec::new();
        for name in self.hex_frames(sample) {
            if names.last() != Some(&name) {
                names.push(name);
            }
            if names.len() == 3 {
                break;
            }
        }
        if names.is_empty() {
            return "(runtime)".to_string();
        }
        names.reverse();
        names.join(" > ")
    }

    fn summary(&self, out: &str) -> String {
        let mut text = String::new();
        let cpu: Vec<&Sample> = self
            .samples
            .iter()
            .filter(|s| s.kind == Kind::Cpu)
            .collect();
        let total: u64 = cpu.iter().map(|s| s.count).sum();
        let seconds = self.duration as f64 / 1e9;
        let plural = if total == 1 { "sample" } else { "samples" };
        let _ = writeln!(
            text,
            "hex prof: {total} {plural} in {seconds:.2}s, {} a second; wrote {out}",
            self.hz
        );
        if self.lost > 0 {
            let _ = writeln!(
                text,
                "hex prof: {} samples were dropped; lower HEX_PROF_HZ to keep them",
                self.lost
            );
        }
        let _ = writeln!(text, "open it with `go tool pprof -http=: {out}`");

        let _ = writeln!(text, "\nTime, by Hex function:");
        if total == 0 {
            let _ = writeln!(
                text,
                "  no samples; the program ran too briefly, or raise HEX_PROF_HZ"
            );
        } else {
            let mut own: HashMap<&str, u64> = HashMap::new();
            let mut within: HashMap<&str, u64> = HashMap::new();
            for sample in &cpu {
                let names: Vec<&str> = self.hex_frames(sample).collect();
                *own.entry(names.first().copied().unwrap_or("(runtime)"))
                    .or_default() += sample.count;
                let mut seen = HashSet::new();
                for name in names {
                    if seen.insert(name) {
                        *within.entry(name).or_default() += sample.count;
                    }
                }
            }
            for name in own.keys() {
                within.entry(name).or_insert(own[name]);
            }
            let mut rows: Vec<(&str, u64, u64)> = within
                .iter()
                .map(|(name, all)| (*name, own.get(name).copied().unwrap_or(0), *all))
                .collect();
            rows.sort_by(|a, b| b.1.cmp(&a.1).then(b.2.cmp(&a.2)).then(a.0.cmp(b.0)));
            let percent = |n: u64| format!("{:.1}%", n as f64 * 100.0 / total as f64);
            let _ = writeln!(text, "     self    total  function");
            for (name, own, all) in rows.iter().take(TOP) {
                let _ = writeln!(text, "  {:>7}  {:>7}  {name}", percent(*own), percent(*all));
            }
        }

        for (kind, title, unit) in [
            (
                Kind::Alloc,
                "Heap allocations, estimated from a sample every 512 KiB:",
                "allocations",
            ),
            (
                Kind::Copy,
                "Copy-on-write copies of arrays and bytes:",
                "copies",
            ),
        ] {
            let _ = writeln!(text, "\n{title}");
            let mut places: HashMap<String, (u64, u64)> = HashMap::new();
            for sample in self.samples.iter().filter(|s| s.kind == kind) {
                let entry = places.entry(self.place(sample)).or_default();
                entry.0 += sample.count;
                entry.1 += sample.bytes;
            }
            if places.is_empty() {
                let _ = writeln!(text, "  none");
                continue;
            }
            let mut rows: Vec<(String, u64, u64)> =
                places.into_iter().map(|(p, (n, b))| (p, n, b)).collect();
            rows.sort_by(|a, b| b.2.cmp(&a.2).then(b.1.cmp(&a.1)).then(a.0.cmp(&b.0)));
            let _ = writeln!(text, "  {:>10}  {:>11}  where", "bytes", unit);
            for (place, count, bytes) in rows.iter().take(TOP) {
                let _ = writeln!(text, "  {:>10}  {count:>11}  {place}", size(*bytes));
            }
        }
        text
    }

    /// The profile in pprof's format: `profile.proto`, not compressed.
    fn pprof(&self) -> Vec<u8> {
        let mut strings = Strings::default();
        strings.id("");
        let mut out = Vec::new();
        for (kind, unit) in [
            ("samples", "count"),
            ("cpu", "nanoseconds"),
            ("alloc_objects", "count"),
            ("alloc_space", "bytes"),
            ("copies", "count"),
            ("copy_space", "bytes"),
        ] {
            let mut value_type = Vec::new();
            field_varint(&mut value_type, 1, strings.id(kind));
            field_varint(&mut value_type, 2, strings.id(unit));
            field_bytes(&mut out, 1, &value_type);
        }
        let period = 1_000_000_000 / self.hz.max(1);
        for sample in &self.samples {
            let values = match sample.kind {
                Kind::Cpu => [sample.count, sample.count * period, 0, 0, 0, 0],
                Kind::Alloc => [0, 0, sample.count, sample.bytes, 0, 0],
                Kind::Copy => [0, 0, 0, 0, sample.count, sample.bytes],
            };
            let mut message = Vec::new();
            let locations: Vec<u64> = sample.frames.iter().map(|f| *f as u64 + 1).collect();
            field_packed(&mut message, 1, &locations);
            field_packed(&mut message, 2, &values);
            field_bytes(&mut out, 2, &message);
        }
        let low = self.frames.iter().map(|f| f.address).min().unwrap_or(0);
        let high = self.frames.iter().map(|f| f.address).max().unwrap_or(0);
        let mut mapping = Vec::new();
        field_varint(&mut mapping, 1, 1);
        field_varint(&mut mapping, 2, low);
        field_varint(&mut mapping, 3, high + 1);
        field_varint(&mut mapping, 5, strings.id(&self.binary));
        field_varint(&mut mapping, 7, 1);
        field_bytes(&mut out, 3, &mapping);
        let mut functions: Vec<(String, String)> = Vec::new();
        let mut function_ids: HashMap<(String, String), u64> = HashMap::new();
        for (i, frame) in self.frames.iter().enumerate() {
            let key = (frame.name.clone(), frame.symbol.clone());
            let function = *function_ids.entry(key.clone()).or_insert_with(|| {
                functions.push(key);
                functions.len() as u64
            });
            let mut line = Vec::new();
            field_varint(&mut line, 1, function);
            let mut location = Vec::new();
            field_varint(&mut location, 1, i as u64 + 1);
            field_varint(&mut location, 2, 1);
            field_varint(&mut location, 3, frame.address);
            field_bytes(&mut location, 4, &line);
            field_bytes(&mut out, 4, &location);
        }
        for (i, (name, symbol)) in functions.iter().enumerate() {
            let mut function = Vec::new();
            field_varint(&mut function, 1, i as u64 + 1);
            field_varint(&mut function, 2, strings.id(name));
            field_varint(&mut function, 3, strings.id(symbol));
            field_bytes(&mut out, 5, &function);
        }
        let default_type = strings.id("cpu");
        let cpu = strings.id("cpu");
        let nanoseconds = strings.id("nanoseconds");
        for text in &strings.list {
            field_bytes(&mut out, 6, text.as_bytes());
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos() as u64);
        field_varint(&mut out, 9, now.saturating_sub(self.duration));
        field_varint(&mut out, 10, self.duration);
        let mut period_type = Vec::new();
        field_varint(&mut period_type, 1, cpu);
        field_varint(&mut period_type, 2, nanoseconds);
        field_bytes(&mut out, 11, &period_type);
        field_varint(&mut out, 12, period);
        field_varint(&mut out, 14, default_type);
        out
    }
}

/// A size in bytes, KiB, MiB or GiB.
fn size(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    let b = bytes as f64;
    if b < KIB {
        format!("{bytes} B")
    } else if b < KIB * KIB {
        format!("{:.1} KiB", b / KIB)
    } else if b < KIB * KIB * KIB {
        format!("{:.1} MiB", b / (KIB * KIB))
    } else {
        format!("{:.1} GiB", b / (KIB * KIB * KIB))
    }
}

/// The string table of a profile.
#[derive(Default)]
struct Strings {
    list: Vec<String>,
    ids: HashMap<String, u64>,
}

impl Strings {
    fn id(&mut self, text: &str) -> u64 {
        if let Some(id) = self.ids.get(text) {
            return *id;
        }
        let id = self.list.len() as u64;
        self.list.push(text.to_string());
        self.ids.insert(text.to_string(), id);
        id
    }
}

fn varint(out: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        out.push(value as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

fn field_varint(out: &mut Vec<u8>, field: u64, value: u64) {
    varint(out, field << 3);
    varint(out, value);
}

fn field_bytes(out: &mut Vec<u8>, field: u64, bytes: &[u8]) {
    varint(out, (field << 3) | 2);
    varint(out, bytes.len() as u64);
    out.extend_from_slice(bytes);
}

fn field_packed(out: &mut Vec<u8>, field: u64, values: &[u64]) {
    let mut packed = Vec::new();
    for value in values {
        varint(&mut packed, *value);
    }
    field_bytes(out, field, &packed);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A profile of fixed samples: `main` calls `spin` and `grow`; `grow`
    /// copies and allocates through the runtime.
    fn fixed() -> Profile {
        let frame = |address: u64, name: &str, hex: bool| Frame {
            address,
            name: name.to_string(),
            hex,
            symbol: format!("sym_{name}"),
        };
        let frames = vec![
            frame(0x100, "main", true),
            frame(0x200, "spin", true),
            frame(0x300, "grow", true),
            frame(0x900, "hex_array_copy", false),
            frame(0x950, "hex_runtime::alloc::object", false),
        ];
        let sample = |kind, count, bytes, frames: &[usize]| Sample {
            kind,
            count,
            bytes,
            frames: frames.to_vec(),
        };
        Profile {
            hz: 1000,
            duration: 1_500_000_000,
            lost: 0,
            frames,
            samples: vec![
                sample(Kind::Cpu, 900, 0, &[1, 0]),
                sample(Kind::Cpu, 60, 0, &[3, 2, 0]),
                sample(Kind::Cpu, 30, 0, &[0]),
                sample(Kind::Cpu, 10, 0, &[4]),
                sample(Kind::Alloc, 40, 3 << 20, &[4, 2, 0]),
                sample(Kind::Alloc, 5, 2048, &[4, 0]),
                sample(Kind::Copy, 50, 40_000_000, &[3, 2, 0]),
            ],
            binary: "hot".to_string(),
        }
    }

    #[test]
    fn the_summary_puts_the_hottest_function_first() {
        insta::assert_snapshot!(fixed().summary("hex.pprof"));
    }

    #[test]
    fn an_empty_profile_says_so() {
        let mut profile = fixed();
        profile.samples.clear();
        profile.lost = 3;
        insta::assert_snapshot!(profile.summary("cpu.pprof"));
    }

    /// The fields of a protobuf message: number, then the value of a
    /// varint or the bytes of a length-delimited field.
    fn fields(mut bytes: &[u8]) -> Vec<(u64, Result<u64, Vec<u8>>)> {
        fn read(bytes: &mut &[u8]) -> u64 {
            let (mut value, mut shift) = (0u64, 0);
            loop {
                let byte = bytes[0];
                *bytes = &bytes[1..];
                value |= u64::from(byte & 0x7f) << shift;
                if byte < 0x80 {
                    return value;
                }
                shift += 7;
            }
        }
        let mut out = Vec::new();
        while !bytes.is_empty() {
            let key = read(&mut bytes);
            match key & 7 {
                0 => out.push((key >> 3, Ok(read(&mut bytes)))),
                2 => {
                    let len = read(&mut bytes) as usize;
                    out.push((key >> 3, Err(bytes[..len].to_vec())));
                    bytes = &bytes[len..];
                }
                wire => panic!("wire type {wire}"),
            }
        }
        out
    }

    #[test]
    fn the_pprof_file_is_a_profile_message() {
        let profile = fixed();
        let bytes = profile.pprof();
        let top = fields(&bytes);
        let count = |n: u64| top.iter().filter(|(f, _)| *f == n).count();
        assert_eq!(count(1), 6, "sample types");
        assert_eq!(count(2), profile.samples.len(), "samples");
        assert_eq!(count(3), 1, "one mapping");
        assert_eq!(count(4), profile.frames.len(), "locations");
        assert_eq!(count(5), profile.frames.len(), "functions");
        let strings: Vec<String> = top
            .iter()
            .filter(|(f, _)| *f == 6)
            .map(|(_, v)| String::from_utf8(v.clone().unwrap_err()).unwrap())
            .collect();
        assert_eq!(strings[0], "");
        for name in ["cpu", "spin", "hex_array_copy", "copy_space", "hot"] {
            assert!(strings.iter().any(|s| s == name), "{name}");
        }
        // The first sample: 900 samples of a millisecond in `spin`.
        let first = top.iter().find(|(f, _)| *f == 2).unwrap();
        let sample = fields(first.1.as_ref().unwrap_err());
        let values = sample.iter().find(|(f, _)| *f == 2).unwrap();
        let mut packed: &[u8] = values.1.as_ref().unwrap_err();
        let mut numbers = Vec::new();
        while !packed.is_empty() {
            let mut value = 0u64;
            let mut shift = 0;
            loop {
                let byte = packed[0];
                packed = &packed[1..];
                value |= u64::from(byte & 0x7f) << shift;
                shift += 7;
                if byte < 0x80 {
                    break;
                }
            }
            numbers.push(value);
        }
        assert_eq!(numbers, vec![900, 900_000_000, 0, 0, 0, 0]);
        // The default is time.
        let default = top.iter().find(|(f, _)| *f == 14).unwrap();
        let id = *default.1.as_ref().unwrap() as usize;
        assert_eq!(strings[id], "cpu");
    }

    #[test]
    fn raw_samples_parse_and_bad_ones_say_where() {
        let raw = Raw::parse(
            "hex prof v1\nhz 1000\nanchor 1f00\nduration 5\nlost 0\n\
             cpu 3 10 20\nalloc 2 4096 30\ncopy 1 80 40 50\n",
        )
        .unwrap();
        assert_eq!((raw.hz, raw.anchor, raw.duration), (1000, 0x1f00, 5));
        assert_eq!(raw.samples.len(), 3);
        assert_eq!(raw.samples[0].frames, vec![0x10, 0x20]);
        assert_eq!(raw.samples[1].bytes, 4096);
        assert_eq!(raw.samples[2].kind, Kind::Copy);
        assert_eq!(
            Raw::parse("hex prof v1\nhz 1000\ncpu x\n").unwrap_err(),
            "line 3 is `cpu x`"
        );
        assert!(Raw::parse("something else\n").is_err());
        assert!(Raw::parse("hex prof v1\n").is_err());
    }

    #[test]
    fn hex_symbols_and_rust_symbols_get_readable_names() {
        assert_eq!(hex_function("hx12_fib"), Some("hx12_fib"));
        assert_eq!(hex_function("hx3_Array_map.cold.1"), Some("hx3_Array_map"));
        assert_eq!(hex_function("hex_start"), None);
        assert_eq!(
            demangle("_ZN11hex_runtime5array14hex_array_copy17h0123456789abcdefE"),
            "hex_runtime::array::hex_array_copy"
        );
        assert_eq!(
            demangle(
                "_ZN4core3ptr42drop_in_place$LT$alloc..string..String$GT$17h0123456789abcdefE"
            ),
            "core::ptr::drop_in_place<alloc::string::String>"
        );
        assert_eq!(demangle("mi_malloc"), "mi_malloc");
        assert_eq!(demangle("_ZN3bad"), "_ZN3bad");
    }

    #[test]
    fn sizes_read_easily() {
        assert_eq!(size(512), "512 B");
        assert_eq!(size(2048), "2.0 KiB");
        assert_eq!(size(40_000_000), "38.1 MiB");
        assert_eq!(size(3 << 30), "3.0 GiB");
    }
}
