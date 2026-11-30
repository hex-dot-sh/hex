//! The documentation site (`docs/site/`, DOC7-DOC9): the package builds with
//! both backends, `docs --build` writes the same files with each (a page for
//! every `##` of the three spec files and for every module of `std` in
//! `target/doc/doc.json`), a second build changes nothing, and the package's
//! own `hex test` passes. The build checks the links of every page it writes
//! (DOC11): it says how many it checked, and a link that leads nowhere stops it
//! before it writes anything.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::Once;

/// Builds `libhex_runtime.a` next to the `hex` binary, where `hex build`
/// looks for it, once for all tests.
fn runtime() {
    static BUILD: Once = Once::new();
    BUILD.call_once(|| {
        let status = Command::new(env!("CARGO"))
            .args(["build", "--quiet", "-p", "hex-runtime"])
            .status()
            .expect("cargo runs");
        assert!(status.success(), "building the runtime failed");
    });
}

/// A fresh directory for one test.
fn workdir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("hex-docs-site-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn text(output: &Output) -> (String, String) {
    (
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// Copies a package, leaving out what a build writes.
fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name();
        let path = entry.path();
        if name == "target" || name == "Cargo.lock" || name == "dist" || name == "docs" {
            continue;
        }
        if path.is_dir() {
            copy_tree(&path, &to.join(&name));
        } else {
            std::fs::copy(&path, to.join(&name)).unwrap();
        }
    }
}

/// Every file under `dir` with its text, ordered by path.
fn files_of(dir: &Path) -> Vec<(String, String)> {
    fn walk(dir: &Path, root: &Path, out: &mut Vec<(String, String)>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, root, out);
            } else {
                let name = path
                    .strip_prefix(root)
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .to_string();
                out.push((name, std::fs::read_to_string(&path).unwrap()));
            }
        }
    }
    let mut files = Vec::new();
    walk(dir, dir, &mut files);
    files.sort();
    files
}

/// `hex build` in `dir`, with Cranelift or with LLVM (`--release`), then
/// `docs --build` into `out`; the files it wrote, and the line it printed
/// about the links it checked.
fn built_files(dir: &Path, release: bool, out: &str) -> (Vec<(String, String)>, String) {
    runtime();
    let _ = std::fs::remove_file(dir.join("docs"));
    let mut build = Command::new(env!("CARGO_BIN_EXE_hex"));
    build.arg("build");
    if release {
        build.arg("--release");
    }
    let built = build.current_dir(dir).output().unwrap();
    assert!(built.status.success(), "{}", text(&built).1);

    let ran = Command::new(dir.join("docs"))
        .args(["--build", "--out-dir", out])
        .env("HEX_LEAK_CHECK", "1")
        .current_dir(dir)
        .output()
        .unwrap();
    let (stdout, stderr) = text(&ran);
    assert_eq!(stderr, "");
    let mut printed = stdout.lines();
    assert_eq!(printed.next(), Some(format!("wrote {out}/").as_str()));
    let summary = printed.next().expect("a line about the links").to_string();
    assert_eq!(printed.next(), None, "{stdout}");
    assert!(ran.status.success());
    (files_of(&dir.join(out)), summary)
}

#[test]
fn docs_site_builds() {
    // DOC7-DOC9: `docs/site` as written. `docs --build` reads the spec
    // files and `target/doc/doc.json` and writes a page for each book and
    // chapter, a page for each module of `std`, and `public/` beside them,
    // the same with Cranelift and with LLVM, and a second build over the
    // first changes nothing.
    // The package sits in `site/` beside a copy of `spec/`, as in the
    // repository, because it reads `../spec/*.md` (DOC8, DOC10); and
    // `hex doc --json` is run in the copy first, because the build reads
    // what it wrote (DOC9). The `hex` of this tree writes it, so the pages
    // are those of the `std` this tree has.
    let docs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs");
    let root = workdir("site");
    let dir = root.join("site");
    copy_tree(&docs.join("site"), &dir);
    copy_tree(&docs.join("spec"), &root.join("spec"));
    let doc = Command::new(env!("CARGO_BIN_EXE_hex"))
        .args(["doc", "--json"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(doc.status.success(), "{}", text(&doc).1);

    let (files, summary) = built_files(&dir, false, "www");
    let names: Vec<&str> = files.iter().map(|(name, _)| name.as_str()).collect();
    // The build says how many pages and links it checked: a page for each
    // `.html` it wrote, and thousands of links (the pages link to each other
    // and to the library from every name in backticks); none are outside.
    let html_files = names.iter().filter(|name| name.ends_with(".html")).count();
    let (pages, rest) = summary.split_once(" pages; ").expect(&summary);
    assert_eq!(pages.parse::<usize>().unwrap(), html_files, "{summary}");
    let (inside, rest) = rest
        .split_once(" links inside the site checked, ")
        .expect(&summary);
    assert!(inside.parse::<usize>().unwrap() > 5000, "{summary}");
    assert_eq!(rest, "0 outside", "{summary}");
    insta::assert_snapshot!(names.join("\n"));
    for (name, body) in &files {
        if name.ends_with(".html") {
            assert!(
                body.starts_with("<!DOCTYPE html><html lang=\"en\">"),
                "{name}"
            );
        }
    }
    // Every `##` of the spec files has a page (the line scanner knows
    // fences, so a `##` in a code block is not one), and the code of Hex in
    // them is coloured.
    for (file, book) in [
        ("overview.md", "overview"),
        ("reference.md", "reference"),
        ("stdlib.md", "stdlib"),
    ] {
        let chapters = std::fs::read_to_string(root.join("spec").join(file))
            .unwrap()
            .lines()
            .scan(false, |fenced, line| {
                if line.starts_with("```") {
                    *fenced = !*fenced;
                }
                Some((*fenced, line.to_string()))
            })
            .filter(|(fenced, line)| !fenced && line.starts_with("## "))
            .count();
        let pages = names
            .iter()
            .filter(|name| name.starts_with(&format!("{book}/")) && name.ends_with("/index.html"))
            .filter(|name| **name != format!("{book}/index.html"))
            .count();
        assert!(chapters > 5, "{file}: {chapters} chapters");
        assert_eq!(pages, chapters, "{book}: a page for each `##` of {file}");
        assert!(names.contains(&format!("{book}/index.html").as_str()));
    }
    // A page for each module of the group `std` of `doc.json`, and none for
    // the modules of the package itself, which the file holds too (DOC9).
    let json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("target/doc/doc.json")).unwrap())
            .unwrap();
    let modules = json["modules"].as_array().unwrap();
    let in_group = |group_is_std: bool| -> Vec<&str> {
        modules
            .iter()
            .filter(|m| (m["group"] == "std") == group_is_std)
            .map(|m| m["module"].as_str().unwrap())
            .collect()
    };
    let (std_modules, own_modules) = (in_group(true), in_group(false));
    let std_pages: Vec<&str> = names
        .iter()
        .filter_map(|name| name.strip_prefix("std/")?.strip_suffix("/index.html"))
        // `std/all` is the list of every item (DOC12), not a module.
        .filter(|name| *name != "all")
        .collect();
    assert!(std_modules.len() > 40, "{std_modules:?}");
    assert!(!own_modules.is_empty());
    assert_eq!(std_pages.len(), std_modules.len());
    for module in &std_modules {
        assert!(std_pages.contains(module), "no page for {module}");
    }
    for module in own_modules {
        assert!(
            std_modules.contains(&module) || !std_pages.contains(&module),
            "a page for {module}, a module of the package"
        );
    }
    assert!(names.contains(&"std/index.html"));
    let option = files
        .iter()
        .find(|(name, _)| name == "std/Option/index.html")
        .map(|(_, body)| body)
        .expect("a page for `Option`");
    assert!(option.contains("<h2 id=\"map\">"), "{option}");
    let traits = files
        .iter()
        .find(|(name, _)| name == "reference/8-traits/index.html")
        .map(|(_, body)| body)
        .expect("a page for `## 8. Traits`");
    assert!(traits.contains("<span class=\"tok-keyword\">"), "{traits}");
    let css = std::fs::read_to_string(dir.join("public/style.css")).unwrap();
    assert!(files.contains(&("style.css".to_string(), css)));
    let script = std::fs::read_to_string(dir.join("public/search.js")).unwrap();
    assert!(files.contains(&("search.js".to_string(), script)));

    // The search (DOC12): `search.json` has an entry for each item of the
    // group `std`, each module and each `##`, and each address in it is a
    // page that was written with the `id` in it, checked here from the files
    // and not by the build's own check. `std/all` lists each item.
    let index = files
        .iter()
        .find(|(name, _)| name == "search.json")
        .map(|(_, body)| body)
        .expect("a file search.json");
    let entries: Vec<serde_json::Value> = serde_json::from_str(index).unwrap();
    let count = |kind: &str| entries.iter().filter(|e| e["kind"] == kind).count();
    let std_items: usize = modules
        .iter()
        .filter(|m| m["group"] == "std" && m["hidden"] == false)
        .map(|m| m["items"].as_array().unwrap().len())
        .sum();
    assert_eq!(count("item"), std_items);
    assert_eq!(count("module"), std_modules.len());
    let spec_chapters = names
        .iter()
        .filter(|n| {
            ["overview/", "reference/", "stdlib/"]
                .iter()
                .any(|b| n.starts_with(b))
        })
        .filter(|n| n.matches('/').count() == 2)
        .count();
    assert_eq!(count("chapter"), spec_chapters);
    assert!(count("section") > 0);
    let page_of = |path: &str| {
        let name = format!("{}/index.html", path.trim_start_matches('/'));
        files.iter().find(|(n, _)| *n == name).map(|(_, b)| b)
    };
    for entry in &entries {
        let url = entry["url"].as_str().unwrap();
        let (path, id) = match url.split_once('#') {
            Some((path, id)) => (path, Some(id)),
            None => (url, None),
        };
        let page = page_of(path).unwrap_or_else(|| panic!("no page for {url}"));
        if let Some(id) = id {
            assert!(page.contains(&format!("id=\"{id}\"")), "{url}");
        }
    }
    let all = page_of("/std/all").expect("the page /std/all");
    assert_eq!(all.matches("<li><a href=\"/std/").count(), std_items);
    assert!(names.contains(&"std/all/index.html"));

    // A second build over the first changes nothing.
    let again = Command::new(dir.join("docs"))
        .args(["--build", "--out-dir", "www"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(again.status.success());
    assert_eq!(files_of(&dir.join("www")), files);

    // The other backend writes the same files.
    #[cfg(feature = "llvm")]
    {
        let (release, release_summary) = built_files(&dir, true, "www-release");
        assert_eq!(release, files);
        assert_eq!(release_summary, summary);
    }

    // A link that leads nowhere stops the build, says where, and nothing is
    // written (DOC11): `notes.md` is no file of the spec, and the address
    // `/reference/nope` is no page, in the copy of the spec.
    let overview = root.join("spec/overview.md");
    let mut spec = std::fs::read_to_string(&overview).unwrap();
    spec.push_str("\n[notes](notes.md)\n");
    std::fs::write(&overview, &spec).unwrap();
    let refused = Command::new(dir.join("docs"))
        .args(["--build", "--out-dir", "www-refused"])
        .current_dir(&dir)
        .output()
        .unwrap();
    let (stdout, stderr) = text(&refused);
    assert!(!refused.status.success(), "{stdout}{stderr}");
    assert!(stderr.contains("overview.md"), "{stderr}");
    assert!(
        stderr.contains("\"notes\" goes to \"notes.md\""),
        "{stderr}"
    );
    spec.truncate(spec.len() - "\n[notes](notes.md)\n".len());
    spec.push_str("\n[nowhere](/reference/nope)\n");
    std::fs::write(&overview, &spec).unwrap();
    let refused = Command::new(dir.join("docs"))
        .args(["--build", "--out-dir", "www-refused"])
        .current_dir(&dir)
        .output()
        .unwrap();
    let (stdout, stderr) = text(&refused);
    assert!(!refused.status.success(), "{stdout}{stderr}");
    assert!(stderr.contains("1 broken link in "), "{stderr}");
    assert!(
        stderr.contains("\"nowhere\" -> /reference/nope"),
        "{stderr}"
    );
    assert!(
        !dir.join("www-refused").exists(),
        "a refused build wrote files"
    );
    // The copy of the spec is as it was for the tests below.
    spec.truncate(spec.len() - "\n[nowhere](/reference/nope)\n".len());
    std::fs::write(&overview, &spec).unwrap();

    // The package's own tests pass. Some read `target/doc/doc.json`, written
    // above, and the others read the spec files copied beside the package:
    // the highlighter must keep whole every code block of both.
    let tested = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("test")
        .current_dir(&dir)
        .output()
        .unwrap();
    let (stdout, stderr) = text(&tested);
    assert!(tested.status.success(), "{stdout}{stderr}");
    assert!(stdout.contains(" tests"), "{stdout}");
    assert!(stdout.contains("rescript blocks checked"), "{stdout}");
    assert!(stdout.contains(" hex blocks ("), "{stdout}");
    let _ = std::fs::remove_dir_all(&root);
}
