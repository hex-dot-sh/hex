//! What a rename in the editor changes (T115): the name where it is
//! defined and at each use, the short forms that stand for two names of
//! which one stays, and the labels at the calls of a function.

use std::collections::{HashMap, HashSet};

use hex_syntax::ast::*;
use hex_syntax::Span;

use crate::check::lambdas::children;
use crate::check::main_at;
use crate::ide::{loc_of_def, loc_of_span, name_at, Analysis, Place, SourceLoc};
use crate::resolve::{DefId, DefKind, Resolution};

/// The name a rename starts from, and where the program defines it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RenameTarget {
    pub name: String,
    pub place: Place,
}

/// A name in the source, and what is written there instead.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    pub place: Place,
    pub text: String,
}

/// What a rename at `offset` renames. An operation in an `impl` or a
/// derive stands for the one its trait declares. The prelude, the stdlib
/// and the modules that are files keep their names.
pub fn rename_target(analysis: &Analysis, offset: u32) -> Result<RenameTarget, String> {
    let none = "there is no name of the program here to rename";
    let (_, named, _) = name_at(analysis, offset).ok_or(none)?;
    let id = Names::of(analysis).operation(named);
    let def = analysis.resolution.def(id);
    let own = !analysis.resolution.stdlib_files.contains(&def.file) && def.kind != DefKind::Module;
    let place = (loc_of_def(analysis, id).filter(|_| own)).and_then(|loc| analysis.place(loc));
    let name = def.name.clone();
    let starts = name == "main"
        && matches!(
            def.kind,
            DefKind::Value {
                top_level: true,
                ..
            }
        )
        && (analysis.checked.def_types.get(&id)).is_some_and(|scheme| main_at(scheme).is_some());
    if starts {
        return Err("the program starts at `main`, so its name cannot change".to_string());
    }
    match place {
        Some(place) => Ok(RenameTarget { name, place }),
        None if id != named => Err(format!(
            "`{name}` is an operation of a trait that comes with Hex, so its name cannot change"
        )),
        None => Err(none.to_string()),
    }
}

/// Every change in `analysis`, in any file it loaded, that gives the
/// definition at `target` the name `new`.
pub fn renames(analysis: &Analysis, target: &Place, new: &str) -> Vec<Edit> {
    let res = &analysis.resolution;
    let names = Names::of(analysis);
    let ids: HashSet<DefId> = (0..res.defs.len() as u32)
        .map(DefId)
        .filter(|id| {
            loc_of_def(analysis, names.operation(*id))
                .and_then(|loc| analysis.place(loc))
                .as_ref()
                == Some(target)
        })
        .collect();
    let mut texts: HashMap<Span, String> = (res.uses.iter().chain(&res.bindings))
        .filter(|(_, id)| ids.contains(id))
        .map(|(span, _)| (*span, new.to_string()))
        .collect();
    // `{age}` names a field, which stays, and a variable.
    for field in &names.short_fields {
        if let Some(text) = texts.get_mut(&field.span) {
            *text = format!("{}: {new}", field.text);
        }
    }
    // `~age` names a parameter of the function and a variable.
    for Label {
        name,
        short,
        callee,
    } in &names.labels
    {
        let old = &name.text;
        let parameter = callee
            .and_then(|callee| names.labeled.get(&callee))
            .into_iter()
            .flatten()
            .any(|param| res.def(*param).name == *old && ids.contains(param));
        let variable = texts.contains_key(&name.span);
        let text = match (parameter, variable) {
            (true, false) if *short => format!("{new}={old}"),
            (true, _) => new.to_string(),
            (false, true) => format!("{old}={new}"),
            (false, false) => continue,
        };
        texts.insert(name.span, text);
    }
    let mut edits: Vec<Edit> = (texts.into_iter())
        .filter_map(|(span, text)| {
            let place = analysis.place(loc_of_span(analysis, span)?)?;
            Some(Edit { place, text })
        })
        .collect();
    edits.sort_by(|a, b| {
        (&a.place.file, a.place.span.start).cmp(&(&b.place.file, b.place.span.start))
    });
    edits
}

/// What each name in the files of the program stands for: where the name
/// is, and where its definition is, if that is not in the stdlib. A rename
/// after which everything has its type can still change it: with `two`
/// renamed to `one`, an `one` after it is no longer the first.
pub fn meanings(analysis: &Analysis) -> Vec<(Place, Option<Place>)> {
    let res = &analysis.resolution;
    let mut files: HashMap<u32, Option<String>> = HashMap::new();
    let mut place = |loc: SourceLoc| {
        let file = files.entry(loc.file).or_insert_with(|| {
            let own = !res.stdlib_files.contains(&loc.file);
            own.then(|| analysis.place(loc)).flatten().map(|p| p.file)
        });
        let base = analysis.source(loc.file)?.base();
        Some(Place {
            file: file.clone()?,
            span: Span::new(loc.span.start - base, loc.span.end - base),
        })
    };
    (res.uses.iter())
        .filter_map(|(span, id)| {
            let name = place(loc_of_span(analysis, *span)?)?;
            Some((name, loc_of_def(analysis, *id).and_then(&mut place)))
        })
        .collect()
}

/// A label at a call, `~age` or `~age=e`, and the function called, when it
/// is called by its name.
struct Label<'a> {
    name: &'a Name,
    short: bool,
    callee: Option<DefId>,
}

/// What the syntax of the program's files says of its names and the name
/// tables do not.
struct Names<'a> {
    res: &'a Resolution,
    /// The fields written `{age}`, in values and in patterns.
    short_fields: Vec<&'a Name>,
    labels: Vec<Label<'a>>,
    /// The labeled parameters of each function defined with a `let`.
    labeled: HashMap<DefId, Vec<DefId>>,
    /// The operation of the trait that each `let` of an `impl` or a derive
    /// is for.
    operations: HashMap<DefId, DefId>,
}

impl<'a> Names<'a> {
    fn of(analysis: &'a Analysis) -> Names<'a> {
        let mut names = Names {
            res: &analysis.resolution,
            short_fields: Vec::new(),
            labels: Vec::new(),
            labeled: HashMap::new(),
            operations: HashMap::new(),
        };
        names.items(&analysis.module.items);
        for loaded in &analysis.resolution.files {
            if !analysis.resolution.stdlib_files.contains(&loaded.id) {
                names.items(&loaded.module.items);
            }
        }
        names
    }

    /// The operation of a trait that `id` implements, or `id` itself.
    fn operation(&self, id: DefId) -> DefId {
        self.operations.get(&id).copied().unwrap_or(id)
    }

    fn items(&mut self, items: &'a [Item]) {
        for item in items {
            match &item.kind {
                ItemKind::Let(binding) => self.binding(binding),
                ItemKind::LetRec(bindings) => self.rec_bindings(bindings),
                ItemKind::Module { items, .. } => self.items(items),
                ItemKind::Impl {
                    trait_ref, items, ..
                }
                | ItemKind::Derive(DeriveItem {
                    trait_ref, items, ..
                }) => {
                    self.implements(trait_ref, items);
                    self.items(items);
                }
                _ => {}
            }
        }
    }

    fn implements(&mut self, trait_ref: &TraitRef, items: &[Item]) {
        let res = self.res;
        let Some(declared) =
            (res.uses.get(&trait_ref.path.last().span)).and_then(|id| res.traits.get(id))
        else {
            return;
        };
        for item in items {
            let ItemKind::Let(Let { pattern, .. }) = &item.kind else {
                continue;
            };
            let PatternKind::Var(name) = &pattern.kind else {
                continue;
            };
            let member = (declared.members.iter()).find(|id| res.def(**id).name == name.text);
            if let (Some(id), Some(member)) = (res.bindings.get(&name.span), member) {
                self.operations.insert(*id, *member);
            }
        }
    }

    fn binding(&mut self, binding: &'a Let) {
        if let PatternKind::Var(name) = &binding.pattern.kind {
            self.function(name, &binding.value);
        }
        self.pattern(&binding.pattern);
        self.expr(&binding.value);
        if let Some(block) = &binding.else_block {
            self.expr(block);
        }
    }

    fn rec_bindings(&mut self, bindings: &'a [RecBinding]) {
        for binding in bindings {
            self.function(&binding.name, &binding.value);
            self.expr(&binding.value);
        }
    }

    /// Notes the labeled parameters of `value`, defined as `name`.
    fn function(&mut self, name: &Name, value: &Expr) {
        let ExprKind::Function(function) = &value.kind else {
            return;
        };
        let bindings = &self.res.bindings;
        let labeled = (function.params.iter())
            .filter_map(|param| match &param.kind {
                ParamKind::Labeled { label, .. } => bindings.get(&label.span).copied(),
                ParamKind::Positional { .. } => None,
            })
            .collect();
        if let Some(id) = bindings.get(&name.span) {
            self.labeled.insert(*id, labeled);
        }
    }

    fn expr(&mut self, expr: &'a Expr) {
        match &expr.kind {
            ExprKind::Record { fields, .. } => {
                let short = fields.iter().filter(|f| f.value.is_none());
                self.short_fields.extend(short.map(|f| &f.name));
            }
            ExprKind::Function(function) => {
                for param in &function.params {
                    if let ParamKind::Positional { pattern, .. } = &param.kind {
                        self.pattern(pattern);
                    }
                }
            }
            ExprKind::Call { callee, args } => self.args(callee, args),
            ExprKind::Pipe {
                func,
                args: Some(args),
                ..
            } => self.args(func, args),
            ExprKind::Switch { arms, .. } | ExprKind::TryCatch { arms, .. } => {
                arms.iter().for_each(|arm| self.pattern(&arm.pattern));
            }
            ExprKind::For { pattern, .. } => self.pattern(pattern),
            ExprKind::Block(stmts) => {
                for stmt in stmts {
                    match &stmt.kind {
                        StmtKind::Let(binding) => self.binding(binding),
                        StmtKind::LetRec(bindings) => self.rec_bindings(bindings),
                        StmtKind::Expr(e) => self.expr(e),
                        StmtKind::Open(_) => {}
                    }
                }
                return;
            }
            _ => {}
        }
        children(expr).into_iter().for_each(|e| self.expr(e));
    }

    fn args(&mut self, callee: &Expr, args: &'a [Arg]) {
        let callee = match &callee.kind {
            ExprKind::Var(path) => self.res.uses.get(&path.last().span).copied(),
            _ => None,
        };
        for arg in args {
            if let ArgKind::Labeled { label, value } = &arg.kind {
                self.labels.push(Label {
                    name: label,
                    short: value.is_none(),
                    callee,
                });
            }
        }
    }

    fn pattern(&mut self, pattern: &'a Pattern) {
        match &pattern.kind {
            PatternKind::Record(fields) => {
                for field in fields {
                    match &field.pattern {
                        Some(pattern) => self.pattern(pattern),
                        None => self.short_fields.push(&field.name),
                    }
                }
            }
            PatternKind::Constructor {
                args: Some(parts), ..
            }
            | PatternKind::Tuple(parts)
            | PatternKind::Or(parts) => parts.iter().for_each(|p| self.pattern(p)),
            PatternKind::Array { elements, rest } => {
                elements.iter().for_each(|p| self.pattern(p));
                if let Some(rest) = rest {
                    self.pattern(rest);
                }
            }
            PatternKind::As { pattern, .. } => self.pattern(pattern),
            _ => {}
        }
    }
}
