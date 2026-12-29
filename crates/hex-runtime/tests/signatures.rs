//! The signatures of the functions marked `#[abi]` against what the
//! compiler calls them with (D422): the types the stdlib declares, and who
//! owns each argument. A mistake in either is memory used after it was
//! freed, or never freed, which no type checks across the two crates.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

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
}

/// The functions marked `#[abi]`, by name.
fn abi_functions() -> BTreeMap<String, Signature> {
    let mut files = Vec::new();
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    walk(&src, "rs", &mut files);
    let mut found = BTreeMap::new();
    for (_, source) in &files {
        for item in source.split("#[abi]\n").skip(1) {
            let item = &item[item.find("pub fn ").unwrap() + 7..];
            let name = item[..item.find('(').unwrap()].to_string();
            let (args, rest) = parenthesized(item);
            let args = (split(args).iter())
                .map(|arg| arg.split_once(": ").unwrap().1)
                .map(|ty| ty.trim_start_matches("crate::").replace("value::", ""))
                .collect();
            let ret = rest[..rest.find('{').unwrap()].trim();
            let ret = ret.strip_prefix("->").unwrap_or("").trim().to_string();
            // Some modules have a test double, or a `cfg`, of the same name.
            found.insert(name, Signature { args, ret });
        }
    }
    assert!(found.len() > 200, "{}", found.len());
    found
}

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
        // A type of the stdlib's own: some object that is none of those.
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
    let mut checked = 0;
    let mut wrong = Vec::new();
    for entry in words.chunks(3) {
        let [module, name, symbol] = entry else {
            panic!("{entry:?}");
        };
        let Some(signature) = functions.get(*symbol) else {
            continue;
        };
        let Some(source) = modules.get(*module) else {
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
        for ty in &signature.args {
            fits &= match ty.as_str() {
                "Call" => before_call,
                "DropNode" | "DropMember" => *symbol == "hex_json_parse",
                ty => {
                    let hex = args.next();
                    before_call = hex.is_some_and(|hex| hex.contains("=>"));
                    hex.is_some_and(|hex| {
                        let hex = hex.rsplit_once(": ").map_or(hex.as_str(), |(_, ty)| ty);
                        stands_for(ty, hex)
                    })
                }
            };
        }
        fits &= args.next().is_none() && stands_for(&signature.ret, &ret);
        checked += 1;
        if !fits {
            wrong.push(format!(
                "{symbol}: {:?} -> {:?}, which {module}.{name} does not declare",
                signature.args, signature.ret
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert!(checked > 150, "{checked}");
}
