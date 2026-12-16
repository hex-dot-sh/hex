//! `hex api openapi` (T427, D330, D347): the document of the package in
//! `tests/openapi`, checked against `tests/openapi/openapi.json` and
//! against the official OpenAPI 3.1 schema in `tests/testdata/openapi-3.1`,
//! and what the command says when a package has no contract or several.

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
    usage: hex api openapi [-p <member>] [-o <file>] [--contract <Module>]
    run `hex api --help` for more
    ");
    let out = hex(&["api", "openapi", "--contract", "Nope"], dir);
    assert_eq!(out.status.code(), Some(2));
    insta::assert_snapshot!(text(&out.stderr), @r"
    hex api: no contract in a module `Nope`; the contracts are in `Admin`, `Public`
    usage: hex api openapi [-p <member>] [-o <file>] [--contract <Module>]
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
