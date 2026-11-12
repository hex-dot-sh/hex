//! `[native]` (T108, D74): build the Cargo crate and write `src/native.hex`.
//!
//! `hex build` runs `cargo rustc --crate-type staticlib` and links that
//! archive with the program. Strings and arrays are copied by `#[export]`.
//! The bindings file is rewritten only when its text changes, so `hex dev`
//! does not rebuild forever. A dependency package with `[native]` is built
//! from its source the same way.

use std::path::{Path, PathBuf};
use std::process::Command;

use hex_types::loader::DepRoot;
use hex_types::manifest;
use hex_types::native::{self, MARKER};

use crate::cli;

/// Static libraries to link, one per native crate that built.
pub(crate) fn prepare(
    package_dir: &Path,
    deps: &[DepRoot],
    release: bool,
) -> Result<Vec<PathBuf>, String> {
    let mut libs = Vec::new();
    libs.extend(prepare_one(package_dir, release)?);
    for dep in deps {
        let Some(dir) = dep.src.parent() else {
            continue;
        };
        libs.extend(prepare_one(dir, release)?);
    }
    Ok(libs)
}

/// Cargo package directories named by `[native]`, for `hex dev` to watch.
pub(crate) fn crate_dirs(package_dir: &Path, deps: &[DepRoot]) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(dir) = crate_dir(package_dir) {
        dirs.push(dir);
    }
    for dep in deps {
        if let Some(dir) = dep.src.parent().and_then(crate_dir) {
            dirs.push(dir);
        }
    }
    dirs
}

fn crate_dir(package_dir: &Path) -> Option<PathBuf> {
    let spec = read_spec(package_dir).ok().flatten()?;
    Some(package_dir.join(spec))
}

fn prepare_one(package_dir: &Path, release: bool) -> Result<Option<PathBuf>, String> {
    let Some(spec) = read_spec(package_dir)? else {
        clear_generated(package_dir);
        return Ok(None);
    };
    let crate_dir = package_dir.join(&spec);
    let manifest_path = crate_dir.join("Cargo.toml");
    if !manifest_path.is_file() {
        return Err(format!(
            "`[native] crate = \"{spec}\"` is `{}`, which has no `Cargo.toml`",
            crate_dir.display()
        ));
    }
    let cargo_name = cargo_package_name(&manifest_path)?;
    let symbol = native::package_symbol(&cargo_name);
    let exports = scan_crate(&crate_dir)?;
    let lib = cargo_staticlib(&manifest_path, release)?;
    let text = bindings(&symbol, &exports);
    write_if_changed(&package_dir.join("src").join("native.hex"), &text)?;
    Ok(Some(lib))
}

fn read_spec(dir: &Path) -> Result<Option<String>, String> {
    let path = dir.join("hex.toml");
    if !path.is_file() {
        return Ok(None);
    }
    let text = std::fs::read_to_string(&path)
        .map_err(|e| format!("cannot read `{}`: {}", path.display(), cli::io_text(&e)))?;
    match manifest::parse(&text) {
        Ok(parsed) => Ok(parsed.native),
        Err(diagnostics) => Err(diagnostics
            .first()
            .map(|d| format!("`{}`: {}", path.display(), d.message))
            .unwrap_or_else(|| format!("cannot read `{}`", path.display()))),
    }
}

fn clear_generated(dir: &Path) {
    let path = dir.join("src").join("native.hex");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return;
    };
    if native::package_of(&text).is_some() {
        let _ = std::fs::remove_file(path);
    }
}

fn cargo_package_name(manifest: &Path) -> Result<String, String> {
    let text = std::fs::read_to_string(manifest)
        .map_err(|e| format!("cannot read `{}`: {}", manifest.display(), cli::io_text(&e)))?;
    let mut in_package = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        if line.starts_with('[') {
            in_package = line == "[package]";
            continue;
        }
        if !in_package {
            continue;
        }
        let Some(rest) = line.strip_prefix("name") else {
            continue;
        };
        let rest = rest.trim_start();
        let Some(rest) = rest.strip_prefix('=') else {
            continue;
        };
        if let Some(name) = unquote(rest.trim()) {
            if !name.is_empty() {
                return Ok(name);
            }
        }
    }
    Err(format!("`{}` has no `[package] name`", manifest.display()))
}

fn unquote(text: &str) -> Option<String> {
    let mut chars = text.chars();
    let quote = chars.next()?;
    if quote != '"' && quote != '\'' {
        return None;
    }
    let mut out = String::new();
    while let Some(c) = chars.next() {
        if c == quote {
            return Some(out);
        }
        if c == '\\' {
            out.push(chars.next().unwrap_or('\\'));
        } else {
            out.push(c);
        }
    }
    None
}

struct Export {
    rust_name: String,
    hex_name: String,
    params: Vec<String>,
    ret: String,
    at: String,
}

fn scan_crate(dir: &Path) -> Result<Vec<Export>, String> {
    let src = dir.join("src");
    let root = if src.is_dir() { src } else { dir.to_path_buf() };
    let mut files = Vec::new();
    walk_rs(&root, &mut files);
    files.sort();
    let mut exports = Vec::new();
    for file in files {
        exports.extend(scan_file(&file)?);
    }
    let mut seen: Vec<&Export> = Vec::new();
    for export in &exports {
        if let Some(first) = seen.iter().find(|e| e.hex_name == export.hex_name) {
            return Err(format!(
                "`{}` ({}) and `{}` ({}) both become `{}`; rename one of them",
                first.rust_name, first.at, export.rust_name, export.at, export.hex_name
            ));
        }
        seen.push(export);
    }
    exports.sort_by(|a, b| a.hex_name.cmp(&b.hex_name));
    Ok(exports)
}

fn walk_rs(dir: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if path.is_dir() {
            if name != "target" && !name.starts_with('.') {
                walk_rs(&path, files);
            }
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            files.push(path);
        }
    }
}

fn scan_file(path: &Path) -> Result<Vec<Export>, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("cannot read `{}`: {}", path.display(), cli::io_text(&e)))?;
    let clean = strip_noise(&text);
    let mut exports = Vec::new();
    let mut offset = 0usize;
    while let Some(abs) = find_plain_export(&clean, offset) {
        let after = abs + "#[export]".len();
        if cfg_test_on_item(&clean, abs) {
            offset = after;
            continue;
        }
        let header = skip_ws_and_attrs(&clean, after);
        let parsed = parse_fn(&clean, header)
            .map_err(|message| format!("`{}`: {message}", display_at(path, &clean, abs)))?;
        let ret = hex_type(&parsed.ret).map_err(|message| {
            format!(
                "`{}` cannot cross the bridge ({message}); use `String`, `&str`, `Vec<T>`, `Option<T>`, `Result<T, E>`, or a number",
                display_at(path, &clean, parsed.name_at)
            )
        })?;
        let mut params = Vec::new();
        for ty in &parsed.params {
            params.push(hex_type(ty).map_err(|message| {
                format!(
                    "`{}` cannot cross the bridge ({message}); use `String`, `&str`, `Vec<T>`, `Option<T>`, `Result<T, E>`, or a number",
                    display_at(path, &clean, parsed.name_at)
                )
            })?);
        }
        exports.push(Export {
            rust_name: parsed.name.clone(),
            hex_name: native::camel(&parsed.name),
            params,
            ret,
            at: display_at(path, &clean, parsed.name_at),
        });
        offset = parsed.end;
    }
    if let Some(at) = clean.find("#[export(") {
        let inside = &clean[at..];
        let message = if inside.starts_with("#[export(blocking)") {
            "remove `blocking`; `#[export]` builds the direct entry"
        } else {
            "write `#[export]` with no arguments"
        };
        return Err(format!("`{}`: {message}", display_at(path, &clean, at)));
    }
    Ok(exports)
}

fn find_plain_export(text: &str, from: usize) -> Option<usize> {
    // `#[export]` includes the closing bracket, so `#[export(blocking)]`
    // does not match.
    text[from..].find("#[export]").map(|at| from + at)
}

fn display_at(path: &Path, text: &str, index: usize) -> String {
    let line = text[..index].bytes().filter(|b| *b == b'\n').count() + 1;
    format!("{}:{line}", path.display())
}

fn cfg_test_on_item(text: &str, export_at: usize) -> bool {
    let before = &text[..export_at];
    let start = before.rfind(['}', ';']).map(|i| i + 1).unwrap_or(0);
    let prelude = &before[start..];
    prelude.contains("#[cfg(test)]") && !prelude.contains("fn ")
}

struct FnHeader {
    name: String,
    name_at: usize,
    params: Vec<String>,
    ret: String,
    end: usize,
}

fn parse_fn(text: &str, mut i: usize) -> Result<FnHeader, String> {
    if word_at(text, i, "pub") {
        i += 3;
        i = skip_ws(text, i);
        if text[i..].starts_with('(') {
            return Err("mark the function `pub`, not `pub(...)`".to_string());
        }
    } else {
        return Err("mark the exported function `pub`".to_string());
    }
    if word_at(text, i, "async") {
        return Err("export a function that returns a value".to_string());
    }
    if word_at(text, i, "unsafe") {
        return Err("export a safe function".to_string());
    }
    if word_at(text, i, "const") {
        i += 5;
        i = skip_ws(text, i);
    }
    if !word_at(text, i, "fn") {
        return Err("put `#[export]` on a function".to_string());
    }
    i += 2;
    i = skip_ws(text, i);
    let name_at = i;
    let name = read_ident(text, i).ok_or_else(|| "give the function a name".to_string())?;
    i += name.len();
    i = skip_ws(text, i);
    if text[i..].starts_with('<') {
        return Err(format!(
            "`{name}` needs concrete types; a generic function has no single entry"
        ));
    }
    if !text[i..].starts_with('(') {
        return Err(format!("`{name}` needs a parameter list"));
    }
    let params_end = close_at(text, i, '(', ')')?;
    let params = split_params(&text[i + 1..params_end])?;
    i = skip_ws(text, params_end + 1);
    if word_at(text, i, "where") {
        return Err(format!(
            "`{name}` needs concrete types; a generic function has no single entry"
        ));
    }
    if !text[i..].starts_with("->") {
        return Err(format!(
            "`{name}` needs a return type, such as `-> String` or `-> i32`"
        ));
    }
    i = skip_ws(text, i + 2);
    let ret_start = i;
    let ret_end = type_end(text, i);
    let ret = text[ret_start..ret_end].trim().to_string();
    if ret.is_empty() {
        return Err(format!("`{name}` needs a return type"));
    }
    Ok(FnHeader {
        name,
        name_at,
        params,
        ret,
        end: ret_end,
    })
}

fn split_params(list: &str) -> Result<Vec<String>, String> {
    if list.trim().is_empty() {
        return Ok(Vec::new());
    }
    let mut params = Vec::new();
    for part in split_top(list, ',') {
        let part = part.trim();
        if part == "self" || part.starts_with("self:") || part.starts_with("&self") {
            return Err("export a free function. A method has no C entry of its own".to_string());
        }
        let Some((_, ty)) = split_once_top(part, ':') else {
            return Err(format!("`{part}` needs a type, as in `title: String`"));
        };
        params.push(ty.trim().to_string());
    }
    Ok(params)
}

fn hex_type(ty: &str) -> Result<String, String> {
    let ty = ty.trim().trim_end_matches(',').trim();
    if ty.starts_with('&') {
        let inner = reference(ty).unwrap_or("");
        if inner == "str" && !ty.contains("mut") {
            return Ok("string".to_string());
        }
        return Err(format!("`{ty}`"));
    }
    let (name, args) = path_type(ty);
    let args: Vec<&str> = if args.trim().is_empty() {
        Vec::new()
    } else {
        split_top(args, ',')
    };
    let hex_args = |n: usize| -> Result<Vec<String>, String> {
        if args.len() != n {
            return Err(format!("`{ty}`"));
        }
        args.iter().map(|arg| hex_type(arg)).collect()
    };
    Ok(match name {
        "String" if args.is_empty() => "string".to_string(),
        "str" => return Err(format!("`{ty}`; use `String` or `&str`")),
        "Vec" => format!("array<{}>", one(&hex_args(1)?, ty)?),
        "Option" => format!("option<{}>", one(&hex_args(1)?, ty)?),
        "Result" => {
            let args = hex_args(2)?;
            format!("result<{}, {}>", args[0], args[1])
        }
        "i8" | "i16" | "i32" | "i64" | "i128" | "u8" | "u16" | "u32" | "u64" | "u128" | "f32"
            if args.is_empty() =>
        {
            name.to_string()
        }
        "f64" if args.is_empty() => "float".to_string(),
        _ => return Err(format!("`{ty}`")),
    })
}

fn one(args: &[String], ty: &str) -> Result<String, String> {
    args.first().cloned().ok_or_else(|| format!("`{ty}`"))
}

fn reference(ty: &str) -> Option<&str> {
    let rest = ty.strip_prefix('&')?.trim_start();
    let rest = if let Some(rest) = rest.strip_prefix('\'') {
        rest.trim_start_matches(|c: char| c == '_' || c.is_ascii_alphanumeric())
            .trim_start()
    } else {
        rest
    };
    if let Some(rest) = rest.strip_prefix("mut") {
        let rest = rest.trim_start();
        if rest.is_empty() {
            return None;
        }
        return Some(rest);
    }
    Some(rest)
}

/// `(name, inner args without the angle brackets)`.
fn path_type(ty: &str) -> (&str, &str) {
    let end = ty.find('<').unwrap_or(ty.len());
    let path = ty[..end].trim();
    let name = path.rsplit("::").next().unwrap_or(path);
    let args = if end < ty.len() {
        ty[end + 1..].trim_end().trim_end_matches('>').trim()
    } else {
        ""
    };
    (name, args)
}

fn bindings(package: &str, exports: &[Export]) -> String {
    let mut out = format!("{MARKER} {package}\n");
    for export in exports {
        let params = match export.params.as_slice() {
            [] => "()".to_string(),
            [one] => one.clone(),
            many => format!("({})", many.join(", ")),
        };
        out.push_str(&format!(
            "pub let {}: {params} => {}\n",
            export.hex_name, export.ret
        ));
    }
    out
}

fn write_if_changed(path: &Path, text: &str) -> Result<(), String> {
    if std::fs::read_to_string(path).ok().as_deref() == Some(text) {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create `{}`: {}", parent.display(), cli::io_text(&e)))?;
    }
    std::fs::write(path, text)
        .map_err(|e| format!("cannot write `{}`: {}", path.display(), cli::io_text(&e)))
}

fn cargo_staticlib(manifest: &Path, release: bool) -> Result<PathBuf, String> {
    let mut cmd = Command::new("cargo");
    cmd.arg("rustc")
        .arg("--manifest-path")
        .arg(manifest)
        .arg("--lib")
        .arg("--crate-type")
        .arg("staticlib")
        .arg("--message-format=json")
        .arg("--color=never");
    if release {
        cmd.arg("--release");
    }
    let output = match cmd.output() {
        Ok(output) => output,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(format!(
                "cannot run `cargo` to build `{}`; install the Rust toolchain",
                manifest.display()
            ));
        }
        Err(e) => {
            return Err(format!(
                "cannot run `cargo` to build `{}`: {e}",
                manifest.display()
            ));
        }
    };
    let stdout = String::from_utf8_lossy(&output.stdout);
    if !output.status.success() {
        let rendered = rendered_errors(&stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        let detail = if rendered.is_empty() {
            stderr.to_string()
        } else {
            rendered
        };
        return Err(format!(
            "the native crate `{}` failed to build\n{detail}",
            manifest.parent().unwrap_or(manifest).display()
        ));
    }
    staticlib_path(&stdout).ok_or_else(|| {
        format!(
            "cargo built `{}` but did not report a static library",
            manifest.display()
        )
    })
}

fn rendered_errors(stdout: &str) -> String {
    let mut out = String::new();
    for line in stdout.lines() {
        if let Some(rendered) = json_field(line, "rendered") {
            out.push_str(&rendered);
        }
    }
    out
}

fn staticlib_path(stdout: &str) -> Option<PathBuf> {
    for line in stdout.lines() {
        let Some(start) = line.find("\"filenames\"") else {
            continue;
        };
        for path in json_strings(&line[start..]) {
            if path.ends_with(".a") {
                return Some(PathBuf::from(path));
            }
        }
    }
    None
}

fn json_field(line: &str, field: &str) -> Option<String> {
    let key = format!("\"{field}\":");
    let rest = &line[line.find(&key)? + key.len()..];
    let rest = rest.trim_start();
    let rest = rest.strip_prefix('"')?;
    Some(unescape(&read_json_string(rest)?))
}

fn json_strings(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find('"') {
        let body = &rest[start + 1..];
        let Some(value) = read_json_string(body) else {
            break;
        };
        out.push(unescape(&value));
        let consumed = value.len() + 1;
        if consumed > body.len() {
            break;
        }
        rest = &body[consumed..];
    }
    out
}

fn read_json_string(text: &str) -> Option<String> {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '"' {
            return Some(out);
        }
        if c == '\\' {
            out.push('\\');
            out.push(chars.next()?);
        } else {
            out.push(c);
        }
    }
    None
}

fn unescape(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('r') => out.push('\r'),
                Some(other) => out.push(other),
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn strip_noise(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '/' && chars.peek() == Some(&'/') {
            out.push(' ');
            chars.next();
            out.push(' ');
            while chars.peek().is_some_and(|n| *n != '\n') {
                chars.next();
                out.push(' ');
            }
            continue;
        }
        if c == '/' && chars.peek() == Some(&'*') {
            out.push(' ');
            chars.next();
            out.push(' ');
            while let Some(n) = chars.next() {
                if n == '*' && chars.peek() == Some(&'/') {
                    chars.next();
                    out.push(' ');
                    out.push(' ');
                    break;
                }
                out.push(if n == '\n' { '\n' } else { ' ' });
            }
            continue;
        }
        if c == '"' || (c == 'r' && starts_raw(&out, chars.peek().copied())) {
            if c == 'r' {
                out.push(' ');
                skip_raw(&mut chars, &mut out);
            } else {
                out.push(' ');
                skip_string(&mut chars, &mut out);
            }
            continue;
        }
        out.push(c);
    }
    out
}

fn starts_raw(out: &str, next: Option<char>) -> bool {
    let ident = out
        .chars()
        .next_back()
        .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
    !ident && matches!(next, Some('"' | '#'))
}

fn skip_string(chars: &mut std::iter::Peekable<std::str::Chars<'_>>, out: &mut String) {
    while let Some(c) = chars.next() {
        if c == '\\' {
            out.push(' ');
            if chars.next().is_some() {
                out.push(' ');
            }
            continue;
        }
        if c == '"' {
            out.push(' ');
            return;
        }
        out.push(if c == '\n' { '\n' } else { ' ' });
    }
}

fn skip_raw(chars: &mut std::iter::Peekable<std::str::Chars<'_>>, out: &mut String) {
    let mut hashes = 0;
    while chars.peek() == Some(&'#') {
        chars.next();
        hashes += 1;
        out.push(' ');
    }
    if chars.peek() != Some(&'"') {
        return;
    }
    chars.next();
    out.push(' ');
    let mut seen = 0;
    for c in chars.by_ref() {
        if c == '"' {
            seen = 0;
            out.push(' ');
            continue;
        }
        if c == '#' {
            seen += 1;
            out.push(' ');
            if seen == hashes {
                return;
            }
            continue;
        }
        seen = 0;
        out.push(if c == '\n' { '\n' } else { ' ' });
    }
}

fn skip_ws(text: &str, mut i: usize) -> usize {
    while text[i..].starts_with(|c: char| c.is_whitespace()) {
        i += text[i..].chars().next().map(char::len_utf8).unwrap_or(1);
    }
    i
}

fn skip_ws_and_attrs(text: &str, mut i: usize) -> usize {
    loop {
        i = skip_ws(text, i);
        if text[i..].starts_with("#[") {
            i = close_at(text, i, '[', ']')
                .map(|end| end + 1)
                .unwrap_or(text.len());
        } else {
            return i;
        }
    }
}

fn close_at(text: &str, open: usize, left: char, right: char) -> Result<usize, String> {
    let mut depth: i32 = 0;
    for (offset, c) in text[open..].char_indices() {
        if c == left {
            depth += 1;
        } else if c == right {
            depth -= 1;
            if depth == 0 {
                return Ok(open + offset);
            }
        }
    }
    Err("this `#[export]` function is missing its closing `)`".to_string())
}

fn word_at(text: &str, i: usize, word: &str) -> bool {
    let rest = &text[i..];
    let Some(rest) = rest.strip_prefix(word) else {
        return false;
    };
    !rest
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn read_ident(text: &str, i: usize) -> Option<String> {
    let mut out = String::new();
    for c in text[i..].chars() {
        if c.is_ascii_alphanumeric() || c == '_' {
            out.push(c);
        } else {
            break;
        }
    }
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

fn type_end(text: &str, start: usize) -> usize {
    let mut depth: i32 = 0;
    for (offset, c) in text[start..].char_indices() {
        match c {
            '<' | '(' => depth += 1,
            '>' | ')' => depth = depth.saturating_sub(1),
            '{' | ';' if depth == 0 => return start + offset,
            _ => {}
        }
    }
    text.len()
}

fn split_top(text: &str, sep: char) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut depth: i32 = 0;
    for (offset, c) in text.char_indices() {
        match c {
            '<' | '(' => depth += 1,
            '>' | ')' => depth = depth.saturating_sub(1),
            _ if c == sep && depth == 0 => {
                parts.push(&text[start..offset]);
                start = offset + c.len_utf8();
            }
            _ => {}
        }
    }
    parts.push(&text[start..]);
    parts
}

fn split_once_top(text: &str, sep: char) -> Option<(&str, &str)> {
    let mut depth: i32 = 0;
    for (offset, c) in text.char_indices() {
        match c {
            '<' | '(' => depth += 1,
            '>' | ')' => depth = depth.saturating_sub(1),
            _ if c == sep && depth == 0 => {
                return Some((&text[..offset], &text[offset + c.len_utf8()..]));
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn types_and_bindings_follow_the_table() {
        assert_eq!(hex_type("String").unwrap(), "string");
        assert_eq!(hex_type("&str").unwrap(), "string");
        assert_eq!(hex_type("&'a str").unwrap(), "string");
        assert_eq!(hex_type("Vec<u8>").unwrap(), "array<u8>");
        assert_eq!(
            hex_type("Result<Vec<u8>, String>").unwrap(),
            "result<array<u8>, string>"
        );
        assert_eq!(hex_type("Option<i32>").unwrap(), "option<i32>");
        assert_eq!(hex_type("f64").unwrap(), "float");
        assert_eq!(hex_type("std::string::String").unwrap(), "string");
        assert!(hex_type("bool").is_err());

        let src = r#"
            /// docs
            #[export]
            pub fn slugify(title: String) -> String { title }

            #[export]
            pub fn resize_image(bytes: Vec<u8>, width: u32) -> Result<Vec<u8>, String> {
                Ok(bytes)
            }

            #[cfg(test)]
            #[export]
            pub fn hidden(n: i32) -> i32 { n }
        "#;
        let clean = strip_noise(src);
        let header = parse_fn(
            &clean,
            skip_ws_and_attrs(&clean, clean.find("#[export]").unwrap() + 9),
        )
        .unwrap();
        assert_eq!(header.name, "slugify");
        assert_eq!(header.params, vec!["String"]);
        assert_eq!(header.ret, "String");
    }

    #[test]
    fn staticlib_path_is_the_archive() {
        let line = r#"{"reason":"compiler-artifact","filenames":["/tmp/libnative.rlib","/tmp/libnative.a"]}"#;
        assert_eq!(
            staticlib_path(line).unwrap(),
            PathBuf::from("/tmp/libnative.a")
        );
    }
}
