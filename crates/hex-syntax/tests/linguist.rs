//! What is prepared for GitHub Linguist (`editors/linguist`, T442) does not
//! drift while it waits for Hex to qualify: the entry names the scope of the
//! TextMate grammar and the `.hex` extension, and the samples are valid Hex,
//! small enough for a diff view.

use std::path::{Path, PathBuf};

use hex_syntax::{parse, Severity, SourceFile};

fn dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../editors/linguist")
}

fn entry() -> String {
    std::fs::read_to_string(dir().join("languages-entry.yml")).expect("languages-entry.yml")
}

/// The value of a top-level key of the entry's one language.
fn field(entry: &str, key: &str) -> Option<String> {
    entry.lines().find_map(|line| {
        line.trim_start()
            .strip_prefix(&format!("{key}:"))
            .map(|v| v.trim().trim_matches('"').to_string())
    })
}

#[test]
fn the_entry_names_the_scope_of_the_grammar_and_the_extension() {
    let entry = entry();
    assert!(
        entry.lines().any(|l| l == "Hex:"),
        "the entry is keyed by the language's name"
    );
    let grammar = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../editors/vscode/syntaxes/hex.tmLanguage.json"),
    )
    .unwrap();
    let scope = field(&entry, "tm_scope").expect("tm_scope");
    assert!(
        grammar.contains(&format!("\"scopeName\": \"{scope}\"")),
        "tm_scope `{scope}` is not the scope of the TextMate grammar"
    );
    assert!(
        entry.lines().any(|l| l.trim() == "- \".hex\""),
        "the entry lists `.hex`"
    );
    assert_eq!(field(&entry, "type").as_deref(), Some("programming"));
    let color = field(&entry, "color").expect("color");
    assert!(
        color.len() == 7
            && color.starts_with('#')
            && color[1..].chars().all(|c| c.is_ascii_hexdigit()),
        "color `{color}` is not #RRGGBB"
    );
    // Linguist writes it; a hand-written one is refused.
    assert!(
        !entry
            .lines()
            .any(|l| l.trim_start().starts_with("language_id:")),
        "`language_id` is written by script/update-ids"
    );
}

#[test]
fn the_samples_are_valid_hex_and_short() {
    let mut samples: Vec<PathBuf> = std::fs::read_dir(dir().join("samples/Hex"))
        .expect("samples/Hex")
        .map(|e| e.unwrap().path())
        .collect();
    samples.sort();
    assert!(
        samples.len() >= 2,
        "Linguist asks for more than one sample; found {}",
        samples.len()
    );
    for sample in samples {
        let text = std::fs::read_to_string(&sample).unwrap();
        let name = sample.file_name().unwrap().to_string_lossy().into_owned();
        assert!(sample.extension().is_some_and(|e| e == "hex"), "{name}");
        assert!(
            text.lines().count() <= 120,
            "{name} is too long for a diff view"
        );
        let parsed = parse(&SourceFile::new(name.clone(), text.as_str()));
        let errors: Vec<_> = parsed
            .diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .collect();
        assert!(errors.is_empty(), "{name} is not valid Hex: {errors:?}");
    }
}
