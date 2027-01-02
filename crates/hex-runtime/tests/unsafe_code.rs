//! Where the runtime may have `unsafe` (D422). The compiler refuses it in
//! every module that `lib.rs` does not allow it in (`deny(unsafe_code)`);
//! this keeps the list of those from growing unseen.

use std::path::{Path, PathBuf};

/// The modules with `allow(unsafe_code)`, by the file that declares them;
/// each says there why it needs it. Before adding one: code that works with
/// Hex values does not, with the types of `value.rs` and `#[abi]`, and one
/// call to the operating system goes in `system.rs`.
const ALLOWED: &[(&str, &[&str])] = &[
    ("http/mod.rs", &["slot"]),
    (
        "lib.rs",
        &[
            "alloc",
            "arena",
            "array",
            "asan",
            "blocking",
            "bytes",
            "channel",
            "compress",
            "cover",
            "entry",
            "environ",
            "held",
            "mapped",
            "node",
            "object",
            "once",
            "panic",
            "pool",
            "prof",
            "sched",
            "scope",
            "shared",
            "signal",
            "sqlite",
            "sqlite_files",
            "sqlite_lock",
            "sqlite_shared",
            "stats",
            "string",
            "system",
            "task",
            "unwind",
            "value",
            "windows",
        ],
    ),
    // `tests` asks the system about the processes it started.
    ("process.rs", &["unix", "tests"]),
];

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// The module declared after each attribute that allows `unsafe`, or the
/// line after it, for one on anything else.
fn allowed_in(source: &str) -> Vec<String> {
    let lines: Vec<&str> = source.lines().map(str::trim).collect();
    let mut found = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let attribute = line.starts_with("#[") || line.starts_with("#![");
        let whole = lines[i..].iter().scan(false, |ended, l| {
            let more = !*ended;
            *ended = l.ends_with(")]");
            more.then_some(*l)
        });
        let whole: Vec<&str> = whole.collect();
        let text = whole.concat();
        if !attribute || !text.contains("unsafe_code") || line.starts_with("#![deny(") {
            continue;
        }
        let item = lines[i + whole.len()..]
            .iter()
            .find(|l| !l.starts_with("#[") && !l.starts_with("//"))
            .copied()
            .unwrap_or("");
        let name = (item.split_once("mod "))
            .map_or(item, |(_, name)| name.trim_end_matches([';', '{', ' ']));
        assert!(text.contains("reason = "), "{item}: say why it is allowed");
        found.push(name.to_string());
    }
    found
}

#[test]
fn unsafe_code_is_only_where_the_list_says() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    sources(&root, &mut files);
    files.sort();
    let mut found = Vec::new();
    for file in &files {
        let mut names = allowed_in(&std::fs::read_to_string(file).unwrap());
        if !names.is_empty() {
            names.sort();
            let name = file.strip_prefix(&root).unwrap().to_str().unwrap();
            found.push((name.replace('\\', "/"), names));
        }
    }
    let expected: Vec<(String, Vec<String>)> = (ALLOWED.iter())
        .map(|(file, names)| {
            let mut names: Vec<String> = names.iter().map(|n| n.to_string()).collect();
            names.sort();
            (file.to_string(), names)
        })
        .collect();
    assert_eq!(found, expected);
    let lib = std::fs::read_to_string(root.join("lib.rs")).unwrap();
    assert!(lib.contains("\n#![deny(unsafe_code)]\n"));
}

#[test]
fn an_attribute_that_allows_it_is_found() {
    let source = "#[allow(unsafe_code, reason = \"r\")]\n#[cfg(unix)]\npub mod a;\n\
                  #[allow(\n    unsafe_code,\n    reason = \"r\"\n)]\nmod b {\n\
                  #[allow(dead_code)]\nmod c;\n#[allow(unsafe_code, reason = \"r\")]\nfn d() {}\n";
    assert_eq!(allowed_in(source), ["a", "b", "fn d() {}"]);
}
