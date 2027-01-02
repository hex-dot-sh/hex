//! `hex api openapi` (T427, D330, D347): the document of the package in
//! `tests/openapi`, checked against `tests/openapi/openapi.json` and
//! against the official OpenAPI 3.1 schema in `tests/testdata/openapi-3.1`,
//! and what the command says when a package has no contract or several.
//! `hex api ts` (T428): its client, checked against
//! `tests/openapi/client.ts` and with `tsc --noEmit` where `tsc` is.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::Once;

use serde_json::Value;

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> TempDir {
        let path = std::env::temp_dir().join(format!("hex-api-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        TempDir(path.canonicalize().unwrap())
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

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

fn tests_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests")
}

fn hex(args: &[&str], dir: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_hex"))
        .args(args)
        .current_dir(dir)
        .env("HEX_CACHE", dir.join(".cache"))
        .output()
        .expect("hex runs")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Copies the files of `from` into `to`, folders too.
fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        let target = to.join(entry.file_name());
        if path.is_dir() {
            copy_tree(&path, &target);
        } else {
            std::fs::copy(&path, &target).unwrap();
        }
    }
}

fn write(path: &Path, text: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, text).unwrap();
}

/// The validator of OpenAPI 3.1 documents whose schemas are in the
/// OpenAPI dialect of JSON Schema: `schema-base`, with the documents it
/// refers to given to it, so that nothing is fetched.
fn openapi_validator() -> jsonschema::Validator {
    let dir = tests_dir().join("testdata/openapi-3.1");
    let read = |name: &str| -> Value {
        serde_json::from_str(&std::fs::read_to_string(dir.join(name)).unwrap()).unwrap()
    };
    let mut builder = jsonschema::Registry::new();
    for (uri, file) in [
        (
            "https://spec.openapis.org/oas/3.1/schema/2022-10-07",
            "schema.json",
        ),
        (
            "https://spec.openapis.org/oas/3.1/dialect/base",
            "dialect.json",
        ),
        ("https://spec.openapis.org/oas/3.1/meta/base", "meta.json"),
    ] {
        builder = builder
            .add(uri, jsonschema::Resource::from_contents(read(file)))
            .unwrap();
    }
    // The registry lives as long as the test: leaked, as the validator
    // borrows it.
    let registry = Box::leak(Box::new(builder.prepare().unwrap()));
    jsonschema::options()
        .with_registry(registry)
        .build(&read("schema-base.json"))
        .unwrap()
}

fn problems(validator: &jsonschema::Validator, document: &Value) -> Vec<String> {
    validator
        .iter_errors(document)
        .map(|e| format!("{} at {}", e, e.instance_path()))
        .collect()
}

#[test]
fn the_document_of_a_contract_is_openapi() {
    runtime();
    let temp = TempDir::new("document");
    let dir = temp.path().join("todo");
    copy_tree(&tests_dir().join("openapi"), &dir);
    let _ = std::fs::remove_file(dir.join("openapi.json"));

    let out = hex(&["api", "openapi"], &dir);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let expected = std::fs::read_to_string(tests_dir().join("openapi/openapi.json")).unwrap();
    assert_eq!(
        text(&out.stdout),
        expected,
        "the document changed: if that is right, write it again with \
         `hex api openapi -o openapi.json` in crates/hex-cli/tests/openapi"
    );

    // `-o` writes the same.
    let out = hex(&["api", "openapi", "-o", "written.json"], &dir);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(
        std::fs::read_to_string(dir.join("written.json")).unwrap(),
        expected
    );

    // It is a valid OpenAPI 3.1 document, and the check would see one that
    // is not.
    let validator = openapi_validator();
    let document: Value = serde_json::from_str(&expected).unwrap();
    assert_eq!(problems(&validator, &document), Vec::<String>::new());
    let mut broken = document.clone();
    broken["paths"]["/todos"]["post"]["responses"]["200"]
        .as_object_mut()
        .unwrap()
        .remove("description");
    broken["components"]["schemas"]["create"]["properties"]["title"]["minLength"] =
        Value::String("one".into());
    assert_eq!(problems(&validator, &broken).len(), 2, "{broken}");

    // The package's own test: `Test.golden` of what
    // `Http.Contract.openapi` writes.
    let out = hex(&["test"], &dir);
    assert!(
        out.status.success(),
        "{}{}",
        text(&out.stdout),
        text(&out.stderr)
    );
}

const PACKAGE: &str = "[package]\nname = \"p\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n";

const TYPES: &str = "@deriving(Json, Http.Schema)\npub type user = {id: int}\n\n\
     @deriving(Http.Route)\npub type t = | @Http.Route.get(\"/users/:id\") User({id: int})\n";

#[test]
fn the_command_says_which_contract_to_choose() {
    runtime();
    let temp = TempDir::new("choose");
    let dir = temp.path();
    write(&dir.join("hex.toml"), PACKAGE);
    write(
        &dir.join("src/main.hex"),
        "pub let main = (_args: array<string>): result<unit, Error.t> => Ok()\n",
    );
    write(&dir.join("src/routes.hex"), TYPES);

    // No contract.
    let out = hex(&["api", "openapi"], dir);
    assert_eq!(out.status.code(), Some(1));
    insta::assert_snapshot!(text(&out.stderr), @"hex api: `p` has no contract: no type it uses has `@deriving(Http.Contract)`");

    // Two: one is chosen by its module.
    let contract =
        "@deriving(Http.Contract)\n@routes(Routes.t)\npub type t = {user: Routes.user}\n";
    write(&dir.join("src/public.hex"), contract);
    write(&dir.join("src/admin.hex"), contract);
    let out = hex(&["api", "openapi"], dir);
    assert_eq!(out.status.code(), Some(2));
    insta::assert_snapshot!(text(&out.stderr), @r"
    hex api: `p` has 2 contracts, in `Admin`, `Public`: choose one with `--contract <Module>`
    usage: hex api openapi|ts [-p <member>] [-o <file>] [--contract <Module>]
    run `hex api --help` for more
    ");
    let out = hex(&["api", "openapi", "--contract", "Nope"], dir);
    assert_eq!(out.status.code(), Some(2));
    insta::assert_snapshot!(text(&out.stderr), @r"
    hex api: no contract in a module `Nope`; the contracts are in `Admin`, `Public`
    usage: hex api openapi|ts [-p <member>] [-o <file>] [--contract <Module>]
    run `hex api --help` for more
    ");
    let out = hex(&["api", "openapi", "--contract", "Admin"], dir);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let document: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(document["info"]["title"], "p");
    assert_eq!(
        document["paths"]["/users/{id}"]["get"]["operationId"],
        "user"
    );
    assert_eq!(
        document["components"]["schemas"]["user"]["required"],
        serde_json::json!(["id"])
    );
}

/// `tsc`: on the PATH, or the one of the VS Code extension
/// (`editors/vscode`, after `npm install` there), if it runs: the second is
/// a script for `node`, which a machine (such as the Linux check's
/// container, which sees the folder) may not have.
fn tsc() -> Option<PathBuf> {
    let runs = |tsc: &Path| {
        let out = Command::new(tsc).arg("--version").output();
        out.is_ok_and(|out| out.status.success())
    };
    let local = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../editors/vscode/node_modules/.bin/tsc")
        .canonicalize()
        .ok();
    std::iter::once(PathBuf::from("tsc"))
        .chain(local)
        .find(|tsc| runs(tsc))
}

/// What `tsc` says of the TypeScript files `files` in `dir`, as strict as
/// it can be; `None` when it finds nothing wrong.
fn typescript_problems(tsc: &Path, dir: &Path, files: &[&str]) -> Option<String> {
    let out = Command::new(tsc)
        .args([
            "--noEmit",
            "--strict",
            "--noUnusedLocals",
            "--noUnusedParameters",
            "--exactOptionalPropertyTypes",
            "--target",
            "es2020",
            "--lib",
            "es2020,dom",
        ])
        .args(files)
        .current_dir(dir)
        .output()
        .expect("tsc runs");
    (!out.status.success()).then(|| format!("{}{}", text(&out.stdout), text(&out.stderr)))
}

#[test]
fn the_client_of_a_contract_is_typescript() {
    runtime();
    let temp = TempDir::new("client");
    let dir = temp.path().join("todo");
    copy_tree(&tests_dir().join("openapi"), &dir);
    let _ = std::fs::remove_file(dir.join("client.ts"));

    let out = hex(&["api", "ts"], &dir);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let expected = std::fs::read_to_string(tests_dir().join("openapi/client.ts")).unwrap();
    assert_eq!(
        text(&out.stdout),
        expected,
        "the client changed: if that is right, write it again with \
         `hex api ts -o client.ts` in crates/hex-cli/tests/openapi"
    );
    let out = hex(&["api", "ts", "-o", "client.ts"], &dir);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(
        std::fs::read_to_string(dir.join("client.ts")).unwrap(),
        expected
    );

    // A program that uses it: each function takes the route's parameters,
    // then its body, and a `result` answer comes back inside `ok: true`.
    write(
        &dir.join("use.ts"),
        "import { createClient, type Result, type Rejected, type Todo } from \"./client\";\n\
         export async function use(): Promise<string> {\n\
         \x20 const api = createClient(\"http://localhost:8080/\");\n\
         \x20 const user = await api.user({ id: 3 });\n\
         \x20 await api.todos();\n\
         \x20 await api.todos({ q: \"milk\" });\n\
         \x20 await api.rename({ id: 3 }, { title: \"Eggs\", priority: 1, list: \"home\" });\n\
         \x20 const added = await api.addTodo({ title: \"\", priority: 0, list: \"work\" });\n\
         \x20 if (!added.ok) return added.error.kind;\n\
         \x20 const answer: Result<Todo, Rejected> = added.value;\n\
         \x20 if (!answer.ok) return typeof answer.error === \"string\" ? answer.error : answer.error.tag;\n\
         \x20 return user.ok ? user.value.display_name : answer.value.title;\n\
         }\n",
    );
    // The same with a mistake: a body without its `list`.
    write(
        &dir.join("wrong.ts"),
        "import { createClient } from \"./client\";\n\
         export const added = createClient(\"http://localhost\").addTodo({ title: \"\", priority: 0 });\n",
    );

    let Some(tsc) = tsc() else {
        eprintln!(
            "skipped: no `tsc`, on the PATH or in editors/vscode/node_modules, \
             to check the client with"
        );
        return;
    };
    assert_eq!(
        typescript_problems(&tsc, &dir, &["client.ts", "use.ts"]),
        None
    );
    let problems = typescript_problems(&tsc, &dir, &["client.ts", "wrong.ts"]);
    assert!(
        problems.as_deref().is_some_and(|p| p.contains("list")),
        "{problems:?}"
    );
}

#[test]
fn every_schema_has_its_typescript_type() {
    runtime();
    let temp = TempDir::new("shapes");
    let dir = temp.path();
    write(&dir.join("hex.toml"), PACKAGE);
    write(
        &dir.join("src/main.hex"),
        "pub let main = (_args: array<string>): result<unit, Error.t> => Ok()\n",
    );
    write(
        &dir.join("src/shapes.hex"),
        "@deriving(Json, Http.Schema)\n\
         pub type kind = Circle(float) | Pair(int, string) | Box({w: int, h: int}) | Empty\n\n\
         @deriving(Json, Validate, Http.Schema)\n\
         pub type t = {\n\
         \x20 maybe: option<int>,\n\
         \x20 counts: Map.t<string, int>,\n\
         \x20 raw: Json.t,\n\
         \x20 kinds: array<kind>,\n\
         \x20 nested: array<option<kind>>,\n\
         \x20 @Json.key(\"two words\") twoWords: bool,\n\
         \x20 big: i128,\n\
         \x20 @Validate.oneOf([1, 2]) small: int,\n\
         }\n\n\
         @deriving(Http.Route)\n\
         pub type route = | @Http.Route.get(\"/shapes/:name\") Get({name: string, at?: float})\n\
         \x20 | @Http.Route.post(\"/shapes\") Put\n\n\
         @deriving(Http.Contract)\n\
         @routes(route)\n\
         pub type api = {get: t, put: option<t> => result<array<t>, kind>}\n",
    );
    let out = hex(&["api", "ts"], dir);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let client = text(&out.stdout);
    let types: String = client
        .split("/** The answer of a call")
        .next()
        .unwrap()
        .to_string();
    insta::assert_snapshot!(types);
    let calls: Vec<&str> = (client.lines())
        .filter(|line| {
            line.starts_with("  get(")
                || line.starts_with("  put(")
                || line.starts_with("      call<")
        })
        .collect();
    insta::assert_snapshot!(calls.join("\n"));
    if let Some(tsc) = tsc() {
        write(&dir.join("client.ts"), &client);
        assert_eq!(typescript_problems(&tsc, dir, &["client.ts"]), None);
    }
}

#[test]
fn a_client_has_only_what_its_routes_use() {
    // TypeScript may be told to refuse a function that nothing calls.
    runtime();
    let temp = TempDir::new("uses");
    let dir = temp.path();
    write(
        &dir.join("hex.toml"),
        "[package]\nname = \"uses\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n",
    );
    for (path, payload, uses) in [
        ("/all", "", [false, false]),
        ("/all/:name", "({name: string})", [true, false]),
        ("/all", "({q?: string})", [false, true]),
        ("/all/:name", "({name: string, q?: string})", [true, true]),
    ] {
        write(
            &dir.join("src/uses.hex"),
            &format!(
                "@deriving(Http.Route)\npub type route = | @Http.Route.get(\"{path}\") All{payload}\n\n\
                 @deriving(Http.Contract)\n@routes(route)\npub type api = {{all: array<string>}}\n"
            ),
        );
        let out = hex(&["api", "ts", "-o", "client.ts"], dir);
        assert!(out.status.success(), "{}", text(&out.stderr));
        let client = std::fs::read_to_string(dir.join("client.ts")).unwrap();
        let has = ["function segment(", "function query("].map(|f| client.contains(f));
        assert_eq!(has, uses, "{client}");
        if let Some(tsc) = tsc() {
            assert_eq!(typescript_problems(&tsc, dir, &["client.ts"]), None);
        }
    }
}

#[test]
fn a_body_after_parameters_that_may_be_left_out() {
    // `add(params?: {...}, body: string)` is no TypeScript: an argument with
    // one after it has no `?`. The schema of `name` had `minLength` twice,
    // and a bound of an `i128` or of a number in a string was a text.
    runtime();
    let temp = TempDir::new("optional");
    let dir = temp.path();
    write(&dir.join("hex.toml"), PACKAGE);
    write(
        &dir.join("src/main.hex"),
        "@deriving(Json, Validate, Http.Schema)\n\
         pub type user = {\n\
         \x20 @nonEmpty @minLength(3) name: string,\n\
         \x20 @minLength(0) @nonEmpty tags: array<string>,\n\
         \x20 @min(5i128) big: i128,\n\
         \x20 @min(1u8) small: u8,\n\
         \x20 @min(1) @oneOf([1, 2]) @Json.string id: int,\n\
         \x20 @min(\"b\") word: string,\n\
         }\n\n\
         @deriving(Http.Route)\npub type route = | @post(\"/users\") Add({draft?: string})\n\n\
         @deriving(Http.Contract)\n@routes(route)\npub type api = {add: user => int}\n\n\
         pub let main = (_args: array<string>): result<unit, Error.t> => Ok()\n",
    );
    let out = hex(&["api", "openapi"], dir);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let document = text(&out.stdout);
    let read: Value = serde_json::from_str(&document).unwrap();
    assert_eq!(problems(&openapi_validator(), &read), Vec::<String>::new());
    let schema = &document[document.find("\"user\": {").unwrap()..];
    insta::assert_snapshot!(schema, @r#"
"user": {
        "type": "object",
        "properties": {
          "name": {
            "type": "string",
            "minLength": 3
          },
          "tags": {
            "type": "array",
            "items": {
              "type": "string"
            },
            "minItems": 1
          },
          "big": {
            "type": "string",
            "pattern": "^-?[0-9]+$"
          },
          "small": {
            "type": "integer",
            "minimum": 1,
            "maximum": 255
          },
          "id": {
            "type": "string",
            "enum": [
              "1",
              "2"
            ]
          },
          "word": {
            "type": "string"
          }
        },
        "required": [
          "name",
          "tags",
          "big",
          "small",
          "id",
          "word"
        ]
      }
    }
  }
}
"#);

    let out = hex(&["api", "ts", "-o", "client.ts"], dir);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let client = std::fs::read_to_string(dir.join("client.ts")).unwrap();
    let signature = client.lines().find(|l| l.starts_with("  add(")).unwrap();
    insta::assert_snapshot!(signature, @"  add(params: { draft?: string } | undefined, body: User): Promise<Result<number, CallError>>;");
    write(
        &dir.join("use.ts"),
        "import { createClient, type User } from \"./client\";\n\
         export const use = (u: User) => {\n\
         \x20 const api = createClient(\"http://localhost\");\n\
         \x20 return [api.add(undefined, u), api.add({}, u), api.add({ draft: \"x\" }, u)];\n\
         };\n",
    );
    let Some(tsc) = tsc() else {
        eprintln!("skipped: no `tsc` to check the client with");
        return;
    };
    assert_eq!(
        typescript_problems(&tsc, dir, &["client.ts", "use.ts"]),
        None
    );
}
