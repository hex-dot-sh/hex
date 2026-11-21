//! Snapshot tests for modules (§9): nested modules, files loaded on
//! demand and named by the file alone, visibility, `opaque`, `open`,
//! `include` and cycles.

use hex_syntax::ast::{ItemKind, PatternKind};
use hex_syntax::{parse, SourceFile};
use hex_types::{check, resolve_program, MemoryLoader, Printer};

/// Checks `main.hex` with the other files next to it, then prints
/// `name: type` for each top-level binding of `main.hex` and every error.
fn program(main: &str, files: &[(&str, &str)]) -> String {
    let root = SourceFile::new("main.hex", main);
    let parsed = parse(&root);
    if let Some(d) = parsed.diagnostics.first() {
        panic!("parse error:\n{}", d.render(&root));
    }
    let mut loader = MemoryLoader::default();
    for (name, text) in files {
        loader.files.insert(name.to_string(), text.to_string());
    }
    let res = resolve_program(&root, &parsed.module, &mut loader);
    let checked = check(&parsed.module, &res);
    let type_name = |id| {
        let def = res.def(id);
        match res.file_modules.get(def.file as usize) {
            Some(module) if def.file != 0 && !module.is_empty() => format!("{module}.{}", def.name),
            _ => def.name.clone(),
        }
    };
    let mut out = String::new();
    let loaded: Vec<&str> = res.files.iter().map(|f| f.file.name()).collect();
    out.push_str(&format!("loaded: [{}]\n", loaded.join(", ")));
    for item in &parsed.module.items {
        let names = match &item.kind {
            ItemKind::Let(binding) => match &binding.pattern.kind {
                PatternKind::Var(name) => vec![name.clone()],
                _ => Vec::new(),
            },
            ItemKind::LetRec(bindings) => bindings.iter().map(|b| b.name.clone()).collect(),
            _ => Vec::new(),
        };
        for name in names {
            let id = res.bindings[&name.span];
            let ty = Printer::new(&type_name)
                .with_names(checked.var_names.clone())
                .print_scheme(&checked.def_types[&id]);
            out.push_str(&format!("{}: {ty}\n", name.text));
        }
    }
    let files: Vec<&SourceFile> = std::iter::once(&root)
        .chain(res.files.iter().map(|f| &f.file))
        .collect();
    for diagnostic in res.diagnostics.iter().chain(&checked.diagnostics) {
        out.push('\n');
        out.push_str(&diagnostic.render_files(&files));
    }
    out
}

const GEOMETRY: &str = "pub type point = {x: float, y: float}\n\
     pub opaque type id = int\n\
     pub let makeId = (n: int): id => n + 1\n\
     pub let next = (i: id): id => i + 1\n\
     pub let show = (i: id): string => `#${i}`\n\
     pub module Vec = {\n  pub let add = (a: point, b: point) => {x: a.x + b.x, y: a.y + b.y}\n  \
     let scale = (a: point, k: float) => {x: a.x * k, y: a.y * k}\n  \
     pub let double = (a: point) => scale(a, 2.0)\n}\n\
     let epsilon = 1e-9\n\
     pub let close = (a: float, b: float) => Vec.scale({x: a - b, y: 0.0}, 1.0).x < epsilon\n";

#[test]
fn modules_across_files() {
    insta::assert_snapshot!(program(
        "open Geometry\n\
         let p = Vec.add({x: 1.0, y: 0.0}, {x: 0.0, y: 2.0})\n\
         let q: Geometry.point = Geometry.Vec.double(p)\n\
         let i = Geometry.makeId(1)->Geometry.next\n\
         let label = Geometry.show(i)\n\
         let near = close(1.0, 1.0)\n\
         let first = Http.port\n\
         let total = Math.pi\n\
         let json = (User.toJson, User.fromJson, User.createFromJson)\n",
        &[
            ("geometry.hex", GEOMETRY),
            (
                "user.hex",
                "@deriving(json)\npub type t = {name: string}\n\
                 @deriving(json)\npub type create = {name: string}\n",
            ),
            // The folder is no part of the name.
            ("net/Http.hex", "pub let port = 8080\n"),
            ("unused.hex", "let broken: int = \"never read\"\n"),
        ],
    ));
}

#[test]
fn nested_modules_open_and_include() {
    insta::assert_snapshot!(program(
        "module Shapes = {\n  pub type shape = Circle(float) | Square(float)\n  \
         let pi = 3.14\n  \
         pub let area = (s: shape) => switch s {\n  | Circle(r) => pi * r * r\n  | Square(w) => w * w\n  }\n}\n\
         let a = Shapes.area(Shapes.Circle(1.0))\n\
         let hidden = Shapes.pi\n\
         let local = {\n  open Shapes\n  area(Square(2.0))\n}\n\
         module More = {\n  include Shapes\n  pub let perimeter = (s: shape) => switch s {\n  | Circle(r) => 2.0 * r\n  | Square(w) => 4.0 * w\n  }\n}\n\
         let b = More.area(More.Square(1.0)) + More.perimeter(Shapes.Circle(1.0))\n\
         let kind = (s: Shapes.shape) => switch s {\n| Shapes.Circle(_) => \"circle\"\n| Shapes.Square(_) => \"square\"\n}\n",
        &[],
    ));
}

#[test]
fn module_errors() {
    insta::assert_snapshot!(program(
        "let a = Geometry.epsilon\n\
         let b = Geometry.Vec.scale\n\
         let c = Geometry.Vec.ad\n\
         let d = Geomtry.close\n\
         let e = Shapes.area\n\
         let f: Geometry.id = 1\n\
         let g = Geometry.next(5)\n\
         let h = Store.Empty\n\
         let i = (s: Store.t) => s.count\n\
         let j = (b: Store.box) => switch b {\n| Store.Box(n) => n\n}\n\
         let k: Store.t = {count: 1}\n\
         let l = Net.Http.port\n\
         let m = Db.Sql.Pool.size\n\
         let n = {\n  open Store\n  count\n}\n\
         let o = count\n",
        &[
            ("geometry.hex", GEOMETRY),
            (
                "store.hex",
                "pub opaque type t = {count: int}\n\
                 pub opaque type box = Box(int) | Empty\n\
                 pub let count = 0\n\
                 pub let make = (): t => {count: 0}\n\
                 pub let size = (s: t) => s.count\n",
            ),
            ("net/http.hex", "pub let port = 8080\n"),
            ("db/sql/Pool.hex", "pub let size = 4\n"),
        ],
    ));
}

#[test]
fn opaque_types_inside_their_file() {
    insta::assert_snapshot!(program(
        "let n = Counter.make()->Counter.increment->Counter.value\n\
         let bad: int = Counter.make()\n",
        &[(
            "counter.hex",
            "pub opaque type t = int\n\
             pub let make = (): t => 0\n\
             pub let increment = (c: t): t => c + 1\n\
             pub let value = (c: t): int => c\n\
             let same: t = 41\n\
             let plain: int = same\n",
        )],
    ));
}

#[test]
fn cycles_between_files() {
    insta::assert_snapshot!(program(
        "let x = A.a\nlet y = Main.y\n",
        &[
            ("a.hex", "pub let a = B.b + 1\n"),
            ("b.hex", "pub let b = C.c + 1\n"),
            ("c.hex", "pub let c = A.a + 1\n"),
        ],
    ));
}

#[test]
fn two_files_using_each_other() {
    insta::assert_snapshot!(program(
        "let x = Ping.ping\n",
        &[
            ("ping.hex", "pub let ping = Pong.pong\n"),
            ("pong.hex", "pub let pong = Main.x\n"),
        ],
    ));
}

#[test]
fn test_files_are_not_modules() {
    // `http_client.hex` is `Http_client`: only the first letter is raised.
    insta::assert_snapshot!(program(
        "let x = ApiTest.run\nlet y = Http_client.get\nlet z = HttpClient.get\n",
        &[
            ("api.test.hex", "pub let run = 1\n"),
            ("http_client.hex", "pub let get = \"GET\"\n"),
        ],
    ));
}

#[test]
fn old_test_file_names_are_not_modules() {
    // `store_test.hex`, as test files were named, is neither the tests of
    // `Store` nor a module `Store_test`: naming it says how to rename it.
    insta::assert_snapshot!(program(
        "let a = Store_test.run\nlet b = Store.size\n",
        &[
            ("store.hex", "pub let size = 1\n"),
            ("checks/store_test.hex", "pub let run = 1\n"),
        ],
    ));
}

#[test]
fn test_modules_are_only_in_test_files() {
    // `Test`, `Bench` and `Fuzz` are named in test files only: not in the
    // program's file, nor in a module it uses, nor through `open`.
    insta::assert_snapshot!(program(
        "let a = () => Test.equal(1, 1)\n\
         let b = () => Bench.loop(() => ())\n\
         let c = Fuzz.register\n\
         module Check = {\n  open Test\n}\n\
         let d = Store.size\n",
        &[(
            "net/store.hex",
            "pub let size = 1\nlet check = () => Test.equal(size, 1)\n"
        )],
    ));
}

#[test]
fn a_module_of_the_package_named_test_is_its_own() {
    // The package's own module comes first, as for any other name, so
    // `Test.hex` is no module of the standard library.
    insta::assert_snapshot!(program(
        "let a = Test.mine\nlet b = Bench.mine\n",
        &[
            ("Test.hex", "pub let mine = 1\n"),
            ("tools/bench.hex", "pub let mine = \"b\"\n"),
        ],
    ));
}

/// Resolves and checks the modules `tested` with their test files, as
/// `hex test` does, and prints what it found and every error.
fn tests(files: &[(&str, &str)], tested: &[&str]) -> String {
    let mut loader = MemoryLoader::default();
    for (name, text) in files {
        loader.files.insert(name.to_string(), text.to_string());
    }
    let root = SourceFile::new("<tests>", "");
    let parsed = parse(&root);
    let modules: Vec<Vec<String>> = tested.iter().map(|m| vec![m.to_string()]).collect();
    let res = hex_types::resolve_tests(&root, &mut loader, &modules);
    let checked = check(&parsed.module, &res);
    let names = |ids: &[hex_types::DefId]| -> String {
        let names: Vec<&str> = ids.iter().map(|id| res.def(*id).name.as_str()).collect();
        names.join(", ")
    };
    let examples: Vec<hex_types::DefId> = res.examples.iter().map(|e| e.id).collect();
    let mut out = String::new();
    let loaded: Vec<&str> = res.files.iter().map(|f| f.file.name()).collect();
    out.push_str(&format!("loaded: [{}]\n", loaded.join(", ")));
    out.push_str(&format!("tests: [{}]\n", names(&res.tests)));
    out.push_str(&format!("examples: [{}]\n", names(&examples)));
    out.push_str(&format!("benchmarks: [{}]\n", names(&res.benches)));
    out.push_str(&format!("fuzz targets: [{}]\n", names(&res.fuzzes)));
    let files: Vec<&SourceFile> = std::iter::once(&root)
        .chain(res.files.iter().map(|f| &f.file))
        .collect();
    for diagnostic in res.diagnostics.iter().chain(&checked.diagnostics) {
        out.push('\n');
        out.push_str(&diagnostic.render_files(&files));
    }
    out
}

#[test]
fn a_test_file_is_named_after_its_module() {
    // `Store.test.hex` and `store.test.hex` both hold the tests of
    // `Store`, in whatever folder: the tests see the private `rows`, name
    // `Test`, `Bench` and `Fuzz`, and may name their module as `Store`.
    let store = "pub let size = 2\nlet rows = [1, 2]\n";
    let checks = "let testRows = () => Test.equal(Array.length(rows), Store.size)\n\
         let exampleSize = () => {\n  Console.log(size)\n  // Output:\n  // 2\n}\n\
         let benchRows = () => Bench.loop(() => Array.length(rows))\n\
         let fuzzSize = (n: int) => Test.equal(n + size, size + n)\n";
    insta::assert_snapshot!(
        "test_file_beside_its_module",
        tests(
            &[("store.hex", store), ("store.test.hex", checks)],
            &["Store"]
        )
    );
    insta::assert_snapshot!(
        "test_file_in_another_folder",
        tests(
            &[("db/store.hex", store), ("checks/Store.test.hex", checks)],
            &["Store"]
        )
    );
}

#[test]
fn test_modules_under_hex_test() {
    // Under `hex test` too, only the test file names `Test`: the module
    // it tests, and a module that one uses, are ordinary files.
    insta::assert_snapshot!(tests(
        &[
            (
                "store.hex",
                "pub let size = Rows.count\nlet check = () => Test.equal(size, 1)\n"
            ),
            (
                "rows.hex",
                "pub let count = 1\nlet time = () => Bench.loop(() => count)\n"
            ),
            (
                "store.test.hex",
                "let testSize = () => Test.equal(size, Rows.count)\n"
            ),
        ],
        &["Store"]
    ));
}

#[test]
fn a_module_is_named_by_its_file_alone() {
    // The first letter is raised and nothing else changes, in whatever
    // folder the file is; a folder named `testdata` is not read.
    insta::assert_snapshot!(program(
        "let a = Http.port\n\
         let b = HttpClient.get\n\
         let c = JsonRpc.version\n\
         let d = Deep.depth\n\
         let e = Fixture.rows\n",
        &[
            ("net/http.hex", "pub let port = 8080\n"),
            ("net/HttpClient.hex", "pub let get = \"GET\"\n"),
            ("jsonRpc.hex", "pub let version = \"2.0\"\n"),
            ("a/b/c/Deep.hex", "pub let depth = 3\n"),
            ("testdata/Fixture.hex", "pub let rows = 2\n"),
            ("store/testdata/Fixture.hex", "pub let rows = 3\n"),
        ],
    ));
}

#[test]
fn two_files_with_one_module_name() {
    // Used twice, reported once; `Http.hex` and `http.hex` are one name too.
    insta::assert_snapshot!(program(
        "let a = Users.count\nlet b = Users.count\nlet c = Http.port\n",
        &[
            ("admin/Users.hex", "pub let count = 1\n"),
            ("api/Users.hex", "pub let count = 2\n"),
            ("Http.hex", "pub let port = 80\n"),
            ("http.hex", "pub let port = 81\n"),
        ],
    ));
}

#[test]
fn a_folder_is_no_part_of_a_module_name() {
    // `Net` is a built-in module and `Db` is none; `http_client/` was
    // `HttpClient` when folders were part of the name.
    insta::assert_snapshot!(program(
        "let a = Net.Http.port\n\
         let b = Db.Pool.size\n\
         let c: Db.Pool.t = 1\n\
         let d = HttpClient.Retry.times\n\
         let e = Other.Pool.size\n",
        &[
            ("net/Http.hex", "pub let port = 8080\n"),
            ("db/Pool.hex", "pub type t = int\npub let size = 4\n"),
            ("http_client/Retry.hex", "pub let times = 3\n"),
        ],
    ));
}

#[test]
fn a_file_of_the_package_hides_the_stdlib() {
    // The package's own module comes first, with no error; a name that is
    // not in it says which file the module is, and what it hides.
    insta::assert_snapshot!(program(
        "let own = Array.pair(1)\n\
         let core = [1, 2]->Array.length\n\
         let near = Array.pairs(1)\n\
         let port = Http.port\n\
         let server = Http.serve\n\
         let other = Json.parse\n",
        &[
            ("array.hex", "pub let pair = (n: int) => (n, n)\n"),
            ("web/Http.hex", "pub let port = 8080\n"),
        ],
    ));
}

#[test]
fn a_moved_error_type_behind_a_module_of_the_package() {
    // `fsError` and its constructors are in the built-in `Fs`, which this
    // package's own `fs.hex` hides: the hint says how to reach it, and
    // offers no change to `Fs.NotFound`, which would be the package's.
    insta::assert_snapshot!(program(
        "let read = (path: string): result<string, fsError> => Error(NotFound(path))\n\
         let own = Fs.root\n",
        &[("fs.hex", "pub let root = \"/\"\n")],
    ));
}

#[test]
fn a_file_of_the_package_hides_a_module_of_test_files() {
    // `Test` has no path, so `[modules]` cannot give it another name: the
    // help says to rename the file.
    insta::assert_snapshot!(program(
        "let own = Test.size\nlet check = Test.equal(1, 1)\n",
        &[("Test.hex", "pub let size = 1\n")],
    ));
}

#[test]
fn closures_across_files() {
    insta::assert_snapshot!(program(
        "let sum = (xs: array<int>) => {\n  let mut total = 0\n  \
         xs->Lib.each(x => total = total + x)\n  \
         Lib.register(() => total = 0)\n  total\n}\n",
        &[(
            "lib.hex",
            "pub let each = (xs: array<int>, f: int => unit) => xs->Array.forEach(f)\n\
             let handlers = (f: () => unit) => [f]\n\
             pub let register = (f: () => unit) => {\n  let _ = handlers(f)\n  ()\n}\n",
        )],
    ));
}

#[test]
fn spreading_types_from_other_files() {
    insta::assert_snapshot!(program(
        "type admin = {...Users.user, perms: array<string>}\n\
         type secret = {...Users.token, note: string}\n\
         let ada: admin = {id: 1, name: \"Ada\", perms: []}\n",
        &[(
            "users.hex",
            "pub type user = {id: int, @json.key(\"full_name\") name: string}\n\
             pub opaque type token = {value: string}\n",
        )],
    ));
}

#[test]
fn impls_across_files() {
    // T99, §8: the `impl` in the type's file is accepted; one in a third
    // file is in neither module, and covers the type a second time.
    insta::assert_snapshot!(program(
        "impl Text.Describe for Shapes.point = {\n  let describe = p => \"again\"\n}\n\
         let shown = 1\n",
        &[
            (
                "text.hex",
                "pub trait Describe = {\n  let describe: self => string\n}\n",
            ),
            (
                "shapes.hex",
                "pub type point = {x: int}\n\
                 impl Text.Describe for point = {\n  let describe = p => `point ${p.x}`\n}\n",
            ),
        ],
    ));
}
