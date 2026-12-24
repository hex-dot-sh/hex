//! The README is the first program a visitor reads: its example is built and
//! tested as it is written, and the files it links to exist.

use std::path::Path;
use std::process::Command;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

fn readme() -> String {
    std::fs::read_to_string(Path::new(ROOT).join("README.md")).unwrap()
}

#[test]
fn the_example_of_the_readme_runs() {
    let dir = std::env::temp_dir().join(format!("hex-readme-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(
        dir.join("hex.toml"),
        "[package]\nname = \"readme\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n",
    )
    .unwrap();
    // Each block of Hex is the file the paragraph before it names first.
    let readme = readme();
    let mut parts = readme.split("```hex\n");
    let mut before = parts.next().unwrap();
    let mut files = Vec::new();
    for part in parts {
        let (code, after) = part.split_once("```\n").unwrap();
        let paragraph = before.trim_end().rsplit("\n\n").next().unwrap();
        let file = paragraph.split('`').nth(1).unwrap();
        assert!(file.starts_with("src/"), "no file named in: {paragraph}");
        std::fs::write(dir.join(file), code).unwrap();
        files.push((file.to_string(), code.to_string()));
        before = after;
    }
    let names: Vec<&str> = files.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["src/app.hex", "src/main.hex", "src/app.test.hex"]);
    for command in [&["build"][..], &["test"], &["fmt"]] {
        let out = Command::new(env!("CARGO_BIN_EXE_hex"))
            .args(command)
            .current_dir(&dir)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "hex {command:?}\n{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }
    for (name, code) in files {
        let formatted = std::fs::read_to_string(dir.join(&name)).unwrap();
        assert_eq!(formatted, code, "{name} is as `hex fmt` writes it");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_files_the_readme_links_to_exist() {
    let readme = readme();
    let links: Vec<&str> = readme
        .split("](")
        .skip(1)
        .filter_map(|rest| rest.split(')').next())
        .filter(|link| !link.starts_with("https://"))
        .collect();
    assert!(links.contains(&"docs/spec/reference.md"), "{links:?}");
    for link in links {
        assert!(Path::new(ROOT).join(link).exists(), "no `{link}`");
    }
}
