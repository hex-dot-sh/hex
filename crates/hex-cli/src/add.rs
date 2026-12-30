//! `hex add`: record a dependency in `hex.toml`, then refresh `hex.lock`
//! (T106). Existing lines are copied unchanged; only the new dependency
//! line is inserted.

use std::path::Path;
use std::process::ExitCode;

use hex_syntax::SourceFile;
use hex_types::git::{self, RefKind};
use hex_types::manifest::{self, ManifestFile};
use hex_types::registry::{self, Registry};

use crate::cli::{self, FAILED};

const USAGE: &str = "hex add <package>[@<version>] | --path <dir> | --git <url> [options] \
                     | <host>/<path>[@<ref>] [options]";

pub const HELP: &str = "\
hex add - add a dependency to this package

Usage:
  hex add <package>[@<version>]
  hex add --path <dir>
  hex add --git <url> [--tag <tag> | --rev <sha> | --branch <name>]
          [--dir <folder>] [--as <Name>]
  hex add <host>/<path>[@<ref>] [--dir <folder>] [--as <Name>]

Run it in a package directory. `hex add greet` adds the newest published
release as a compatible requirement: `1.2` when that release is `1.2.3`.
`hex add greet@2.3` adds the requirement you wrote. Both need a
`[registry]` in `hex.toml`; Hex has none of its own. `hex add --path
../left` depends on that directory, under the name in its `hex.toml`.

`hex add --git ../fiber --branch dev` reads a commit of a repository: a
URL, or a folder on this machine. `hex add github.com/ana/hex-slugify@v1.2.0`
is the short form for a host (the first part has a dot), and the address
from a browser, with `https://`, is the same: `@<ref>` is
looked up as a tag, then a branch, then a commit, and written as what it
is. Without it, the highest tag like `v1.2.3` is used; a branch is never
chosen on its own. `--dir` names the package's folder in a repository that
holds several, and `--as` the module name. The line written is
`name = { git = \"...\", tag = \"...\" }`, with the name from the package's
`hex.toml`.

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
                Some(ws) => open_registry(&ws.root, ws.parsed.registry.as_ref(), package),
                None => open_registry(Path::new("."), parsed.registry.as_ref(), package),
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
        Request::Git(request) => match git_addition(request) {
            Ok(added) => added,
            Err(code) => return code,
        },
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
    Git(GitRequest),
}

/// `--git <url>` with its options, or `<host>/<path>[@<ref>]`.
struct GitRequest {
    url: String,
    /// `--tag`, `--rev` or `--branch`.
    flag: Option<(RefKind, String)>,
    /// `@<ref>` of the short form.
    at: Option<String>,
    dir: Option<String>,
    alias: Option<String>,
}

struct Added {
    key: String,
    line: String,
}

/// The first part of `spec`, before any `/` and `@`, has a dot: a host
/// (D139 c). A package of the registry has none. The address of a page, as a
/// browser shows it, is the same with `https://` in front (D461).
fn is_host_form(spec: &str) -> bool {
    let spec = spec.strip_prefix("https://").unwrap_or(spec);
    let first = spec.split(['/', '@']).next().unwrap_or("");
    first.contains('.') && !first.starts_with('.') && spec.contains('/')
}

fn parse_args(args: &[String]) -> Result<Request, String> {
    if args.is_empty() {
        return Err("give a package, as in `hex add greet` or `hex add --path ../left`".into());
    }
    let git_flags = ["--git", "--tag", "--rev", "--branch", "--dir", "--as"];
    if args.iter().any(|arg| git_flags.contains(&arg.as_str())) || is_host_form(&args[0]) {
        return parse_git_args(args);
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

fn parse_git_args(args: &[String]) -> Result<Request, String> {
    let mut url = None;
    let mut positional = None;
    let mut flag: Option<(RefKind, String)> = None;
    let mut dir = None;
    let mut alias = None;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        let name = arg.as_str();
        if !name.starts_with("--") {
            if positional.replace(arg.clone()).is_some() {
                return Err(format!("unexpected argument `{arg}`"));
            }
            continue;
        }
        if !["--git", "--tag", "--rev", "--branch", "--dir", "--as"].contains(&name) {
            return Err(format!("unexpected argument `{arg}`"));
        }
        let Some(value) = rest.next().filter(|value| !value.starts_with("--")) else {
            return Err(format!("`{name}` needs a value"));
        };
        let twice = || format!("`{name}` is given twice");
        match name {
            "--git" => {
                if url.replace(value.clone()).is_some() {
                    return Err(twice());
                }
            }
            "--dir" => {
                if dir.replace(value.clone()).is_some() {
                    return Err(twice());
                }
            }
            "--as" => {
                if alias.replace(value.clone()).is_some() {
                    return Err(twice());
                }
            }
            _ => {
                let kind = RefKind::parse(&name[2..]).expect("a ref flag");
                if let Some((before, _)) = flag.replace((kind, value.clone())) {
                    return Err(format!(
                        "give one of `--tag`, `--rev` and `--branch`, not `--{}` and `{name}`",
                        before.word()
                    ));
                }
            }
        }
    }
    let (url, at) = match (url, positional) {
        (Some(_), Some(extra)) => return Err(format!("unexpected argument `{extra}`")),
        (Some(url), None) => (url, None),
        (None, Some(spec)) => {
            if !is_host_form(&spec) {
                return Err(format!(
                    "`{spec}` is not a git repository, and these options are for one: write \
                     `--git <url>`, or `host/path` with a dot in the host, as in \
                     `github.com/ana/hex-slugify`"
                ));
            }
            if flag.is_some() {
                return Err("the short form takes its ref after `@`, as in \
                            `github.com/ana/hex-slugify@v1.2.0`"
                    .into());
            }
            let place = spec.strip_prefix("https://").unwrap_or(&spec);
            let (place, at) = match place.rsplit_once('@') {
                Some((place, at)) if !at.is_empty() && !place.is_empty() => {
                    (place, Some(at.to_string()))
                }
                Some(_) => return Err(format!("`{spec}` is not `host/path` or `host/path@ref`")),
                None => (place, None),
            };
            (format!("https://{}", place.trim_end_matches('/')), at)
        }
        (None, None) => return Err("`--git` needs a URL or a folder".into()),
    };
    Ok(Request::Git(GitRequest {
        url,
        flag,
        at,
        dir,
        alias,
    }))
}

/// Chooses and downloads the commit that `request` names, reads the name of
/// its package, and gives the line for `hex.toml` (D139 c, D317 (m)).
fn git_addition(request: &GitRequest) -> Result<Added, ExitCode> {
    let fail = |message: String, help: &str| {
        eprintln!("hex add: {message}\n  = help: {help}");
        ExitCode::from(FAILED)
    };
    let problem = |p: git::Problem| fail(p.message, &p.help);
    let dir = match &request.dir {
        Some(dir) => Some(git::normalize_dir(dir).map_err(|m| {
            fail(
                m,
                "`--dir` is the folder of the package in the repository, relative to its root",
            )
        })?),
        None => None,
    };
    if let Some(alias) = &request.alias {
        if !alias.starts_with(|c: char| c.is_ascii_uppercase())
            || !alias.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            return Err(fail(
                format!("`{alias}` is not a module name"),
                "a module name starts with an uppercase letter, as in `Slug`",
            ));
        }
    }
    let source = git::Source::new(&request.url, Path::new(".")).map_err(|m| {
        fail(
            m,
            "`--git` is the URL of a repository, or a folder on this machine that is one",
        )
    })?;
    let (kind, reference, commit) = match (&request.flag, &request.at) {
        (Some((kind, text)), _) => {
            let commit = if *kind == RefKind::Rev {
                if !git::is_sha(text) {
                    return Err(fail(
                        format!("`{text}` is not a commit: it has 40 hexadecimal digits"),
                        "`--rev` is the full sha of a commit, as `git rev-parse` prints it",
                    ));
                }
                text.clone()
            } else {
                git::resolve(&source, *kind, text).map_err(problem)?
            };
            (*kind, text.clone(), commit)
        }
        (None, Some(text)) => {
            let (kind, commit) = git::lookup(&source, text).map_err(problem)?;
            (kind, text.clone(), commit)
        }
        (None, None) => match git::highest_semver_tag(&source).map_err(problem)? {
            Some((tag, commit)) => (RefKind::Tag, tag, commit),
            None => {
                return Err(fail(
                    format!("`{}` has no tag like `v1.2.3`", source.written),
                    "write `@<tag>`, `--branch <name>` or `--rev <commit>`; a branch is never \
                     chosen on its own",
                ));
            }
        },
    };
    let fetched = git::fetch(&source, &commit, None).map_err(problem)?;
    let name = git::package_name(&fetched.root, dir.as_deref(), &source).map_err(problem)?;
    let mut line = format!(
        "{} = {{ git = \"{}\", {} = \"{}\"",
        quote_key(&name),
        escape_toml(&request.url),
        kind.word(),
        escape_toml(&reference)
    );
    if let Some(dir) = &dir {
        line.push_str(&format!(", dir = \"{}\"", escape_toml(dir)));
    }
    if let Some(alias) = &request.alias {
        line.push_str(&format!(", as = \"{alias}\""));
    }
    line.push_str(" }");
    Ok(Added { key: name, line })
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
    package: &str,
) -> Result<Registry, String> {
    let Some(registry) = registry else {
        return Err(no_registry(package));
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
    Err(no_registry(package))
}

/// There is no registry but one that `hex.toml` names (D461): a package is
/// found by the address of its repository.
fn no_registry(package: &str) -> String {
    let help = if package.contains(':') {
        format!("give the URL of a repository with `--git`, as in `hex add --git {package}`")
    } else {
        let place = match package.split('/').count() {
            2 => package.to_string(),
            _ => format!("<owner>/{}", package.rsplit('/').next().unwrap_or(package)),
        };
        format!(
            "a package is added by the address of its repository, as in \
             `hex add github.com/{place}`"
        )
    };
    format!("`{package}` does not say where the package is\n  = help: {help}")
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
    fn an_address_from_a_browser_is_the_short_form() {
        for (spec, at) in [
            ("github.com/ana/slug", None),
            ("https://github.com/ana/slug", None),
            ("https://github.com/ana/slug/", None),
            ("https://github.com/ana/slug@v1.2.0", Some("v1.2.0")),
        ] {
            let Ok(Request::Git(request)) = parse_args(&[spec.to_string()]) else {
                panic!("{spec}");
            };
            assert_eq!(request.url, "https://github.com/ana/slug", "{spec}");
            assert_eq!(request.at.as_deref(), at, "{spec}");
        }
    }

    #[test]
    fn a_name_without_a_registry_is_answered_with_an_address() {
        let said = ["htmx", "ana/slug", "git@github.com:ana/slug.git"].map(no_registry);
        insta::assert_snapshot!(said.join("\n"), @r"
        `htmx` does not say where the package is
          = help: a package is added by the address of its repository, as in `hex add github.com/<owner>/htmx`
        `ana/slug` does not say where the package is
          = help: a package is added by the address of its repository, as in `hex add github.com/ana/slug`
        `git@github.com:ana/slug.git` does not say where the package is
          = help: give the URL of a repository with `--git`, as in `hex add --git git@github.com:ana/slug.git`
        ");
    }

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

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|a| a.to_string()).collect()
    }

    #[test]
    fn a_host_has_a_dot_and_a_package_does_not() {
        assert!(is_host_form("github.com/ana/hex-slugify"));
        assert!(is_host_form("github.com/ana/hex-slugify@v1.2.0"));
        assert!(is_host_form("https://github.com/ana/hex-slugify"));
        assert!(!is_host_form("git@github.com:ana/hex-slugify.git"));
        assert!(!is_host_form("acme/greet"));
        assert!(!is_host_form("acme/greet@1.2"));
        assert!(!is_host_form("greet"));
        assert!(!is_host_form("../left"));
    }

    #[test]
    fn the_short_form_is_a_https_url_with_a_ref() {
        let Ok(Request::Git(request)) =
            parse_args(&args(&["github.com/ana/hex-slugify@v1.2.0", "--dir", "v3"]))
        else {
            panic!("a git request");
        };
        assert_eq!(request.url, "https://github.com/ana/hex-slugify");
        assert_eq!(request.at.as_deref(), Some("v1.2.0"));
        assert_eq!(request.dir.as_deref(), Some("v3"));
        let Ok(Request::Git(request)) = parse_args(&args(&["gitlab.com/g/s/x"])) else {
            panic!("a git request");
        };
        assert_eq!(request.url, "https://gitlab.com/g/s/x");
        assert!(request.at.is_none());
        assert!(matches!(
            parse_args(&args(&["acme/greet@1.2"])),
            Ok(Request::Version { .. })
        ));
    }
}
