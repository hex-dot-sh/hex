//! `hex check`: what it finds, and that what it remembers changes nothing
//! of it.

use std::path::{Path, PathBuf};
use std::process::Command;

struct TempDir(PathBuf);

impl TempDir {
    /// A package `demo` of these files of `src/`.
    fn new(name: &str, files: &[(&str, &str)]) -> TempDir {
        let path = std::env::temp_dir().join(format!("hex-check-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(path.join("src")).unwrap();
        // The temporary directory may be a link (`/var` on macOS).
        let dir = TempDir(path.canonicalize().unwrap());
        let toml = "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n";
        std::fs::write(dir.0.join("hex.toml"), toml).unwrap();
        for (file, text) in files {
            dir.write(file, text);
        }
        dir
    }

    fn write(&self, file: &str, text: &str) {
        std::fs::write(self.0.join("src").join(file), text).unwrap();
    }

    /// Checks with what the last check remembered, and again with nothing:
    /// the same is said, which is returned with whether it passed.
    fn check(&self) -> (bool, String) {
        let remembered = hex(&["check"], &self.0);
        std::fs::remove_dir_all(self.0.join("target")).unwrap();
        let fresh = hex(&["check"], &self.0);
        assert_eq!(remembered, fresh);
        // And what this one remembered is as good.
        assert_eq!(hex(&["check"], &self.0), fresh);
        fresh
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn hex(args: &[&str], dir: &Path) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_hex"))
        .args(args)
        .current_dir(dir)
        .output()
        .expect("hex runs");
    assert!(out.stdout.is_empty());
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

const MAIN: &str = "pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(`${Shop.total([1, 2]) + 1}`)
  Ok()
}
";

const SHOP: &str = "pub let total = (prices: array<int>): int =>
  prices->Array.reduce(0, (sum, price) => sum + price)
";

#[test]
fn a_changed_body_is_checked_again() {
    let dir = TempDir::new("body", &[("main.hex", MAIN), ("Shop.hex", SHOP)]);
    assert_eq!(dir.check(), (true, String::new()));
    dir.write("Shop.hex", &SHOP.replace("sum + price", "sum + \"1\""));
    let (passed, said) = dir.check();
    assert!(!passed);
    assert!(said.contains("src/Shop.hex:2:"), "{said}");
    assert!(said.contains("expected `int`, found `string`"), "{said}");
    assert!(said.contains("hex: `demo` has 1 error\n"), "{said}");
    dir.write("Shop.hex", SHOP);
    assert_eq!(dir.check(), (true, String::new()));
}

#[test]
fn a_changed_type_checks_the_files_that_use_it() {
    let dir = TempDir::new("type", &[("main.hex", MAIN), ("Shop.hex", SHOP)]);
    assert!(dir.check().0);
    dir.write(
        "Shop.hex",
        "pub let total = (prices: array<string>): int => prices->Array.length\n",
    );
    let (passed, said) = dir.check();
    assert!(!passed);
    assert!(said.contains("src/main.hex:2:"), "{said}");
    // One whose result is not written has the type of its body.
    dir.write(
        "Shop.hex",
        "pub let total = (prices: array<int>) => prices->Array.length\n",
    );
    assert!(dir.check().0);
    dir.write(
        "Shop.hex",
        "pub let total = (prices: array<int>) => x => prices->Array.length + x\n",
    );
    assert!(!dir.check().0);
}

#[test]
fn a_function_that_starts_to_keep_its_closure_is_found_where_it_is_called() {
    let twice = "pub let twice = (f: () => unit): array<() => unit> => {
  f()
  []
}
";
    let main = "pub let main = (_args: array<string>): result<unit, Error.t> => {
  let mut count = 0
  let _ = Run.twice(() => count = count + 1)
  Console.log(`${count}`)
  Ok()
}
";
    let dir = TempDir::new("keeps", &[("main.hex", main), ("Run.hex", twice)]);
    assert_eq!(dir.check(), (true, String::new()));
    // The type is the same, and so is the file with the error.
    dir.write("Run.hex", &twice.replace("[]", "[f]"));
    let (passed, said) = dir.check();
    assert!(!passed);
    assert!(said.contains("src/main.hex:3:"), "{said}");
}

#[test]
fn a_warning_is_given_each_time() {
    let dir = TempDir::new(
        "warning",
        &[
            ("main.hex", MAIN),
            ("Shop.hex", SHOP),
            (
                "Shape.hex",
                "pub type t = Round | Flat | Tall

pub let flat = (shape: t): bool =>
  switch shape {
  | Flat => true
  | Flat => false
  | _ => false
  }
",
            ),
        ],
    );
    let (_, said) = dir.check();
    assert!(said.contains("src/Shape.hex:"), "{said}");
}

#[test]
fn a_library_and_a_module_nothing_uses_are_checked() {
    let dir = TempDir::new("library", &[("Shop.hex", SHOP)]);
    assert_eq!(dir.check(), (true, String::new()));
    dir.write("Left.hex", "pub let left = (): int => \"none\"\n");
    let (passed, said) = dir.check();
    assert!(!passed);
    assert!(said.contains("src/Left.hex:1:"), "{said}");
}

#[test]
fn a_constructor_found_by_its_type_is_still_found() {
    let shapes = "pub type t = Round | Flat\n";
    let uses = "pub let all = (): array<Shapes.t> => [Round, Flat]\n";
    let dir = TempDir::new("constructor", &[("Shapes.hex", shapes), ("Uses.hex", uses)]);
    assert_eq!(dir.check(), (true, String::new()));
    dir.write("Shapes.hex", "pub type t = Round | Square\n");
    let (passed, said) = dir.check();
    assert!(!passed);
    assert!(said.contains("src/Uses.hex:1:"), "{said}");
}

#[test]
fn a_query_is_read_with_its_types() {
    let users = "@deriving(Query.Table)
@name(\"users\")
pub type user = {@primary id: int, name: string}

pub let named = (db: Sql.t<'d>, name: string): result<option<user>, Sql.sqlError> =>
  db->Query.first(users->Query.filter(u => u.name == name))

pub let count = (names: array<string>): int => names->Array.length
";
    let dir = TempDir::new("query", &[("Users.hex", users)]);
    let (_, first) = dir.check();
    assert_eq!(first, "");
    dir.write("Other.hex", "pub let one = (): int => 1\n");
    let (_, second) = dir.check();
    assert_eq!(first, second);
}

#[test]
fn an_embedded_file_is_looked_for_each_time() {
    let dir = TempDir::new(
        "embed",
        &[(
            "Page.hex",
            "pub let page = (): string => Fs.embedText(\"page.txt\")\n",
        )],
    );
    let (passed, said) = dir.check();
    assert!(!passed);
    assert!(said.contains("page.txt"), "{said}");
    std::fs::write(dir.0.join("page.txt"), "hello").unwrap();
    assert_eq!(dir.check(), (true, String::new()));
    std::fs::remove_file(dir.0.join("page.txt")).unwrap();
    assert!(!dir.check().0);
}

#[test]
fn a_file_by_its_name() {
    let dir = TempDir::new("file", &[]);
    std::fs::write(
        dir.0.join("one.hex"),
        MAIN.replace("Shop.total([1, 2]) + 1", "1"),
    )
    .unwrap();
    assert_eq!(hex(&["check", "one.hex"], &dir.0), (true, String::new()));
    assert!(!dir.0.join("target").exists());
    std::fs::write(dir.0.join("two.hex"), "pub let two = 2\n").unwrap();
    let (passed, said) = hex(&["check", "two.hex"], &dir.0);
    assert!(!passed);
    assert!(said.contains("this program has no `main`"), "{said}");
}
