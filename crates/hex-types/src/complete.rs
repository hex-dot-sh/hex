//! Completion and signature help for an editor (T114).
//!
//! Code being typed often does not parse, so each query looks at the text
//! around the cursor first: a name being typed, the `.` of a module path or
//! a field, the `->` of a pipe, or the `(` of a call. When the cursor
//! starts a name with nothing typed yet, a placeholder name is put there,
//! so the line parses; the file is then checked as usual, and the resolver
//! records the names in scope at that spot
//! ([`crate::resolve::Resolution::scope_at`]).

use hex_syntax::{parse, SourceFile, Span};

use crate::check::check;
use crate::ide::{print_scheme, print_type, Analysis, SymbolKind};
use crate::loader::Loader;
use crate::reflect::LANGUAGE_DECORATORS;
use crate::resolve::{resolve_program_at, DefId, DefKind, Derive, ModuleOrigin, TEST_MODULES};
use crate::types::{substitute, DeclBody, Param, TyCon, Type};
use hex_syntax::ast::Visibility;

/// One completion an editor offers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Completion {
    /// What the list shows and filters on.
    pub label: String,
    pub kind: SymbolKind,
    /// The type, when it has one.
    pub detail: Option<String>,
    /// What replaces the name being typed.
    pub insert: String,
}

/// A module name a file may start a path with, and what it stands for in
/// that file's package.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModuleName {
    pub name: String,
    pub origin: ModuleOrigin,
}

/// The call around the cursor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignatureHelp {
    /// `resizeImage(bytes: array<u8>, width: u32) => result<...>`.
    pub label: String,
    /// Where each parameter is in `label`, as byte ranges.
    pub params: Vec<(u32, u32)>,
    /// The parameter the cursor is on.
    pub active: Option<usize>,
}

/// The name completion replaces, when nothing is typed yet.
const PLACEHOLDER: &str = "hexCompletion";

/// What the text before the cursor asks for.
#[derive(Debug, PartialEq)]
enum Context {
    /// A name on its own.
    Scope,
    /// After `Module.`, with the module path.
    Module(Vec<String>),
    /// After `value.`: the value ends at this offset.
    Field(u32),
    /// After `value->`: the value ends at this offset.
    Pipe(u32),
    /// In the parentheses of `@deriving(...)` (T411).
    Deriving,
    /// After `@`: a decorator, or an attribute of the derives named in the
    /// `@deriving(...)` that starts at this offset, if any (T411).
    Attribute(Option<u32>),
}

fn is_name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// The completions at byte `offset` of `text`, the file `name`. `modules`
/// are the module names the file may start a path with besides those in
/// scope and those that ship with the compiler: its package's files and
/// the names of its `hex.toml`. Each hides a built-in or core module of
/// the same name, which is then not offered.
pub fn complete(
    text: &str,
    offset: u32,
    name: &str,
    loader: &mut dyn Loader,
    modules: &[ModuleName],
) -> Vec<Completion> {
    let offset = (offset as usize).min(text.len());
    let before = &text[..offset];
    let start = before
        .char_indices()
        .rev()
        .take_while(|(_, c)| is_name_char(*c))
        .last()
        .map_or(offset, |(i, _)| i);
    let prefix = &text[start..offset];
    let context = context(text, start);
    let (probe_text, probe) = if prefix.is_empty() {
        (
            format!("{}{PLACEHOLDER}{}", &text[..offset], &text[offset..]),
            offset as u32,
        )
    } else {
        (text.to_string(), start as u32)
    };
    let preload: Vec<Vec<String>> = match context {
        Context::Pipe(_) => ["Array", "String", "Option", "Result", "Int", "Float"]
            .iter()
            .map(|m| vec![m.to_string()])
            .collect(),
        Context::Module(ref path) => vec![path.clone()],
        _ => Vec::new(),
    };
    let analysis = analyze_at(name, probe_text, probe, loader, &preload);
    let mut out = match &context {
        Context::Scope => scope_items(&analysis, modules),
        Context::Module(path) if outside_tests(&analysis, path) => Vec::new(),
        Context::Module(path) => module_items(&analysis, path),
        Context::Field(end) => field_items(&analysis, *end),
        Context::Pipe(end) => pipe_items(&analysis, *end),
        Context::Deriving => deriving_items(&analysis),
        Context::Attribute(deriving) => attribute_items(&analysis, *deriving, offset as u32),
    };
    let lower = prefix.to_lowercase();
    out.retain(|item| item.label.to_lowercase().starts_with(&lower) && item.label != PLACEHOLDER);
    out.sort_by(|a, b| a.label.cmp(&b.label));
    out.dedup_by(|a, b| a.label == b.label && a.insert == b.insert && a.kind == b.kind);
    out
}

/// What the text just before `start`, where the name being typed starts,
/// asks for.
fn context(text: &str, start: usize) -> Context {
    let before = &text[..start];
    if before.ends_with('@') {
        return Context::Attribute(deriving_above(before));
    }
    if let Some(open) = before.rfind("@deriving(") {
        let inside = &before[open + "@deriving(".len()..];
        let names = inside.chars().all(|c| is_name_char(c) || ", .".contains(c));
        let at_name = inside.trim_end().is_empty() || inside.trim_end().ends_with(',');
        if !inside.contains(')') && names && at_name {
            return Context::Deriving;
        }
    }
    if let Some(rest) = before.trim_end().strip_suffix("->") {
        return Context::Pipe(rest.trim_end().len() as u32);
    }
    let Some(rest) = before.strip_suffix('.') else {
        return Context::Scope;
    };
    let path_start = rest
        .char_indices()
        .rev()
        .take_while(|(_, c)| is_name_char(*c) || *c == '.')
        .last()
        .map_or(rest.len(), |(i, _)| i);
    let path = &rest[path_start..];
    if path.starts_with(|c: char| c.is_ascii_uppercase()) {
        let segments: Vec<String> = path.split('.').map(str::to_string).collect();
        if segments
            .iter()
            .all(|s| s.starts_with(|c: char| c.is_ascii_uppercase()))
        {
            return Context::Module(segments);
        }
    }
    Context::Field(rest.len() as u32)
}

fn analyze_at(
    name: &str,
    text: String,
    probe: u32,
    loader: &mut dyn Loader,
    preload: &[Vec<String>],
) -> Analysis {
    let file = SourceFile::new(name, text);
    let parsed = parse(&file);
    let mut resolution = resolve_program_at(&file, &parsed.module, loader, Some(probe), preload);
    let checked = check(&parsed.module, &mut resolution);
    Analysis {
        file,
        module: parsed.module,
        resolution,
        checked,
        diagnostics: Vec::new(),
    }
}

/// The completion for the definition `id`, named `label`.
fn item(analysis: &Analysis, label: &str, id: DefId, insert: String) -> Completion {
    let def = analysis.resolution.def(id);
    let scheme = analysis.checked.def_types.get(&id);
    let kind = match def.kind {
        DefKind::Value { .. } => match scheme.map(|s| &s.ty) {
            Some(Type::Fun(..)) => SymbolKind::Function,
            _ => SymbolKind::Variable,
        },
        DefKind::Constructor => SymbolKind::Constructor,
        DefKind::Type | DefKind::TypeVar => SymbolKind::Type,
        DefKind::Module => SymbolKind::Module,
        DefKind::Trait => SymbolKind::Trait,
    };
    let detail = match def.kind {
        DefKind::Value { .. } | DefKind::Constructor => scheme.map(|s| print_scheme(analysis, s)),
        DefKind::Trait => Some(format!("trait {}", def.name)),
        DefKind::Module => Some(format!("module {}", def.name)),
        _ => None,
    };
    Completion {
        label: label.to_string(),
        kind,
        detail,
        insert,
    }
}

/// The names in scope, and the modules a path may start with, each with
/// what it is: a module of the package, a name of its `hex.toml`, a
/// built-in module with its path, or a core module.
fn scope_items(analysis: &Analysis, modules: &[ModuleName]) -> Vec<Completion> {
    let mut out = Vec::new();
    // Where a variant is expected, its constructors and no others, also
    // those not in scope (D331 (2)).
    let expected = expected_ctors(analysis);
    for (name, id) in analysis.resolution.scope_at.iter().flatten() {
        let def = analysis.resolution.def(*id);
        if matches!(def.kind, DefKind::TypeVar | DefKind::Type) {
            continue;
        }
        if def.kind == DefKind::Constructor && expected.is_some() {
            continue;
        }
        out.push(item(analysis, name, *id, name.clone()));
    }
    for (name, id) in expected.into_iter().flatten() {
        out.push(item(analysis, &name, id, name.clone()));
    }
    // `Test` and `Bench` are modules in a test file only.
    let tests = crate::loader::is_test_file(analysis.file.name());
    let shipped = crate::stdlib::names()
        .filter(|module| tests || !TEST_MODULES.contains(module))
        .map(|module| (module, ModuleOrigin::of_stdlib(module)));
    // The package's names come first: a module that ships with the
    // compiler is not what a name means once the package has that name.
    let named = (modules.iter()).map(|module| (module.name.as_str(), module.origin.clone()));
    for (module, origin) in named.chain(shipped) {
        if out
            .iter()
            .any(|c| c.label == module && c.kind == SymbolKind::Module)
        {
            continue;
        }
        let detail = (origin.describe(module)).unwrap_or_else(|| format!("module {module}"));
        out.push(Completion {
            label: module.to_string(),
            kind: SymbolKind::Module,
            detail: Some(detail),
            insert: module.to_string(),
        });
    }
    out
}

/// The constructors of the variant expected where the name is typed, if
/// one is: a declared variant whose constructors the file may name,
/// `option` or `result`.
fn expected_ctors(analysis: &Analysis) -> Option<Vec<(String, DefId)>> {
    let prelude = |name: &str| {
        let defs = &analysis.resolution.defs;
        let index = (defs.iter()).position(|d| d.span.is_none() && d.name == name)?;
        Some((name.to_string(), DefId(index as u32)))
    };
    match analysis.checked.expected_at.as_ref()? {
        Type::Con(TyCon::Named(id), _) => {
            let decl = analysis.checked.types.get(id)?;
            let DeclBody::Variant(ctors) = &decl.body else {
                return None;
            };
            if decl.opaque && analysis.resolution.def(*id).file != 0 {
                return None;
            }
            Some(ctors.iter().map(|c| (c.name.clone(), c.id)).collect())
        }
        Type::Con(TyCon::Option, _) => ["Some", "None"].iter().map(|n| prelude(n)).collect(),
        Type::Con(TyCon::Result, _) => ["Ok", "Error"].iter().map(|n| prelude(n)).collect(),
        _ => None,
    }
}

/// Where the `@deriving(` of the type item an `@` at the end of `before`
/// is in starts: the last one above it, with at most one `type` between
/// them, which is that item's.
fn deriving_above(before: &str) -> Option<u32> {
    let open = before.rfind("@deriving(")?;
    let types = before[open..]
        .lines()
        .skip(1)
        .filter(|line| {
            let line = line.trim_start();
            let line = line.strip_prefix("pub ").unwrap_or(line);
            let line = line.strip_prefix("opaque ").unwrap_or(line);
            line.starts_with("type ")
        })
        .count();
    (types <= 1).then_some(open as u32)
}

/// The derives `@deriving(...)` may name (T411): the built-in ones, and
/// the traits with a derive written in Hex.
fn deriving_items(analysis: &Analysis) -> Vec<Completion> {
    let mut out: Vec<Completion> = (Derive::NAMES.iter())
        .map(|name| Completion {
            label: name.to_string(),
            kind: SymbolKind::Trait,
            detail: Some("built-in derive".to_string()),
            insert: name.to_string(),
        })
        .collect();
    let res = &analysis.resolution;
    let mut traits: Vec<DefId> = (res.user_derives.values())
        .filter(|d| d.file == 0 || d.visibility != Visibility::Private)
        .filter_map(|d| d.trait_def)
        // `Json` is above (T413).
        .filter(|t| !res.is_json_codec(*t))
        .collect();
    traits.sort();
    traits.dedup();
    for trait_def in traits {
        let def = res.def(trait_def);
        let name = if def.file == 0 {
            def.name.clone()
        } else {
            match res.file_modules.get(def.file as usize) {
                Some(module) if !module.is_empty() => format!("{module}.{}", def.name),
                _ => def.name.clone(),
            }
        };
        let shapes: Vec<&str> = (res.derive_blocks(trait_def).iter())
            .map(|b| b.shape.word())
            .collect();
        out.push(Completion {
            label: name.clone(),
            kind: SymbolKind::Trait,
            detail: Some(format!("derive {} for {}", def.name, shapes.join(" and "))),
            insert: name,
        });
    }
    out
}

/// What may follow `@` (T411): the decorators of the language, and the
/// attributes of the derives that the `@deriving(...)` at `deriving`
/// names, short.
fn attribute_items(analysis: &Analysis, deriving: Option<u32>, offset: u32) -> Vec<Completion> {
    let mut out: Vec<Completion> = (LANGUAGE_DECORATORS.iter())
        .map(|name| Completion {
            label: name.to_string(),
            kind: SymbolKind::Function,
            detail: Some("decorator of the language".to_string()),
            insert: name.to_string(),
        })
        .collect();
    let Some(open) = deriving else {
        return out;
    };
    let res = &analysis.resolution;
    let mut named: Vec<(Span, DefId)> = (res.derive_uses.iter())
        .filter(|(span, _)| open <= span.start && span.end <= offset)
        .map(|(span, id)| (*span, *id))
        .collect();
    named.sort_by_key(|(span, _)| span.start);
    for (_, id) in named {
        let Some(derive) = res.derive_of(id) else {
            continue;
        };
        match derive {
            Derive::User(trait_def) => {
                let trait_name = res.deriving_label(trait_def);
                for block in res.derive_blocks(trait_def) {
                    for attr in &block.attributes {
                        let ty = (analysis.checked.def_types.get(&attr.def))
                            .map(|scheme| print_scheme(analysis, scheme));
                        out.push(Completion {
                            label: attr.name.clone(),
                            kind: SymbolKind::Function,
                            detail: Some(match ty {
                                Some(ty) => format!("attribute of {trait_name}: {ty}"),
                                None => format!("attribute of {trait_name}"),
                            }),
                            insert: attr.name.clone(),
                        });
                    }
                }
            }
            builtin => {
                for schema in builtin.attributes() {
                    out.push(Completion {
                        label: schema.name.to_string(),
                        kind: SymbolKind::Function,
                        detail: Some(format!("attribute of {}", builtin.name())),
                        insert: schema.name.to_string(),
                    });
                }
            }
        }
    }
    out
}

/// Whether `path` names `Test`, `Bench` or `Fuzz` of the standard library
/// in a file that is no test file, where they are not modules.
fn outside_tests(analysis: &Analysis, path: &[String]) -> bool {
    let res = &analysis.resolution;
    if crate::loader::is_test_file(analysis.file.name()) || res.stdlib_files.contains(&0) {
        return false;
    }
    let Some(file) = module_def(analysis, path).map(|id| res.def(id).file) else {
        return false;
    };
    res.stdlib_files.contains(&file)
        && (res.file_modules.get(file as usize))
            .is_some_and(|module| TEST_MODULES.contains(&module.as_str()))
}

/// The module that `path` names: one in scope, or a loaded file module.
fn module_def(analysis: &Analysis, path: &[String]) -> Option<DefId> {
    let res = &analysis.resolution;
    let (first, rest) = path.split_first()?;
    let in_scope = res
        .scope_at
        .iter()
        .flatten()
        .find(|(name, id)| {
            name == first && matches!(res.def(*id).kind, DefKind::Module | DefKind::Trait)
        })
        .map(|(_, id)| *id);
    let mut found = in_scope;
    let mut used = 1;
    if found.is_none() {
        // The longest loaded file module that starts the path: `Slugify.Text`.
        for file in &res.files {
            let n = file.path.len();
            if n <= path.len()
                && n > 0
                && file.path.iter().zip(path).all(|(a, b)| a == b)
                && (found.is_none() || n > used)
            {
                found = Some(file.def);
                used = n;
            }
        }
        // A dependency is loaded under its own path, which may differ
        // from the name the file gives it (D80).
        if found.is_none() {
            for file in &res.files {
                if file.path.len() >= 2
                    && file.path.last() == path.last()
                    && file.path[1..].iter().zip(rest).all(|(a, b)| a == b)
                {
                    found = Some(file.def);
                    used = path.len();
                }
            }
        }
    }
    let mut module = found?;
    for segment in &path[used..] {
        module = res
            .modules
            .get(&module)?
            .get(crate::resolve::Ns::Module, segment)?;
    }
    Some(module)
}

/// Whether `def`, of another file, is offered there: not private, and not
/// what the standard library keeps for itself with `pub(package)`, such as
/// `Formal.registerVerify`, which the compiler calls.
fn offered(res: &crate::Resolution, def: &crate::Def) -> bool {
    match def.visibility {
        Visibility::Private => false,
        Visibility::Package => !res.stdlib_files.contains(&def.file),
        Visibility::Public => true,
    }
}

/// The public members of the module or trait `path`.
fn module_items(analysis: &Analysis, path: &[String]) -> Vec<Completion> {
    let res = &analysis.resolution;
    // No file is loaded under a name that `hex.toml` gives: the file being
    // completed resolved that path itself.
    let Some(module) = module_def(analysis, path).or(res.module_at) else {
        return Vec::new();
    };
    let Some(members) = res.modules.get(&module) else {
        return Vec::new();
    };
    let visible = |id: DefId| {
        let def = res.def(id);
        def.file == 0 || offered(res, def)
    };
    let mut out = Vec::new();
    for (name, id) in members
        .values
        .iter()
        .chain(&members.constructors)
        .chain(&members.modules)
        .chain(&members.types)
    {
        if visible(*id) {
            out.push(item(analysis, name, *id, name.clone()));
        }
    }
    out
}

/// The type of the expression that ends at `end`: the widest one.
fn type_ending_at(analysis: &Analysis, end: u32) -> Option<Type> {
    analysis
        .checked
        .expr_types
        .iter()
        .filter(|(span, _)| span.end == end && !span.is_empty())
        .max_by_key(|(span, _)| span.len())
        .map(|(_, ty)| ty.clone())
}

/// The fields of the record before `.`.
fn field_items(analysis: &Analysis, end: u32) -> Vec<Completion> {
    let Some(Type::Con(TyCon::Named(id), args)) = type_ending_at(analysis, end) else {
        return Vec::new();
    };
    let Some(decl) = analysis.checked.types.get(&id) else {
        return Vec::new();
    };
    let DeclBody::Record(fields) = &decl.body else {
        return Vec::new();
    };
    let map = decl.args_map(&args);
    fields
        .iter()
        .map(|field| Completion {
            label: field.name.clone(),
            kind: SymbolKind::Field,
            detail: Some(print_type(analysis, &substitute(&field.ty, &map))),
            insert: field.name.clone(),
        })
        .collect()
}

/// Whether a value of type `value` can be the first argument of a
/// parameter of type `param`: the same type constructor, or a variable.
fn fits(param: &Type, value: &Type) -> bool {
    match (param, value) {
        (Type::Var(_), _) => true,
        (Type::Con(a, _), Type::Con(b, _)) => a == b,
        (Type::Tuple(a), Type::Tuple(b)) => a.len() == b.len(),
        (Type::Fun(..), Type::Fun(..)) => true,
        _ => false,
    }
}

/// The functions whose first parameter takes the value before `->`: in
/// scope, and the public ones of the loaded modules.
fn pipe_items(analysis: &Analysis, end: u32) -> Vec<Completion> {
    let Some(value) = type_ending_at(analysis, end) else {
        return Vec::new();
    };
    let res = &analysis.resolution;
    let takes = |id: DefId| match analysis.checked.def_types.get(&id).map(|s| &s.ty) {
        Some(Type::Fun(params, _)) => params
            .iter()
            .find(|p: &&Param| p.label.is_none())
            .is_some_and(|p| fits(&p.ty, &value)),
        _ => false,
    };
    let exact = |id: DefId| match analysis.checked.def_types.get(&id).map(|s| &s.ty) {
        Some(Type::Fun(params, _)) => params
            .iter()
            .find(|p| p.label.is_none())
            .is_some_and(|p| !matches!(p.ty, Type::Var(_))),
        _ => false,
    };
    let mut out = Vec::new();
    for (name, id) in res.scope_at.iter().flatten() {
        if matches!(res.def(*id).kind, DefKind::Value { .. }) && takes(*id) {
            out.push(item(analysis, name, *id, name.clone()));
        }
    }
    for file in &res.files {
        let Some(members) = res.modules.get(&file.def) else {
            continue;
        };
        let module = &res.file_modules[file.id as usize];
        if module.is_empty() {
            continue;
        }
        for (name, id) in &members.values {
            let def = res.def(*id);
            if !offered(res, def) || !takes(*id) || !exact(*id) {
                continue;
            }
            let label = format!("{module}.{name}");
            out.push(item(analysis, &label, *id, label.clone()));
        }
    }
    out
}

/// The call that the cursor at byte `offset` of `text` is in, with the
/// parameter it is on.
pub fn signature_help(
    text: &str,
    offset: u32,
    name: &str,
    loader: &mut dyn Loader,
) -> Option<SignatureHelp> {
    let offset = (offset as usize).min(text.len());
    let code = code_mask(text);
    let (open, closers) = open_paren(text, &code, offset)?;
    let callee_end = text[..open].trim_end().len();
    let callee_start = text[..callee_end]
        .char_indices()
        .rev()
        .take_while(|(_, c)| is_name_char(*c) || *c == '.')
        .last()
        .map_or(callee_end, |(i, _)| i);
    if callee_start == callee_end {
        return None;
    }
    let callee = Span::new(callee_start as u32, callee_end as u32);
    let piped = text[..callee_start].trim_end().ends_with("->");
    let (index, label, given) = argument_at(text, &code, open + 1, offset);
    // A call left open is closed after the cursor, so the line parses.
    let probe_text = if closers.is_empty() {
        text.to_string()
    } else {
        format!(
            "{}{PLACEHOLDER}{closers}{}",
            &text[..offset],
            &text[offset..]
        )
    };
    let analysis = analyze_at(name, probe_text, callee_start as u32, loader, &[]);
    let last = callee_text_last(text, callee);
    let ty = analysis
        .resolution
        .uses
        .iter()
        .filter(|(span, _)| span.start >= last && span.end == callee.end)
        .find_map(|(span, id)| {
            analysis
                .checked
                .expr_types
                .get(span)
                .cloned()
                .or_else(|| analysis.checked.def_types.get(id).map(|s| s.ty.clone()))
        })?;
    let Type::Fun(params, ret) = ty else {
        return None;
    };
    let shown = &text[callee_start..callee_end];
    let mut label_text = format!("{shown}(");
    let mut ranges = Vec::new();
    for (i, param) in params.iter().enumerate() {
        if i > 0 {
            label_text.push_str(", ");
        }
        let start = label_text.len() as u32;
        let ty = print_type(&analysis, &param.ty);
        match &param.label {
            Some(name) if param.optional => label_text.push_str(&format!("~{name}: {ty}=?")),
            Some(name) => label_text.push_str(&format!("~{name}: {ty}")),
            None => label_text.push_str(&ty),
        }
        ranges.push((start, label_text.len() as u32));
    }
    label_text.push_str(&format!(") => {}", print_type(&analysis, &ret)));
    let positional: Vec<usize> = (0..params.len())
        .filter(|i| params[*i].label.is_none())
        .collect();
    let labeled_next = || {
        params.iter().position(|p| {
            p.label
                .as_ref()
                .is_some_and(|l| !given.iter().any(|g| g == l))
        })
    };
    let active = match label {
        // `~wid` while typing `~width`.
        Some(label) => params
            .iter()
            .position(|p| p.label.as_deref() == Some(label.as_str()))
            .or_else(|| {
                params.iter().position(|p| {
                    p.label
                        .as_ref()
                        .is_some_and(|l| l.starts_with(label.as_str()))
                })
            }),
        // Past the positional ones, the next label not given yet.
        None => {
            let index = index + usize::from(piped);
            positional.get(index).copied().or_else(labeled_next)
        }
    };
    Some(SignatureHelp {
        label: label_text,
        params: ranges,
        active,
    })
}

/// The start of the last segment of the callee path at `callee`.
fn callee_text_last(text: &str, callee: Span) -> u32 {
    let path = &text[callee.start as usize..callee.end as usize];
    callee.start + path.rfind('.').map_or(0, |i| i as u32 + 1)
}

/// Whether each byte of `text` is code rather than inside a string, a
/// char or a comment.
fn code_mask(text: &str) -> Vec<bool> {
    let bytes = text.as_bytes();
    let mut mask = vec![true; bytes.len()];
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'"' | b'`' => {
                let quote = bytes[i];
                let start = i;
                i += 1;
                while i < bytes.len() && bytes[i] != quote {
                    if bytes[i] == b'\\' {
                        i += 1;
                    }
                    i += 1;
                }
                for m in &mut mask[start..(i + 1).min(bytes.len())] {
                    *m = false;
                }
            }
            b'/' if bytes.get(i + 1) == Some(&b'/') => {
                let start = i;
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
                for m in &mut mask[start..i] {
                    *m = false;
                }
            }
            _ => {}
        }
        i += 1;
    }
    mask
}

/// The `(` of the innermost call open at `offset`, and the brackets that
/// would close what is open after it when the rest of the file does not.
fn open_paren(text: &str, code: &[bool], offset: usize) -> Option<(usize, String)> {
    let bytes = text.as_bytes();
    let mut depth = 0i32;
    let mut open = None;
    for i in (0..offset).rev() {
        if !code[i] {
            continue;
        }
        match bytes[i] {
            b')' | b']' | b'}' => depth += 1,
            b'(' if depth == 0 => {
                open = Some(i);
                break;
            }
            b'[' | b'{' if depth == 0 => return None,
            b'(' | b'[' | b'{' => depth -= 1,
            _ => {}
        }
    }
    let open = open?;
    // Is the call closed later in the file?
    let mut depth = 0i32;
    for i in open..bytes.len() {
        if !code[i] {
            continue;
        }
        match bytes[i] {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some((open, String::new()));
                }
            }
            _ => {}
        }
    }
    let mut closers = String::new();
    let mut stack = Vec::new();
    for i in open..offset {
        if !code[i] {
            continue;
        }
        match bytes[i] {
            b'(' => stack.push(')'),
            b'[' => stack.push(']'),
            b'{' => stack.push('}'),
            b')' | b']' | b'}' => {
                stack.pop();
            }
            _ => {}
        }
    }
    while let Some(c) = stack.pop() {
        closers.push(c);
    }
    Some((open, closers))
}

/// Which argument the cursor is in: how many positional ones come before
/// it, its label when it is `~label`, and the labels given before it.
fn argument_at(
    text: &str,
    code: &[bool],
    from: usize,
    offset: usize,
) -> (usize, Option<String>, Vec<String>) {
    let bytes = text.as_bytes();
    let mut depth = 0i32;
    let mut index = 0;
    let mut arg_start = from;
    let mut given = Vec::new();
    let label_of = |arg: &str| {
        arg.trim_start().strip_prefix('~').map(|rest| {
            rest.chars()
                .take_while(|c| is_name_char(*c))
                .collect::<String>()
        })
    };
    for i in from..offset {
        if !code[i] {
            continue;
        }
        match bytes[i] {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            b',' if depth == 0 => {
                match label_of(&text[arg_start..i]) {
                    Some(label) => given.push(label),
                    None => index += 1,
                }
                arg_start = i + 1;
            }
            _ => {}
        }
    }
    (index, label_of(&text[arg_start..offset]), given)
}
