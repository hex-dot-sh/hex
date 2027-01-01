//! `hex build --release --target wasm32-browser` (D390, D394). What it
//! writes is run in Node 22 or newer, which needs Rust's
//! `wasm32-unknown-unknown` target for the runtime, and `zig` or `rust-lld`
//! to link. Without them those tests are skipped, unless
//! `HEX_REQUIRE_WASM=1` (as in `scripts/linux.Dockerfile`).

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::{Once, OnceLock};

/// A fresh directory for one test, removed at its end.
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> TempDir {
        let path = std::env::temp_dir().join(format!("hex-browser-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        TempDir(path)
    }

    fn write(&self, name: &str, text: &str) {
        let path = self.0.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn hex(dir: &TempDir, runtimes: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .args(args)
        .current_dir(&dir.0)
        .env("HEX_RUNTIME_DIR", runtimes)
        .output()
        .expect("hex runs")
}

const FOR_BROWSER: [&str; 3] = ["--release", "--target", "wasm32-browser"];

/// The folder with the runtime for the browser, or `None` when this
/// machine cannot build or run a program for it.
fn runtimes() -> Option<&'static Path> {
    static FOUND: OnceLock<Result<PathBuf, String>> = OnceLock::new();
    match FOUND.get_or_init(build_runtime) {
        Ok(dir) => Some(dir),
        Err(why) if std::env::var_os("HEX_REQUIRE_WASM").is_some() => {
            panic!("programs for the browser cannot run: {why}")
        }
        Err(why) => {
            eprintln!("browser: skipped, {why} (set HEX_REQUIRE_WASM=1 to make this an error)");
            None
        }
    }
}

fn build_runtime() -> Result<PathBuf, String> {
    let said = |command: &str, args: &[&str]| {
        let output = (Command::new(command).args(args).output())
            .map_err(|e| format!("`{command}` does not run: {e}"))?;
        Ok::<_, String>(text(&output.stdout).trim().to_string())
    };
    let version = said("node", &["--version"])?;
    let major = (version.strip_prefix('v'))
        .and_then(|v| v.split('.').next()?.parse::<u32>().ok())
        .ok_or("`node --version` gives no version")?;
    if major < 22 {
        return Err(format!("Node {version} is older than 22"));
    }
    let triple = "wasm32-unknown-unknown";
    let sysroot = said("rustc", &["--print", "sysroot"])?;
    if !(Path::new(&sysroot).join("lib/rustlib").join(triple)).is_dir() {
        return Err(format!("Rust has no target `{triple}`"));
    }
    // As `scripts/runtimes.sh` builds it, in the folder that the tests of
    // hex-codegen use too.
    let target = Path::new(env!("CARGO_TARGET_TMPDIR")).join("wasm-runtime");
    let built = Command::new(env!("CARGO"))
        .args(["rustc", "--release", "-p", "hex-runtime"])
        .args(["--target", triple, "--target-dir"])
        .arg(&target)
        .env("CARGO_PROFILE_RELEASE_OPT_LEVEL", "2")
        .env("CARGO_PROFILE_RELEASE_PANIC", "abort")
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("cargo runs");
    // Not a reason to skip: the runtime must compile.
    assert!(built.status.success(), "{}", text(&built.stderr));
    let runtimes = target.join("runtimes");
    let dir = runtimes.join("wasm32-browser");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(
        target.join(triple).join("release/libhex_runtime.a"),
        dir.join("libhex_runtime.a"),
    )
    .unwrap();
    Ok(runtimes)
}

/// Builds the runtime of native programs, which these are compared with.
fn native_runtime() {
    static NATIVE: Once = Once::new();
    NATIVE.call_once(|| {
        let built = Command::new(env!("CARGO"))
            .args(["build", "--quiet", "-p", "hex-runtime"])
            .status();
        assert!(built.expect("cargo runs").success());
    });
}

/// Starts the module `name` of `dir`: whether it worked, and what the
/// console got.
fn start(dir: &TempDir, name: &str, content_type: &str) -> (bool, String, String) {
    said_by(&mut page(dir, name, content_type))
}

/// The command that starts the module `name` of `dir` in Node.
fn page(dir: &TempDir, name: &str, content_type: &str) -> Command {
    let page = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/browser/page.mjs");
    let mut command = Command::new("node");
    (command.arg(page)).arg(dir.0.join(name)).arg(content_type);
    command
}

/// Runs `command`: whether it worked, and what it printed.
fn said_by(command: &mut Command) -> (bool, String, String) {
    let ran = command.output().expect("the program runs");
    (ran.status.success(), text(&ran.stdout), text(&ran.stderr))
}

/// Builds the program `source` for the browser and starts it.
fn run(name: &str, source: &str) -> Option<(bool, String, String)> {
    let runtimes = runtimes()?;
    let dir = TempDir::new(name);
    dir.write("app.hex", source);
    let args = [&FOR_BROWSER[..], &["app.hex"]].concat();
    let built = hex(&dir, runtimes, &args);
    assert!(built.status.success(), "{name}: {}", text(&built.stderr));
    Some(start(&dir, "app.js", "application/wasm"))
}

#[test]
fn the_m1_examples_do_what_native_programs_do() {
    let Some(runtimes) = runtimes() else { return };
    native_runtime();
    let dir = TempDir::new("m1");
    let mut count = 0;
    for entry in std::fs::read_dir("../../examples/m1").unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|ext| ext != "hex") {
            continue;
        }
        count += 1;
        let file = path.file_name().unwrap().to_str().unwrap();
        let name = path.file_stem().unwrap().to_str().unwrap();
        dir.write(file, &std::fs::read_to_string(&path).unwrap());
        for args in [&FOR_BROWSER[..], &[]] {
            let built = hex(&dir, runtimes, &[args, &[file]].concat());
            assert!(built.status.success(), "{name}: {}", text(&built.stderr));
        }
        let native = Command::new(dir.0.join(name)).output().unwrap();
        assert!(native.status.success(), "{name}");
        // Of a server that does not know the type, too.
        for content_type in ["application/wasm", "application/octet-stream"] {
            assert_eq!(
                start(&dir, &format!("{name}.js"), content_type),
                (true, text(&native.stdout), text(&native.stderr)),
                "{name}"
            );
        }
    }
    assert!(count >= 5, "{count} examples");
}

#[test]
fn time_and_random_come_from_the_page() {
    let Some(runtimes) = runtimes() else { return };
    native_runtime();
    let dir = TempDir::new("time");
    dir.write("clock.hex", include_str!("browser/clock.hex"));
    for args in [&FOR_BROWSER[..], &[]] {
        let built = hex(&dir, runtimes, &[args, &["clock.hex"]].concat());
        assert!(built.status.success(), "{}", text(&built.stderr));
    }
    // The line of `Log`, without the time that it starts with.
    let logged = |errors: &str| {
        let (time, rest) = errors.split_once(' ').expect("a line of the log");
        assert!(time.starts_with("time=2") && time.ends_with('Z'), "{time}");
        rest.to_string()
    };
    // With and without summer time, south of the equator too, and one that
    // moves its clocks by half an hour.
    for zone in [
        "UTC",
        "Asia/Jakarta",
        "America/New_York",
        "Australia/Lord_Howe",
    ] {
        let native = said_by(Command::new(dir.0.join("clock")).env("TZ", zone));
        let browser = said_by(page(&dir, "clock.js", "application/wasm").env("TZ", zone));
        assert!(native.0, "{zone}: {}", native.2);
        assert_eq!((native.0, &native.1), (browser.0, &browser.1), "{zone}");
        assert!(native.1.contains("asia/jakarta: 7/3/2024, 4:46:40 PM"));
        assert_eq!(
            logged(&native.2),
            "level=INFO msg=\"two words\" a=\"b c\"\n"
        );
        assert_eq!(logged(&native.2), logged(&browser.2), "{zone}");
    }
}

#[test]
fn numbers_and_letters_are_those_of_native_programs() {
    let Some(runtimes) = runtimes() else { return };
    native_runtime();
    let dir = TempDir::new("numbers");
    dir.write("numbers.hex", include_str!("browser/numbers.hex"));
    for args in [&FOR_BROWSER[..], &[]] {
        let built = hex(&dir, runtimes, &[args, &["numbers.hex"]].concat());
        assert!(built.status.success(), "{}", text(&built.stderr));
    }
    let native = said_by(&mut Command::new(dir.0.join("numbers")));
    let browser = start(&dir, "numbers.js", "application/wasm");
    assert!(native.0, "{}", native.2);
    assert!(native.1.lines().count() > 10_000);
    for (native, browser) in native.1.lines().zip(browser.1.lines()) {
        assert_eq!(native, browser);
    }
    assert_eq!(native, browser);
}

/// Copies the package `bells`, whose crate and JavaScript are for the
/// browser, into `dir`.
fn write_bells(dir: &TempDir) {
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/browser/bells");
    for file in [
        "hex.toml",
        "src/bells.hex",
        "native/src/lib.rs",
        "web/bells.js",
    ] {
        let text = std::fs::read_to_string(from.join(file)).unwrap();
        dir.write(&format!("bells/{file}"), &text);
    }
    let hex_ffi = Path::new(env!("CARGO_MANIFEST_DIR")).join("../hex-ffi");
    dir.write(
        "bells/native/Cargo.toml",
        &format!(
            "[package]\nname = \"bells\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n\
             [dependencies]\nhex-ffi = {{ path = \"{}\" }}\n",
            hex_ffi.canonicalize().unwrap().display()
        ),
    );
}

/// The most pages of 64 KB that the memory of a module can have, if the
/// module says so.
fn most_memory(wasm: &Path) -> Option<u32> {
    let bytes = std::fs::read(wasm).unwrap();
    let mut at = 8;
    let number = |at: &mut usize| {
        let (mut n, mut shift) = (0, 0);
        loop {
            let byte = bytes[*at];
            *at += 1;
            n |= u32::from(byte & 0x7f) << shift;
            shift += 7;
            if byte < 0x80 {
                return n;
            }
        }
    };
    loop {
        let section = number(&mut at);
        let length = number(&mut at) as usize;
        if section == 5 {
            assert_eq!(number(&mut at), 1, "one memory");
            let limited = number(&mut at) == 1;
            number(&mut at);
            return limited.then(|| number(&mut at));
        }
        at += length;
    }
}

#[test]
fn a_package_brings_rust_and_javascript() {
    let Some(runtimes) = runtimes() else { return };
    let dir = TempDir::new("bells");
    write_bells(&dir);
    let toml = "[package]\nname = \"app\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n\n\
                [dependencies]\nbells = { path = \"../bells\" }\n";
    dir.write("app/hex.toml", toml);
    dir.write(
        "app/src/main.hex",
        "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         Bells.kinds()\n  Bells.run()\n  Ok()\n}\n",
    );
    let app = TempDir(dir.0.join("app"));
    // Twice: the second build replaces what the first wrote.
    for _ in 0..2 {
        let built = hex(&app, runtimes, &FOR_BROWSER);
        assert!(built.status.success(), "{}", text(&built.stderr));
    }
    let run = |events: &str| said_by(page(&app, "app.js", "application/wasm").arg(events));
    let kinds = "1.5\n-170141183460469231731687303715884105728\ntrue\n[Some(1), None]\n\
                 4 one and two, the longer one\n";
    let (worked, said, errors) = run("bells.ring('door front é', 1); bells.ring('phone', 2);\n\
         console.log(Object.keys(bells.exports).join());\n\
         console.log(Object.entries(bells.files).join());");
    assert_eq!((worked, &*errors), (true, ""), "{said}");
    assert_eq!(
        said,
        format!(
            "{kinds}page: door [\"front\", \"é\"] false: 1\n1 so far\n\
             page: phone [] true: 3\n3 so far\nbells_event\n\
             tune.txt,100,105,110,103\n"
        )
    );
    // The memory a package asks for is written in the program.
    assert_eq!(most_memory(&app.0.join("app.wasm")), None);
    let manifest = std::fs::read_to_string(dir.0.join("bells/hex.toml")).unwrap();
    dir.write(
        "bells/hex.toml",
        &manifest.replace("[native]\n", "[native]\nmemory = \"8 MB\"\n"),
    );
    let built = hex(&app, runtimes, &FOR_BROWSER);
    assert!(built.status.success(), "{}", text(&built.stderr));
    assert_eq!(most_memory(&app.0.join("app.wasm")), Some(8 * 16));

    // A panic ends the program: what comes after it does nothing.
    let (worked, said, errors) = run("let stopped = 0;\n\
         for (const name of ['broken', 'door']) {\n\
           try { bells.ring(name, 1); } catch { stopped += 1; }\n\
         }\n\
         console.log(`stopped ${stopped}`);");
    assert!(worked, "{errors}");
    assert_eq!(said, format!("{kinds}stopped 1\n"));
    assert!(
        errors.starts_with("panic: a broken bell\n  at "),
        "{errors}"
    );
    assert!(errors.ends_with("src/bells.hex:5:31\n"), "{errors}");

    // A file with the name of the copy, which someone wrote, is kept.
    app.write("app.bells.js", "let mine = 1;\n");
    let built = hex(&app, runtimes, &FOR_BROWSER);
    assert!(!built.status.success());
    let errors = text(&built.stderr);
    assert!(
        errors.contains("app.bells.js`, the module of the package `bells`: a file that"),
        "{errors}"
    );
}

/// A package with several files of JavaScript: a program has the first, and
/// of the others those with a function that it calls (D416).
#[test]
fn a_program_has_only_the_javascript_that_it_calls() {
    let Some(runtimes) = runtimes() else { return };
    let dir = TempDir::new("parts");
    write_bells(&dir);
    let manifest = std::fs::read_to_string(dir.0.join("bells/hex.toml")).unwrap();
    let list =
        "js = [\n  \"web/bells.js\", # the first\n  \"web/drums.js\",\n  \"web/horns.js\",\n]";
    dir.write(
        "bells/hex.toml",
        &manifest.replace("js = \"web/bells.js\"", list),
    );
    let first = std::fs::read_to_string(dir.0.join("bells/web/bells.js")).unwrap();
    let first = first.replace(
        "  return {\n",
        "  return {\n    say: (text) => console.log(text),\n",
    );
    dir.write("bells/web/bells.js", &first);
    for name in ["drum", "horn"] {
        // Each has what the first gives.
        dir.write(
            &format!("bells/web/{name}s.js"),
            &format!(
                "export default (program, bells) => ({{\n  {name}: () => \
                 bells.say(`{name} ${{typeof program.exports}}`),\n}});\n"
            ),
        );
    }
    let lib = std::fs::read_to_string(dir.0.join("bells/native/src/lib.rs")).unwrap();
    let part = |name: &str| {
        format!(
            "\n#[export]\npub fn beat_{name}() {{\n    #[link(wasm_import_module = \"bells.{name}s\")]\n    \
             extern \"C\" {{\n        fn {name}();\n    }}\n    unsafe {{ {name}() }}\n}}\n"
        )
    };
    dir.write(
        "bells/native/src/lib.rs",
        &(lib + &part("drum") + &part("horn")),
    );
    let hex_code = std::fs::read_to_string(dir.0.join("bells/src/bells.hex")).unwrap();
    // Only an `Horn` would call for its file, and a program may build none.
    let kinds = "\npub type part = Bell | Drum | Horn\n\n\
                 pub let play = (p: part): unit =>\n  switch p {\n  | Bell => Native.show(\"bell\")\n  \
                 | Drum => Native.beatDrum()\n  | Horn => Native.beatHorn()\n  }\n";
    dir.write("bells/src/bells.hex", &(hex_code + kinds));
    dir.write(
        "app/hex.toml",
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n\n\
         [dependencies]\nbells = { path = \"../bells\" }\n",
    );
    let app = TempDir(dir.0.join("app"));
    let build = |main: &str| {
        app.write(
            "src/main.hex",
            &format!("pub let main = (_args: array<string>): result<unit, Error.t> => {{\n{main}  Ok()\n}}\n"),
        );
        let built = hex(&app, runtimes, &FOR_BROWSER);
        assert!(built.status.success(), "{}", text(&built.stderr));
        let mut files: Vec<String> = (std::fs::read_dir(&app.0).unwrap())
            .map(|file| file.unwrap().file_name().into_string().unwrap())
            .filter(|name| name.ends_with(".js"))
            .collect();
        files.sort();
        let (worked, said, errors) = start(&app, "app.js", "application/wasm");
        assert_eq!((worked, &*errors), (true, ""), "{said}");
        (files.join(" "), said)
    };
    let told = |files: &str, said: &str| (files.to_string(), said.to_string());
    assert_eq!(
        build("  Bells.play(Bell)\n  Bells.play(Drum)\n"),
        told(
            "app.bells.drums.js app.bells.js app.js",
            "page: bell\ndrum object\n"
        )
    );
    // What the last build had and this one has not is gone, but for a file
    // that someone wrote.
    app.write("app.bells.mine.js", "let mine = 1;\n");
    assert_eq!(
        build("  Bells.play(Horn)\n"),
        told(
            "app.bells.horns.js app.bells.js app.bells.mine.js app.js",
            "horn object\n"
        )
    );
    assert_eq!(
        build("  Console.log(\"none\")\n"),
        told("app.bells.js app.bells.mine.js app.js", "none\n"),
        "the page may still call `bells_event`, which needs the first"
    );
}

/// The files in the folder `dir`, by their paths in it.
fn files_in(dir: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut folders = vec![dir.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            match path.is_dir() {
                true => folders.push(path),
                false => found.push(path.strip_prefix(dir).unwrap().display().to_string()),
            }
        }
    }
    found.sort();
    found
}

#[test]
fn an_app_is_a_folder_for_a_web_server() {
    // D495: with `[app]` the program has its page, its files and its icon.
    let Some(runtimes) = runtimes() else { return };
    let dir = TempDir::new("page");
    write_bells(&dir);
    let toml = "[package]\nname = \"rock\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n\n\
                [dependencies]\nbells = { path = \"../bells\" }\n\n\
                [app]\nid = \"sh.hex.rock\"\nname = \"Rock & Roll\"\n\
                orientation = \"landscape\"\nfiles = [\"tunes\", \"one.txt\"]\n";
    dir.write("rock/hex.toml", toml);
    let main = |body: &str| {
        let text = format!(
            "pub let main = (args: array<string>): result<unit, string> => {{\n  \
             Console.log(\"hello\")\n  Bells.run()\n  {body}\n}}\n"
        );
        dir.write("rock/src/main.hex", &text);
    };
    main("Ok()");
    dir.write("rock/tunes/a #1 é.txt", "ding");
    dir.write("rock/one.txt", "1");
    let package = TempDir(dir.0.join("rock"));
    let build = || {
        let built = hex(&package, runtimes, &FOR_BROWSER);
        assert!(built.status.success(), "{}", text(&built.stderr));
    };
    let app = package.0.join("Rock & Roll.web");
    // Twice: the second build makes the folder anew.
    build();
    std::fs::write(app.join("old.txt"), "").unwrap();
    build();
    assert_eq!(
        files_in(&app),
        [
            "app.webmanifest",
            "index.html",
            "one.txt",
            "rock.bells.js",
            "rock.js",
            "rock.wasm",
            "tunes/a #1 é.txt"
        ]
    );
    assert!(!package.0.join("rock.wasm").exists());

    let opener = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/browser/app.mjs");
    let open = |more: &[&str]| {
        let (worked, said, errors) =
            said_by(Command::new("node").arg(&opener).arg(&app).args(more));
        assert!(worked, "{errors}");
        said
    };
    let files = "console.log(JSON.stringify(Object.entries(bells.files)\
                 .map(([name, bytes]) => [name, String.fromCharCode(...bytes)])));";
    assert_eq!(
        open(&["https:", files]),
        "listens to fullscreenchange\nhello\n\
         [[\"one.txt\",\"1\"],[\"tunes/a #1 é.txt\",\"ding\"]]\nstarted at 100%\n"
    );

    // What the page shows when it cannot start.
    let shows = |more: &[&str]| {
        let said = open(more);
        said.split_once("the text: ").expect("a text").1.to_string()
    };
    let from_disk = shows(&["file:"]);
    assert!(from_disk.contains("only from a web server"), "{from_disk}");
    main("panic(\"broken\")");
    build();
    assert_eq!(
        shows(&[]),
        "This page could not start: the program panicked\n"
    );
    std::fs::remove_file(app.join("one.txt")).unwrap();
    assert_eq!(
        shows(&[]),
        "This page could not start: cannot load one.txt: status 404\n"
    );
    // As one whose browser knows no tail calls.
    std::fs::write(app.join("one.txt"), "1").unwrap();
    std::fs::write(app.join("rock.wasm"), b"\0asm\x01\0\0\0\xff").unwrap();
    assert!(shows(&[]).contains("too old"));

    // A program for a page that a server has is not an app.
    dir.write(
        "hex.toml",
        "[workspace]\nmembers = [\"rock\", \"server\"]\n",
    );
    dir.write(
        "server/hex.toml",
        "[package]\nname = \"server\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n\n\
         [browser]\nrock = \"public\"\n",
    );
    dir.write(
        "server/src/main.hex",
        "pub let main = (_: array<string>): result<unit, string> => Ok()\n",
    );
    native_runtime();
    let server = TempDir(dir.0.join("server"));
    let built = hex(&server, runtimes, &[]);
    assert!(built.status.success(), "{}", text(&built.stderr));
    let public: Vec<_> = (files_in(&server.0.join("public")).into_iter())
        .filter(|file| !file.ends_with(".br"))
        .collect();
    assert_eq!(public, ["rock.bells.js", "rock.js", "rock.wasm"]);
}

#[test]
fn the_example_for_the_browser_works_and_is_small() {
    // The same checks run in browsers with `scripts/browsers.mjs`.
    let Some(runtimes) = runtimes() else { return };
    let dir = TempDir::new("rows");
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/browser");
    for file in [
        "hex.toml",
        "src/dom.hex",
        "src/main.hex",
        "src/native.hex",
        "native/src/lib.rs",
        "web/rows.js",
    ] {
        dir.write(file, &std::fs::read_to_string(from.join(file)).unwrap());
    }
    let hex_ffi = Path::new(env!("CARGO_MANIFEST_DIR")).join("../hex-ffi");
    let hex_ffi = hex_ffi.canonicalize().unwrap();
    let toml = std::fs::read_to_string(from.join("native/Cargo.toml")).unwrap();
    dir.write(
        "native/Cargo.toml",
        &toml.replace("../../../crates/hex-ffi", hex_ffi.to_str().unwrap()),
    );
    let built = hex(&dir, runtimes, &FOR_BROWSER);
    assert!(built.status.success(), "{}", text(&built.stderr));
    let page = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/browser/rows.mjs");
    let (worked, said, errors) = said_by(Command::new("node").arg(page).arg(dir.0.join("rows.js")));
    assert!(worked, "{errors}");
    let (size, growth) = said.trim().split_once(' ').expect("two numbers");
    // D101 allows 50 KB with gzip for a program without JSON. This one was
    // 27 KB when it was last measured (D417).
    let size: usize = size.parse().unwrap();
    assert!(size < 30_000, "rows.wasm is {size} bytes with gzip");
    assert_eq!(growth, "0", "the memory grew in 1,000 events");
}

#[test]
fn a_published_package_needs_no_rust() {
    // Its archive has the library for the browser and the JavaScript.
    let Some(runtimes) = runtimes() else { return };
    let path = std::env::var_os("PATH").unwrap_or_default();
    let Some(zig) = std::env::split_paths(&path)
        .map(|dir| dir.join("zig"))
        .find(|zig| zig.is_file())
    else {
        eprintln!("browser: skipped, linking without Rust needs `zig`");
        return;
    };
    let dir = TempDir::new("published");
    write_bells(&dir);
    let bells = TempDir(dir.0.join("bells"));
    let command = |dir: &TempDir, args: &[&str]| {
        let mut hex = Command::new(env!("CARGO_BIN_EXE_hex"));
        hex.args(args)
            .current_dir(&dir.0)
            .env("HEX_RUNTIME_DIR", runtimes)
            .env("HEX_CACHE", dir.0.join("cache"));
        hex
    };
    let lock = Command::new("cargo")
        .args(["generate-lockfile", "--offline", "--manifest-path"])
        .arg(bells.0.join("native/Cargo.toml"))
        .output()
        .unwrap();
    assert!(lock.status.success(), "{}", text(&lock.stderr));
    let publish = [
        "publish",
        "--registry",
        "../registry",
        "--name",
        "test/bells",
    ];
    let publish = [&publish[..], &["--native-targets", "wasm32-browser"]].concat();
    let (worked, _, errors) = said_by(&mut command(&bells, &publish));
    assert!(worked, "{errors}");

    let app = TempDir(dir.0.join("app"));
    app.write(
        "hex.toml",
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n\n\
         [registry]\npath = \"../registry\"\n\n[dependencies]\n\"test/bells\" = \"0.1\"\n",
    );
    app.write(
        "src/main.hex",
        "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         Bells.Bells.kinds()\n  Ok()\n}\n",
    );
    // No Rust: only `zig` and the system's tools.
    std::fs::create_dir(dir.0.join("tools")).unwrap();
    std::os::unix::fs::symlink(zig, dir.0.join("tools/zig")).unwrap();
    let build = [&["build"], &FOR_BROWSER[..]].concat();
    let mut build = command(&app, &build);
    let tools = format!("{}:/usr/bin:/bin", dir.0.join("tools").display());
    let (worked, _, errors) = said_by(build.env("PATH", tools));
    assert!(worked, "{errors}");
    let (worked, said, errors) = start(&app, "app.js", "application/wasm");
    assert!(worked, "{errors}");
    assert!(said.ends_with("4 one and two, the longer one\n"), "{said}");
}

#[test]
fn a_package_has_the_name_of_its_program() {
    let Some(runtimes) = runtimes() else { return };
    let dir = TempDir::new("package");
    dir.write(
        "hex.toml",
        "[package]\nname = \"my-page\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n",
    );
    dir.write("src/words.hex", "pub let hello = \"halo, dunia é\"\n");
    dir.write(
        "src/main.hex",
        "pub let main = (args: array<string>): result<unit, Error.t> => {\n  \
         Console.log(`${Words.hello} ${Array.length(args)}\\nsecond line`)\n  Ok()\n}\n",
    );
    // Twice: the second build replaces what the first wrote.
    for _ in 0..2 {
        let built = hex(&dir, runtimes, &FOR_BROWSER);
        assert!(built.status.success(), "{}", text(&built.stderr));
    }
    assert!(!dir.0.join("my-page").exists());
    assert_eq!(
        start(&dir, "my-page.js", "application/wasm"),
        (
            true,
            "halo, dunia é 0\nsecond line\n".to_string(),
            String::new()
        )
    );
    std::fs::remove_file(dir.0.join("my-page.wasm")).unwrap();
    let (worked, _, errors) = start(&dir, "my-page.js", "application/wasm");
    assert!(
        !worked && errors.contains("my-page.wasm: status 404"),
        "{errors}"
    );
}

#[test]
fn start_fails_when_the_program_does() {
    let main = |body: &str| {
        format!("pub let main = (args: array<string>): result<unit, Error.t> => {{\n{body}\n}}\n")
    };
    let error = main("  Console.log(\"before\")\n  Error(Error.make(\"no such thing\"))");
    let Some(ran) = run("error", &error) else {
        return;
    };
    assert_eq!(
        ran,
        (
            false,
            "before\n".to_string(),
            "error: no such thing\nstart: the program ended with an error\n".to_string()
        )
    );
    let panic = main("  Console.log(`${100 / Array.length(args)}`)\n  Ok()");
    assert_eq!(
        run("panic", &panic).unwrap(),
        (
            false,
            String::new(),
            "panic: division by zero\n  at app.hex:2:22\nstart: the program panicked\n".to_string()
        )
    );
    let deep = format!(
        "let rec depth = (n: int): int => if n < 0 {{ 0 }} else {{ 1 + depth(n + 1) }}\n{}",
        main("  Console.log(`${depth(Array.length(args))}`)\n  Ok()")
    );
    assert_eq!(
        run("deep", &deep).unwrap(),
        (
            false,
            String::new(),
            "panic: stack overflow\nstart: the program panicked\n".to_string()
        )
    );
}

#[test]
fn a_build_for_the_browser_says_what_is_missing() {
    let dir = TempDir::new("missing");
    let hello = "pub let main = (_args: array<string>): result<unit, Error.t> => Ok()\n";
    dir.write("hello.hex", hello);
    dir.write("page.hex", hello);
    dir.write("page.js", "document.title = \"mine\";\n");
    dir.write("runtimes/wasm32-browser/libhex_runtime.a", "");
    dir.write(
        "pkg/hex.toml",
        "[package]\nname = \"pkg\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n\n[native]\ncrate = \"native\"\njs = \"native/page.js\"\n",
    );
    dir.write("pkg/src/main.hex", hello);
    dir.write(
        "pkg/native/Cargo.toml",
        "[package]\nname = \"pkg-native\"\n",
    );
    dir.write("pkg/native/src/lib.rs", "");
    for (name, js) in [
        ("list", "[]\njs = [\"../page.js\"]"),
        ("same", "[\"native/page.js\", \"web/page.js\"]"),
    ] {
        dir.write(
            &format!("{name}/hex.toml"),
            &format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n\n[native]\ncrate = \"native\"\njs = {js}\n"),
        );
        dir.write(&format!("{name}/src/main.hex"), hello);
    }
    let mut transcript = String::new();
    for (folder, args, path) in [
        (".", vec!["--target", "wasm32-browser", "hello.hex"], None),
        (".", [&FOR_BROWSER[..], &["page.hex"]].concat(), None),
        (
            ".",
            [&FOR_BROWSER[..], &["hello.hex"]].concat(),
            Some("/nowhere"),
        ),
        ("pkg", FOR_BROWSER.to_vec(), None),
        ("list", FOR_BROWSER.to_vec(), None),
        ("same", FOR_BROWSER.to_vec(), None),
    ] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_hex"));
        command
            .arg("build")
            .args(&args)
            .current_dir(dir.0.join(folder))
            .env("HEX_RUNTIME_DIR", dir.0.join("runtimes"));
        if let Some(path) = path {
            command.env("PATH", path);
        }
        let output = command.output().unwrap();
        transcript.push_str(&format!(
            "$ hex build {}\n{}[status {}]\n\n",
            args.join(" "),
            text(&output.stderr),
            output.status.code().unwrap_or(-1)
        ));
    }
    assert_eq!(
        std::fs::read_to_string(dir.0.join("page.js")).unwrap(),
        "document.title = \"mine\";\n"
    );
    insta::assert_snapshot!(transcript);
}

const WORKSPACE: &str = "[workspace]\nmembers = [\"pages\", \"server\", \"app\"]\n";

/// A workspace whose server names the program `app` in `[browser]`, and
/// prints what both know (D396).
fn write_workspace(dir: &TempDir) {
    let package = |name: &str, rest: &str| {
        let toml =
            format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n{rest}");
        dir.write(&format!("{name}/hex.toml"), &toml);
    };
    let pages = "\n[dependencies]\npages = { workspace = true }\n";
    dir.write("hex.toml", WORKSPACE);
    package("pages", "");
    package("app", pages);
    package(
        "server",
        &format!("{pages}\n[browser]\napp = \"public/js\"\n"),
    );
    dir.write("pages/src/greet.hex", "pub let text = \"hello\"\n");
    dir.write("app/src/main.hex", &says("Pages.Greet.text"));
    dir.write(
        "server/src/main.hex",
        &says("`server: ${Pages.Greet.text}`"),
    );
}

fn says(what: &str) -> String {
    format!(
        "pub let main = (_args: array<string>): result<unit, Error.t> => {{\n  \
         Console.log({what})\n  Ok()\n}}\n"
    )
}

#[test]
fn a_server_is_built_with_its_program_for_the_browser() {
    let Some(runtimes) = runtimes() else { return };
    native_runtime();
    let dir = TempDir::new("workspace");
    write_workspace(&dir);
    let server = TempDir(dir.0.join("server"));
    let build = |at: &TempDir, args: &[&str]| {
        let built = hex(at, runtimes, args);
        (built.status.success(), text(&built.stderr))
    };
    let worked = (true, String::new());
    let public = || {
        let mut names: Vec<String> = std::fs::read_dir(server.0.join("public/js"))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    };
    let hello = (true, "hello\n".to_string(), String::new());

    // All of the workspace: `app` is no program of this machine.
    assert_eq!(build(&dir, &[]), worked);
    let all = ["app.js", "app.js.br", "app.wasm", "app.wasm.br"];
    assert_eq!(public(), all);
    let file = |name: &str| std::fs::read(server.0.join("public/js").join(name)).unwrap();
    // What a browser that takes brotli gets is the same program (D413).
    let opens = || {
        for name in ["app.js", "app.wasm"] {
            let mut out = Vec::new();
            let small = file(&format!("{name}.br"));
            brotli::BrotliDecompress(&mut &small[..], &mut out).unwrap();
            assert!(out == file(name), "{name}.br is of another");
        }
    };
    opens();
    assert_eq!(
        start(&server, "public/js/app.js", "application/wasm"),
        hello
    );
    let ran = Command::new(server.0.join("server")).output().unwrap();
    assert_eq!(text(&ran.stdout), "server: hello\n");
    let left: Vec<_> = (std::fs::read_dir(dir.0.join("app")).unwrap())
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(left.len(), 2, "{left:?}");

    // The same files are not written again.
    let wasm = server.0.join("public/js/app.wasm");
    let changed = || std::fs::metadata(&wasm).unwrap().modified().unwrap();
    let before = changed();
    assert_eq!(build(&dir, &["-p", "server"]), worked);
    assert_eq!(changed(), before);

    // From its own folder, and with the program inside the server.
    dir.write("pages/src/greet.hex", "pub let text = \"hello again\"\n");
    dir.write(
        "server/src/main.hex",
        &says("Fs.embedBytes(\"public/js/app.wasm\")->Bytes.length"),
    );
    assert_eq!(build(&server, &[]), worked);
    let (_, said, _) = start(&server, "public/js/app.js", "application/wasm");
    assert_eq!(said, "hello again\n");
    opens();
    let ran = Command::new(server.0.join("server")).output().unwrap();
    let size = std::fs::metadata(&wasm).unwrap().len();
    assert_eq!(text(&ran.stdout), format!("{size}\n"));

    // An error of the program names its file, and no server is built.
    std::fs::remove_file(server.0.join("server")).unwrap();
    dir.write("app/src/main.hex", &says("1 + true"));
    let (built, errors) = build(&server, &[]);
    assert!(!built && errors.contains("app/src/main.hex:2:"), "{errors}");
    assert!(!server.0.join("server").exists());
    dir.write("app/src/main.hex", &says("1"));

    // A file that someone wrote is kept.
    server.write("public/js/app.js", "let mine = 1;\n");
    let (built, errors) = build(&server, &[]);
    assert!(
        !built && errors.contains("public/js/app.js`: a file that `hex build` did not write"),
        "{errors}"
    );
    let kept = std::fs::read_to_string(server.0.join("public/js/app.js")).unwrap();
    assert_eq!(kept, "let mine = 1;\n");
}

#[test]
fn a_program_for_the_browser_is_another_member() {
    let dir = TempDir::new("members");
    let error = |browser: &str| {
        write_workspace(&dir);
        let path = dir.0.join("server/hex.toml");
        let toml = std::fs::read_to_string(&path).unwrap();
        dir.write("server/hex.toml", &toml.replace("app = ", browser));
        let built = hex(&dir, Path::new("none"), &["-p", "server"]);
        assert!(!built.status.success());
        text(&built.stderr)
    };
    let mut errors = String::new();
    for browser in ["ap = ", "shop = ", "server = "] {
        errors.push_str(&format!("# {browser}\n{}\n", error(browser)));
    }
    write_workspace(&dir);
    dir.write("hex.toml", "[workspace]\nmembers = [\"pages\"]\n");
    let toml = "[package]\nname = \"server\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n\n\
                [browser]\napp = \"public\"\n";
    dir.write("server/hex.toml", toml);
    let alone = hex(&TempDir(dir.0.join("server")), Path::new("none"), &[]);
    errors.push_str(&format!("# alone\n{}", text(&alone.stderr)));
    let whole = dir.0.canonicalize().unwrap();
    let errors = errors.replace(&whole.display().to_string(), "<dir>");
    insta::assert_snapshot!(errors);
}

/// Kills `hex dev` when the test ends, even when it fails.
struct Running(std::process::Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn hex_dev_builds_the_program_for_the_browser_again() {
    use std::io::{BufRead, BufReader};
    use std::time::Duration;
    let Some(runtimes) = runtimes() else { return };
    native_runtime();
    let dir = TempDir::new("dev");
    write_workspace(&dir);
    // It holds the program too: what a build writes is no change by itself.
    let server = |text: &str| {
        let size = "Fs.embedBytes(\"public/js/app.wasm\")->Bytes.length > 0";
        dir.write(
            "server/src/main.hex",
            &says(&format!("`{text} ${{{size}}}`")),
        );
    };
    server("one");
    let mut child = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("dev")
        .current_dir(dir.0.join("server"))
        .env("HEX_RUNTIME_DIR", runtimes)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("hex runs");
    let (send, lines) = std::sync::mpsc::channel();
    let errors = BufReader::new(child.stderr.take().unwrap());
    std::thread::spawn(move || {
        for line in errors.lines().map_while(Result::ok) {
            let _ = send.send(line);
        }
    });
    let _running = Running(child);
    // What it says until `text`, and whether it built for the browser.
    let until = |text: &str| {
        let mut said = Vec::new();
        loop {
            match lines.recv_timeout(Duration::from_secs(60)) {
                Ok(line) => said.push(line),
                Err(_) => panic!("no line with {text:?} in time; saw {said:#?}"),
            }
            if said.last().unwrap().contains(text) {
                return said
                    .iter()
                    .any(|line| line.contains("built `app` for the browser"));
            }
        }
    };
    let page = TempDir(dir.0.join("server/public/js"));
    let said = || start(&page, "app.js", "application/wasm").1;
    let quiet = || {
        let more = lines.recv_timeout(Duration::from_millis(1200));
        assert!(more.is_err(), "built again: {more:?}");
    };

    assert!(until("exited with status 0"));
    assert_eq!(said(), "hello\n");
    quiet();
    // Its own time goes to no copies in brotli.
    assert!(!page.0.join("app.wasm.br").exists());
    // What both use.
    dir.write("pages/src/greet.hex", "pub let text = \"hello again\"\n");
    assert!(until("exited with status 0"));
    assert_eq!(said(), "hello again\n");
    quiet();
    // Only the server's: the other is not built again.
    server("one more");
    assert!(!until("exited with status 0"));
    // An error is shown, and the next save repairs it.
    dir.write("app/src/main.hex", &says("1 + true"));
    assert!(!until("the build failed; waiting for a change"));
    dir.write("app/src/main.hex", &says("\"repaired\""));
    assert!(until("exited with status 0"));
    assert_eq!(said(), "repaired\n");
}
