//! The standard library is documented (D307 (c), LRN12): `hex doc --json`
//! on a new package gives every module of `std`, and each has a module
//! doc, each item has a doc, and each function has an example in its doc.
//!
//! What was missing when the guard was written is listed in
//! `doc_guard.missing`, one a line:
//!
//! ```text
//! module Arena            the module has no `/*** */`
//! doc Json.derive.Codec.record    the item has no doc comment
//! example Http.Route.parse        the function's doc has no `hex` fence
//! ```
//!
//! A module or an item that is not in the list and lacks one of the three
//! fails the test, and so does a line of the list that is no longer true, so
//! the list only gets shorter.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::process::Command;

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> TempDir {
        let path =
            std::env::temp_dir().join(format!("hex-doc-guard-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        TempDir(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// `doc.json` of the package `hex new` makes: its group `std` is the
/// whole standard library.
fn std_modules() -> Vec<serde_json::Value> {
    let dir = TempDir::new("std");
    // `hex new` writes the package, so the test follows what `hex.toml` needs.
    let made = Command::new(env!("CARGO_BIN_EXE_hex"))
        .args(["new", "probe"])
        .current_dir(&dir.0)
        .output()
        .expect("hex runs");
    assert!(
        made.status.success(),
        "hex new failed:\n{}",
        String::from_utf8_lossy(&made.stderr)
    );
    let package = dir.0.join("probe");
    let output = Command::new(env!("CARGO_BIN_EXE_hex"))
        .args(["doc", "--json"])
        .current_dir(&package)
        .output()
        .expect("hex runs");
    assert!(
        output.status.success(),
        "hex doc --json failed:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = std::fs::read_to_string(package.join("target/doc/doc.json")).unwrap();
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    json["modules"]
        .as_array()
        .expect("doc.json has modules")
        .iter()
        .filter(|module| module["group"] == "std")
        .cloned()
        .collect()
}

fn has_text(value: &serde_json::Value) -> bool {
    value.as_str().is_some_and(|doc| !doc.trim().is_empty())
}

/// What the library lacks now, as lines of `doc_guard.missing`.
fn missing(modules: &[serde_json::Value]) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for module in modules {
        let name = module["module"].as_str().expect("a module has a name");
        if !has_text(&module["doc"]) {
            out.insert(format!("module {name}"));
        }
        for item in module["items"].as_array().expect("a module has items") {
            let item_name = item["name"].as_str().expect("an item has a name");
            let kind = item["kind"].as_str().unwrap_or("");
            let signature = item["signature"].as_str().unwrap_or("");
            if !has_text(&item["doc"]) {
                out.insert(format!("doc {name}.{item_name}"));
            } else if kind == "let"
                && signature.contains("=>")
                && !item["doc"].as_str().unwrap_or("").contains("```hex")
            {
                // A function, not a constant: its doc shows a call.
                out.insert(format!("example {name}.{item_name}"));
            }
        }
    }
    out
}

fn listed() -> BTreeSet<String> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/doc_guard.missing");
    std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::to_string)
        .collect()
}

#[test]
fn the_standard_library_is_documented() {
    let modules = std_modules();
    assert!(
        modules.len() > 50,
        "doc.json has only {} modules of std",
        modules.len()
    );
    let now = missing(&modules);
    let allowed = listed();

    let new: Vec<&String> = now.difference(&allowed).collect();
    let done: Vec<&String> = allowed.difference(&now).collect();
    let mut report = String::new();
    if !new.is_empty() {
        report.push_str(
            "not documented (D307). `module M`: write a `/*** */` at the top of the \
             file; `doc M.x`: write a `/** */` above the item; `example M.x`: add a \
             ```hex fence with a call to the function's doc:\n",
        );
        for line in &new {
            report.push_str(&format!("  {line}\n"));
        }
    }
    if !done.is_empty() {
        report.push_str(
            "documented now, or gone: remove these lines from \
             crates/hex-cli/tests/doc_guard.missing:\n",
        );
        for line in &done {
            report.push_str(&format!("  {line}\n"));
        }
    }
    assert!(report.is_empty(), "{report}");
}

#[test]
fn the_guard_sees_what_is_missing() {
    let modules: Vec<serde_json::Value> = serde_json::from_str(
        r#"[
          {"module": "Good", "doc": "A module.", "items": [
            {"name": "one", "kind": "let", "signature": "let one: int", "doc": "The number one."},
            {"name": "add", "kind": "let", "signature": "let add: (int, int) => int",
             "doc": "Adds.\n\n```hex\nGood.add(1, 2) == 3\n```"},
            {"name": "t", "kind": "type", "signature": "type t = int", "doc": "A number."}
          ]},
          {"module": "Bad", "doc": null, "items": [
            {"name": "quiet", "kind": "let", "signature": "let quiet: int => int", "doc": null},
            {"name": "bare", "kind": "let", "signature": "let bare: int => int", "doc": "Says what."},
            {"name": "empty", "kind": "type", "signature": "type empty", "doc": "  "}
          ]}
        ]"#,
    )
    .unwrap();
    let found: Vec<String> = missing(&modules).into_iter().collect();
    assert_eq!(
        found,
        [
            "doc Bad.empty",
            "doc Bad.quiet",
            "example Bad.bare",
            "module Bad"
        ]
    );
}
