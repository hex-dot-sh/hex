//! The signatures of the functions marked `#[abi]` against what the
//! compiler calls them with (D422): the types the stdlib declares, and who
//! owns each argument. A mistake in either is memory used after it was
//! freed, or never freed, which no type checks across the two crates.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::rc::Rc;

use regex::Regex;

fn read(path: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(path);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn walk(dir: &Path, extension: &str, out: &mut Vec<(String, String)>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            walk(&path, extension, out);
        } else if path.extension().is_some_and(|e| e == extension) {
            let name = path.file_stem().unwrap().to_str().unwrap().to_string();
            out.push((name, std::fs::read_to_string(&path).unwrap()));
        }
    }
}

/// `text` split at the commas outside any bracket.
fn split(text: &str) -> Vec<String> {
    let mut parts = vec![String::new()];
    let mut depth = 0;
    let mut before = ' ';
    for c in text.chars() {
        match c {
            '(' | '<' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            '>' if before != '=' && before != '-' => depth -= 1,
            _ => {}
        }
        if c == ',' && depth == 0 {
            parts.push(String::new());
        } else {
            parts.last_mut().unwrap().push(c);
        }
        before = c;
    }
    (parts.iter())
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .collect()
}

/// `text` from after its first `(` to the matching `)`, and what follows.
fn parenthesized(text: &str) -> (&str, &str) {
    let open = text.find('(').unwrap();
    let mut depth = 0;
    for (i, c) in text[open..].char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return (&text[open + 1..open + i], &text[open + i + 1..]);
        }
    }
    panic!("no end: {text}");
}

struct Signature {
    args: Vec<String>,
    ret: String,
    /// The file it is in, by its name without `.rs`, and its text.
    module: String,
    source: Rc<String>,
}

/// The functions marked `#[abi]`, by name.
fn abi_functions() -> BTreeMap<String, Signature> {
    let mut files = Vec::new();
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    walk(&src, "rs", &mut files);
    let mut found = BTreeMap::new();
    for (module, source) in files {
        let source = Rc::new(source);
        let mut before = source.find("#[abi]\n").unwrap_or(0);
        for item in source.split("#[abi]\n").skip(1) {
            let at = before;
            before += "#[abi]\n".len() + item.len();
            let item = &item[item.find("pub fn ").unwrap() + 7..];
            let name = item[..item.find('(').unwrap()].to_string();
            let names = match name.as_str() {
                "$name" => made_by_macro(&source, at),
                _ => vec![name],
            };
            let (args, rest) = parenthesized(item);
            let args: Vec<String> = (split(args).iter())
                .map(|arg| arg.split_once(": ").unwrap().1)
                .map(|ty| ty.trim_start_matches("crate::").replace("value::", ""))
                .collect();
            let ret = rest[..rest.find('{').unwrap()].trim();
            let ret = ret.strip_prefix("->").unwrap_or("").trim().to_string();
            // Some modules have a test double, or a `cfg`, of the same name.
            for name in names {
                let signature = Signature {
                    args: args.clone(),
                    ret: ret.clone(),
                    module: module.clone(),
                    source: source.clone(),
                };
                found.insert(name, signature);
            }
        }
    }
    assert!(found.len() > 200, "{}", found.len());
    found
}

/// The names a macro whose rule has the function at `at` gives it, as
/// `math1! { hex_math_floor => f64::floor, ... }` does.
fn made_by_macro(source: &str, at: usize) -> Vec<String> {
    let start = source[..at].rfind("macro_rules! ").unwrap() + "macro_rules! ".len();
    let name = source[start..].split(' ').next().unwrap();
    let call = format!("\n{name}! {{\n");
    let names: Vec<String> = (source.split(&call).skip(1))
        .flat_map(|body| body[..body.find("\n}").unwrap()].lines())
        .filter_map(|line| Some(line.trim().split_once(" =>")?.0.to_string()))
        .collect();
    assert!(!names.is_empty(), "{name}! makes no function");
    names
}

/// What `rust` holds, for an object of a type of the stdlib's own: the
/// type `T` of `Own<Holding<T>>`, `&Arc<T>` and `Opaque<'_, T>`, with the
/// file that defines it, as two may have one name.
fn held(rust: &str, signature: &Signature) -> String {
    let mut ty = rust.to_string();
    if let Some(alias) = rust.strip_prefix('&') {
        let start = format!("\ntype {alias} = ");
        if let Some((_, rest)) = signature.source.split_once(&start) {
            ty = format!("&{}", rest.split_once(';').unwrap().0);
        }
    }
    // What `Json.t` is made of, borrowed.
    if ty == "Node<'_>" {
        ty = "Own<Json>".to_string();
    }
    let ty = [("Own<Holding<", ">>"), ("&Arc<", ">"), ("Opaque<'_, ", ">")]
        .iter()
        .find_map(|(start, end)| ty.strip_prefix(start)?.strip_suffix(end))
        .unwrap_or(&ty);
    // `Gated<FormReader>` is the `FormReader`'s.
    let inner = ty.rsplit('<').next().unwrap().trim_end_matches('>');
    let name = inner.rsplit("::").next().unwrap();
    let defined = Regex::new(&format!(r"\n(pub(\(crate\))? )?(struct|enum) {name}\b")).unwrap();
    let used = Regex::new(&format!(
        r"use (?:crate|super)::(?:\w+::)*?(\w+)::(?:\{{[^}}]*\b{name}\b[^}}]*\}}|{name});"
    ))
    .unwrap();
    let module = if let Some((path, _)) = inner.rsplit_once("::") {
        path.rsplit("::").next().unwrap()
    } else if defined.is_match(&signature.source) {
        &signature.module
    } else if let Some(found) = used.captures(&signature.source) {
        found.get(1).unwrap().as_str()
    } else {
        panic!("where is `{name}`, which {} uses?", signature.module)
    };
    format!("{module}::{}", ty.rsplit("::").next().unwrap())
}

/// Which Rust type each type of the stdlib's own stands for, and the other
/// way round, with the function that said so first.
#[derive(Default)]
struct Pairs {
    rust_of: BTreeMap<String, (String, String)>,
    hex_of: BTreeMap<String, (String, String)>,
}

impl Pairs {
    /// Adds what `symbol` says, that `hex` is `rust`, or gives what is
    /// wrong with it.
    fn add(&mut self, hex: &str, rust: &str, symbol: &str) -> Option<String> {
        for (map, from, to) in [
            (&mut self.rust_of, hex, rust),
            (&mut self.hex_of, rust, hex),
        ] {
            let (known, by) = (map.entry(from.to_string()))
                .or_insert_with(|| (to.to_string(), symbol.to_string()));
            if known != to {
                return Some(format!(
                    "{symbol}: `{from}` is `{to}`, but `{known}` in {by}"
                ));
            }
        }
        None
    }
}

#[test]
fn a_type_that_stands_for_two_is_found() {
    let mut pairs = Pairs::default();
    assert_eq!(pairs.add("Net.server", "net::Server", "a"), None);
    assert_eq!(pairs.add("Net.socket", "net::Socket", "b"), None);
    assert_eq!(pairs.add("Net.server", "net::Server", "c"), None);
    assert_eq!(
        pairs.add("Net.server", "net::Socket", "d").unwrap(),
        "d: `Net.server` is `net::Socket`, but `net::Server` in a"
    );
    assert_eq!(
        pairs.add("Tls.socket", "net::Socket", "e").unwrap(),
        "e: `net::Socket` is `Tls.socket`, but `Net.socket` in b"
    );
}

/// The functions the compiler calls from a match arm of its own in
/// `intrinsics.rs`, most as they take a closure, and what declares each.
const LOWERED: &[(&str, &str, &str)] = &[
    ("Crypto", "seededRun", "hex_crypto_seeded_run"),
    ("Env", "varsRun", "hex_env_vars_run"),
    ("Fs", "memoryRun", "hex_fs_memory_run"),
    ("Http", "mockRun", "hex_http_mock_run"),
    ("Http", "serveLocalRaw", "hex_http_serve_local"),
    ("Http", "serveRaw", "hex_http_serve"),
    ("Http", "serveTlsRaw", "hex_http_serve_tls"),
    ("Http", "wsLater", "hex_http_later"),
    ("Json", "parseFast", "hex_json_parse"),
    ("Log", "collectRun", "hex_log_collect_run"),
    ("Net", "serveRaw", "hex_net_serve"),
    ("Process", "mockRun", "hex_process_mock_run"),
    ("Task", "panicAgain", "hex_task_panic_again"),
    ("Task", "panicText", "hex_task_panic_text"),
    ("Task", "sleepRaw", "hex_task_sleep"),
    ("Test", "runRaw", "hex_test_run"),
    ("Time", "fixedRun", "hex_time_fixed_run"),
    ("Tls", "serveRaw", "hex_tls_serve"),
];

/// The functions no declaration of the stdlib is compared with, by how
/// their names begin, and why: what calls them is made by the compiler, for
/// any type or for none. None takes a type of the stdlib's own.
const NOT_DECLARED: &[(&str, &str)] = &[
    ("hex_buf_", "a derived `Show`, for each type of field"),
    (
        "hex_bytes_write",
        "`Bytes.write...`, for each type of number",
    ),
    ("hex_console_", "`Console.log`, of any type"),
    ("hex_f32_rem", "the operator `%`"),
    ("hex_float_rem", "the operator `%`"),
    ("hex_hash_", "a derived `Hash`, for each type of field"),
    ("hex_i128_", "the operators of `i128`"),
    ("hex_int_", "every type of integer, widened to `i128`"),
    ("hex_show_", "`Show`, for each type"),
    (
        "hex_test_add",
        "the tests, benchmarks and fuzz targets of a program",
    ),
    ("hex_test_main", "the `main` of a test program"),
    (
        "hex_tzdata_install",
        "a program with the time zones built in",
    ),
    ("hex_u128_", "the operators of `u128`"),
];

fn number(ty: &str) -> bool {
    [
        "i64",
        "u64",
        "i128",
        "u128",
        "i32",
        "u32",
        "f64",
        "f32",
        "bool",
        "Call",
        "DropNode",
        "DropMember",
    ]
    .contains(&ty)
}

/// The strings in the list `name` of `ir.rs`.
fn list(source: &str, name: &str) -> Vec<String> {
    let start = source
        .find(&format!("pub const {name}: &[&str] = &["))
        .unwrap();
    let body = &source[start..start + source[start..].find("\n];").unwrap()];
    (body.split('"').skip(1).step_by(2))
        .map(str::to_string)
        .collect()
}

#[test]
fn each_function_owns_the_arguments_the_compiler_hands_over() {
    let ir = read("../hex-codegen/src/ir.rs");
    let all = list(&ir, "TAKES_OVER");
    let first = list(&ir, "TAKES_OVER_FIRST");
    let last = list(&ir, "TAKES_OVER_LAST");
    assert!(all.contains(&"hex_net_serve".to_string()));
    let mut wrong = Vec::new();
    for (name, signature) in abi_functions() {
        let objects: Vec<&String> = signature.args.iter().filter(|a| !number(a)).collect();
        for (i, ty) in objects.iter().enumerate() {
            let handed_over = all.contains(&name)
                || first.contains(&name) && i == 0
                || last.contains(&name) && i + 1 == objects.len();
            if ty.starts_with("Own<") != handed_over {
                wrong.push(format!("{name}: `{ty}`, handed over: {handed_over}"));
            }
        }
        if !number(&signature.ret) && !signature.ret.is_empty() {
            // What it gives back is the caller's.
            if !signature.ret.starts_with("Own<") {
                wrong.push(format!("{name} gives `{}`", signature.ret));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Whether the Rust type `rust` stands for the Hex type `hex`.
fn stands_for(rust: &str, hex: &str) -> bool {
    let object = !number(rust) && !rust.is_empty();
    // `hex_http_mock_sent` alone, which gives a text or a list of them by
    // the number it is given.
    if rust == "Own<Any>" && ["string", "array<string>"].contains(&hex) {
        return true;
    }
    match hex {
        // What a closure gave, of any type.
        "ran<'a>" => rust == "Own<Any>",
        "unit" => rust.is_empty(),
        "bool" => rust == "bool",
        // A duration is its nanoseconds.
        "int" | "Duration.t" => rust == "i64",
        "float" => rust == "f64",
        "char" | "u32" => rust == "u32",
        "i32" => rust == "i32",
        "f32" => rust == "f32",
        "u64" => rust == "u64",
        "i128" => rust == "i128",
        "u128" => rust == "u128",
        "string" => ["&str", "Own<Text>"].contains(&rust),
        "bytes" => ["&[u8]", "&mut [u8]", "Own<Blob>"].contains(&rust),
        "array<string>" => ["Items<'_, Text>", "Own<Array<Text>>"].contains(&rust),
        "array<bytes>" => ["Items<'_, Blob>", "Own<Array<Blob>>"].contains(&rust),
        "array<float>" => ["&[f64]"].contains(&rust),
        "array<char>" => ["&[u32]"].contains(&rust),
        _ if hex.contains("=>") => ["Own<Func>", "Borrowed<'_, Func>"].contains(&rust),
        // A type of the stdlib's own: some object that is none of those,
        // which [`Pairs`] checks.
        _ => {
            object
                && ![
                    "&str",
                    "Own<Text>",
                    "&[u8]",
                    "&mut [u8]",
                    "Own<Blob>",
                    "&[f64]",
                    "&[u32]",
                    "Own<Func>",
                    "Borrowed<'_, Func>",
                ]
                .contains(&rust)
        }
    }
}

/// Whether `hex` is a type the stdlib declares for itself, such as
/// `socket` or `Net.socket`, and not one every module has.
fn of_the_stdlib(hex: &str) -> bool {
    const ALL: &[&str] = &[
        "unit",
        "bool",
        "int",
        "Duration.t",
        "float",
        "char",
        "u32",
        "i32",
        "f32",
        "u64",
        "i128",
        "u128",
        "string",
        "bytes",
        "ran<'a>",
    ];
    !ALL.contains(&hex) && !hex.starts_with("array<") && !hex.contains("=>")
}

/// `hex`, or what it is another name for in `source`, as `strings` is for
/// `array<string>`, when that is a type every module has.
fn plain<'a>(source: &'a str, hex: &'a str) -> &'a str {
    (source.lines())
        .filter_map(|line| line.trim().strip_prefix("type ")?.split_once(" = "))
        .find(|(name, ty)| *name == hex && !ty.contains(['(', '{']) && !of_the_stdlib(ty))
        .map_or(hex, |(_, ty)| ty)
}

/// The types of the arguments and the result of `name`, which `source`
/// declares without a body: `let name: (int) => bool`.
fn declaration(source: &str, name: &str) -> Option<(Vec<String>, String)> {
    let start = format!("let {name}: ");
    (source.match_indices(&start)).find_map(|(at, _)| {
        let declared = &source[at + start.len()..];
        let (args, rest) = if declared.starts_with('(') {
            let (args, rest) = parenthesized(declared);
            (split(args), rest)
        } else {
            let (arg, rest) = declared.split_once(" =>")?;
            (
                vec![arg.to_string()],
                &declared[declared.len() - rest.len() - 3..],
            )
        };
        let ret = rest.trim_start().strip_prefix("=>")?.trim_start();
        let ret = ret.lines().next()?.trim();
        (!ret.contains(" = ")).then(|| (args, ret.to_string()))
    })
}

#[test]
fn each_function_has_the_types_the_stdlib_declares() {
    let intrinsics = read("../hex-codegen/src/lower/intrinsics.rs");
    let start = intrinsics.find("const RUNTIME:").unwrap();
    let table = &intrinsics[start..start + intrinsics[start..].find("\n];").unwrap()];
    // Comments may quote.
    let table: String = (table.lines())
        .filter(|l| !l.trim_start().starts_with("//"))
        .collect();
    let words: Vec<&str> = table.split('"').skip(1).step_by(2).collect();
    let mut entries: Vec<(&str, &str, &str)> =
        words.chunks(3).map(|e| (e[0], e[1], e[2])).collect();
    for (module, name, symbol) in LOWERED {
        // The arm that names the declaration is the one with the function.
        let arm = intrinsics
            .find(&format!("(\"{module}\", \"{name}\")"))
            .unwrap_or_else(|| panic!("no arm for {module}.{name}"));
        let arm = &intrinsics[arm..];
        let arm = &arm[..arm.find("\n            }\n").unwrap()];
        assert!(
            arm.contains(&format!("\"{symbol}\"")),
            "the arm of {module}.{name} does not call {symbol}"
        );
        entries.push((module, name, symbol));
    }
    let mut modules = Vec::new();
    let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../lib");
    walk(&lib, "hex", &mut modules);
    let mut modules: HashMap<String, String> = modules.into_iter().collect();
    // The two float modules are one file, with lines for one of them alone.
    let float = modules.remove("float").unwrap();
    for (module, ty, other) in [("Float", "float", "#f32 "), ("F32", "f32", "#float ")] {
        let lines = float.lines().filter(|l| !l.starts_with(other));
        let own: Vec<&str> = lines
            .map(|l| l.strip_prefix(&format!("#{ty} ")).unwrap_or(l))
            .collect();
        modules.insert(module.to_string(), own.join("\n").replace("{t}", ty));
    }
    let functions = abi_functions();
    let mut compared = BTreeSet::new();
    let mut pairs = Pairs::default();
    let mut wrong = Vec::new();
    for (module, name, symbol) in entries {
        let Some(signature) = functions.get(symbol) else {
            continue;
        };
        let Some(source) = modules.get(module) else {
            wrong.push(format!("{module}.{name}: no module"));
            continue;
        };
        let Some((args, ret)) = declaration(source, name) else {
            wrong.push(format!("{module}.{name}: no declaration"));
            continue;
        };
        // The compiler passes what calls a closure right after it, and the
        // functions that release a `Json.t` at the end.
        let mut args = args.iter();
        let mut before_call = false;
        let mut fits = true;
        let mut own = Vec::new();
        for ty in &signature.args {
            fits &= match ty.as_str() {
                "Call" => before_call,
                "DropNode" | "DropMember" => symbol == "hex_json_parse",
                ty => {
                    let hex = args.next();
                    before_call = hex.is_some_and(|hex| hex.contains("=>"));
                    hex.is_some_and(|hex| {
                        let hex = hex.rsplit_once(": ").map_or(hex.as_str(), |(_, ty)| ty);
                        let hex = plain(source, hex);
                        own.push((hex.to_string(), ty.to_string()));
                        stands_for(ty, hex)
                    })
                }
            };
        }
        fits &= args.next().is_none() && stands_for(&signature.ret, plain(source, &ret));
        own.push((plain(source, &ret).to_string(), signature.ret.clone()));
        compared.insert(symbol);
        for (hex, rust) in own {
            if fits && of_the_stdlib(&hex) {
                let hex = match hex.contains('.') {
                    true => hex,
                    false => format!("{module}.{hex}"),
                };
                wrong.extend(pairs.add(&hex, &held(&rust, signature), symbol));
            }
        }
        if !fits {
            wrong.push(format!(
                "{symbol}: {:?} -> {:?}, which {module}.{name} does not declare",
                signature.args, signature.ret
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    let skipped: Vec<&String> = (functions.keys())
        .filter(|name| !compared.contains(name.as_str()))
        .collect();
    let listed = |name: &str| {
        NOT_DECLARED
            .iter()
            .any(|(start, _)| name.starts_with(start))
    };
    let unlisted: Vec<_> = skipped.iter().filter(|name| !listed(name)).collect();
    assert!(
        unlisted.is_empty(),
        "no declaration was compared with {unlisted:?}: add each to `LOWERED`, or to \
         `NOT_DECLARED` with why it has none"
    );
    for (start, why) in NOT_DECLARED {
        assert!(
            skipped.iter().any(|name| name.starts_with(start)),
            "nothing begins with {start} any more ({why})"
        );
    }
    for name in skipped {
        let signature = &functions[name];
        let own =
            |ty: &String| ty.contains("Arc<") || ty.contains("Holding<") || ty.contains("Opaque<");
        assert!(
            !signature.args.iter().any(own) && !own(&signature.ret),
            "{name} takes or gives a type of the stdlib's own, so it needs a declaration"
        );
    }
    assert!(pairs.rust_of.len() > 15, "{:?}", pairs.rust_of);
}
