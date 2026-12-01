//! `hex add`: record a dependency in `hex.toml`, then refresh `hex.lock`
//! (T106). Existing lines are copied unchanged; only the new dependency
//! line is inserted.

use std::path::Path;
use std::process::ExitCode;

use hex_syntax::SourceFile;
use hex_types::manifest::{self, ManifestFile};
use hex_types::registry::{self, Registry};

use crate::cli::{self, FAILED};

const USAGE: &str = "hex add <package>[@<version>] | hex add --path <dir>";

pub const HELP: &str = "\
hex add - add a dependency to this package

Usage:
  hex add <package>[@<version>]
  hex add --path <dir>

Run it in a package directory. `hex add greet` adds the newest published
release as a compatible requirement: `1.2` when that release is `1.2.3`.
`hex add greet@2.3` adds the requirement you wrote. `hex add --path
../left` depends on that directory, under the name in its `hex.toml`.

Other lines of `hex.toml` are not rewritten. `hex.lock` is updated when
the package has a version dependency. A package that is not in the
registry, a requirement that matches nothing, or a dependency already
listed is an error and leaves `hex.toml` unchanged. So is a name in the
scope `hex/`: those modules are built into the compiler, and are used by
name with no line in `hex.toml`.
";

pub fn run(args: &[String]) -> ExitCode {
    if cli::wants_help(args) {
        return cli::help(HELP);
    }
    let request = match parse_args(args) {
        Ok(request) => request,
        Err(message) => return usage(&message),
    };
    let manifest_path = Path::new("hex.toml");
    if !manifest_path.is_file() {
        eprintln!("hex add: run it in a directory with `hex.toml`");
        return ExitCode::from(FAILED);
    }
    let original = match std::fs::read_to_string(manifest_path) {
        Ok(text) => text,
        Err(e) => {
            eprintln!("hex add: cannot read `hex.toml`: {}", cli::io_text(&e));
            return ExitCode::from(FAILED);
        }
    };
    let text = original
        .strip_prefix('\u{feff}')
        .unwrap_or(&original)
        .to_string();
    let file = SourceFile::new("hex.toml", text);
    let parsed = match manifest::parse(file.text()) {
        Ok(parsed) => parsed,
        Err(diagnostics) => return show(&[ManifestFile { file, diagnostics }]),
    };
    let addition = match &request {
        Request::Version { package, version } => {
            if let Some(scope) = manifest::hex_scope(package) {
                return refuse_hex_scope(&scope, package);
            }
            // A member of a workspace uses the registry of the root (T187).
            let workspace = match manifest::find_workspace(Path::new(".")) {
                Ok(workspace) => workspace,
                Err(files) => return show(&files),
            };
            let registry = match &workspace {
                Some(ws) => open_registry(&ws.root, ws.parsed.registry.as_ref()),
                None => open_registry(Path::new("."), parsed.registry.as_ref()),
            };
            let registry = match registry {
                Ok(registry) => registry,
                Err(message) => {
                    eprintln!("hex add: {message}");
                    return ExitCode::from(FAILED);
                }
            };
            let version = match version {
                Some(version) => match registry::has_match(&registry, package, version) {
                    Ok(Ok(())) => version.clone(),
                    Ok(Err(have)) => {
                        let help = if have.is_empty() {
                            format!("`{package}` has no published versions yet")
                        } else {
                            format!("the registry has {have}; ask for one of those")
                        };
                        eprintln!(
                            "hex add: registry has no version of `{package}` matching `{version}`\n  \
                             = help: {help}"
                        );
                        return ExitCode::from(FAILED);
                    }
                    Err(message) => {
                        eprintln!("hex add: {}", unknown_package(package, &message));
                        return ExitCode::from(FAILED);
                    }
                },
                None => match registry::latest_version(&registry, package) {
                    Ok(exact) => compatible_requirement(&exact),
                    Err(message) => {
                        eprintln!("hex add: {}", unknown_package(package, &message));
                        return ExitCode::from(FAILED);
                    }
                },
            };
            Added {
                key: package.clone(),
                line: format!("{} = \"{}\"", quote_key(package), version),
            }
        }
        Request::Path(path) => {
            let manifest = Path::new(path).join("hex.toml");
            let text = match std::fs::read_to_string(&manifest) {
                Ok(text) => text,
                Err(_) => {
                    eprintln!("hex add: `{path}` has no `hex.toml`");
                    return ExitCode::from(FAILED);
                }
            };
            let parsed = match manifest::parse(&text) {
                Ok(parsed) => parsed,
                Err(diagnostics) => {
                    let file = SourceFile::new(manifest.display().to_string(), text);
                    return show(&[ManifestFile { file, diagnostics }]);
                }
            };
            let escaped = escape_toml(path);
            Added {
                key: parsed.name.clone(),
                line: format!("{} = {{ path = \"{escaped}\" }}", quote_key(&parsed.name)),
            }
        }
    };
    if parsed
        .dependencies
        .iter()
        .any(|dep| dep.key == addition.key)
    {
        eprintln!(
            "hex add: `{0}` is already a dependency; edit `hex.toml` to change it",
            addition.key
        );
        return ExitCode::from(FAILED);
    }
    let updated = insert_dependency(file.text(), &addition.line);
    if let Err(e) = std::fs::write(manifest_path, &updated) {
        eprintln!("hex add: cannot write `hex.toml`: {}", cli::io_text(&e));
        return ExitCode::from(FAILED);
    }
    let written = SourceFile::new("hex.toml", updated.clone());
    let reread = match manifest::parse(written.text()) {
        Ok(parsed) => parsed,
        Err(diagnostics) => {
            let _ = std::fs::write(manifest_path, &original);
            return show(&[ManifestFile {
                file: written,
                diagnostics,
            }]);
        }
    };
    if let Err(files) = manifest::mounts(Path::new("."), &written, &reread, false) {
        let _ = std::fs::write(manifest_path, &original);
        return show(&files);
    }
    ExitCode::SUCCESS
}

/// A package in the scope `hex/` is never added: the scope belongs to the
/// compiler, and its modules need no line in `hex.toml` (D136).
fn refuse_hex_scope(scope: &manifest::HexScope, package: &str) -> ExitCode {
    eprintln!(
        "hex add: {}\n  = help: {}",
        scope.message(package),
        scope.help(package, "there is nothing to add")
    );
    ExitCode::from(FAILED)
}

enum Request {
    Version {
        package: String,
        version: Option<String>,
    },
    Path(String),
}

struct Added {
    key: String,
    line: String,
}

fn parse_args(args: &[String]) -> Result<Request, String> {
    if args.is_empty() {
        return Err("give a package, as in `hex add greet` or `hex add --path ../left`".into());
    }
    if args[0] == "--path" {
        return match args.get(1) {
            Some(path) if args.len() == 2 && !path.starts_with('-') => {
                Ok(Request::Path(path.clone()))
            }
            Some(_) if args.len() != 2 => Err("`--path` takes only the directory".into()),
            _ => Err("`--path` needs a directory, as in `hex add --path ../left`".into()),
        };
    }
    if args.len() != 1 || args[0].starts_with('-') {
        return Err(format!("unexpected argument `{}`", args[0]));
    }
    let spec = &args[0];
    match spec.rsplit_once('@') {
        Some((package, version)) if !package.is_empty() && !version.is_empty() => {
            Ok(Request::Version {
                package: package.to_string(),
                version: Some(version.to_string()),
            })
        }
        Some(_) => Err(format!("`{spec}` is not `package` or `package@version`")),
        None => Ok(Request::Version {
            package: spec.to_string(),
            version: None,
        }),
    }
}

/// `1.2.3` becomes `1.2`, the compatible requirement that includes it (D72).
fn compatible_requirement(exact: &str) -> String {
    let mut parts = exact.split('.');
    match (parts.next(), parts.next()) {
        (Some(major), Some(minor)) => format!("{major}.{minor}"),
        _ => exact.to_string(),
    }
}

fn quote_key(key: &str) -> String {
    let bare = !key.is_empty()
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if bare {
        key.to_string()
    } else {
        format!("\"{}\"", escape_toml(key))
    }
}

fn escape_toml(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Inserts `line` into the `[dependencies]` section. Every existing line is
/// copied unchanged.
fn insert_dependency(text: &str, line: &str) -> String {
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines = split_lines(text);
    let header = lines
        .iter()
        .position(|line| section_name(line) == Some("dependencies"));
    let entry = format!("{line}{nl}");
    if let Some(header) = header {
        let end = lines
            .iter()
            .skip(header + 1)
            .position(|line| section_name(line).is_some())
            .map(|offset| header + 1 + offset)
            .unwrap_or(lines.len());
        let mut at = header;
        for (index, line) in lines.iter().enumerate().take(end).skip(header + 1) {
            if !line.trim().is_empty() {
                at = index;
            }
        }
        lines.insert(at + 1, entry);
        ensure_newline(&mut lines[at], nl);
    } else if lines.is_empty() {
        lines.push(format!("[dependencies]{nl}"));
        lines.push(entry);
    } else {
        let last = lines.len() - 1;
        ensure_newline(&mut lines[last], nl);
        // A new section starts after a blank line, as the others do.
        if !lines[last].trim().is_empty() {
            lines.push(nl.to_string());
        }
        lines.push(format!("[dependencies]{nl}"));
        lines.push(entry);
    }
    lines.concat()
}

/// The name of the section a line starts, as `hex.toml` reads it: spaces
/// inside the brackets and a comment after them do not count.
fn section_name(line: &str) -> Option<&str> {
    let line = line.trim_start_matches('\u{feff}').trim();
    let inner = line.strip_prefix('[')?;
    let (name, rest) = inner.split_once(']')?;
    let rest = rest.trim();
    (rest.is_empty() || rest.starts_with('#')).then_some(name.trim())
}

fn ensure_newline(line: &mut String, nl: &str) {
    if !line.ends_with('\n') {
        line.push_str(nl);
    }
}

fn split_lines(text: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        if let Some(i) = rest.find('\n') {
            lines.push(rest[..=i].to_string());
            rest = &rest[i + 1..];
        } else {
            lines.push(rest.to_string());
            break;
        }
    }
    lines
}

fn open_registry(
    dir: &Path,
    registry: Option<&hex_types::manifest::RegistryDecl>,
) -> Result<Registry, String> {
    let Some(registry) = registry else {
        return Err(
            "this package has no `[registry]`; add `path` or `url` before `hex add`".into(),
        );
    };
    if let Some((path, _)) = &registry.path {
        let full = dir.join(path);
        return full
            .canonicalize()
            .map(Registry::Dir)
            .map_err(|_| format!("cannot find registry `{path}`"));
    }
    if let Some((url, _)) = &registry.url {
        if url.starts_with("https://") || url.starts_with("file://") {
            return Ok(Registry::Url(url.clone()));
        }
        return Err(format!("`{url}` is not a registry URL"));
    }
    Err("this package has no `[registry]`; add `path` or `url` before `hex add`".into())
}

fn show(files: &[ManifestFile]) -> ExitCode {
    let mut n = 0;
    for manifest in files {
        for diagnostic in &manifest.diagnostics {
            eprint!("{}", diagnostic.render(&manifest.file));
            eprintln!();
            n += 1;
        }
    }
    let plural = if n == 1 { "error" } else { "errors" };
    eprintln!("hex: could not read `hex.toml` ({n} {plural})");
    ExitCode::from(FAILED)
}

fn unknown_package(package: &str, message: &str) -> String {
    if message.contains("has no package") {
        format!("registry has no package `{package}`")
    } else {
        message.to_string()
    }
}

fn usage(message: &str) -> ExitCode {
    cli::usage_error("add", message, USAGE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_section_header_is_found_as_the_parser_reads_it() {
        for header in [
            "[dependencies] # deps",
            "[ dependencies ]",
            "[dependencies]",
        ] {
            let text = format!(
                "[package]\nname = \"app\"\n\n{header}\na = \"1.0\"\n\n[registry]\npath = \"r\"\n"
            );
            let updated = insert_dependency(&text, "b = \"2.0\"");
            assert_eq!(
                updated,
                format!("[package]\nname = \"app\"\n\n{header}\na = \"1.0\"\nb = \"2.0\"\n\n[registry]\npath = \"r\"\n"),
                "{header}"
            );
        }
    }
}
