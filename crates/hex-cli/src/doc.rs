//! `hex doc`: static HTML for the public items of this package, its
//! dependencies, and `std` (overview, D75, T113).
//!
//! Each module is one page in `target/doc/`, with the signature, the
//! `/** */` comment, and any `example...` from the module's `.test.hex`. A name in a
//! signature links to the type it names. A comment is Markdown (reference
//! §1) and is shown as such (D211 (e), DOC6).
//!
//! `hex doc --json` writes the same modules and items as one file,
//! `target/doc/doc.json`, for programs to read (D211, DOC5).

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use hex_syntax::ast::{Item, ItemKind, TypeBody, Visibility};
use hex_syntax::{Diagnostic, SourceFile, Span};
use hex_types::loader::DepRoot;
use hex_types::resolve::{ModuleOrigin, PRELUDE_FILE};
use hex_types::types::{CtorPayload, DeclBody, Printer, Type, TypeDecl};
use hex_types::{
    check, doc_examples, resolve_modules, Checked, DefId, Loader, Modules, PackageLoader,
    Resolution,
};
use pulldown_cmark::{Alignment, CodeBlockKind, Event, LinkType, Options, Parser, Tag, TagEnd};

use crate::build;
use crate::cli::{self, FAILED};
use crate::package::{self, Package};

const USAGE: &str = "hex doc [--json]";

pub const HELP: &str = "\
hex doc - write HTML documentation

Usage: hex doc [--json]

In a directory that has `hex.toml`, writes one HTML page per module to
`target/doc/`: this package, its dependencies, and `std`. A page lists each
`pub` item with its signature, its `/** */` comment, and an `example...`
from the module's `.test.hex` (`exampleSplit` belongs to `split`).

--json  Write `target/doc/doc.json` instead, for programs to read, and no
        HTML. The same modules and items, in this shape (`version` is 1
        and may change before v0.1):

  {\"version\": 1, \"package\": name, \"modules\": [module]}
  module: group (the package, a dependency, or `std`), module, origin
    (null, or {kind: \"core\" | \"builtin\" | \"tests\", path} where `path` is
    `hex/http` for builtin and null otherwise), hidden, doc (Markdown or
    null), examples (array of source text), items
  item: name (also its anchor), kind (`let`, `type`, `trait` or
    `module`), signature (text), links, doc, examples, and for a type
    with a constructor that has a doc comment, constructors
  constructor: name, signature (`Paid(int)`), doc (Markdown)
  link: start and end (byte offsets into `signature`, as `String.slice`
    counts them; `None` when a bound falls inside a character), group, module, item: the item the name points to
";

pub fn run(args: &[String]) -> ExitCode {
    if cli::wants_help(args) {
        return cli::help(HELP);
    }
    let mut json = false;
    for arg in args {
        match arg.as_str() {
            "--json" => json = true,
            _ => return cli::usage_error("doc", &format!("unknown argument `{arg}`"), USAGE),
        }
    }
    let pkg = match package::load(Path::new(".")) {
        Ok(Some(pkg)) => pkg,
        Ok(None) => return cli::usage_error("doc", "run it in a directory with `hex.toml`", USAGE),
        Err(status) => return ExitCode::from(status),
    };
    match write(&pkg, json) {
        Ok(index) => {
            println!("wrote {index}");
            ExitCode::SUCCESS
        }
        Err(status) => ExitCode::from(status),
    }
}

fn write(pkg: &Package, json: bool) -> Result<String, u8> {
    let src = pkg
        .main
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("src"));
    // Every module of the package and of its dependencies, wherever its
    // file is in `src/`.
    // A file named `x_test.hex`, as test files were, has no examples to
    // show until it is renamed.
    crate::native::write_bindings(src.parent().unwrap_or(Path::new(".")), &pkg.mounts.deps)
        .map_err(|message| {
            eprintln!("hex: {message}");
            FAILED
        })?;
    let listed = Modules::read(&src);
    let shown = src.strip_prefix(".").unwrap_or(&src);
    let mut misnamed = listed.old_test_errors(shown);
    misnamed.extend(listed.twice_errors(shown));
    if !misnamed.is_empty() {
        for error in &misnamed {
            eprintln!("hex: {error}");
        }
        return Err(FAILED);
    }
    let mut modules: Vec<Vec<String>> = (listed.names())
        .map(|module| vec![module.to_string()])
        .collect();
    for dep in &pkg.mounts.deps {
        let listed = Modules::read(&dep.src);
        modules.extend((listed.names()).map(|module| vec![dep.module.clone(), module.to_string()]));
    }
    // The modules that ship with the compiler are read with them, also
    // those whose name a module of the package has.
    modules.sort();
    modules.dedup();

    let root = SourceFile::new("<doc>", "");
    let mut loader = PackageLoader::new(src, &pkg.mounts);
    let mut res = resolve_modules(&root, &mut loader, &modules);
    let checked = check(
        &hex_syntax::ast::SourceModule {
            doc: None,
            items: Vec::new(),
        },
        &mut res,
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

    let mut loader = PackageLoader::new(
        pkg.main
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("src")),
        &pkg.mounts,
    );
    let pages = pages(&res, &checked, &pkg.name, &pkg.mounts.deps, &mut loader);
    let out = PathBuf::from("target/doc");
    if json {
        // Only the one file: the HTML of an earlier `hex doc` stays.
        let path = out.join("doc.json");
        fs::create_dir_all(&out).map_err(|e| {
            eprintln!(
                "hex: cannot create `{}`: {}",
                out.display(),
                cli::io_text(&e)
            );
            FAILED
        })?;
        fs::write(&path, json_text(&pkg.name, &pages)).map_err(|e| {
            eprintln!(
                "hex: cannot write `{}`: {}",
                path.display(),
                cli::io_text(&e)
            );
            FAILED
        })?;
        return Ok(path.display().to_string());
    }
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

struct Page {
    group: String,
    /// `Greet`, or `Slugify.Text` in a dependency.
    module: String,
    file: String,
    /// For a module that ships with the compiler, what it is: a built-in
    /// module with its path, or a core module.
    shipped: Option<ModuleOrigin>,
    /// Whether a module of the package has this module's name, so that in
    /// the package the name is that one.
    hidden: bool,
    /// The `/*** */` at the top of the module's file, without its markers.
    doc: Option<String>,
    examples: Vec<String>,
    items: Vec<DocItem>,
}

struct DocItem {
    anchor: String,
    /// `let`, `type`, `trait`, `module`, `derive` or `impl`.
    kind: &'static str,
    signature: String,
    doc: Option<String>,
    examples: Vec<String>,
    /// The constructors of a variant that have a doc comment, in order.
    constructors: Vec<DocConstructor>,
}

/// A documented constructor of a type on the page.
struct DocConstructor {
    name: String,
    /// `Paid(int)`, as the type's signature shows it.
    signature: String,
    doc: String,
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
            res.file_modules[loaded.id as usize].clone()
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
        render_members(res, checked, members, &examples, "", &mut items);
        render_derives(res, checked, loaded, &mut items);
        if items.is_empty() && module_examples.is_empty() {
            continue;
        }
        let doc = loaded
            .module
            .doc
            .map(|span| doc_text(&loaded.file, span))
            .filter(|text| !text.is_empty());
        let shipped =
            (res.stdlib_files.contains(&loaded.id)).then(|| ModuleOrigin::of_stdlib(&module));
        let hidden = shipped.is_some()
            && (res.files.iter())
                .any(|other| other.path == loaded.path && !res.stdlib_files.contains(&other.id));
        pages.push(Page {
            group,
            file: format!("{module}.html"),
            module,
            shipped,
            hidden,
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
        let kind = match def.kind {
            hex_types::DefKind::Value { .. } => "let",
            hex_types::DefKind::Type => "type",
            hex_types::DefKind::Trait => "trait",
            hex_types::DefKind::Module => "module",
            // Not listed: only values, types, traits and modules are.
            hex_types::DefKind::Constructor | hex_types::DefKind::TypeVar => "let",
        };
        // An item brought in by `include` (the attributes of `Html`, the
        // selectors of `Htmx.Css`) is declared in another file: its comment
        // is read from that file, not from the page's.
        let declared = res.files.iter().find(|f| f.id == def.file).unwrap();
        let item = def
            .span
            .and_then(|span| find_item(&declared.module.items, span));
        let doc = item
            .and_then(|item| item.doc)
            .map(|span| doc_text(&declared.file, span));
        let constructors = match (def.kind, item) {
            (hex_types::DefKind::Type, Some(item)) => {
                documented_constructors(&declared.file, item, &def.name, &signature)
            }
            _ => Vec::new(),
        };
        // The file of a nested item is the enclosing file module. `def.file`
        // points at it for items declared there.
        let own_examples = examples.get(&def.name).cloned().unwrap_or_default();
        match def.kind {
            hex_types::DefKind::Module | hex_types::DefKind::Trait => {
                out.push(DocItem {
                    anchor,
                    kind,
                    signature,
                    doc,
                    examples: own_examples,
                    constructors,
                });
                if let Some(inner) = res.modules.get(&id) {
                    let nested = if prefix.is_empty() {
                        def.name.clone()
                    } else {
                        format!("{prefix}.{}", def.name)
                    };
                    render_members(res, checked, inner, examples, &nested, out);
                }
            }
            _ => out.push(DocItem {
                anchor,
                kind,
                signature,
                doc,
                examples: own_examples,
                constructors,
            }),
        }
    }
}

/// The `pub` derives written in Hex at the top of the file of `loaded`,
/// each with its `where` and its attributes, and the `impl` that a derive
/// written in Hex gives each `pub` type of the file, after the type (T411).
fn render_derives(
    res: &Resolution,
    checked: &Checked,
    loaded: &hex_types::resolve::LoadedFile,
    out: &mut Vec<DocItem>,
) {
    let label = |id: DefId| type_label(res, id);
    let mut printer = Printer::new(&label).with_names(checked.var_names.clone());
    for item in &loaded.module.items {
        let ItemKind::Derive(derive) = &item.kind else {
            continue;
        };
        if item.visibility != Visibility::Public {
            continue;
        }
        let end = derive.bounds.last().map_or(derive.head.end, |b| b.span.end);
        let mut signature = loaded
            .file
            .slice(Span::new(derive.head.start, end))
            .to_string();
        for member in &derive.items {
            let Some(marker) = (member.decorators.iter())
                .find(|d| matches!(d.name.segments.as_slice(), [n] if n.text == "attribute"))
            else {
                continue;
            };
            let ItemKind::Let(binding) = &member.kind else {
                continue;
            };
            let hex_syntax::ast::PatternKind::Var(name) = &binding.pattern.kind else {
                continue;
            };
            let ty = (res.bindings.get(&name.span))
                .and_then(|id| checked.def_types.get(id))
                .map(|scheme| format!(": {}", printer.print_scheme(scheme)))
                .unwrap_or_default();
            signature.push_str(&format!(
                "\n  {} let {}{ty}",
                loaded.file.slice(marker.span),
                name.text
            ));
        }
        out.push(DocItem {
            anchor: format!(
                "derive.{}.{}",
                derive.trait_ref.path.last().text,
                derive.shape.word()
            ),
            kind: "derive",
            signature,
            doc: item.doc.map(|span| doc_text(&loaded.file, span)),
            examples: Vec::new(),
            constructors: Vec::new(),
        });
    }
    for record in checked.impls.iter().filter(|i| i.self_var.is_some()) {
        let Type::Con(hex_types::TyCon::Named(type_def), _) = &record.for_type else {
            continue;
        };
        let def = res.def(*type_def);
        if def.file != loaded.id || def.visibility != Visibility::Public {
            continue;
        }
        let trait_name = res.def(record.trait_def).name.clone();
        let derive_name = res
            .files
            .iter()
            .find(|f| f.id == def.file)
            .map(|f| f.file.slice(record.span).to_string())
            .unwrap_or_else(|| trait_name.clone());
        let item = DocItem {
            anchor: format!("impl.{trait_name}.{}", def.name),
            kind: "impl",
            signature: format!("impl {trait_name} for {}", def.name),
            doc: Some(format!("From `@deriving({derive_name})`.")),
            examples: Vec::new(),
            constructors: Vec::new(),
        };
        // Right after its type.
        let at = (out
            .iter()
            .position(|i| i.kind == "type" && i.anchor == def.name))
        .map_or(out.len(), |i| i + 1);
        let at = at + out[at..].iter().take_while(|i| i.kind == "impl").count();
        out.insert(at, item);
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

/// The constructors of the type `name`, declared in `item`, that have a
/// doc comment that shows something, each with its line of the type's
/// `signature` (`| Paid(int)`) without the `|`. An opaque type shows none.
fn documented_constructors(
    file: &SourceFile,
    item: &Item,
    name: &str,
    signature: &str,
) -> Vec<DocConstructor> {
    let ItemKind::Type(type_item) = &item.kind else {
        return Vec::new();
    };
    if type_item.opaque {
        return Vec::new();
    }
    let Some(def) = type_item.defs.iter().find(|def| def.name.text == name) else {
        return Vec::new();
    };
    let TypeBody::Variant(ctors) = &def.body else {
        return Vec::new();
    };
    let lines: Vec<&str> = signature
        .lines()
        .filter_map(|line| line.trim_start().strip_prefix("| "))
        .collect();
    ctors
        .iter()
        .filter_map(|ctor| {
            let doc = doc_text(file, ctor.doc?);
            if doc.is_empty() {
                return None;
            }
            let own = ctor.name.text.as_str();
            let shown = lines.iter().find(|line| {
                line.strip_prefix(own)
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with('('))
            });
            Some(DocConstructor {
                name: own.to_string(),
                signature: shown.map_or_else(|| own.to_string(), |line| line.to_string()),
                doc,
            })
        })
        .collect()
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
        let (name, note) = listed(page);
        out.push_str(&format!(
            "<li><a href=\"{}/{}\">{name}</a>{note}</li>\n",
            escape(&page.group),
            escape(&page.file),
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

/// How the index lists `page`: the text of its link, and what follows
/// it. A built-in module is listed with its path, and one whose name a
/// module of the package has by that path alone, so that no two lines
/// have the same name.
fn listed(page: &Page) -> (String, String) {
    let name = escape(&page.module);
    match (&page.shipped, page.hidden) {
        (Some(ModuleOrigin::BuiltIn { path, .. }), false) => {
            (name, format!(" <code>{}</code>", escape(path)))
        }
        (Some(ModuleOrigin::BuiltIn { path, .. }), true) => (escape(path), String::new()),
        (Some(ModuleOrigin::Core), true) => (name, " (core module)".to_string()),
        (Some(ModuleOrigin::Tests), true) => (name, " (built in, for test files)".to_string()),
        _ => (name, String::new()),
    }
}

/// The line under the name of a module that ships with the compiler.
fn shipped_html(page: &Page) -> Option<String> {
    let mut out = match page.shipped.as_ref()? {
        ModuleOrigin::BuiltIn { path, .. } => {
            format!("Built-in module <code>{}</code>", escape(path))
        }
        ModuleOrigin::Core => "Core module".to_string(),
        ModuleOrigin::Tests => "Built-in module, for test files only".to_string(),
        _ => return None,
    };
    if page.hidden {
        out.push_str(&format!(
            ". In this package, <code>{}</code> is the package's own module",
            escape(&page.module)
        ));
    }
    Some(format!("<p class=\"origin\">{out}</p>\n"))
}

fn page_html(package: &str, page: &Page, pages: &[Page]) -> String {
    let links = link_map(pages, &page.group);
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
    if let Some(shipped) = shipped_html(page) {
        out.push_str(&shipped);
    }
    if let Some(doc) = &page.doc {
        push_doc(&mut out, doc, "module");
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
            push_doc(&mut out, doc, &item.anchor);
        }
        // The documented constructors of a type, each with its doc.
        if !item.constructors.is_empty() {
            out.push_str("<dl class=\"constructors\">\n");
            for ctor in &item.constructors {
                let anchor = format!("{}.{}", item.anchor, ctor.name);
                out.push_str(&format!("<dt id=\"{}\"><code>", escape(&anchor)));
                out.push_str(&linkify(&ctor.signature, &page.group, &page.file, &links));
                out.push_str("</code></dt>\n<dd>\n");
                push_doc(&mut out, &ctor.doc, &anchor);
                out.push_str("</dd>\n");
            }
            out.push_str("</dl>\n");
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
    module: String,
    file: String,
    anchor: String,
}

/// Where each `Module.item` is, for a page in `group`. Two modules may
/// have one name, a built-in one and one of the package: a name means the
/// module of the page's own group first, then the one that ships with the
/// compiler.
fn link_map(pages: &[Page], group: &str) -> HashMap<String, Link> {
    let rank = |page: &Page| -> u8 {
        if page.group == group {
            2
        } else if page.shipped.is_some() {
            1
        } else {
            0
        }
    };
    let mut ordered: Vec<&Page> = pages.iter().collect();
    ordered.sort_by_key(|page| rank(page));
    let mut map = HashMap::new();
    // A later page replaces an earlier one that has the same name.
    for page in ordered {
        for item in &page.items {
            let key = format!("{}.{}", page.module, item.anchor);
            map.insert(
                key,
                Link {
                    group: page.group.clone(),
                    module: page.module.clone(),
                    file: page.file.clone(),
                    anchor: item.anchor.clone(),
                },
            );
        }
    }
    map
}

fn linkify(text: &str, group: &str, file: &str, links: &HashMap<String, Link>) -> String {
    let mut out = String::new();
    let mut at = 0;
    for (start, end, key) in link_spans(text, links) {
        out.push_str(&escape(&text[at..start]));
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
        at = end;
    }
    out.push_str(&escape(&text[at..]));
    out
}

/// The names in `text` that `links` knows, as byte ranges (`String.slice`
/// counts bytes and returns `option`) with the key of each, in order and
/// not overlapping. The longest key wins where two start at one place.
fn link_spans<'a>(text: &str, links: &'a HashMap<String, Link>) -> Vec<(usize, usize, &'a str)> {
    let mut keys: Vec<&str> = links.keys().map(String::as_str).collect();
    keys.sort_by_key(|key| std::cmp::Reverse(key.len()));
    let mut spans = Vec::new();
    let mut at = 0;
    while at < text.len() {
        let rest = &text[at..];
        let found = keys.iter().find_map(|key| {
            if !rest.starts_with(key) {
                return None;
            }
            let end = at + key.len();
            let before_ok = text[..at].chars().next_back().is_none_or(|c| !is_name(c));
            let after_ok = text[end..].chars().next().is_none_or(|c| !is_name(c));
            (before_ok && after_ok).then_some((*key, end))
        });
        if let Some((key, end)) = found {
            spans.push((at, end, key));
            at = end;
        } else {
            at += rest.chars().next().map_or(1, char::len_utf8);
        }
    }
    spans
}

fn is_name(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '.'
}

/// A JSON value whose objects keep the order they are built in, so that
/// `doc.json` is the same text every time.
enum Json {
    Null,
    Bool(bool),
    Int(usize),
    Str(String),
    Array(Vec<Json>),
    Object(Vec<(&'static str, Json)>),
}

impl Json {
    fn text(value: &Option<String>) -> Json {
        value.clone().map_or(Json::Null, Json::Str)
    }

    fn strings(values: &[String]) -> Json {
        Json::Array(values.iter().cloned().map(Json::Str).collect())
    }

    fn scalar(&self) -> bool {
        !matches!(self, Json::Array(_) | Json::Object(_))
    }

    fn write(&self, out: &mut String, indent: usize) {
        match self {
            Json::Null => out.push_str("null"),
            Json::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Json::Int(n) => out.push_str(&n.to_string()),
            Json::Str(text) => out.push_str(&serde_json::to_string(text).unwrap()),
            Json::Array(values) if values.is_empty() => out.push_str("[]"),
            Json::Array(values) => {
                out.push_str("[\n");
                for (i, value) in values.iter().enumerate() {
                    out.push_str(&"  ".repeat(indent + 1));
                    value.write(out, indent + 1);
                    out.push_str(if i + 1 < values.len() { ",\n" } else { "\n" });
                }
                out.push_str(&"  ".repeat(indent));
                out.push(']');
            }
            // An object of plain values is one line.
            Json::Object(fields) if fields.iter().all(|(_, value)| value.scalar()) => {
                out.push('{');
                for (i, (key, value)) in fields.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    out.push_str(&format!("\"{key}\": "));
                    value.write(out, indent);
                }
                out.push('}');
            }
            Json::Object(fields) => {
                out.push_str("{\n");
                for (i, (key, value)) in fields.iter().enumerate() {
                    out.push_str(&"  ".repeat(indent + 1));
                    out.push_str(&format!("\"{key}\": "));
                    value.write(out, indent + 1);
                    out.push_str(if i + 1 < fields.len() { ",\n" } else { "\n" });
                }
                out.push_str(&"  ".repeat(indent));
                out.push('}');
            }
        }
    }
}

/// `doc.json` (D211): the modules and items `pages` holds, as the HTML
/// shows them.
fn json_text(package: &str, pages: &[Page]) -> String {
    let modules: Vec<Json> = pages
        .iter()
        .map(|page| {
            let links = link_map(pages, &page.group);
            let origin = match &page.shipped {
                Some(ModuleOrigin::BuiltIn { path, .. }) => Json::Object(vec![
                    ("kind", Json::Str("builtin".to_string())),
                    ("path", Json::Str(path.clone())),
                ]),
                Some(ModuleOrigin::Core) => Json::Object(vec![
                    ("kind", Json::Str("core".to_string())),
                    ("path", Json::Null),
                ]),
                Some(ModuleOrigin::Tests) => Json::Object(vec![
                    ("kind", Json::Str("tests".to_string())),
                    ("path", Json::Null),
                ]),
                _ => Json::Null,
            };
            let items: Vec<Json> = page
                .items
                .iter()
                .map(|item| {
                    let spans = link_spans(&item.signature, &links);
                    let spans = spans.into_iter().map(|(start, end, key)| {
                        let link = &links[key];
                        Json::Object(vec![
                            ("start", Json::Int(start)),
                            ("end", Json::Int(end)),
                            ("group", Json::Str(link.group.clone())),
                            ("module", Json::Str(link.module.clone())),
                            ("item", Json::Str(link.anchor.clone())),
                        ])
                    });
                    let doc = item.doc.clone().filter(|doc| !doc.is_empty());
                    let mut fields = vec![
                        ("name", Json::Str(item.anchor.clone())),
                        ("kind", Json::Str(item.kind.to_string())),
                        ("signature", Json::Str(item.signature.clone())),
                        ("links", Json::Array(spans.collect())),
                        ("doc", Json::text(&doc)),
                        ("examples", Json::strings(&item.examples)),
                    ];
                    // Only a type with a documented constructor has them.
                    if !item.constructors.is_empty() {
                        let constructors = item.constructors.iter().map(|ctor| {
                            Json::Object(vec![
                                ("name", Json::Str(ctor.name.clone())),
                                ("signature", Json::Str(ctor.signature.clone())),
                                ("doc", Json::Str(ctor.doc.clone())),
                            ])
                        });
                        fields.push(("constructors", Json::Array(constructors.collect())));
                    }
                    Json::Object(fields)
                })
                .collect();
            Json::Object(vec![
                ("group", Json::Str(page.group.clone())),
                ("module", Json::Str(page.module.clone())),
                ("origin", origin),
                ("hidden", Json::Bool(page.hidden)),
                ("doc", Json::text(&page.doc)),
                ("examples", Json::strings(&page.examples)),
                ("items", Json::Array(items)),
            ])
        })
        .collect();
    let mut out = String::new();
    Json::Object(vec![
        ("version", Json::Int(1)),
        ("package", Json::Str(package.to_string())),
        ("modules", Json::Array(modules)),
    ])
    .write(&mut out, 0);
    out.push('\n');
    out
}

/// The dialect of `Markdown` in the runtime (stdlib §6): CommonMark with
/// tables, strikethrough, task lists and footnotes.
fn markdown_options() -> Options {
    Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_FOOTNOTES
}

/// Adds the `<div class="doc">` of a comment to `out`, or nothing when the
/// comment shows nothing. `scope` keeps the footnote ids of one comment
/// apart from those of the others on the page.
fn push_doc(out: &mut String, doc: &str, scope: &str) {
    let html = markdown_html(doc, scope);
    if html.is_empty() {
        return;
    }
    out.push_str("<div class=\"doc\">\n");
    out.push_str(&html);
    out.push_str("</div>\n");
}

/// The HTML of a doc comment, which is Markdown. The page has its own
/// `h1` (the module) and `h2` (each item), so a heading of the comment is
/// two levels lower than it is written (`## Examples` is an `h4`; `h6`
/// is as low as HTML goes). Raw HTML is escaped, and so is a link whose
/// destination could run a script, as `Markdown.toHtml` does by default.
fn markdown_html(doc: &str, scope: &str) -> String {
    let mut out = String::new();
    // The alignment of each column of the table being written, and which
    // column the next cell is.
    let mut aligns: Vec<Alignment> = Vec::new();
    let mut column = 0;
    let mut in_head = false;
    // Inside an image the text is its `alt` and no tag is written.
    let mut in_image = false;
    for event in Parser::new_ext(doc, markdown_options()) {
        match event {
            Event::Start(_) if in_image => {}
            Event::End(end) if in_image && end != TagEnd::Image => {}
            Event::Start(Tag::Paragraph) => out.push_str("<p>"),
            Event::Start(Tag::Heading { level, .. }) => {
                out.push_str(&format!("<h{}>", (level as usize + 2).min(6)));
            }
            Event::Start(Tag::BlockQuote(_)) => out.push_str("<blockquote>\n"),
            Event::Start(Tag::CodeBlock(kind)) => {
                let lang = match &kind {
                    CodeBlockKind::Fenced(info) => info.split_whitespace().next().unwrap_or(""),
                    CodeBlockKind::Indented => "",
                };
                if lang.is_empty() {
                    out.push_str("<pre><code>");
                } else {
                    out.push_str(&format!("<pre><code class=\"language-{}\">", escape(lang)));
                }
            }
            Event::Start(Tag::HtmlBlock) => out.push_str("<p class=\"raw\">"),
            Event::Start(Tag::List(None)) => out.push_str("<ul>\n"),
            Event::Start(Tag::List(Some(1))) => out.push_str("<ol>\n"),
            Event::Start(Tag::List(Some(first))) => {
                out.push_str(&format!("<ol start=\"{first}\">\n"));
            }
            Event::Start(Tag::Item) => out.push_str("<li>"),
            Event::Start(Tag::FootnoteDefinition(label)) => {
                out.push_str(&format!(
                    "<div class=\"footnote\" id=\"{}\"><sup>{}</sup>\n",
                    footnote_id(scope, &label),
                    escape(&label)
                ));
            }
            Event::Start(Tag::Table(columns)) => {
                aligns = columns;
                out.push_str("<table>\n");
            }
            Event::Start(Tag::TableHead) => {
                in_head = true;
                column = 0;
                out.push_str("<thead><tr>");
            }
            Event::Start(Tag::TableRow) => {
                column = 0;
                out.push_str("<tr>");
            }
            Event::Start(Tag::TableCell) => {
                let name = if in_head { "th" } else { "td" };
                let align = match aligns.get(column) {
                    Some(Alignment::Left) => " style=\"text-align: left\"",
                    Some(Alignment::Center) => " style=\"text-align: center\"",
                    Some(Alignment::Right) => " style=\"text-align: right\"",
                    _ => "",
                };
                out.push_str(&format!("<{name}{align}>"));
            }
            Event::Start(Tag::Emphasis) => out.push_str("<em>"),
            Event::Start(Tag::Strong) => out.push_str("<strong>"),
            Event::Start(Tag::Strikethrough) => out.push_str("<del>"),
            Event::Start(Tag::Link {
                link_type,
                dest_url,
                title,
                ..
            }) => {
                let dest = if link_type == LinkType::Email {
                    format!("mailto:{dest_url}")
                } else {
                    dest_url.to_string()
                };
                out.push_str(&format!("<a href=\"{}\"", safe_url(&dest)));
                if !title.is_empty() {
                    out.push_str(&format!(" title=\"{}\"", escape(&title)));
                }
                out.push('>');
            }
            Event::Start(Tag::Image {
                dest_url, title, ..
            }) => {
                in_image = true;
                out.push_str(&format!("<img src=\"{}\"", safe_url(&dest_url)));
                if !title.is_empty() {
                    out.push_str(&format!(" title=\"{}\"", escape(&title)));
                }
                out.push_str(" alt=\"");
            }
            Event::Start(_) => {}
            Event::End(TagEnd::Paragraph) => out.push_str("</p>\n"),
            Event::End(TagEnd::Heading(level)) => {
                out.push_str(&format!("</h{}>\n", (level as usize + 2).min(6)));
            }
            Event::End(TagEnd::BlockQuote(_)) => out.push_str("</blockquote>\n"),
            Event::End(TagEnd::CodeBlock) => out.push_str("</code></pre>\n"),
            Event::End(TagEnd::HtmlBlock) => {
                out.truncate(out.trim_end_matches('\n').len());
                out.push_str("</p>\n");
            }
            Event::End(TagEnd::List(ordered)) => {
                out.push_str(if ordered { "</ol>\n" } else { "</ul>\n" });
            }
            Event::End(TagEnd::Item) => out.push_str("</li>\n"),
            Event::End(TagEnd::FootnoteDefinition) => out.push_str("</div>\n"),
            Event::End(TagEnd::Table) => out.push_str("</tbody></table>\n"),
            Event::End(TagEnd::TableHead) => {
                in_head = false;
                out.push_str("</tr></thead>\n<tbody>\n");
            }
            Event::End(TagEnd::TableRow) => out.push_str("</tr>\n"),
            Event::End(TagEnd::TableCell) => {
                column += 1;
                out.push_str(if in_head { "</th>" } else { "</td>" });
            }
            Event::End(TagEnd::Emphasis) => out.push_str("</em>"),
            Event::End(TagEnd::Strong) => out.push_str("</strong>"),
            Event::End(TagEnd::Strikethrough) => out.push_str("</del>"),
            Event::End(TagEnd::Link) => out.push_str("</a>"),
            Event::End(TagEnd::Image) => {
                in_image = false;
                out.push_str("\">");
            }
            Event::End(_) => {}
            // Raw HTML, in a block or inline, is text.
            Event::Text(text) | Event::Html(text) | Event::InlineHtml(text) => {
                out.push_str(&escape(&text));
            }
            Event::Code(text) if in_image => out.push_str(&escape(&text)),
            Event::Code(text) => out.push_str(&format!("<code>{}</code>", escape(&text))),
            Event::SoftBreak if in_image => out.push(' '),
            Event::SoftBreak => out.push('\n'),
            Event::HardBreak => out.push_str("<br>\n"),
            Event::Rule => out.push_str("<hr>\n"),
            Event::FootnoteReference(label) => {
                out.push_str(&format!(
                    "<sup class=\"footnote\"><a href=\"#{}\">{}</a></sup>",
                    footnote_id(scope, &label),
                    escape(&label)
                ));
            }
            Event::TaskListMarker(checked) => {
                let state = if checked { " checked" } else { "" };
                out.push_str(&format!("<input type=\"checkbox\" disabled{state}> "));
            }
            // Math, and the rest of what the options above leave off.
            _ => {}
        }
    }
    out
}

fn footnote_id(scope: &str, label: &str) -> String {
    format!("fn-{}-{}", escape(scope), escape(label))
}

/// A destination as an attribute value: `about:invalid` when it could run a
/// script or read a file of the reader, as `Markdown.toHtml` does:
/// `javascript:`, `vbscript:`, `file:`, and a `data:` that is not a PNG, GIF,
/// JPEG or WebP image. The list is longer than that of `Attr.href`
/// (`javascript:` and `vbscript:`), because the text is often someone
/// else's (D250).
fn safe_url(url: &str) -> String {
    // Browsers ignore whitespace and control characters inside a scheme.
    let compact: String = url
        .chars()
        .filter(|c| !c.is_whitespace() && !c.is_control())
        .flat_map(char::to_lowercase)
        .collect();
    let image = ["png", "gif", "jpeg", "webp"]
        .iter()
        .any(|kind| compact.starts_with(&format!("data:image/{kind}")));
    let unsafe_scheme = compact.starts_with("javascript:")
        || compact.starts_with("vbscript:")
        || compact.starts_with("file:")
        || (compact.starts_with("data:") && !image);
    if unsafe_scheme {
        "about:invalid".to_string()
    } else {
        escape(url)
    }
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
.doc h3, .doc h4, .doc h5, .doc h6 { font-size: 1rem; margin: 1rem 0 0.25rem; }
.doc :not(pre) > code { background: #f4f4f4; padding: 0 0.25em; }
.doc table { border-collapse: collapse; }
.doc th, .doc td { border: 1px solid #ccc; padding: 0.25rem 0.5rem; }
.doc blockquote { margin-left: 0; padding-left: 1rem; border-left: 3px solid #ccc; }
.doc .raw { font-family: ui-monospace, monospace; white-space: pre-wrap; }
a { color: #0645ad; }
</style>
";
