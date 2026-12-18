//! Queries an editor asks after one check: the type at a cursor, where a
//! name is defined, where it is used, and the outline of the file.
//!
//! A cursor is a byte offset into the file that was analyzed. Spans of
//! other files in the same program sit past that file (see
//! [`SourceFile::with_base`]), so an offset in the analyzed file only
//! matches spans in it. The answer for a definition may point at another
//! file of the program.

use hex_syntax::ast::*;
use hex_syntax::{parse, Diagnostic, SourceFile, Span};

use crate::check::{check, check_main, Checked};
use crate::loader::Loader;
use crate::resolve::{
    resolve_program, DefId, DefKind, Derive, DeriveAttr, DeriveDecl, ModuleUse, Resolution,
    PRELUDE_FILE,
};
use crate::types::{DeclBody, Printer, Scheme, TyCon, Type};

/// One check of a file and the modules it uses, plus the messages an
/// editor draws.
pub struct Analysis {
    pub file: SourceFile,
    pub module: SourceModule,
    pub resolution: Resolution,
    pub checked: Checked,
    /// Parse, name resolution, and type checking. A file with no `main` is
    /// not an error here: an open file is often a module. A `main` that is
    /// present is still checked.
    pub diagnostics: Vec<Diagnostic>,
}

/// A span in one file of an [`Analysis`]. File 0 is the file that was
/// analyzed; other ids index [`Resolution::file_names`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SourceLoc {
    pub file: u32,
    pub span: Span,
}

/// The type an editor shows for a hover, already printed as in source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hover {
    pub span: Span,
    pub text: String,
    /// On a module name, what the name stands for here: `built-in module
    /// `hex/http``, or the file of a module of the package.
    pub origin: Option<String>,
    /// The item's `/** */` comment, with the markers removed (T111); for a
    /// module name, the `/*** */` comment at the top of the module's file.
    pub doc: Option<String>,
}

/// One row of a file's outline.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Symbol {
    pub name: String,
    pub kind: SymbolKind,
    /// The whole declaration.
    pub span: Span,
    /// The name the cursor jumps to.
    pub selection: Span,
    pub children: Vec<Symbol>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SymbolKind {
    Function,
    Constant,
    Variable,
    Type,
    Record,
    Variant,
    Constructor,
    Field,
    Module,
    Trait,
    Impl,
}

impl SymbolKind {
    pub fn label(self) -> &'static str {
        match self {
            SymbolKind::Function => "function",
            SymbolKind::Constant => "constant",
            SymbolKind::Variable => "variable",
            SymbolKind::Type => "type",
            SymbolKind::Record => "record",
            SymbolKind::Variant => "variant",
            SymbolKind::Constructor => "constructor",
            SymbolKind::Field => "field",
            SymbolKind::Module => "module",
            SymbolKind::Trait => "trait",
            SymbolKind::Impl => "impl",
        }
    }
}

/// Checks `file` the way `hex build` loads a program: `loader` supplies the
/// modules the file names.
pub fn analyze(file: SourceFile, loader: &mut dyn Loader) -> Analysis {
    let parsed = parse(&file);
    let mut resolution = resolve_program(&file, &parsed.module, loader);
    let checked = check(&parsed.module, &mut resolution);
    let mut diagnostics = parsed.diagnostics;
    diagnostics.extend(resolution.diagnostics.iter().cloned());
    diagnostics.extend(checked.diagnostics.iter().cloned());
    // A stdlib file is no program: `Html.main` is an element.
    if !crate::stdlib::is_source(file.name()) && !crate::stdlib::is_prelude_source(file.name()) {
        diagnostics.extend(
            check_main(&parsed.module, &resolution, &checked)
                .into_iter()
                .filter(|d| d.message != "this program has no `main`"),
        );
    }
    Analysis {
        file,
        module: parsed.module,
        resolution,
        checked,
        diagnostics,
    }
}

impl Analysis {
    /// The source of file `id`, or `None` for the prelude's nameless defs.
    pub fn source(&self, id: u32) -> Option<&SourceFile> {
        if id == 0 {
            return Some(&self.file);
        }
        self.resolution
            .files
            .iter()
            .find(|f| f.id == id)
            .map(|f| &f.file)
    }

    pub fn file_name(&self, id: u32) -> Option<&str> {
        self.resolution
            .file_names
            .get(id as usize)
            .map(String::as_str)
    }

    /// Which file holds `offset`, counting the end of the file.
    pub fn file_of(&self, offset: u32) -> Option<u32> {
        if self.file.contains(offset) {
            return Some(0);
        }
        self.resolution
            .files
            .iter()
            .find(|f| f.file.contains(offset))
            .map(|f| f.id)
    }
}

/// The type at `offset`: the scheme on a binding, the instantiated type on
/// a use, and the type of the smallest expression otherwise.
pub fn hover(analysis: &Analysis, offset: u32) -> Option<Hover> {
    if let Some((span, id)) = short_attribute_at(analysis, offset) {
        return short_attribute_hover(analysis, span, id);
    }
    if let Some((span, block)) = user_derive_at(analysis, offset) {
        return derive_hover(analysis, span, block);
    }
    // A module name is the tightest thing at its place: the path it starts
    // is an expression around it.
    if let Some(hover) = module_at(analysis, offset).and_then(|at| module_hover(analysis, at)) {
        return Some(hover);
    }
    let (span, hit) = at_offset(analysis, offset, true)?;
    let text = hover_text(analysis, span, hit)?;
    // A use of a name is often covered by the expression span, which wins
    // the hover. The doc still belongs to that name.
    let doc = match hit {
        Hit::Binding(id) | Hit::Use(id) => doc_text(analysis, id),
        Hit::Expr => name_at(analysis, offset).and_then(|(_, id, _)| doc_text(analysis, id)),
    };
    Some(Hover {
        span,
        text,
        origin: None,
        doc,
    })
}

/// Where the name at `offset` is bound: for a module name the start of
/// the module's file, or its `module X = { ... }`. `None` when the cursor
/// is not on a name, or the definition has no source (the prelude, or a
/// dependency named without one of its modules).
pub fn definition(analysis: &Analysis, offset: u32) -> Option<SourceLoc> {
    if let Some((span, id)) = short_attribute_at(analysis, offset) {
        // One of a derive written in Hex: its `let` (T411).
        if let Some(attr) = user_attribute(analysis, span, id) {
            return loc_of_def(analysis, attr.def);
        }
        return module_loc(analysis, id);
    }
    if let Some((_, block)) = user_derive_at(analysis, offset) {
        return Some(SourceLoc {
            file: block.file,
            span: block.span,
        });
    }
    if let Some((_, used)) = module_at(analysis, offset) {
        return module_loc(analysis, used.def?);
    }
    let (_, id, _) = name_at(analysis, offset)?;
    loc_of_def(analysis, id)
}

/// The name of a short attribute of a derive at `offset`, as `key` in
/// `@key("id")` (D177), with the derive it belongs to: its module or trait,
/// as for the `Json` of `@Json.key`.
fn short_attribute_at(analysis: &Analysis, offset: u32) -> Option<(Span, DefId)> {
    let uses = &analysis.resolution.short_attributes;
    uses.iter()
        .find(|(span, _)| span.start <= offset && offset <= span.end)
        .map(|(span, id)| (*span, *id))
}

/// A short attribute names its derive in full: `attribute `@Json.key``,
/// with the documentation of the derive's module or trait.
fn short_attribute_hover(analysis: &Analysis, span: Span, id: DefId) -> Option<Hover> {
    if let Some(attr) = user_attribute(analysis, span, id) {
        return user_attribute_hover(analysis, span, id, &attr);
    }
    let derive = analysis.resolution.derive_of(id)?;
    let written = analysis.file.slice(span);
    let doc = match analysis.resolution.def(id).kind {
        DefKind::Module => module_doc(analysis, id),
        _ => doc_text(analysis, id),
    };
    Some(Hover {
        span,
        text: format!(
            "attribute `@{}.{written}` of `@deriving({})`",
            derive.name(),
            derive.name()
        ),
        origin: None,
        doc,
    })
}

/// The attribute named at `span`, of the derive written in Hex that `id`
/// names (T411).
fn user_attribute(analysis: &Analysis, span: Span, id: DefId) -> Option<DeriveAttr> {
    let Some(Derive::User(trait_def)) = analysis.resolution.derive_of(id) else {
        return None;
    };
    let name = analysis.file.slice(span);
    let found = analysis.resolution.user_attributes(trait_def, name);
    found.into_iter().next().map(|(_, attr)| attr)
}

/// An attribute of a derive written in Hex: its `let` as its block has
/// it, and the derive it belongs to.
fn user_attribute_hover(
    analysis: &Analysis,
    span: Span,
    id: DefId,
    attr: &DeriveAttr,
) -> Option<Hover> {
    let Some(Derive::User(trait_def)) = analysis.resolution.derive_of(id) else {
        return None;
    };
    // `Json` for `Json.Codec`, as `@deriving(...)` names it (T413).
    let trait_name = analysis.resolution.deriving_label(trait_def);
    let places: Vec<&str> = attr.places.iter().map(|p| p.word()).collect();
    let ty = (analysis.checked.def_types.get(&attr.def))
        .map(|scheme| format!(": {}", print_scheme(analysis, scheme)))
        .unwrap_or_default();
    Some(Hover {
        span,
        text: format!("@attribute({})\nlet {}{ty}", places.join(", "), attr.name),
        origin: Some(format!(
            "attribute `@{trait_name}.{}` of `@deriving({trait_name})`",
            attr.name
        )),
        doc: doc_text(analysis, attr.def),
    })
}

/// The name of a derive written in Hex in `@deriving(...)` at `offset`,
/// with the block of it for the type that asks for it (T411).
fn user_derive_at(analysis: &Analysis, offset: u32) -> Option<(Span, DeriveDecl)> {
    let res = &analysis.resolution;
    let (&span, &id) =
        (res.derive_uses.iter()).find(|(span, _)| span.start <= offset && offset <= span.end)?;
    let Some(Derive::User(trait_def)) = res.derive_of(id) else {
        return None;
    };
    // The shape of the type, from the `impl` the derive gives it.
    let shape = (analysis.checked.impls.iter())
        .find(|i| i.span == span && i.self_var.is_some())
        .and_then(|i| match &i.for_type {
            Type::Con(TyCon::Named(t), _) => analysis.checked.types.get(t),
            _ => None,
        })
        .map(|decl| match decl.body {
            DeclBody::Variant(_) => DeriveShape::Variant,
            _ => DeriveShape::Record,
        });
    let blocks = res.derive_blocks(trait_def);
    let block = (blocks.iter())
        .find(|b| Some(b.shape) == shape)
        .or(blocks.first())?;
    Some((span, (*block).clone()))
}

/// A derive written in Hex: the head of its block, and the trait's doc.
fn derive_hover(analysis: &Analysis, span: Span, block: DeriveDecl) -> Option<Hover> {
    let head = analysis.source(block.file)?.slice(block.span).to_string();
    let trait_def = block.trait_def?;
    let file = analysis.resolution.file_names.get(block.file as usize);
    Some(Hover {
        span,
        text: head,
        origin: file.map(|f| format!("derive written in Hex, in `{f}`")),
        doc: doc_text(analysis, trait_def),
    })
}

/// The module name at `offset` that starts a path, also when the cursor is
/// just after it.
fn module_at(analysis: &Analysis, offset: u32) -> Option<(Span, &ModuleUse)> {
    let uses = &analysis.resolution.module_uses;
    uses.iter()
        .find(|(span, _)| span.start <= offset && offset < span.end)
        .or_else(|| uses.iter().find(|(span, _)| span.end == offset))
        .map(|(span, used)| (*span, used))
}

/// What a module name stands for, and the documentation of its module.
fn module_hover(analysis: &Analysis, (span, used): (Span, &ModuleUse)) -> Option<Hover> {
    let written = analysis.file.slice(span);
    let Some(origin) = used.origin.describe(written) else {
        // A `module X = { ... }` or a trait, as its definition has it.
        let id = used.def?;
        return Some(Hover {
            span,
            text: describe(analysis, span, id, false)?,
            origin: None,
            doc: doc_text(analysis, id),
        });
    };
    // A dependency alone is no module: it is a package of them.
    let word = match used.def {
        Some(_) => "module",
        None => "package",
    };
    Some(Hover {
        span,
        text: format!("{word} {written}"),
        origin: Some(origin),
        doc: used.def.and_then(|id| module_doc(analysis, id)),
    })
}

/// The `/*** */` comment at the top of the file of the module `id`,
/// without its markers.
fn module_doc(analysis: &Analysis, id: DefId) -> Option<String> {
    let loaded = analysis.resolution.files.iter().find(|f| f.def == id)?;
    let text = hex_syntax::doc_text(loaded.file.slice(loaded.module.doc?));
    (!text.is_empty()).then_some(text)
}

/// Where the module `id` is: the start of its file, or the name of its
/// `module X = { ... }`.
fn module_loc(analysis: &Analysis, id: DefId) -> Option<SourceLoc> {
    let def = analysis.resolution.def(id);
    if def.span.is_some() || def.file == PRELUDE_FILE {
        return loc_of_def(analysis, id);
    }
    let source = analysis.source(def.file)?;
    Some(SourceLoc {
        file: def.file,
        span: Span::empty(source.base()),
    })
}

/// Where the type of the name or expression at `offset` is declared.
/// A constructor goes to its variant; a value goes to the user type in its
/// type. Built-in types have no declaration.
pub fn type_definition(analysis: &Analysis, offset: u32) -> Option<SourceLoc> {
    if let Some((span, id, binding)) = name_at(analysis, offset) {
        let def = analysis.resolution.def(id);
        return match def.kind {
            DefKind::Type | DefKind::TypeVar => loc_of_def(analysis, id),
            DefKind::Constructor => {
                constructor_type(analysis, id).and_then(|id| loc_of_def(analysis, id))
            }
            DefKind::Value { .. } => value_ty(analysis, span, id, binding)
                .as_ref()
                .and_then(nominal)
                .and_then(|id| loc_of_def(analysis, id)),
            DefKind::Trait => loc_of_def(analysis, id),
            DefKind::Module => None,
        };
    }
    let (span, Hit::Expr) = at_offset(analysis, offset, true)? else {
        return None;
    };
    let ty = analysis.checked.expr_types.get(&span)?;
    nominal(ty).and_then(|id| loc_of_def(analysis, id))
}

/// Every use of the name at `offset`. The binding is included when
/// `include_declaration` is set. Empty when the cursor is not on a name.
pub fn references(analysis: &Analysis, offset: u32, include_declaration: bool) -> Vec<SourceLoc> {
    let Some((_, id, _)) = name_at(analysis, offset) else {
        return Vec::new();
    };
    let mut locs = Vec::new();
    for (&span, &def) in &analysis.resolution.uses {
        if def == id {
            if let Some(loc) = loc_of_span(analysis, span) {
                locs.push(loc);
            }
        }
    }
    if include_declaration {
        for (&span, &def) in &analysis.resolution.bindings {
            if def == id {
                if let Some(loc) = loc_of_span(analysis, span) {
                    locs.push(loc);
                }
            }
        }
    }
    locs.sort_by_key(|loc| (loc.file, loc.span.start, loc.span.end));
    locs.dedup();
    locs
}

/// The outline of the analyzed file: its items, and the fields and
/// constructors of its types. Locals inside a function are not listed.
pub fn document_symbols(analysis: &Analysis) -> Vec<Symbol> {
    item_symbols(&analysis.file, &analysis.module.items)
}

#[derive(Clone, Copy)]
enum Hit {
    Binding(DefId),
    Use(DefId),
    Expr,
}

/// The smallest span covering `offset`. On a tie the binding wins, then an
/// expression, then a use, so a generic name keeps its scheme and a use
/// shows the instantiated type. `names_only` ignores expressions.
fn at_offset(analysis: &Analysis, offset: u32, expressions: bool) -> Option<(Span, Hit)> {
    let mut inside: Option<(Span, Hit)> = None;
    let mut edge: Option<(Span, Hit)> = None;
    let mut offer = |span: Span, hit: Hit| {
        if span.is_empty() {
            return;
        }
        if span.start <= offset && offset < span.end {
            if prefer(span, hit, inside) {
                inside = Some((span, hit));
            }
        } else if span.end == offset && prefer(span, hit, edge) {
            edge = Some((span, hit));
        }
    };
    for (&span, &id) in &analysis.resolution.bindings {
        offer(span, Hit::Binding(id));
    }
    if expressions {
        for &span in analysis.checked.expr_types.keys() {
            offer(span, Hit::Expr);
        }
    }
    for (&span, &id) in &analysis.resolution.uses {
        offer(span, Hit::Use(id));
    }
    if inside.is_some() {
        return inside;
    }
    // A cursor on `(` of `id(1)` sits at the end of `id` and inside the
    // call. The call owns that spot; the name's end is only a fallback
    // when nothing else covers the offset, such as the space after `n`.
    if !expressions
        && analysis
            .checked
            .expr_types
            .keys()
            .any(|span| !span.is_empty() && span.start < offset && offset < span.end)
    {
        return None;
    }
    edge
}

/// The name at `offset`, and whether it is the binding rather than a use.
fn name_at(analysis: &Analysis, offset: u32) -> Option<(Span, DefId, bool)> {
    match at_offset(analysis, offset, false)? {
        (span, Hit::Binding(id)) => Some((span, id, true)),
        (span, Hit::Use(id)) => Some((span, id, false)),
        (_, Hit::Expr) => None,
    }
}

/// Whether `span` should replace `current`: a shorter span is a tighter
/// hit, and an equal span prefers a binding over an expression over a use.
fn prefer(span: Span, hit: Hit, current: Option<(Span, Hit)>) -> bool {
    let Some((prev, prev_hit)) = current else {
        return true;
    };
    match span.len().cmp(&prev.len()) {
        std::cmp::Ordering::Less => true,
        std::cmp::Ordering::Greater => false,
        std::cmp::Ordering::Equal => match hit_rank(hit).cmp(&hit_rank(prev_hit)) {
            std::cmp::Ordering::Less => true,
            std::cmp::Ordering::Greater => false,
            std::cmp::Ordering::Equal => span.start > prev.start,
        },
    }
}

fn hit_rank(hit: Hit) -> u8 {
    match hit {
        Hit::Binding(_) => 0,
        Hit::Expr => 1,
        Hit::Use(_) => 2,
    }
}

/// The doc comment of `id`, without its `/**` and `*/`.
fn doc_text(analysis: &Analysis, id: DefId) -> Option<String> {
    let span = *analysis.resolution.docs.get(&id)?;
    let file = analysis.source(analysis.resolution.def(id).file)?;
    let text = hex_syntax::doc_text(file.slice(span));
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

fn hover_text(analysis: &Analysis, span: Span, hit: Hit) -> Option<String> {
    match hit {
        Hit::Binding(id) => describe(analysis, span, id, true),
        Hit::Use(id) => describe(analysis, span, id, false),
        Hit::Expr => analysis
            .checked
            .expr_types
            .get(&span)
            .map(|ty| print_type(analysis, ty)),
    }
}

/// `scheme` for a binding. A use of a value prints the instantiated type
/// when the expression has one.
fn describe(analysis: &Analysis, span: Span, id: DefId, binding: bool) -> Option<String> {
    let def = analysis.resolution.def(id);
    match def.kind {
        DefKind::Value { .. } | DefKind::Constructor => {
            if !binding {
                if let Some(ty) = analysis.checked.expr_types.get(&span) {
                    return Some(print_type(analysis, ty));
                }
            }
            analysis
                .checked
                .def_types
                .get(&id)
                .map(|scheme| print_scheme(analysis, scheme))
        }
        DefKind::Type => Some(declared_type(analysis, id)),
        DefKind::TypeVar => Some(def.name.clone()),
        DefKind::Module => Some(format!("module {}", def.name)),
        DefKind::Trait => Some(format!("trait {}", def.name)),
    }
}

/// The type of a value: its scheme on a binding, the instantiated type on a
/// use when that expression was typed.
fn value_ty(analysis: &Analysis, span: Span, id: DefId, binding: bool) -> Option<Type> {
    if !binding {
        if let Some(ty) = analysis.checked.expr_types.get(&span) {
            return Some(ty.clone());
        }
    }
    analysis
        .checked
        .def_types
        .get(&id)
        .map(|scheme| scheme.ty.clone())
}

fn declared_type(analysis: &Analysis, id: DefId) -> String {
    match analysis.checked.types.get(&id) {
        Some(decl) => {
            let args = decl.params.iter().copied().map(Type::Var).collect();
            print_type(analysis, &Type::Con(TyCon::Named(id), args))
        }
        None => analysis.resolution.def(id).name.clone(),
    }
}

pub(crate) fn print_type(analysis: &Analysis, ty: &Type) -> String {
    let type_name = |id: DefId| type_label(analysis, id);
    Printer::new(&type_name)
        .with_names(analysis.checked.var_names.clone())
        .print(ty)
}

pub(crate) fn print_scheme(analysis: &Analysis, scheme: &Scheme) -> String {
    let type_name = |id: DefId| type_label(analysis, id);
    Printer::new(&type_name)
        .with_names(analysis.checked.var_names.clone())
        .print_scheme(scheme)
}

fn type_label(analysis: &Analysis, id: DefId) -> String {
    analysis.resolution.type_path(id, 0)
}

fn loc_of_def(analysis: &Analysis, id: DefId) -> Option<SourceLoc> {
    let def = analysis.resolution.def(id);
    if def.file == PRELUDE_FILE {
        return None;
    }
    let span = def.span?;
    Some(SourceLoc {
        file: def.file,
        span,
    })
}

fn loc_of_span(analysis: &Analysis, span: Span) -> Option<SourceLoc> {
    Some(SourceLoc {
        file: analysis.file_of(span.start)?,
        span,
    })
}

/// The variant a constructor belongs to.
fn constructor_type(analysis: &Analysis, ctor: DefId) -> Option<DefId> {
    analysis
        .checked
        .types
        .iter()
        .find_map(|(&id, decl)| match &decl.body {
            DeclBody::Variant(ctors) if ctors.iter().any(|c| c.id == ctor) => Some(id),
            _ => None,
        })
}

/// The first user-declared type in `ty`. `array<point>` is `point`; `int`
/// has none.
fn nominal(ty: &Type) -> Option<DefId> {
    match ty {
        Type::Con(TyCon::Named(id), _) => Some(*id),
        Type::Con(_, args) => args.iter().find_map(nominal),
        Type::Tuple(elements) => elements.iter().find_map(nominal),
        Type::Fun(params, ret) => params
            .iter()
            .map(|p| &p.ty)
            .chain(std::iter::once(ret.as_ref()))
            .find_map(nominal),
        Type::Var(_) | Type::Error => None,
    }
}

fn item_symbols(file: &SourceFile, items: &[Item]) -> Vec<Symbol> {
    items
        .iter()
        .flat_map(|item| item_symbol(file, item))
        .collect()
}

fn item_symbol(file: &SourceFile, item: &Item) -> Vec<Symbol> {
    match &item.kind {
        ItemKind::Let(binding) => {
            let kind = value_kind(binding.mutable, is_function(&binding.value));
            bound_names(&binding.pattern)
                .into_iter()
                .map(|name| leaf(name.text, kind, item.span, name.span))
                .collect()
        }
        ItemKind::LetRec(bindings) => bindings
            .iter()
            .map(|binding| {
                leaf(
                    binding.name.text.clone(),
                    SymbolKind::Function,
                    binding.span,
                    binding.name.span,
                )
            })
            .collect(),
        ItemKind::LetDecl {
            name, annotation, ..
        } => {
            let kind = value_kind(false, is_fn_type(annotation));
            vec![leaf(name.text.clone(), kind, item.span, name.span)]
        }
        ItemKind::Type(ty) => ty.defs.iter().map(type_symbol).collect(),
        ItemKind::Module { name, items } => vec![Symbol {
            name: name.text.clone(),
            kind: SymbolKind::Module,
            span: item.span,
            selection: name.span,
            children: item_symbols(file, items),
        }],
        ItemKind::Trait { name, members, .. } => vec![Symbol {
            name: name.text.clone(),
            kind: SymbolKind::Trait,
            span: item.span,
            selection: name.span,
            children: item_symbols(file, members),
        }],
        ItemKind::Impl {
            trait_ref,
            for_type,
            items,
            ..
        } => vec![Symbol {
            name: format!(
                "{} for {}",
                file.slice(trait_ref.span),
                file.slice(for_type.span)
            ),
            kind: SymbolKind::Impl,
            span: item.span,
            selection: trait_ref.span,
            children: item_symbols(file, items),
        }],
        ItemKind::Derive(derive) => vec![Symbol {
            name: format!(
                "{} for {}",
                file.slice(derive.trait_ref.span),
                derive.shape.word()
            ),
            kind: SymbolKind::Impl,
            span: item.span,
            selection: derive.trait_ref.span,
            children: item_symbols(file, &derive.items),
        }],
        ItemKind::Open(_) | ItemKind::Include(_) => Vec::new(),
    }
}

fn type_symbol(def: &TypeDef) -> Symbol {
    let (kind, children) = match &def.body {
        TypeBody::Alias(_) => (SymbolKind::Type, Vec::new()),
        TypeBody::Record(entries) => (SymbolKind::Record, record_fields(entries)),
        TypeBody::Variant(ctors) => (
            SymbolKind::Variant,
            ctors.iter().map(constructor_symbol).collect(),
        ),
    };
    Symbol {
        name: def.name.text.clone(),
        kind,
        span: def.span,
        selection: def.name.span,
        children,
    }
}

fn record_fields(entries: &[RecordEntry]) -> Vec<Symbol> {
    entries
        .iter()
        .filter_map(|entry| match entry {
            RecordEntry::Field(field) => Some(leaf(
                field.name.text.clone(),
                SymbolKind::Field,
                field.span,
                field.name.span,
            )),
            RecordEntry::Spread(_) => None,
        })
        .collect()
}

fn constructor_symbol(ctor: &ConstructorDecl) -> Symbol {
    let children = match &ctor.payload {
        Some(Payload::Record(entries)) => record_fields(entries),
        _ => Vec::new(),
    };
    Symbol {
        name: ctor.name.text.clone(),
        kind: SymbolKind::Constructor,
        span: ctor.span,
        selection: ctor.name.span,
        children,
    }
}

fn leaf(name: String, kind: SymbolKind, span: Span, selection: Span) -> Symbol {
    Symbol {
        name,
        kind,
        span,
        selection,
        children: Vec::new(),
    }
}

fn value_kind(mutable: bool, function: bool) -> SymbolKind {
    if function {
        SymbolKind::Function
    } else if mutable {
        SymbolKind::Variable
    } else {
        SymbolKind::Constant
    }
}

fn is_function(expr: &Expr) -> bool {
    matches!(expr.kind, ExprKind::Function(_))
}

fn is_fn_type(ty: &TypeExpr) -> bool {
    matches!(ty.kind, TypeExprKind::Function { .. })
}

fn bound_names(pattern: &Pattern) -> Vec<Name> {
    let mut names = Vec::new();
    collect_names(pattern, &mut names);
    names
}

fn collect_names(pattern: &Pattern, names: &mut Vec<Name>) {
    match &pattern.kind {
        PatternKind::Var(name) => names.push(name.clone()),
        PatternKind::Constructor {
            args: Some(args), ..
        } => {
            args.iter().for_each(|arg| collect_names(arg, names));
        }
        PatternKind::Tuple(elements) => elements.iter().for_each(|p| collect_names(p, names)),
        PatternKind::Record(fields) => {
            for field in fields {
                match &field.pattern {
                    Some(pattern) => collect_names(pattern, names),
                    None => names.push(field.name.clone()),
                }
            }
        }
        PatternKind::Array { elements, rest } => {
            elements.iter().for_each(|p| collect_names(p, names));
            if let Some(rest) = rest {
                collect_names(rest, names);
            }
        }
        PatternKind::Or(alts) => {
            if let Some(first) = alts.first() {
                collect_names(first, names);
            }
        }
        PatternKind::As { pattern, name } => {
            collect_names(pattern, names);
            names.push(name.clone());
        }
        PatternKind::Wildcard
        | PatternKind::Literal(_)
        | PatternKind::Range { .. }
        | PatternKind::Unit
        | PatternKind::Constructor { args: None, .. } => {}
    }
}

/// The outline of `file` from parsing alone, for a workspace search
/// (T115), where checking every file would be slow.
pub fn file_symbols(file: &SourceFile) -> Vec<Symbol> {
    item_symbols(file, &parse(file).module.items)
}

/// A place in a file named as the loader names it, with a span relative
/// to that file's start: the same across analyses of different files.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Place {
    pub file: String,
    pub span: Span,
}

impl Analysis {
    /// `loc` as a [`Place`].
    pub fn place(&self, loc: SourceLoc) -> Option<Place> {
        let source = self.source(loc.file)?;
        let base = source.base();
        // One file can be named two ways (`src/../src/a.hex`); its
        // canonical path is the same in every analysis.
        let name = source.name();
        let file = std::fs::canonicalize(name)
            .map(|path| path.display().to_string())
            .unwrap_or_else(|_| name.to_string());
        Some(Place {
            file,
            span: Span::new(loc.span.start - base, loc.span.end - base),
        })
    }
}

/// Where the name at `offset` is defined, as a [`Place`], when the
/// program defines it: not the prelude, the stdlib, or a file module.
pub fn definition_place(analysis: &Analysis, offset: u32) -> Option<Place> {
    let (_, id, _) = name_at(analysis, offset)?;
    let def = analysis.resolution.def(id);
    if analysis.resolution.stdlib_files.contains(&def.file) || def.kind == DefKind::Module {
        return None;
    }
    analysis.place(loc_of_def(analysis, id)?)
}

/// Every place in `analysis` that names the definition at `target`: its
/// binding and its uses, in any file the analysis loaded.
pub fn occurrences(analysis: &Analysis, target: &Place) -> Vec<Place> {
    let res = &analysis.resolution;
    let ids: Vec<DefId> = (0..res.defs.len() as u32)
        .map(DefId)
        .filter(|id| {
            loc_of_def(analysis, *id)
                .and_then(|loc| analysis.place(loc))
                .as_ref()
                == Some(target)
        })
        .collect();
    let mut out = Vec::new();
    for (span, id) in res.uses.iter().chain(&res.bindings) {
        if ids.contains(id) {
            if let Some(place) = loc_of_span(analysis, *span).and_then(|loc| analysis.place(loc)) {
                out.push(place);
            }
        }
    }
    out.sort_by(|a, b| (&a.file, a.span.start).cmp(&(&b.file, b.span.start)));
    out.dedup();
    out
}

/// A type an editor shows after a name whose type was inferred (T115).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InlayHint {
    /// Where the hint goes: the end of the name.
    pub offset: u32,
    /// `: int`.
    pub label: String,
}

/// The inferred types of the names bound in the analyzed file, between
/// `start` and `end`: local `let`s, parameters and pattern names written
/// without a type, and top-level values that are not functions.
pub fn inlay_hints(analysis: &Analysis, start: u32, end: u32) -> Vec<InlayHint> {
    let text = analysis.file.text();
    let mut out = Vec::new();
    for (span, id) in &analysis.resolution.bindings {
        if span.start < start || span.end > end || !analysis.file.contains(span.start) {
            continue;
        }
        let def = analysis.resolution.def(*id);
        let DefKind::Value { top_level, .. } = def.kind else {
            continue;
        };
        if def.name.starts_with('_') {
            continue;
        }
        // Written with a type: `x: int`, `(n: int) =>`.
        let after = text[span.end as usize..].trim_start();
        if after.starts_with(':') {
            continue;
        }
        let Some(scheme) = analysis.checked.def_types.get(id) else {
            continue;
        };
        if scheme.ty == Type::Error || (top_level && matches!(scheme.ty, Type::Fun(..))) {
            continue;
        }
        // A function bound with `let` shows its type on hover instead.
        if !top_level && matches!(scheme.ty, Type::Fun(..)) && after.starts_with('=') {
            continue;
        }
        out.push(InlayHint {
            offset: span.end,
            label: format!(": {}", print_scheme(analysis, scheme)),
        });
    }
    out.sort_by_key(|hint| hint.offset);
    out
}
