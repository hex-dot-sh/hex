//! Snapshot tests for modules (§9): nested modules, files loaded on
//! demand and named by the file alone, visibility, `opaque`, `open`,
//! `include` and cycles.

use hex_syntax::ast::{ItemKind, PatternKind};
use hex_syntax::{parse, SourceFile};
use hex_types::{check, resolve_program, DirLoader, Loader, MemoryLoader, Modules, Printer};

/// Checks `main.hex` with the other files next to it, then prints
/// `name: type` for each top-level binding of `main.hex` and every error.
fn program(main: &str, files: &[(&str, &str)]) -> String {
    let mut loader = MemoryLoader::default();
    for (name, text) in files {
        loader.files.insert(name.to_string(), text.to_string());
    }
    program_with("main.hex", main, &mut loader)
}

/// The same for the main file `name`, with the modules `loader` finds.
fn program_with(name: &str, main: &str, loader: &mut dyn Loader) -> String {
    let root = SourceFile::new(name, main);
    let parsed = parse(&root);
    if let Some(d) = parsed.diagnostics.first() {
        panic!("parse error:\n{}", d.render(&root));
    }
    let mut res = resolve_program(&root, &parsed.module, loader);
    let checked = check(&parsed.module, &mut res);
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
         let json = (u: User.t, c: User.create) => (Json.toJson(u), Json.toJson(c))\n",
        &[
            ("geometry.hex", GEOMETRY),
            (
                "user.hex",
                "@deriving(Json)\npub type t = {name: string}\n\
                 @deriving(Json)\npub type create = {name: string}\n",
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
fn formal_is_only_in_test_files() {
    // `Formal` (D267 (a)) is a module of test files, as `Test` is.
    insta::assert_snapshot!(program(
        "let a = Formal.problems\nlet b = Store.size\n",
        &[(
            "store.hex",
            "pub let size = 1\nlet check = () => Formal.verify(~init=0, ~actions=[1], \
             ~step=(n, _) => Ok(n))\n"
        )],
    ));
}

#[test]
fn page_test_is_only_in_test_files() {
    // `PageTest` (T421, D333 (a)) is a module of test files, as `Test` is.
    insta::assert_snapshot!(program(
        "let a = PageTest.path\nlet b = Store.size\n",
        &[(
            "store.hex",
            "pub let size = 1\nlet l = PageTest.Any(PageTest.Button)\n"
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
    let mut res = hex_types::resolve_tests(&root, &mut loader, &modules);
    let checked = check(&parsed.module, &mut res);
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
fn a_test_files_pub_items_are_for_test_files_alone() {
    // D267 (ad): `Routes.test.hex` names the `pub` value, type and
    // constructors of `App.test.hex` by its module's name, but not its
    // private `secret`. Ordinary files may not name them under `hex test`
    // either, as a build has no test files: `routes.hex` by the module's
    // name, and `app.hex`, read with its tests, without it.
    let app_tests = "pub type state = Idle | Busy\n\
         pub let actions = [Idle, Busy]\n\
         let secret = 3\n\
         let testActions = () => Test.equal(Array.length(actions), 2)\n";
    let route_tests = "let testGate = () => {\n\
         \x20 let first: App.state = App.Idle\n\
         \x20 Test.equal(Array.length(App.actions) + App.secret, 2)\n\
         }\n";
    let routes = "pub let count = Array.length(App.actions)\n\
         pub let idle = (s: App.state) => s == App.Idle\n";
    insta::assert_snapshot!(tests(
        &[
            ("app.hex", "pub let all = () => actions\n"),
            ("App.test.hex", app_tests),
            ("routes.hex", routes),
            ("Routes.test.hex", route_tests),
        ],
        &["App", "Routes"]
    ));
}

#[test]
fn a_test_file_sees_inside_its_modules_opaque_types() {
    // `Order.test.hex` reads the fields of `Order.t`, builds and updates
    // it, spreads it into a type, and builds and matches the constructors
    // of `Order.status`, as `Order.hex` may (D268). The tests of `Cart`,
    // and `Cart` itself, may not.
    let order = "pub opaque type status = Open | Paid(int)\n\
         pub opaque type t = {id: int, status: status}\n\
         pub let make = (id: int): t => {id, status: Open}\n";
    let order_tests = "type wide = {...Order.t, note: string}\n\
         let paid = (o: Order.t): bool => switch o.status {\n\
         | Paid(_) => true\n| Order.Open => false\n}\n\
         let testPay = () => {\n\
         \x20 let o: Order.t = {id: 1, status: Order.Paid(5)}\n\
         \x20 let p = {...Order.make(2), status: Paid(3)}\n\
         \x20 let {id, status: _} = p\n\
         \x20 let w: wide = {id: o.id, status: Open, note: \"\"}\n\
         \x20 Test.equal(paid(o) && paid(p) && id == 2 && w.id == 1, true)\n\
         }\n";
    let cart = "pub let total = (o: Order.t) => o.id\n\
         pub let fresh = (): Order.t => {id: 1, status: Order.Open}\n";
    let cart_tests = "type wide = {...Order.t, note: string}\n\
         let testCart = () => {\n\
         \x20 let o = Order.make(1)\n\
         \x20 let paid = switch o.status {\n  | Order.Paid(_) => true\n  | _ => false\n  }\n\
         \x20 let {id, status: _} = o\n\
         \x20 let q = {...o, id: 3}\n\
         \x20 Test.equal(paid || q == o || o.id == id, Cart.total(o) == 1)\n\
         }\n";
    insta::assert_snapshot!(tests(
        &[
            ("order.hex", order),
            ("Order.test.hex", order_tests),
            ("cart.hex", cart),
            ("Cart.test.hex", cart_tests),
        ],
        &["Order", "Cart"]
    ));
}

#[test]
fn a_test_file_as_main_file_sees_its_modules_items() {
    // The editor opens `Order.test.hex` as the main file: it sees the
    // items of `Order`, private ones too, with or without the module
    // name, and inside its `opaque` types, as under `hex test` (§9, D268).
    // `Cart.test.hex` does not see inside `Order`.
    let order = "pub opaque type t = {id: int}\n\
         pub let make = (id: int): t => {id: id}\n\
         let secret = 7\n";
    let mut loader = MemoryLoader::default();
    loader.files.insert("order.hex".into(), order.into());
    loader
        .files
        .insert("cart.hex".into(), "pub let n = 1\n".into());
    let text = "let testMake = () => Test.equal((make(1)).id + secret + Order.secret, 15)\n\
         let testBuilt = (o: Order.t) => (o.id, Order.make(2).id, n)\n";
    let shown = program_with("order.test.hex", text, &mut loader);
    assert!(shown.contains("testMake"), "{shown}");
    // `n` is Cart's, not Order's: the only error.
    assert_eq!(shown.matches("error").count(), 1, "{shown}");
    assert!(shown.contains("cannot find value `n`"), "{shown}");
    let text = "let testBuilt = (o: Order.t) => o.id\n";
    let shown = program_with("cart.test.hex", text, &mut loader);
    assert!(shown.contains("fields of `Order.t` are private"), "{shown}");
    assert!(shown.contains("error"), "{shown}");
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
fn a_module_named_like_a_built_in_trait() {
    // Every file sees the trait `Hash` by its name, so `Hash.hash` was the
    // trait's and `Hash.hex` was passed over without a word.
    let hash = "pub let hash = (s: string): int => String.length(s)\n";
    insta::assert_snapshot!(
        program(
            "let a = Hash.hash(\"four\")\n\
             let b = (s: string) => {\n  open Hash\n  hash(s)\n}\n\
             let c = (x: 'x): int where 'x: Hash => hash(x)\n",
            &[("util/hash.hex", hash)],
        ),
        @r#"
loaded: [core/prelude.hex]
a: _
b: string => int
c: 'x => int where 'x: Hash

error: `Hash` is both a built-in trait and a module
 --> main.hex:1:9
  |
1 | let a = Hash.hash("four")
  |         ^^^^ `util/hash.hex` has this name too
  |
  = help: rename the file: every file sees the trait by this name

error: `Hash` is both a built-in trait and a module
 --> main.hex:3:8
  |
3 |   open Hash
  |        ^^^^ `util/hash.hex` has this name too
  |
  = help: rename the file: every file sees the trait by this name
"#
    );
    // A module inside the file is nearer than the trait.
    assert_eq!(
        program(
            &format!(
                "module Hash = {{ {} }}\nlet a = Hash.hash(\"four\")\n",
                hash.trim_end()
            ),
            &[("Other.hex", hash)],
        ),
        "loaded: [core/prelude.hex, core/Char.hex, core/Option.hex, core/String.hex]\na: int\n"
    );
}

#[test]
fn a_file_of_the_package_hides_a_derive() {
    // A derive is named like a module (D151): the package's own `Json`
    // declares none, and the attributes named after it belong to it.
    insta::assert_snapshot!(program(
        "@deriving(Json)\ntype user = {@Json.key(\"n\") name: string}\n",
        &[("json.hex", "pub let parse = (s: string) => s\n")],
    ));
}

#[test]
fn a_table_of_type_t_names_itself() {
    // T239 (D179): the table of a `type t` is not named after its file,
    // which a rename would change under the database: without `@name` it
    // is an error whose help names the module, in snake case, or the
    // nested module.
    insta::assert_snapshot!(program(
        "let rows = OrderLines.t\nlet posts = Blog.Post.t\n",
        &[
            (
                "orderLines.hex",
                "@deriving(Query.Table)\npub type t = {@primary id: int}\n",
            ),
            (
                "blog.hex",
                "pub module Post = {\n  @deriving(Query.Table)\n  pub type t = {@primary id: int}\n}\n",
            ),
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
            "pub type user = {id: int, @Json.key(\"full_name\") name: string}\n\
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

/// A folder of files on disk, removed when the test ends.
struct Folder(std::path::PathBuf);

impl Folder {
    fn new(name: &str, files: &[(&str, &str)]) -> Folder {
        let dir = std::env::temp_dir().join(format!("hex-modules-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (file, text) in files {
            let path = dir.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        Folder(dir)
    }

    /// Checks `main.hex` of the folder as a file that is in no package,
    /// as `hex build main.hex` does, with the folder shown as `<dir>`.
    fn alone(&self, main: &str) -> String {
        let name = self.0.join("main.hex").display().to_string();
        let mut loader = DirLoader::beside(self.0.clone());
        program_with(&name, main, &mut loader).replace(&self.0.display().to_string(), "<dir>")
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_file_in_no_package_sees_only_the_files_beside_it() {
    // `hex build main.hex`, with no `hex.toml`: `Greet.hex` beside it is a
    // module, and a file in a folder below is not. The error says so for
    // one that is one or two folders below; further down, in a hidden
    // folder, in `target` or `node_modules`, and in another package, it
    // is not looked for.
    let folder = Folder::new(
        "beside",
        &[
            ("Greet.hex", "pub let hi = \"hi\"\n"),
            ("web/Page.hex", "pub let title = \"Home\"\n"),
            ("web/parts/Card.hex", "pub let size = 2\n"),
            ("a/b/c/Far.hex", "pub let away = 1\n"),
            (".cache/Secret.hex", "pub let key = 1\n"),
            ("target/Built.hex", "pub let n = 1\n"),
            ("node_modules/Dep.hex", "pub let n = 1\n"),
            ("tool/hex.toml", ""),
            ("tool/Tool.hex", "pub let name = \"tool\"\n"),
            ("web/Page.test.hex", ""),
            ("web/Notes.test.hex", ""),
        ],
    );
    insta::assert_snapshot!(folder.alone(
        "let a = Greet.hi\n\
         let b = Page.title\n\
         let c = Card.size\n\
         let d = Far.away\n\
         let e = Secret.key\n\
         let f = Built.n\n\
         let g = Dep.n\n\
         let h = Tool.name\n\
         let i = Notes.all\n",
    ));
}

#[test]
fn the_folders_below_a_file_in_no_package_are_not_read() {
    // What is below the file cannot break its build: a second `Greet`,
    // which in the `src/` of a package is an error, a file that does not
    // parse, and a module of the same name as a built-in one.
    let files = [
        ("Greet.hex", "pub let hi = \"hi\"\n"),
        ("old/Greet.hex", "pub let hi = 1\n"),
        ("old/Broken.hex", "pub let = (\n"),
        ("old/Http.hex", "pub let port = 1\n"),
        ("old/deep/Greet.hex", "let\n"),
    ];
    let folder = Folder::new("not-read", &files);
    let main = "let a: string = Greet.hi\nlet b = Http.get\n";
    let alone = folder.alone(main);
    assert!(alone.contains("<dir>/Greet.hex, "), "{alone}");
    assert!(alone.contains("hex/Http.hex"), "{alone}");
    assert!(
        !alone.contains("/old/") && !alone.contains("error"),
        "{alone}"
    );

    let beside = Modules::beside(&folder.0);
    assert_eq!(beside.names().collect::<Vec<_>>(), ["Greet"]);
    assert_eq!(beside.twice("Greet"), None);
    // The same folder as the `src/` of a package is read to the bottom.
    let package = Modules::read(&folder.0);
    assert_eq!(
        package.names().collect::<Vec<_>>(),
        ["Broken", "Greet", "Http"]
    );
    assert_eq!(package.twice("Greet"), Some(("Greet.hex", "old/Greet.hex")));
    let name = folder.0.join("main.hex").display().to_string();
    let mut loader = DirLoader::new(folder.0.clone());
    let in_package = program_with(&name, main, &mut loader);
    assert!(
        in_package.contains("are both the module `Greet`"),
        "{in_package}"
    );
}

#[test]
fn a_file_is_in_a_package_when_it_is_under_its_src() {
    // Only then are the folders below read: in whatever folder of `src/`
    // the file is, and not beside the `hex.toml` or in another folder of
    // the package.
    let folder = Folder::new(
        "package-src",
        &[
            ("app/hex.toml", ""),
            ("app/src/main.hex", ""),
            ("app/src/web/Page.hex", ""),
            ("app/tool.hex", ""),
            ("app/scripts/gen.hex", ""),
            ("app/src/inner/hex.toml", ""),
            ("app/src/inner/Lib.hex", ""),
            ("loose/x.hex", ""),
        ],
    );
    let src = |file: &str| hex_types::loader::package_src(&folder.0.join(file));
    let app = Some(folder.0.join("app/src"));
    assert_eq!(src("app/src/main.hex"), app);
    assert_eq!(src("app/src/web/Page.hex"), app);
    assert_eq!(src("app/tool.hex"), None);
    assert_eq!(src("app/scripts/gen.hex"), None);
    assert_eq!(src("app/src/inner/Lib.hex"), None);
    assert_eq!(src("loose/x.hex"), None);
}

#[test]
fn messages_name_a_derive_of_another_module_as_deriving_does() {
    // A missing derive written in Hex is named in messages as `@deriving`
    // names it from the file (`Resolution::derive_name`): by its module
    // when that module declares only it (`Codec`), by its trait when the
    // module declares more (`Two.A`), and in both cases the trait by its
    // path; the help names the type inside the field that lacks it.
    insta::assert_snapshot!(program(
        "type member = M1 | M2\n\
         @deriving(Codec)\ntype user = {who: member, all: array<member>}\n\
         @deriving(Two.A)\ntype both = {who: member}\n\
         type bare = {id: int}\n\
         let a = (b: bare): int => Two.A.a(b)\n\
         let e = (b: bare): string => Codec.Encode.encode(b)\n",
        &[
            (
                "codec.hex",
                "pub trait Encode = {\n  let encode: self => string\n}\n\
                 impl Encode for array<'a> where 'a: Encode = {\n  let encode = _ => \"\"\n}\n\
                 pub derive Encode for record where 'field: Encode = {\n  let encode = _ => \"\"\n}\n",
            ),
            (
                "two.hex",
                "pub trait A = {\n  let a: self => int\n}\npub trait B = {\n  let b: self => int\n}\n\
                 pub derive A for record where 'field: A = {\n  let a = _ => 1\n}\n\
                 pub derive B for record = {\n  let b = _ => 2\n}\n",
            ),
        ],
    ));
}

#[test]
fn derives_of_other_modules() {
    // T406 (D329 point 6, D151): a derive of another module is named by
    // its trait or by a module with one derive, and must be `pub` there;
    // a module with the derives of two traits is named by trait; and a
    // derive is written beside its trait.
    insta::assert_snapshot!(program(
        "@deriving(Codec.Encode, Slug)\ntype user = {id: int}\n\
         @deriving(Secret.Hide)\ntype login = {name: string}\n\
         @deriving(Two)\ntype both = {id: int}\n\
         derive Codec.Encode for record = {}\n",
        &[
            (
                "codec.hex",
                "pub trait Encode = {\n  let encode: self => string\n}\n\
                 pub derive Encode for record where 'field: Encode = {\n  let encode = _ => \"\"\n}\n",
            ),
            (
                "slug.hex",
                "pub trait Slugify = {\n  let slug: self => string\n}\n\
                 pub(package) derive Slugify for record = {\n  let slug = _ => \"\"\n}\n",
            ),
            (
                "secret.hex",
                "pub trait Hide = {\n  let hide: self => string\n}\n\
                 derive Hide for record = {\n  let hide = _ => \"***\"\n}\n",
            ),
            (
                "two.hex",
                "pub trait A = {\n  let a: self => int\n}\npub trait B = {\n  let b: self => int\n}\n\
                 pub derive A for record = {\n  let a = _ => 1\n}\n\
                 pub derive B for record = {\n  let b = _ => 2\n}\n",
            ),
        ],
    ));
}

#[test]
fn constructors_of_another_module_from_the_switched_type() {
    // DOC4 (D322 point 3, D331 (2) (i) (a), T430): a `switch` over a value
    // whose type is known finds that type's constructors without `open`
    // and without the module's name, in a pattern and in an expression
    // where the type is expected. With no expected type the name is still
    // not visible.
    insta::assert_snapshot!(program(
        r#"let title = (route: Routes.t) =>
  switch route {
  | Home => "home"
  | Post({id}) => `post ${id}`
  | About => "about"
  }
let home: Routes.t = Home
let link = Routes.href(Post({id: 3}))
let lost = About
"#,
        &[(
            "routes.hex",
            r#"pub type t = Home | Post({id: int}) | About
pub let href = (r: t) =>
  switch r {
  | Home => "/"
  | Post({id}) => `/posts/${id}`
  | About => "/about"
  }
"#,
        )],
    ));
}

#[test]
fn an_opened_constructor_beside_a_local_one() {
    // WEB7 (D322 point 3, D331 (2) (ii), T430): a name `open` brings is no
    // definition of the module, so the module may define its own `Small`.
    // With no expected type the module's own wins; where a selector is
    // expected, the selector's `Small` is taken.
    insta::assert_snapshot!(program(
        r#"open Html.Css.Selector
type size = Small | Large
let mine = Small
let tag: Html.Css.Selector.t = Small
let rule = Html.Css.rule(Small, {})
let both = (s: size) =>
  switch s {
  | Small => 1
  | Large => 2
  }
let picked = Form
"#,
        &[],
    ));
}

#[test]
fn an_item_that_is_included_and_opened_is_a_member() {
    // Attack round 21: `open` marked the definition, so what `include`
    // brought was no member either, and `B.limit` of a program that opens
    // `B` was another one of its own. The module's own definition wins over
    // both, and over a constructor of a later `open`.
    insta::assert_snapshot!(program(
        r#"module A = {
  pub type size = Small | Large
  pub let limit = 1
  pub let name = "A"
}
module Other = {
  pub type depth = Small | Deep
}
module B = {
  include A
  open A
  open Other
  pub let twice = limit * 2
  pub let small = Small
}
module C = {
  open A
  include A
  pub let limit = "C"
  open A
  pub let seen = limit
}
module D = {
  open A
  pub let twice = limit * 2
}
let limit = 1.5
let a = B.limit
let b = {
  open B
  (limit, name, Large)
}
let c = (C.limit, C.seen)
let d = {
  open D
  (limit, twice)
}
let none = D.name
"#,
        &[],
    ));
}

#[test]
fn a_type_or_a_trait_may_have_the_name_of_an_opened_one() {
    // Attack round 21: they were "defined twice", which a value and a
    // constructor are not. One that `include` brought is a definition of
    // the module.
    insta::assert_snapshot!(program(
        r#"module M = {
  pub trait Mark = {
    let mark: self => int
  }
  pub type t = int
}
module N = {
  open M
  pub let before: t = 1
  pub type t = string
  pub let after: t = "s"
  pub trait Mark = {
    let mark: self => string
  }
  impl Mark for int = {
    let mark = n => `${n}`
  }
}
let marked = N.Mark.mark(1)
let text: N.t = N.after
module P = {
  include M
  pub type t = string
  pub trait Mark = {
    let mark: self => string
  }
}
"#,
        &[],
    ));
}

/// A module with a record of the fields `zip` and `zap`, `declared` as
/// written, and a function that uses it.
fn with_zips(declared: &str) -> String {
    format!(
        "{declared} = {{zip: string, zap: string}}\n\
         pub let make = (): string => {{\n  let x: a = {{zip: \"1\", zap: \"2\"}}\n  x.zip\n}}\n"
    )
}

#[test]
fn a_record_is_never_a_private_type_of_another_file() {
    // D373: a literal, a pattern and a field do not choose a type that
    // cannot be written here; the message names it.
    let zips = with_zips("type a");
    let uses = "let used = Aa.make()\n\
         let literal = () => {zip: \"1\", zap: \"2\"}\n\
         let field = x => x.zap\n\
         let pattern = v => {\n  let {zip, zap: _} = v\n  zip\n}\n\
         let typo = () => {zipp: \"1\"}\n";
    insta::assert_snapshot!(program(uses, &[("Aa.hex", &zips)]));
}

#[test]
fn a_record_of_a_private_module_is_private() {
    // D373: `pub` in a module that is not `pub` cannot be written either.
    let inner = "module In = {\n  pub type a = {zip: string, zap: string}\n}\n\
         pub module Out = {\n  pub type b = {tip: string, tap: string}\n}\n\
         pub let one = 1\n";
    let uses = "let used = Aa.one\n\
         let hidden = () => {zip: \"1\", zap: \"2\"}\n\
         let seen = () => {tip: \"1\", tap: \"2\"}\n";
    insta::assert_snapshot!(program(uses, &[("Aa.hex", inner)]));
}

/// `main.hex` with `lines` in it, and its files; what was printed.
fn with_uses(lines: &[&str], files: &[(&str, &str)]) -> String {
    program(&(lines.join("\n") + "\n"), files)
}

const TALL: &str = "pub let tall = x => x.height\n\
     pub let make = () => {height: 1, width: 2}\n\
     pub let both = v => {\n  let {height, width} = v\n  height + width\n}\n";

#[test]
fn a_field_finds_its_type_whatever_the_order_of_the_files() {
    // D411: `Other` names no module, and the type is in a file read before
    // it, after it, or at the end.
    let point = "pub type t = {height: int, width: int}\npub let one = 1\n";
    let files = [("Other.hex", TALL), ("Point.hex", point)];
    let [tall, make, both, one] = [
        "let a = Other.tall",
        "let b = Other.make",
        "let c = Other.both",
        "let one = Point.one",
    ];
    for lines in [[one, tall, make, both], [tall, make, both, one]] {
        let shown = with_uses(&lines, &files);
        for line in ["a: Point.t => int", "b: () => Point.t", "c: Point.t => int"] {
            assert!(shown.contains(line), "{shown}");
        }
        assert!(!shown.contains("error"), "{shown}");
    }
}

#[test]
fn a_field_finds_the_nearest_type() {
    // D411: the file's own type, then one of a module it uses, directly or
    // through another, then one of any other file.
    let far = "pub type t = {height: int, width: int}\npub let one = 1\n";
    let deep = "pub type t = {height: int, width: int}\npub let two = 2\n";
    let used = "pub let two = Deep.two\n";
    let cases = [
        (format!("let two = Used.two\n{TALL}"), "Deep.t"),
        (
            format!("type t = {{height: int, width: int}}\nlet two = Used.two\n{TALL}")
                .replace("type t", "pub type t"),
            "Other.t",
        ),
    ];
    for (other, found) in &cases {
        let files = [
            ("Other.hex", other.as_str()),
            ("Used.hex", used),
            ("Deep.hex", deep),
            ("Far.hex", far),
        ];
        for lines in [
            [
                "let one = Far.one",
                "let a = Other.tall",
                "let b = Other.make",
            ],
            [
                "let a = Other.tall",
                "let b = Other.make",
                "let one = Far.one",
            ],
        ] {
            let shown = with_uses(&lines, &files);
            assert!(!shown.contains("error"), "{shown}");
            assert!(shown.contains(&format!("a: {found} => int")), "{shown}");
            assert!(shown.contains(&format!("b: () => {found}")), "{shown}");
        }
    }
}

#[test]
fn a_field_of_two_types_as_near_needs_an_annotation() {
    // D411: the same error in both orders. A type of a file that uses this
    // one, which no annotation here could name, is no candidate, nor is one
    // declared further down.
    let one = "pub type t = {height: int}\npub let one = 1\n";
    let two = "pub type t = {height: int}\npub let two = 2\n";
    let files = [
        ("Other.hex", "pub let tall = x => x.height\n"),
        ("One.hex", one),
        ("Two.hex", two),
    ];
    let [a, b, c] = ["let a = Other.tall", "let b = One.one", "let c = Two.two"];
    for lines in [[a, b, c], [c, b, a]] {
        let shown = with_uses(&lines, &files);
        assert!(
            shown.contains("cannot tell which type has this field `height`"),
            "{shown}"
        );
    }
    let user = "pub type person = {height: int}\nlet a = Other.tall\n";
    let shown = program(user, &files[..1]);
    assert!(shown.contains("no type has a field `height`"), "{shown}");
    let below = "let tall = x => x.height\ntype person = {height: int}\n";
    let shown = program(below, &[]);
    assert!(shown.contains("no type has a field `height`"), "{shown}");
}

#[test]
fn an_open_type_is_decided_by_its_uses() {
    // D411: no annotation is needed while the uses agree, in whatever file
    // they are; the error for one that does not shows the one that decided.
    let store = "pub let box = Shared.make([])\n";
    let push = |value: &str| {
        format!("pub let add = () => Shared.modify(Store.box, (mut xs) => {{ xs = Array.concat(xs, [{value}]) }})\n")
    };
    let (one, two, text) = (push("1"), push("2"), push("\"x\""));
    let main = "let a = Aa.add\nlet b = Bb.add\nlet box = Store.box\n";
    let shown = program(
        main,
        &[("Store.hex", store), ("Aa.hex", &one), ("Bb.hex", &two)],
    );
    assert!(!shown.contains("error"), "{shown}");
    assert!(shown.contains("box: Shared.t<array<int>>"), "{shown}");
    insta::assert_snapshot!(program(
        main,
        &[("Store.hex", store), ("Aa.hex", &one), ("Bb.hex", &text)]
    ));
    // In one file too; an error about something else does not name it.
    insta::assert_snapshot!(
        "an_open_type_is_decided_by_its_uses_in_one_file",
        program(
            "let last = Shared.make(None)\n\
             let set = () => Shared.modify(last, (mut v) => { v = Some(1) })\n\
             let wrong = () => Shared.modify(last, (mut v) => { v = Some(\"a\") })\n\
             let other = () => {\n  Shared.modify(last, (mut v) => { v = None })\n  let flag: bool = \"a\"\n  flag\n}\n",
            &[],
        )
    );
}

#[test]
fn a_record_of_this_file_comes_before_one_of_another() {
    // D373: whatever the other type is, `b` is chosen, in a literal, in a
    // pattern and for a field.
    let uses = "type b = {zip: string, zap: string}\n\
         let used = Aa.make()\n\
         let literal = () => {zip: \"1\", zap: \"2\"}\n\
         let spread = v => {...v, zip: \"3\"}\n\
         let field = x => x.zap\n\
         let pattern = v => {\n  let {zip, zap: _} = v\n  zip\n}\n";
    for declared in ["type a", "pub type a", "pub opaque type a"] {
        let zips = with_zips(declared);
        let shown = program(uses, &[("Aa.hex", &zips)]);
        assert!(!shown.contains("error"), "{declared}: {shown}");
        for line in [
            "literal: () => b",
            "field: b => string",
            "pattern: b => string",
        ] {
            assert!(shown.contains(line), "{declared}: {shown}");
        }
    }
}

#[test]
fn records_of_other_files_by_their_fields() {
    // D373: a `pub` type of another file is still found by its fields, two
    // of them are ambiguous, and an `opaque` one says that it is.
    let public = with_zips("pub type a");
    let opaque = with_zips("pub opaque type a");
    let uses = "let used = Aa.make()\n\
         let literal = () => {zip: \"1\", zap: \"2\"}\n\
         let field = x => x.zap\n";
    let both = format!("{uses}let other = Bb.make()\n");
    insta::assert_snapshot!([
        program(uses, &[("Aa.hex", &public)]),
        program(&both, &[("Aa.hex", &public), ("Bb.hex", &public)]),
        program(uses, &[("Aa.hex", &opaque)]),
    ]
    .join("\n---\n"));
}

#[test]
fn records_of_a_module_and_its_test_file() {
    // D373: the test file finds the private records of its module, and the
    // module is not made ambiguous by a record of its test file.
    let module = "type a = {zip: string, zap: string}\n\
         let make = () => {zip: \"1\", zap: \"2\"}\n\
         pub let zip = (): string => make().zip\n";
    let test = "let testZip = () => {\n  let mine = {zip: \"1\", zap: \"2\"}\n  Test.equal(mine == make(), true)\n}\n";
    let same = "type b = {zip: string, zap: string}\n\
         let testZip = () => {\n  let mine: b = {zip: \"1\", zap: \"2\"}\n  Test.equal(mine.zip, zip())\n}\n";
    for test in [test, same] {
        let shown = tests(&[("Aa.hex", module), ("Aa.test.hex", test)], &["Aa"]);
        assert!(!shown.contains("error"), "{shown}");
    }
}

#[test]
fn the_stdlib_sees_no_record_of_the_program() {
    // D373: `Jwt` has a private record `{kid, key}`; neither side finds the
    // other's.
    let store = "pub type e = {kid: string, key: string}\npub let one = 1\n";
    let uses = "let used = Store.one\n\
         let keys = Jwt.parseKeySet(\"{}\")\n\
         let mine = () => {kid: \"a\", key: \"b\"}\n";
    let shown = program(uses, &[("Store.hex", store)]);
    assert!(!shown.contains("error"), "{shown}");
    let alone = "let keys = Jwt.parseKeySet(\"{}\")\n\
         let mine = () => {kid: Some(\"a\"), key: \"b\"}\n";
    insta::assert_snapshot!(program(alone, &[]));
}

#[test]
fn an_opaque_type_found_in_another_file_has_what_it_names_has() {
    // Attack round 16: `kept` leaves the type of `v` open, and `main` finds
    // that it is a `Money.t`, where only its `impl`s count. The operators in
    // `Money` are those of what it names: `string` has no `+`, and a
    // function no `==`; those of `int` are there.
    let main = "let a = Money.twice(Money.make())\n\
                let b = Money.same(Money.hook(), Money.hook())\n\
                let c = Money.sum(Money.one())\n\
                let d = Money.sorted(Money.hook())\n";
    let nums = |to: &str| {
        format!(
            "impl Num for {to} = {{\n  let add = (x, _) => x\n  \
             let subtract = (x, _) => x\n  let multiply = (x, _) => x\n  \
             let divide = (x, _) => x\n  let remainder = (x, _) => x\n  \
             let negate = x => x\n}}\n"
        )
    };
    let money = format!(
        "pub opaque type t = string\n{}\
         pub let make = (): t => \"abc\"\n\
         let kept = Shared.make([])\n\
         pub let twice = v => {{\n  kept->Shared.update(_ => [v])\n  v + v\n}}\n\
         pub opaque type hook = int => int\n\
         impl Eq for hook = {{ let equal = (_, _) => true }}\n\
         impl Ord for hook = {{ let compare = (_, _) => 0 }}\n\
         pub let hook = (): hook => x => x\n\
         let hooks = Shared.make([])\n\
         pub let same = (a, b) => {{\n  hooks->Shared.update(_ => [a])\n  a == b\n}}\n\
         let others = Shared.make([])\n\
         pub let sorted = a => {{\n  others->Shared.update(_ => [a])\n  compare(a, a)\n}}\n\
         pub opaque type cents = int\n{}\
         pub let one = (): cents => 1\n\
         let sums = Shared.make([])\n\
         pub let sum = v => {{\n  sums->Shared.update(_ => [v])\n  v + v\n}}\n",
        nums("t"),
        nums("cents"),
    );
    insta::assert_snapshot!(program(main, &[("Money.hex", &money)]), @r#"
loaded: [core/prelude.hex, core/Shared.hex, Money.hex]
a: Money.t
b: bool
c: Money.cents
d: int

error: `string` does not implement `Num`
  --> Money.hex:14:3
   |
14 |   v + v
   |   ^ this is a `t`, as another file says
   |
   = help: in the file of an `opaque` type an operator on it is the one of the type it names; move this function to another file, or write the type here, as in `(v: t)`, to see what is missing

error: `int => int` does not implement `Eq`
  --> Money.hex:23:3
   |
23 |   a == b
   |   ^ this is a `hook`, as another file says
   |
   = help: in the file of an `opaque` type an operator on it is the one of the type it names; move this function to another file, or write the type here, as in `(v: hook)`, to see what is missing

error: `int => int` does not implement `Ord`
  --> Money.hex:28:3
   |
28 |   compare(a, a)
   |   ^^^^^^^ this is a `hook`, as another file says
   |
   = help: in the file of an `opaque` type an operator on it is the one of the type it names; move this function to another file, or write the type here, as in `(v: hook)`, to see what is missing
"#);
}
