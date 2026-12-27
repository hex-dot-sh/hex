//! The site (`site/web/`, DOC7-DOC9, WEB5): the package builds with
//! both backends, `web --build` writes the same files with each (a page for
//! every `##` of the three spec files and for every module of `std` in
//! `target/doc/doc.json`), a second build changes nothing, and the package's
//! own `hex test` passes. The build checks the links of every page it writes
//! (DOC11): it says how many it checked, and a link that leads nowhere stops it
//! before it writes anything. It writes `404.html` too, the page of an address
//! that no route takes, and the real server (`web --port`) answers each file
//! of the build with the bytes of that file (DOC14).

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
        if name == "target" || name == "Cargo.lock" || name == "dist" || name == "web" {
            continue;
        }
        if path.is_dir() {
            copy_tree(&path, &to.join(&name));
        } else {
            std::fs::copy(&path, to.join(&name)).unwrap();
        }
    }
}

/// Every file under `dir` with its text, ordered by path. The bytes of an
/// image that are no text are replaced, as `assert_server_matches` does too.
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
                let bytes = std::fs::read(&path).unwrap();
                out.push((name, String::from_utf8_lossy(&bytes).into_owned()));
            }
        }
    }
    let mut files = Vec::new();
    walk(dir, dir, &mut files);
    files.sort();
    files
}

/// A port no one listens on now, for the server under test.
fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

/// The server of the site (`web --port`), killed when this is dropped, so a
/// test that fails does not leave it running.
struct Server {
    child: std::process::Child,
    port: u16,
}

impl Server {
    /// Runs `web --port` in `dir`, once it listens.
    fn start(dir: &Path) -> Server {
        let port = free_port();
        let child = Command::new(dir.join("web"))
            .args(["--port", &port.to_string()])
            .env("HEX_LEAK_CHECK", "1")
            .current_dir(dir)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let mut server = Server { child, port };
        // A new binary can wait seconds before it runs, while macOS assesses it.
        let start = std::time::Instant::now();
        while std::net::TcpStream::connect(("127.0.0.1", port)).is_err() {
            assert!(
                start.elapsed() < std::time::Duration::from_secs(30),
                "the server never listened"
            );
            if let Some(status) = server.child.try_wait().unwrap() {
                panic!("the server stopped at start: {status}");
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        server
    }

    /// `GET path`: the status, the `content-type`, and the body, unchunked.
    fn get(&self, path: &str) -> (u16, String, Vec<u8>) {
        use std::io::{Read, Write};
        let mut stream = std::net::TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        stream
            .set_read_timeout(Some(std::time::Duration::from_secs(60)))
            .unwrap();
        let request = format!("GET {path} HTTP/1.1\r\nhost: x\r\nconnection: close\r\n\r\n");
        stream.write_all(request.as_bytes()).unwrap();
        let mut got = Vec::new();
        stream.read_to_end(&mut got).unwrap();
        let end = got
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .unwrap_or_else(|| panic!("{path}: no answer"));
        let head = String::from_utf8_lossy(&got[..end]).to_ascii_lowercase();
        let status = head[9..12].parse().unwrap();
        let kind = head
            .lines()
            .find_map(|line| line.strip_prefix("content-type: "))
            .unwrap_or("")
            .to_string();
        let rest = &got[end + 4..];
        if !head.contains("transfer-encoding: chunked") {
            return (status, kind, rest.to_vec());
        }
        let (mut body, mut rest) = (Vec::new(), rest);
        loop {
            let line = rest.windows(2).position(|w| w == b"\r\n").unwrap();
            let size =
                usize::from_str_radix(std::str::from_utf8(&rest[..line]).unwrap(), 16).unwrap();
            if size == 0 {
                break;
            }
            body.extend_from_slice(&rest[line + 2..line + 2 + size]);
            rest = &rest[line + 4 + size..];
        }
        (status, kind, body)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The address a static host answers with the file `name` of the folder of a
/// build: `index.html` is `/`, `std/Array/index.html` is `/std/Array`, and
/// any other file is its own name.
fn address_of(name: &str) -> String {
    match name.strip_suffix("index.html") {
        Some("") => "/".to_string(),
        Some(folder) => format!("/{}", folder.trim_end_matches('/')),
        None => format!("/{name}"),
    }
}

/// The server answers each file of the build with the bytes of the file, for
/// the address a host would give it, and an address that has no file with
/// `404.html` and the status 404.
fn assert_server_matches(dir: &Path, files: &[(String, String)]) {
    let server = Server::start(dir);
    let mut asked = 0;
    for (name, written) in files {
        if name == "404.html" {
            continue;
        }
        let path = address_of(name);
        let (status, kind, body) = server.get(&path);
        assert_eq!(status, 200, "{path}");
        assert!(
            String::from_utf8_lossy(&body) == written.as_str(),
            "{path} is not what the build wrote to {name}"
        );
        let expected = match name.rsplit_once('.').map(|(_, ext)| ext) {
            Some("html") => "text/html",
            Some("json") => "application/json",
            Some("css") => "text/css",
            Some("js") => "javascript",
            Some("svg") => "image/svg+xml",
            Some("png") => "image/png",
            Some("xml") => "application/xml",
            Some("txt") => "text/plain",
            // `Http.static` has no shell type, so `install.sh` is octets.
            Some("sh") => "application/octet-stream",
            other => panic!("{name}: a file of a kind this test does not know: {other:?}"),
        };
        assert!(kind.contains(expected), "{path}: content-type {kind}");
        asked += 1;
    }
    assert_eq!(asked, files.len() - 1);
    let missing = files
        .iter()
        .find(|(name, _)| name == "404.html")
        .map(|(_, body)| body)
        .expect("a file 404.html");
    for path in [
        "/no-such-page",
        "/reference/no-such-chapter/",
        "/std/NoSuchModule",
        "/a/b/c/d",
        "/404.html",
        "/std/Array/index.html",
    ] {
        let (status, kind, body) = server.get(path);
        assert_eq!(status, 404, "{path}");
        assert!(kind.contains("text/html"), "{path}: {kind}");
        assert!(
            body == missing.as_bytes(),
            "{path} is not the page that the build wrote to 404.html"
        );
    }
}

/// `hex build` in `dir`, with Cranelift or with LLVM (`--release`), then
/// `web --build` into `out`; the files it wrote, and the line it printed
/// about the links it checked.
fn built_files(dir: &Path, release: bool, out: &str) -> (Vec<(String, String)>, String) {
    runtime();
    let _ = std::fs::remove_file(dir.join("web"));
    let mut build = Command::new(env!("CARGO_BIN_EXE_hex"));
    build.arg("build");
    if release {
        build.arg("--release");
    }
    let built = build.current_dir(dir).output().unwrap();
    assert!(built.status.success(), "{}", text(&built).1);

    let ran = Command::new(dir.join("web"))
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
    // DOC7-DOC9: `site/web` as written. `web --build` reads the spec
    // files and `target/doc/doc.json` and writes a page for each book and
    // chapter, a page for each module of `std`, and `public/` beside them,
    // the same with Cranelift and with LLVM, and a second build over the
    // first changes nothing.
    // The package sits in `site/web/` and a copy of the spec in
    // `docs/spec/`, as in the repository, because it reads
    // `../../docs/spec/*.md` (DOC8, DOC10, WEB5); and
    // `hex doc --json` is run in the copy first, because the build reads
    // what it wrote (DOC9). The `hex` of this tree writes it, so the pages
    // are those of the `std` this tree has.
    let docs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs");
    let root = workdir("site");
    let dir = root.join("site/web");
    copy_tree(&docs.join("../site/web"), &dir);
    // The design system, a path dependency of the site (D290, WEB9).
    copy_tree(&docs.join("../site/aurelle"), &root.join("site/aurelle"));
    copy_tree(&docs.join("spec"), &root.join("docs/spec"));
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
    // and to the library from every name in backticks); outside is only rustup
    // on `/install` (WEB12): no page loads a font (D369).
    let html_files = names.iter().filter(|name| name.ends_with(".html")).count();
    let (pages, rest) = summary.split_once(" pages; ").expect(&summary);
    assert_eq!(pages.parse::<usize>().unwrap(), html_files, "{summary}");
    let (inside, rest) = rest
        .split_once(" links inside the site checked, ")
        .expect(&summary);
    assert!(inside.parse::<usize>().unwrap() > 5000, "{summary}");
    // The canonical address of each page, and GitHub in its footer.
    let outside = rest.strip_suffix(" outside").expect(&summary);
    assert!(outside.parse::<usize>().unwrap() > 300, "{summary}");
    insta::assert_snapshot!(names.join("\n"));
    // WEB11: the programs the landing page and the playground show are the files of
    // `samples/` (a test of the site compares them), and each builds, alone
    // in a folder of its own.
    for sample in [
        "api", "books", "tasks", "errors", "orders", "temps", "users",
    ] {
        let alone = workdir(&format!("site-sample-{sample}"));
        let file = alone.join(format!("{sample}.hex"));
        std::fs::copy(dir.join(format!("samples/{sample}.hex")), &file).unwrap();
        let built = Command::new(env!("CARGO_BIN_EXE_hex"))
            .arg("build")
            .arg(&file)
            .current_dir(&alone)
            .output()
            .unwrap();
        assert!(built.status.success(), "{sample}: {}", text(&built).1);
        assert!(alone.join(sample).exists(), "{sample}");
    }
    for (name, body) in &files {
        if name.ends_with(".html") {
            assert!(
                body.starts_with("<!DOCTYPE html><html lang=\"en\">"),
                "{name}"
            );
        }
    }
    // `404.html` is the page of an address that no route takes (DOC14), in the
    // frame of the site, with its search box and script, and is counted and
    // checked with the other pages.
    let missing = files
        .iter()
        .find(|(name, _)| name == "404.html")
        .map(|(_, body)| body)
        .expect("a file 404.html");
    assert!(missing.contains("<h1>Not found</h1>"), "{missing}");
    assert!(missing.contains("id=\"search-q\""), "{missing}");
    assert!(missing.contains("src=\"/search.js\""), "{missing}");
    assert!(missing.contains("href=\"/aurelle.css\""), "{missing}");
    assert!(
        !names
            .iter()
            .any(|name| name.starts_with("404") && *name != "404.html"),
        "{names:?}"
    );
    // Every `##` of the spec files has a page (the line scanner knows
    // fences, so a `##` in a code block is not one), and the code of Hex in
    // them is coloured.
    for (file, book) in [
        ("overview.md", "overview"),
        ("reference.md", "reference"),
        ("stdlib.md", "stdlib"),
    ] {
        let chapters = std::fs::read_to_string(root.join("docs/spec").join(file))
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
    // An example that can be run is an editor of Run (D352), over the same
    // code in colour.
    assert!(traits.contains("<textarea class=\"run-code\""), "{traits}");
    assert!(traits.contains("<span class=\"tok-keyword\">"), "{traits}");
    // The style sheet is written by the program, with `Html.Css` (WEB10):
    // Aurelle, and the colors of the classes of the highlighter.
    let css = files
        .iter()
        .find(|(name, _)| name == "aurelle.css")
        .map(|(_, body)| body)
        .expect("a file aurelle.css");
    assert!(css.contains(".au-btn {"), "{css}");
    assert!(
        css.contains(".tok-keyword {\n  color: var(--code-keyword);\n}"),
        "{css}"
    );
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
    let again = Command::new(dir.join("web"))
        .args(["--build", "--out-dir", "www"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(again.status.success());
    assert_eq!(files_of(&dir.join("www")), files);

    // The server answers what the build wrote (DOC14): each file for its
    // address, and the page of `404.html` with the status 404 for one that no
    // file or route has.
    assert_server_matches(&dir, &files);

    // The other backend writes the same files.
    #[cfg(feature = "llvm")]
    {
        let (release, release_summary) = built_files(&dir, true, "www-release");
        assert_eq!(release, files);
        assert_eq!(release_summary, summary);
    }

    // A module of the library that `doc.json` marks `hidden` stops the build,
    // naming it, and writes nothing (DOC14): the site is the reference of the
    // whole library, and its pages and its search must not differ.
    let doc_json = dir.join("target/doc/doc.json");
    let original = std::fs::read_to_string(&doc_json).unwrap();
    let mut json: serde_json::Value = serde_json::from_str(&original).unwrap();
    let hidden = json["modules"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|m| m["group"] == "std" && m["module"] == "Option")
        .expect("a module Option");
    hidden["hidden"] = serde_json::Value::Bool(true);
    std::fs::write(&doc_json, serde_json::to_string(&json).unwrap()).unwrap();
    let refused = Command::new(dir.join("web"))
        .args(["--build", "--out-dir", "www-hidden"])
        .current_dir(&dir)
        .output()
        .unwrap();
    let (stdout, stderr) = text(&refused);
    assert!(!refused.status.success(), "{stdout}{stderr}");
    assert!(
        stderr.contains("marks the module Option of the standard library hidden"),
        "{stderr}"
    );
    assert!(
        !dir.join("www-hidden").exists(),
        "a refused build wrote files"
    );
    std::fs::write(&doc_json, &original).unwrap();

    // A link that leads nowhere stops the build, says where, and nothing is
    // written (DOC11): `notes.md` is no file of the spec, and the address
    // `/reference/nope` is no page, in the copy of the spec.
    let overview = root.join("docs/spec/overview.md");
    let mut spec = std::fs::read_to_string(&overview).unwrap();
    spec.push_str("\n[notes](notes.md)\n");
    std::fs::write(&overview, &spec).unwrap();
    let refused = Command::new(dir.join("web"))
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
    let refused = Command::new(dir.join("web"))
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
    // `-v`: the counts below are printed by tests that pass (FV33).
    // The tests of Run (D352) build programs: `HEX` names the compiler,
    // as no `target/` is above the copy.
    let tested = Command::new(env!("CARGO_BIN_EXE_hex"))
        .args(["test", "-v"])
        .env("HEX", env!("CARGO_BIN_EXE_hex"))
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
