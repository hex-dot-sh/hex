//! Guards the documentation of the standard library (D103): every `pub`
//! item of `lib/core` and `lib/hex` has a doc comment in the form that
//! [`missing`] says, in every file that is not in [`NOT_DONE`].
//!
//! That the examples are true is not checked here: `hex test -std` runs
//! them (`the_examples_of_the_standard_library_run` in `hex-cli`).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use hex_syntax::ast::{Item, ItemKind, PatternKind, Visibility};
use hex_syntax::{doc_text, parse, SourceFile};
use hex_types::examples::{fences, HEADING};
use hex_types::stdlib;

/// The files whose items are not all documented yet, as they are named
/// under `lib/`. A file here is not checked. The modules are documented a
/// few at a time: when one is done, its line goes, and the test says so.
const NOT_DONE: &[&str] = &[
    "core/Array.hex",
    "core/Bytes.hex",
    "core/Channel.hex",
    "core/Char.hex",
    "core/Console.hex",
    "core/Error.hex",
    "core/Json.hex",
    "core/Map.hex",
    "core/Math.hex",
    "core/Set.hex",
    "core/Shared.hex",
    "core/String.hex",
    "core/Task.hex",
    "core/float.hex",
    "core/integer.hex",
    "core/prelude.hex",
    "hex/Alpine.hex",
    "hex/Arena.hex",
    "hex/Attr.hex",
    "hex/Bench.hex",
    "hex/Crypto.hex",
    "hex/Date.hex",
    "hex/Dgram.hex",
    "hex/Dns.hex",
    "hex/Duration.hex",
    "hex/Env.hex",
    "hex/Flag.hex",
    "hex/Form.hex",
    "hex/Fs.hex",
    "hex/Html.hex",
    "hex/Htmx.hex",
    "hex/Http.hex",
    "hex/Log.hex",
    "hex/Net.hex",
    "hex/Postgres.hex",
    "hex/Sql.hex",
    "hex/Sqlite.hex",
    "hex/Test.hex",
    "hex/Time.hex",
    "hex/Tls.hex",
    "hex/Url.hex",
];

/// What a `pub` item is, for what its documentation must have.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// A `pub let`: a function or another value.
    Value,
    /// A type, a `module` or a trait.
    Other,
}

/// The rule, in this one place: what the doc comment of the `pub` item
/// `name` lacks, or `None` when it has all that is asked. `doc` is the
/// comment with its `/**` and `*/`.
///
/// - Every `pub` item has a `/** */` with a description.
/// - A `pub let` starts its description by naming the call in backticks,
///   as in `` `length(xs)` returns ... `` (a value that is not called is
///   named alone: `` `pi` is ... ``), and has a `## Examples` section
///   with at least one fence tagged `hex` or `hex ignore`.
/// - For a type, a `module` or a trait, examples are optional.
///
/// D103 says "a description and examples" of every `pub` item. That
/// examples are required of values only is how it is read here, not
/// something decided: to ask them of every item, drop the `kind` test on
/// the last rule.
fn missing(kind: Kind, name: &str, doc: Option<&str>) -> Option<String> {
    let Some(doc) = doc else {
        return Some("has no doc comment: write `/** ... */` above it".to_string());
    };
    let text = doc_text(doc);
    let description = text.split(HEADING).next().unwrap_or_default().trim();
    if description.is_empty() {
        return Some("has a doc comment without a description".to_string());
    }
    if kind == Kind::Other {
        return None;
    }
    let call = (description.strip_prefix('`'))
        .and_then(|rest| rest.split_once('`'))
        .filter(|(call, _)| {
            (call.strip_prefix(name))
                .is_some_and(|after| after.is_empty() || after.starts_with('('))
        });
    let Some((_, after)) = call else {
        return Some(format!(
            "does not start its doc comment by naming the call in backticks, as in \
             `` `{name}(...)` returns ... ``"
        ));
    };
    if after.trim().is_empty() {
        return Some(format!(
            "says nothing after `` `{name}(...)` ``: say what it returns or does"
        ));
    }
    if !fences(doc).iter().any(|fence| fence.is_example()) {
        return Some(format!(
            "has no example: add `{HEADING}` with a fence tagged `hex` (or `hex ignore`)"
        ));
    }
    None
}

/// What the `pub` items of `items` lack, each with its line in `file`.
fn problems(file: &SourceFile, items: &[Item], out: &mut BTreeSet<(u32, String)>) {
    for item in items {
        if item.visibility != Visibility::Public {
            continue;
        }
        let (kind, what, name) = match &item.kind {
            ItemKind::Let(binding) => match &binding.pattern.kind {
                PatternKind::Var(name) => (Kind::Value, "let", name),
                _ => continue,
            },
            ItemKind::LetRec(bindings) => match bindings.first() {
                Some(binding) => (Kind::Value, "let rec", &binding.name),
                None => continue,
            },
            ItemKind::LetDecl { name, .. } => (Kind::Value, "let", name),
            ItemKind::Type(item) => match item.defs.first() {
                Some(def) => (Kind::Other, "type", &def.name),
                None => continue,
            },
            ItemKind::Module { name, .. } => (Kind::Other, "module", name),
            ItemKind::Trait { name, .. } => (Kind::Other, "trait", name),
            ItemKind::Impl { .. } | ItemKind::Open(_) | ItemKind::Include(_) => continue,
        };
        let doc = item.doc.map(|span| file.slice(span));
        if let Some(lack) = missing(kind, &name.text, doc) {
            let line = file.line_col(name.span.start).line;
            out.insert((line, format!("`pub {what} {}` {lack}", name.text)));
        }
        if let ItemKind::Module { items, .. } = &item.kind {
            problems(file, items, out);
        }
    }
}

/// What the `pub` items of the library file `path` lack, in the order of
/// its lines. A template of the number modules is read as each module
/// written from it, and what one of them lacks is said once, at its line
/// of the template: the lines keep their numbers.
fn problems_of(path: &Path, name: &str) -> Vec<String> {
    let texts: Vec<String> = match name {
        "core/integer.hex" => (stdlib::INTEGER_TYPES.iter())
            .map(stdlib::integer_module)
            .collect(),
        "core/float.hex" => (stdlib::FLOAT_TYPES.iter())
            .map(|(module, ty)| stdlib::float_module(module, ty))
            .collect(),
        _ => vec![std::fs::read_to_string(path).expect("the file is read")],
    };
    let mut found = BTreeSet::new();
    for text in texts {
        let file = SourceFile::new(name, text);
        let parsed = parse(&file);
        assert!(
            parsed.diagnostics.is_empty(),
            "lib/{name} does not parse:\n{}",
            parsed.diagnostics[0].render(&file)
        );
        problems(&file, &parsed.module.items, &mut found);
    }
    (found.into_iter())
        .map(|(line, problem)| format!("lib/{name}:{line}: {problem}"))
        .collect()
}

/// Every `.hex` file of `lib/core` and `lib/hex`, as it is named under
/// `lib/`, with where it is.
fn library() -> Vec<(String, PathBuf)> {
    let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../lib");
    let mut files = Vec::new();
    for folder in ["core", "hex"] {
        for entry in std::fs::read_dir(lib.join(folder)).expect("the folder is read") {
            let path = entry.expect("an entry").path();
            let file = path.file_name().and_then(|name| name.to_str());
            if let Some(file) = file.filter(|file| file.ends_with(".hex")) {
                files.push((format!("{folder}/{file}"), path.clone()));
            }
        }
    }
    files.sort();
    files
}

#[test]
fn every_pub_item_of_the_library_is_documented() {
    let files = library();
    let mut failures: Vec<String> = Vec::new();
    for listed in NOT_DONE {
        if !files.iter().any(|(name, _)| name == listed) {
            failures.push(format!(
                "`{listed}` is in NOT_DONE and is no file of `lib/`: take it off the list"
            ));
        }
    }
    for (name, path) in &files {
        let found = problems_of(path, name);
        match (NOT_DONE.contains(&name.as_str()), found.is_empty()) {
            (false, true) | (true, false) => {}
            (false, false) => failures.extend(found),
            (true, true) => failures.push(format!(
                "every `pub` item of `lib/{name}` is documented: take `{name}` off NOT_DONE \
                 in `crates/hex-types/tests/library_docs.rs`, so that it stays so"
            )),
        }
    }
    assert!(
        failures.is_empty(),
        "the documentation of the standard library is not as asked ({} problems):\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn the_rule_says_what_a_doc_comment_lacks() {
    fn value(doc: Option<&str>) -> Option<String> {
        missing(Kind::Value, "length", doc)
    }
    let full = "/**\n`length(xs)` returns how many elements `xs` has.\n\n## Examples\n\n\
                ```hex\n[1]->Array.length == 1\n```\n*/";
    assert_eq!(value(Some(full)), None);
    // An example that is shown and not run counts.
    assert_eq!(value(Some(&full.replace("```hex", "```hex ignore"))), None);
    // A value that is not called is named alone.
    let alone = full.replace("`length(xs)` returns", "`length` is");
    assert_eq!(value(Some(&alone)), None);

    let lack = |doc: &str| value(Some(doc)).expect("something is missing");
    assert!(value(None).expect("no comment").contains("no doc comment"));
    assert!(lack("/** */").contains("without a description"));
    assert!(lack("/** How many elements. */").contains("naming the call"));
    // Another item's call is not this one's.
    assert!(lack(&full.replace("`length(", "`lengthOf(")).contains("naming the call"));
    assert!(lack("/** `length(xs)` */").contains("says nothing"));
    assert!(lack("/** `length(xs)` returns the size. */").contains("no example"));
    // A fence of another language, or outside the section, is no example.
    assert!(lack(&full.replace("```hex", "```js")).contains("no example"));
    assert!(lack(&full.replace("## Examples", "## Notes")).contains("no example"));

    // A type needs the description alone.
    fn other(doc: Option<&str>) -> Option<String> {
        missing(Kind::Other, "t", doc)
    }
    assert_eq!(other(Some("/** A list of numbers. */")), None);
    assert!(other(None).is_some());
    assert!(other(Some("/** */")).is_some());
}
