//! `hex api openapi` and `hex api ts`: the OpenAPI 3.1 document of a
//! route contract, and a TypeScript client of it (D330, D347, T427,
//! T428).
//!
//! The document is written in Hex, by `Http.Contract.openapi`. The
//! command checks the package, with every module of its `src/`, to find
//! its contracts (the types with `@deriving(Http.Contract)`, its own and
//! those of the packages it uses), builds the package with a `main` of
//! its own that prints the document of the one chosen, runs it, and
//! writes what it printed, indented, to standard output or to a file.
//! `ts` writes the client from that document instead (`typescript`).

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use hex_syntax::{parse, Diagnostic, SourceFile};
use hex_types::{check, manifest, resolve_tests_with, DirLoader, Modules, PackageLoader};

use crate::build;
use crate::cli::{self, FAILED};
use crate::package;
use crate::workspace::{self, Plan};

mod typescript;

const USAGE: &str = "hex api openapi|ts [-p <member>] [-o <file>] [--contract <Module>]";

pub const HELP: &str = "\
hex api - write the document or the client of a route contract

Usage: hex api openapi [-p <member>] [-o <file>] [--contract <Module>]
       hex api ts [-p <member>] [-o <file>] [--contract <Module>]

Writes the OpenAPI 3.1 document of the package's route contract, the type
with `@deriving(Http.Contract)`, as JSON: paths and parameters from its
routes, the `requestBody` and the answer with 200 from the contract, and
for an answer that is a `result`, its 422 with the schema of its error.
The schemas of the types, from `Http.Schema`, are in `components`, named
after their types; a type `t` is named after its module. A route without
a contract is not in the document. The title and version are the
package's.

The contract may be the package's own or one of a package it uses, as
the member `contract` of a workspace that `api` and `web` depend on.
The command builds the package with a `main` of its own that prints the
document, and runs it.

`ts` writes a TypeScript client from the same document: a type for each
schema of `components`, named after it in Pascal case (`Note.tag` is
`NoteTag`), and `createClient(baseUrl, fetch?)` with one function per
field of the contract, which takes the route's parameters, then its body,
and gives a `Result` with the answer or a `CallError`, as `Http.client`
does in Hex.

Options:
  -o <file>             Write the document to <file> rather than to
                        standard output
  --contract <Module>   The module of the contract, in a package that has
                        more than one
  -p <member>           The member of a workspace, from its root
";

pub fn run(args: &[String]) -> ExitCode {
    if cli::wants_help(args) {
        return cli::help(HELP);
    }
    match args.first().map(String::as_str) {
        Some("openapi") => write(Kind::OpenApi, &args[1..]),
        Some("ts") => write(Kind::TypeScript, &args[1..]),
        Some(other) => usage(&format!(
            "unknown subcommand `{other}`; it is `openapi` or `ts`"
        )),
        None => usage("name what to write: `openapi` or `ts`"),
    }
}

fn usage(message: &str) -> ExitCode {
    cli::usage_error("api", message, USAGE)
}

/// What the command writes.
#[derive(Clone, Copy)]
enum Kind {
    OpenApi,
    TypeScript,
}

/// What the command line asks for, once `-p` is taken out.
struct Wanted {
    kind: Kind,
    output: Option<PathBuf>,
    contract: Option<String>,
}

fn write(kind: Kind, args: &[String]) -> ExitCode {
    let plan = match workspace::plan("api", args, false) {
        Ok(plan) => plan,
        Err(status) => return status,
    };
    let (rest, folder) = match plan {
        Plan::Here { args, .. } => (args, None),
        Plan::Members { folders, args, .. } => {
            if folders.len() != 1 {
                return usage("a workspace has a document per member: name one with `-p <member>`");
            }
            (args, Some(folders[0].clone()))
        }
    };
    let mut wanted = Wanted {
        kind,
        output: None,
        contract: None,
    };
    let mut rest = rest.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "-o" | "--output" => match rest.next() {
                // From the folder the command was run in, not the member's.
                Some(file) => wanted.output = Some(absolute(Path::new(file))),
                None => return usage("`-o` needs a file name"),
            },
            "--contract" | "-contract" => match rest.next() {
                Some(module) => wanted.contract = Some(module.clone()),
                None => return usage("`--contract` needs the name of a module"),
            },
            _ => return usage(&format!("unknown argument `{arg}`")),
        }
    }
    match folder {
        None => here(&wanted),
        Some(folder) => workspace::each(&[folder], |_| here(&wanted)),
    }
}

fn absolute(path: &Path) -> PathBuf {
    if path.is_absolute() {
        return path.to_path_buf();
    }
    std::env::current_dir()
        .map(|dir| dir.join(path))
        .unwrap_or_else(|_| path.to_path_buf())
}

/// A contract of the package: the path that names its type from the
/// package (`Api.t`, `Contract.Api.t`), and its module (`Api`).
struct Found {
    path: String,
    module: String,
}

fn here(wanted: &Wanted) -> ExitCode {
    let pkg = match package::load_library(Path::new(".")) {
        Ok(Some(pkg)) => pkg,
        Ok(None) => return usage("run it in a directory with `hex.toml`"),
        Err(status) => return ExitCode::from(status),
    };
    let version = std::fs::read_to_string("hex.toml")
        .ok()
        .and_then(|text| manifest::parse(text.trim_start_matches('\u{feff}')).ok())
        .map(|parsed| parsed.version)
        .unwrap_or_default();
    // A contract may have types of the package's crate.
    if let Err(message) = crate::native::write_bindings(Path::new("."), &pkg.mounts.deps) {
        eprintln!("hex api: {message}");
        return ExitCode::from(FAILED);
    }
    let src = PathBuf::from("src");
    let found = match contracts(&src, &pkg.mounts) {
        Ok(found) => found,
        Err(status) => return ExitCode::from(status),
    };
    let name = pkg.name.as_str();
    let chosen = match choose(&found, wanted.contract.as_deref(), name) {
        Ok(chosen) => chosen,
        Err(status) => return status,
    };
    let text = format!(
        "pub let main = (_args: array<string>): result<unit, Error.t> => {{\n  \
         let witness: Type.t<{}> = Type.make()\n  \
         Console.log(Http.Contract.openapi(witness, ~title={}, ~version={}))\n  \
         Ok()\n}}\n",
        chosen.path,
        quoted(name),
        quoted(&version),
    );
    let temp = match cli::TempDir::new("hex-api") {
        Ok(temp) => temp,
        Err(e) => {
            eprintln!(
                "hex api: cannot create a temporary directory: {}",
                cli::io_text(&e)
            );
            return ExitCode::from(FAILED);
        }
    };
    let binary =
        match build::build_source(&src, "<openapi>.hex", text, temp.path(), name, &pkg.mounts) {
            Ok(binary) => binary,
            Err(status) => return ExitCode::from(status),
        };
    let ran = match Command::new(&binary).output() {
        Ok(ran) => ran,
        Err(e) => {
            eprintln!(
                "hex api: cannot run `{}`: {}",
                binary.display(),
                cli::io_text(&e)
            );
            return ExitCode::from(FAILED);
        }
    };
    if !ran.status.success() {
        eprint!("{}", String::from_utf8_lossy(&ran.stderr));
        eprintln!("hex api: the program that writes the document failed");
        return ExitCode::from(FAILED);
    }
    let printed = String::from_utf8_lossy(&ran.stdout);
    let document = match wanted.kind {
        Kind::OpenApi => indented(printed.trim()),
        Kind::TypeScript => match typescript::parse(printed.trim()) {
            Ok(json) => {
                let client = typescript::client(&json, &chosen.path, name, &version);
                client.trim_end().to_string()
            }
            Err(problem) => {
                eprintln!("hex api: the document does not read as JSON: {problem}");
                return ExitCode::from(FAILED);
            }
        },
    };
    match &wanted.output {
        None => {
            println!("{document}");
            ExitCode::SUCCESS
        }
        Some(file) => match std::fs::write(file, format!("{document}\n")) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!(
                    "hex api: cannot write `{}`: {}",
                    file.display(),
                    cli::io_text(&e)
                );
                ExitCode::from(FAILED)
            }
        },
    }
}

/// `text` as a Hex string literal.
fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '$' => out.push_str("\\$"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The contracts of the package whose modules are in `src`, by the path
/// of their type, in order.
fn contracts(src: &Path, mounts: &hex_types::loader::Mounts) -> Result<Vec<Found>, u8> {
    let listed = Modules::read(src);
    let modules: Vec<Vec<String>> = listed.names().map(|m| vec![m.to_string()]).collect();
    let root = SourceFile::new("<api>", "");
    let parsed = parse(&root);
    let mut res = if mounts.is_empty() {
        let mut loader = DirLoader::new(src.to_path_buf());
        resolve_tests_with(&root, &mut loader, &modules, &[])
    } else {
        let mut loader = PackageLoader::new(src.to_path_buf(), mounts);
        resolve_tests_with(&root, &mut loader, &modules, &[])
    };
    let checked = check(&parsed.module, &mut res);
    let files: Vec<&SourceFile> = std::iter::once(&root)
        .chain(res.files.iter().map(|f| &f.file))
        .collect();
    let diagnostics: Vec<&Diagnostic> =
        res.diagnostics.iter().chain(&checked.diagnostics).collect();
    let errors = build::report(&diagnostics, &files);
    if errors > 0 {
        return Err(build::failed(src, errors));
    }
    let mut found: Vec<Found> = Vec::new();
    for contract in checked.contracts.values() {
        let def = res.def(contract.table);
        let Some(file) = res.files.iter().find(|f| f.id == def.file) else {
            continue;
        };
        // The module of its file as the package names it, then the
        // modules it is nested in, then its name.
        let short = res.type_path(contract.table, u32::MAX);
        let own = res
            .file_modules
            .get(def.file as usize)
            .cloned()
            .unwrap_or_default();
        let inner = short.strip_prefix(&format!("{own}.")).unwrap_or(&short);
        let path = format!("{}.{inner}", file.path.join("."));
        let module = path.rsplit_once('.').map_or("", |(m, _)| m).to_string();
        if !found.iter().any(|f| f.path == path) {
            found.push(Found { path, module });
        }
    }
    found.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(found)
}

/// The contract `wanted` names, or the only one.
fn choose<'f>(found: &'f [Found], wanted: Option<&str>, name: &str) -> Result<&'f Found, ExitCode> {
    let listed = || {
        (found.iter())
            .map(|f| format!("`{}`", f.module))
            .collect::<Vec<_>>()
            .join(", ")
    };
    if found.is_empty() {
        eprintln!(
            "hex api: `{name}` has no contract: no type it uses has `@deriving(Http.Contract)`"
        );
        return Err(ExitCode::from(FAILED));
    }
    match wanted {
        Some(module) => {
            let matching: Vec<&Found> = (found.iter())
                .filter(|f| f.module == module || f.module.ends_with(&format!(".{module}")))
                .collect();
            match matching.as_slice() {
                [one] => Ok(one),
                [] => Err(usage(&format!(
                    "no contract in a module `{module}`; the contracts are in {}",
                    listed()
                ))),
                _ => Err(usage(&format!(
                    "more than one contract is in a module `{module}`: name it whole, one of {}",
                    listed()
                ))),
            }
        }
        None => match found {
            [one] => Ok(one),
            _ => Err(usage(&format!(
                "`{name}` has {} contracts, in {}: choose one with `--contract <Module>`",
                found.len(),
                listed()
            ))),
        },
    }
}

/// The compact JSON `text`, indented by two spaces, with `": "` after a
/// key; an empty object or array stays on its line.
fn indented(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 2);
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    let chars: Vec<char> = text.chars().collect();
    let newline = |out: &mut String, depth: usize| {
        out.push('\n');
        for _ in 0..depth {
            out.push_str("  ");
        }
    };
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if in_string {
            out.push(c);
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        match c {
            '"' => {
                in_string = true;
                out.push(c);
            }
            '{' | '[' => {
                let close = if c == '{' { '}' } else { ']' };
                if chars.get(i + 1) == Some(&close) {
                    out.push(c);
                    out.push(close);
                    i += 1;
                } else {
                    out.push(c);
                    depth += 1;
                    newline(&mut out, depth);
                }
            }
            '}' | ']' => {
                depth = depth.saturating_sub(1);
                newline(&mut out, depth);
                out.push(c);
            }
            ',' => {
                out.push(c);
                newline(&mut out, depth);
            }
            ':' => out.push_str(": "),
            c if c.is_whitespace() => {}
            c => out.push(c),
        }
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::indented;

    #[test]
    fn json_is_indented_with_empty_ones_on_their_line() {
        assert_eq!(
            indented(r#"{"a":[1,{"b":"x,:{"}],"c":{},"d":[]}"#),
            "{\n  \"a\": [\n    1,\n    {\n      \"b\": \"x,:{\"\n    }\n  ],\n  \"c\": {},\n  \"d\": []\n}"
        );
    }
}
