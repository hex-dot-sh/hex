//! `hex doc`: static HTML for the public items of this package, its
//! dependencies, and `std` (overview, D75, T113).
//!
//! Each module is one page in `target/doc/`, with the signature, the
//! `/** */` comment, and any `example...` from the module's `_test.hex`. A name in a
//! signature links to the type it names.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use hex_syntax::ast::{Item, ItemKind, Visibility};
use hex_syntax::{Diagnostic, SourceFile, Span};
use hex_types::loader::DepRoot;
use hex_types::resolve::{PRELUDE_FILE, STDLIB_MODULES};
use hex_types::types::{CtorPayload, DeclBody, Printer, Type, TypeDecl};
use hex_types::{
    check, doc_examples, module_name, resolve_modules, Checked, DefId, Loader, PackageLoader,
    Resolution,
};

use crate::build;
use crate::cli::{self, FAILED};
use crate::package::{self, Package};

const USAGE: &str = "hex doc";

pub const HELP: &str = "\
hex doc - write HTML documentation

Usage: hex doc

In a directory that has `hex.toml`, writes one HTML page per module to
`target/doc/`: this package, its dependencies, and `std`. A page lists each
`pub` item with its signature, its `/** */` comment, and an `example...`
from the module's `_test.hex` (`exampleSplit` belongs to `split`).
";

pub fn run(args: &[String]) -> ExitCode {
    if cli::wants_help(args) {
        return cli::help(HELP);
    }
    if let Some(arg) = args.first() {
        return cli::usage_error("doc", &format!("unknown argument `{arg}`"), USAGE);
    }
    let pkg = match package::load(Path::new(".")) {
        Ok(Some(pkg)) => pkg,
        Ok(None) => return cli::usage_error("doc", "run it in a directory with `hex.toml`", USAGE),
        Err(status) => return ExitCode::from(status),
    };
    match write(&pkg) {
        Ok(index) => {
            println!("wrote {index}");
            ExitCode::SUCCESS
        }
        Err(status) => ExitCode::from(status),
    }
}

fn write(pkg: &Package) -> Result<String, u8> {
    let src = pkg
        .main
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("src"));
    let mut modules = Vec::new();
    collect(&src, &[], &mut modules);
    for dep in &pkg.deps {
        collect(&dep.src, std::slice::from_ref(&dep.module), &mut modules);
    }
    for name in STDLIB_MODULES {
        modules.push(vec![(*name).to_string()]);
    }
    modules.sort();
    modules.dedup();

    let root = SourceFile::new("<doc>", "");
    let mut loader = PackageLoader {
        root: src,
        deps: pkg.deps.clone(),
    };
    let res = resolve_modules(&root, &mut loader, &modules);
    let checked = check(
        &hex_syntax::ast::SourceModule {
            doc: None,
            items: Vec::new(),
        },
        &res,
    );
    let files: Vec<&SourceFile> = std::iter::once(&root)
        .chain(res.files.iter().map(|file| &file.file))
        .collect();
    let diagnostics: Vec<&Diagnostic> =
        res.diagnostics.iter().chain(&checked.diagnostics).collect();
    let errors = build::report(&diagnostics, &files);
    if errors > 0 {
        return Err(build::failed(Path::new(&pkg.name), errors));
    }

    let mut loader = PackageLoader {
        root: pkg
            .main
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("src")),
        deps: pkg.deps.clone(),
    };
    let pages = pages(&res, &checked, &pkg.name, &pkg.deps, &mut loader);
    let out = PathBuf::from("target/doc");
    if out.exists() {
        fs::remove_dir_all(&out).map_err(|e| {
            eprintln!(
                "hex: cannot clear `{}`: {}",
                out.display(),
                cli::io_text(&e)
            );
            FAILED
        })?;
    }
    let mut index = index_page(&pkg.name, &pages);
    // The index is written after the pages so a reader of the snapshot sees
    // the same links the pages use.
    for page in &pages {
        let path = out.join(&page.group).join(&page.file);
        fs::create_dir_all(path.parent().unwrap()).map_err(|e| {
            eprintln!(
                "hex: cannot create `{}`: {}",
                path.display(),
                cli::io_text(&e)
            );
            FAILED
        })?;
        fs::write(&path, page_html(&pkg.name, page, &pages)).map_err(|e| {
            eprintln!(
                "hex: cannot write `{}`: {}",
                path.display(),
                cli::io_text(&e)
            );
            FAILED
        })?;
    }
    let index_path = out.join("index.html");
    index.push('\n');
    fs::write(&index_path, index).map_err(|e| {
        eprintln!(
            "hex: cannot write `{}`: {}",
            index_path.display(),
            cli::io_text(&e)
        );
        FAILED
    })?;
    Ok(index_path.display().to_string())
}

fn collect(dir: &Path, prefix: &[String], out: &mut Vec<Vec<String>>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = entries.filter_map(|entry| entry.ok()).collect();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') || name == "target" {
            continue;
        }
        let path = entry.path();
        if path.is_dir() {
            let mut next = prefix.to_vec();
            next.push(module_name(&name));
            collect(&path, &next, out);
        } else if name.ends_with(".hex") && !name.ends_with("_test.hex") {
            let mut module = prefix.to_vec();
            module.push(module_name(&name));
            out.push(module);
        }
    }
}

struct Page {
    group: String,
    /// `Greet` or `Net.Http`.
    module: String,
    file: String,
    /// The `/*** */` at the top of the module's file, without its markers.
    doc: Option<String>,
    examples: Vec<String>,
    items: Vec<DocItem>,
}

struct DocItem {
    anchor: String,
    signature: String,
    doc: Option<String>,
    examples: Vec<String>,
}

fn pages(
    res: &Resolution,
    checked: &Checked,
    package: &str,
    deps: &[DepRoot],
    loader: &mut PackageLoader,
) -> Vec<Page> {
    let mut pages = Vec::new();
    for loaded in &res.files {
        let group = group_of(loaded.id, &loaded.path, res, package, deps);
        let module = if loaded.path.is_empty() {
            continue;
        } else {
            loaded.path.join(".")
        };
        let Some(members) = res.modules.get(&loaded.def) else {
            continue;
        };
        let mut examples: HashMap<String, Vec<String>> = HashMap::new();
        if group == package {
            if let Some((name, text)) = loader.test_file(&loaded.path) {
                let _ = name;
                for (item, source) in doc_examples(&text) {
                    examples.entry(item).or_default().push(source);
                }
            }
        }
        let module_examples = examples.remove("").unwrap_or_default();
        let mut items = Vec::new();
        render_members(
            res,
            checked,
            &loaded.module.items,
            members,
            &examples,
            "",
            &mut items,
        );
        if items.is_empty() && module_examples.is_empty() {
            continue;
        }
        let doc = loaded
            .module
            .doc
            .map(|span| doc_text(&loaded.file, span))
            .filter(|text| !text.is_empty());
        pages.push(Page {
            group,
            file: format!("{module}.html"),
            module,
            doc,
            examples: module_examples,
            items,
        });
    }
    let rank = |group: &str| -> u8 {
        if group == package {
            0
        } else if group == "std" {
            2
        } else {
            1
        }
    };
    pages.sort_by(|a, b| {
        (rank(&a.group), &a.group, &a.module).cmp(&(rank(&b.group), &b.group, &b.module))
    });
    pages
}

fn group_of(id: u32, path: &[String], res: &Resolution, package: &str, deps: &[DepRoot]) -> String {
    if res.stdlib_files.contains(&id) {
        return "std".to_string();
    }
    if let Some(first) = path.first() {
        if let Some(dep) = deps.iter().find(|dep| &dep.module == first) {
            return dep.module.replace('/', ".");
        }
    }
    package.replace('/', ".")
}

fn render_members(
    res: &Resolution,
    checked: &Checked,
    items: &[Item],
    members: &hex_types::Members,
    examples: &HashMap<String, Vec<String>>,
    prefix: &str,
    out: &mut Vec<DocItem>,
) {
    let mut ids: Vec<DefId> = members
        .values
        .iter()
        .chain(&members.types)
        .chain(&members.modules)
        .map(|(_, id)| *id)
        .collect();
    ids.sort_by_key(|id| res.def(*id).span.map(|span| span.start).unwrap_or(0));
    ids.dedup();
    for id in ids {
        let def = res.def(id);
        if def.visibility != Visibility::Public {
            continue;
        }
        let anchor = if prefix.is_empty() {
            def.name.clone()
        } else {
            format!("{prefix}.{}", def.name)
        };
        let signature = signature(res, checked, id);
        let doc = def
            .span
            .and_then(|span| find_item(items, span))
            .and_then(|item| item.doc)
            .map(|span| {
                doc_text(
                    &res.files.iter().find(|f| f.id == def.file).unwrap().file,
                    span,
                )
            });
        // The file of a nested item is the enclosing file module. `def.file`
        // points at it for items declared there.
        let own_examples = examples.get(&def.name).cloned().unwrap_or_default();
        match def.kind {
            hex_types::DefKind::Module | hex_types::DefKind::Trait => {
                out.push(DocItem {
                    anchor,
                    signature,
                    doc,
                    examples: own_examples,
                });
                if let Some(inner) = res.modules.get(&id) {
                    let nested = if prefix.is_empty() {
                        def.name.clone()
                    } else {
                        format!("{prefix}.{}", def.name)
                    };
                    render_members(res, checked, items, inner, examples, &nested, out);
                }
            }
            _ => out.push(DocItem {
                anchor,
                signature,
                doc,
                examples: own_examples,
            }),
        }
    }
}

fn find_item(items: &[Item], span: Span) -> Option<&Item> {
    for item in items {
        if item.span.start <= span.start && span.end <= item.span.end {
            let nested = match &item.kind {
                ItemKind::Module { items, .. }
                | ItemKind::Trait { members: items, .. }
                | ItemKind::Impl { items, .. } => find_item(items, span),
                _ => None,
            };
            return nested.or(Some(item));
        }
    }
    None
}

fn doc_text(file: &SourceFile, span: Span) -> String {
    hex_syntax::doc_text(file.slice(span))
}

fn signature(res: &Resolution, checked: &Checked, id: DefId) -> String {
    let def = res.def(id);
    let label = |id: DefId| type_label(res, id);
    let mut printer = Printer::new(&label).with_names(checked.var_names.clone());
    match def.kind {
        hex_types::DefKind::Value { .. } => match checked.def_types.get(&id) {
            Some(scheme) => format!("let {}: {}", def.name, printer.print_scheme(scheme)),
            None => format!("let {}", def.name),
        },
        hex_types::DefKind::Type => match checked.types.get(&id) {
            Some(decl) => type_signature(checked, decl, &mut printer),
            None => format!("type {}", def.name),
        },
        hex_types::DefKind::Trait => trait_head(res, id, &def.name),
        hex_types::DefKind::Module => format!("module {}", def.name),
        hex_types::DefKind::Constructor | hex_types::DefKind::TypeVar => def.name.clone(),
    }
}

fn type_signature(checked: &Checked, decl: &TypeDecl, printer: &mut Printer<'_>) -> String {
    let params = if decl.params.is_empty() {
        String::new()
    } else {
        let names: Vec<String> = decl
            .params
            .iter()
            .map(|var| printer.print(&Type::Var(*var)))
            .collect();
        format!("<{}>", names.join(", "))
    };
    let kind = if decl.opaque { "opaque type" } else { "type" };
    if decl.opaque {
        return format!("{kind} {}{params}", decl.name);
    }
    match &decl.body {
        DeclBody::Alias(ty) => format!("{kind} {}{params} = {}", decl.name, printer.print(ty)),
        DeclBody::Record(fields) => {
            let fields: Vec<String> = fields
                .iter()
                .map(|field| {
                    let mut text = String::new();
                    if field.mutable {
                        text.push_str("mut ");
                    }
                    text.push_str(&field.name);
                    if field.optional {
                        text.push('?');
                    }
                    text.push_str(": ");
                    text.push_str(&printer.print(&field.ty));
                    text
                })
                .collect();
            format!("{kind} {}{params} = {{ {} }}", decl.name, fields.join(", "))
        }
        DeclBody::Variant(ctors) => {
            let ctors: Vec<String> = ctors
                .iter()
                .map(|ctor| match &ctor.payload {
                    CtorPayload::None => format!("| {}", ctor.name),
                    CtorPayload::Tuple(types) => {
                        let types: Vec<String> = types.iter().map(|ty| printer.print(ty)).collect();
                        format!("| {}({})", ctor.name, types.join(", "))
                    }
                    CtorPayload::Record => match checked.types.get(&ctor.id) {
                        Some(TypeDecl {
                            body: DeclBody::Record(fields),
                            ..
                        }) => {
                            let fields: Vec<String> = fields
                                .iter()
                                .map(|field| {
                                    format!("{}: {}", field.name, printer.print(&field.ty))
                                })
                                .collect();
                            format!("| {}({{ {} }})", ctor.name, fields.join(", "))
                        }
                        _ => format!("| {}({{ ... }})", ctor.name),
                    },
                })
                .collect();
            format!("{kind} {}{params} =\n  {}", decl.name, ctors.join("\n  "))
        }
    }
}

fn trait_head(res: &Resolution, id: DefId, name: &str) -> String {
    let params = res.traits.get(&id).map(|info| {
        info.params
            .iter()
            .map(|param| res.def(*param).name.clone())
            .collect::<Vec<_>>()
    });
    match params {
        Some(params) if !params.is_empty() => format!("trait {name}<{}>", params.join(", ")),
        _ => format!("trait {name}"),
    }
}

fn type_label(res: &Resolution, id: DefId) -> String {
    let def = res.def(id);
    if def.file == PRELUDE_FILE {
        return def.name.clone();
    }
    res.type_path(id, u32::MAX)
}

fn index_page(package: &str, pages: &[Page]) -> String {
    let mut out =
        String::from("<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n");
    out.push_str(&format!("<title>{}</title>\n", escape(package)));
    out.push_str(STYLE);
    out.push_str("</head>\n<body>\n");
    out.push_str(&format!("<h1>{}</h1>\n", escape(package)));
    let mut group = String::new();
    for page in pages {
        if page.group != group {
            group = page.group.clone();
            out.push_str(&format!("<h2>{}</h2>\n<ul>\n", escape(&group)));
        }
        out.push_str(&format!(
            "<li><a href=\"{}/{}\">{}</a></li>\n",
            escape(&page.group),
            escape(&page.file),
            escape(&page.module)
        ));
        if pages
            .get(
                pages
                    .iter()
                    .position(|other| std::ptr::eq(other, page))
                    .unwrap()
                    + 1,
            )
            .is_none_or(|next| next.group != page.group)
        {
            out.push_str("</ul>\n");
        }
    }
    out.push_str("</body>\n</html>\n");
    out
}

fn page_html(package: &str, page: &Page, pages: &[Page]) -> String {
    let links = link_map(pages);
    let mut out =
        String::from("<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n");
    out.push_str(&format!(
        "<title>{} — {}</title>\n",
        escape(&page.module),
        escape(package)
    ));
    out.push_str(STYLE);
    out.push_str("</head>\n<body>\n");
    out.push_str(&format!(
        "<p><a href=\"../index.html\">{}</a> / {}</p>\n",
        escape(package),
        escape(&page.group)
    ));
    out.push_str(&format!("<h1>{}</h1>\n", escape(&page.module)));
    if let Some(doc) = &page.doc {
        out.push_str("<div class=\"doc\">");
        out.push_str(&escape(doc));
        out.push_str("</div>\n");
    }
    for source in &page.examples {
        out.push_str("<pre class=\"example\">");
        out.push_str(&escape(source));
        out.push_str("</pre>\n");
    }
    for item in &page.items {
        out.push_str(&format!("<h2 id=\"{}\">", escape(&item.anchor)));
        out.push_str(&linkify(&item.signature, &page.group, &page.file, &links));
        out.push_str("</h2>\n");
        if let Some(doc) = &item.doc {
            if !doc.is_empty() {
                out.push_str("<div class=\"doc\">");
                out.push_str(&escape(doc));
                out.push_str("</div>\n");
            }
        }
        for source in &item.examples {
            out.push_str("<pre class=\"example\">");
            out.push_str(&escape(source));
            out.push_str("</pre>\n");
        }
    }
    out.push_str("</body>\n</html>\n");
    out
}

struct Link {
    group: String,
    file: String,
    anchor: String,
}

fn link_map(pages: &[Page]) -> HashMap<String, Link> {
    let mut map = HashMap::new();
    for page in pages {
        for item in &page.items {
            let key = format!("{}.{}", page.module, item.anchor);
            map.insert(
                key,
                Link {
                    group: page.group.clone(),
                    file: page.file.clone(),
                    anchor: item.anchor.clone(),
                },
            );
        }
    }
    map
}

fn linkify(text: &str, group: &str, file: &str, links: &HashMap<String, Link>) -> String {
    let mut keys: Vec<&str> = links.keys().map(String::as_str).collect();
    keys.sort_by_key(|key| std::cmp::Reverse(key.len()));
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let rest: String = chars[i..].iter().collect();
        let found = keys.iter().find_map(|key| {
            if !rest.starts_with(key) {
                return None;
            }
            let end = i + key.chars().count();
            let before_ok = i == 0 || !is_name(chars[i - 1]);
            let after_ok = end >= chars.len() || !is_name(chars[end]);
            (before_ok && after_ok).then_some((*key, end))
        });
        if let Some((key, end)) = found {
            let link = &links[key];
            let href = if link.group == group && link.file == file {
                format!("#{}", escape(&link.anchor))
            } else {
                format!(
                    "../{}/{}#{}",
                    escape(&link.group),
                    escape(&link.file),
                    escape(&link.anchor)
                )
            };
            out.push_str(&format!("<a href=\"{href}\">{}</a>", escape(key)));
            i = end;
        } else {
            out.push_str(&escape(&chars[i].to_string()));
            i += 1;
        }
    }
    out
}

fn is_name(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '.'
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

const STYLE: &str = "\
<style>
body { font: 16px/1.5 sans-serif; max-width: 46rem; margin: 2rem auto; padding: 0 1rem; }
pre, code, h2 { font-family: ui-monospace, monospace; }
h2 { font-size: 1rem; font-weight: 600; white-space: pre-wrap; }
pre { background: #f4f4f4; padding: 0.75rem; overflow: auto; }
.doc { white-space: pre-wrap; }
a { color: #0645ad; }
</style>
";
