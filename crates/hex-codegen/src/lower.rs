//! Lowering the typed AST to the IR (T35).
//!
//! Functions are lowered as they are reached from the program's `main`,
//! one instance for each list of concrete type arguments
//! (monomorphization). Stdlib declarations without a body become calls to
//! runtime functions. Then [`crate::rc::insert`] counts the references.
//!
//! `hex_main`, which the runtime's C `main` calls (D8), runs the program's
//! `main` and returns the tag of its `result` as the exit status: 0 for
//! `Ok`, 1 for `Error`. Printing the error comes with T49.
//!
//! M1 starts from what `hello.hex` needs; every other form is reported as
//! not supported yet, with the task that adds it.

use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};

use hex_syntax::ast::*;
use hex_syntax::{Diagnostic, SourceFile, Span};
use hex_types::check::{derives::AttrRecord, ImplRecord};
use hex_types::types::{collect_vars, overlap, substitute};
use hex_types::{
    Checked, DeclBody, DefId, DefKind, Printer, Resolution, Scheme, TyCon, TyVar, Type, Undecided,
};

use crate::ir::{
    Alloc, ArithOp, Charge, Chunks, CmpOp, Const, Conv, FuncId, Function, GlobalId, LocId,
    Location, Program, Stmt, StrId, Ty, Value, VarId,
};
use crate::rc;
use patterns::Case;

mod arrays;
mod bytes;
mod calls;
mod closures;
mod collections;
mod contract;
mod copies;
mod derive;
mod errors;
mod fields;
mod flags;
mod flat;
mod fuzz;
mod intrinsics;
mod json;
mod patterns;
mod query;
mod reflect;
mod sql;
mod values;

/// Lowers the program whose main file is `root`, parsed as `module`, with
/// the files it loaded in `res`.
pub fn lower(
    root: &SourceFile,
    module: &SourceModule,
    res: &Resolution,
    checked: &Checked,
) -> Result<Program, Vec<Diagnostic>> {
    lower_as(root, module, res, checked, None, false)
}

/// [`lower`] for a `--release` build: small functions and closures are
/// put in place of their calls first ([`crate::inline`], T200).
pub fn lower_release(
    root: &SourceFile,
    module: &SourceModule,
    res: &Resolution,
    checked: &Checked,
) -> Result<Program, Vec<Diagnostic>> {
    lower_as(root, module, res, checked, None, true)
}

/// The test program of `hex test` (T76): its `hex_main` registers the
/// tests of `res`, then runs them (see `hex_runtime::test`).
pub fn lower_tests(
    root: &SourceFile,
    module: &SourceModule,
    res: &Resolution,
    checked: &Checked,
) -> Result<Program, Vec<Diagnostic>> {
    lower_as(root, module, res, checked, Some(None), false)
}

/// [`lower_tests`] for `hex test -cover` (T164): the files of `cover`
/// mark their blocks ([`crate::cover`]), and `hex_main` hands the counters
/// to the runtime. With `release`, as [`lower_release`] does.
pub fn lower_tests_with(
    root: &SourceFile,
    module: &SourceModule,
    res: &Resolution,
    checked: &Checked,
    cover: Option<&crate::cover::Options>,
    release: bool,
) -> Result<Program, Vec<Diagnostic>> {
    lower_as(root, module, res, checked, Some(cover), release)
}

/// `tests` is `None` for a program, else the test program, measured with
/// the options it holds, if any.
fn lower_as(
    root: &SourceFile,
    module: &SourceModule,
    res: &Resolution,
    checked: &Checked,
    tests: Option<Option<&crate::cover::Options>>,
    inline: bool,
) -> Result<Program, Vec<Diagnostic>> {
    let cover = tests.flatten().map(|options| {
        let mut files: Vec<_> = (res.files.iter())
            .filter(|f| options.files.contains(&f.id))
            .map(|f| (&f.file, &f.module))
            .collect();
        files.sort_by(|a, b| a.0.name().cmp(b.0.name()));
        let examples: HashSet<Span> = (res.doc_examples.iter())
            .filter_map(|(id, _)| res.def(*id).span)
            .collect();
        crate::cover::Plan::new(&files, &examples, options.mode)
    });
    let files = std::iter::once(root)
        .chain(res.files.iter().map(|f| &f.file))
        .collect();
    let mut lowerer = Lowerer {
        res,
        checked,
        attributes: Vec::new(),
        recheck: hex_types::recheck::enabled(),
        concrete: hex_types::recheck::Concrete::new(res, checked),
        files,
        program: Program::default(),
        bodies: HashMap::new(),
        tags: HashMap::new(),
        instances: HashMap::new(),
        queue: VecDeque::new(),
        strings: HashMap::new(),
        endless: None,
        drops: HashMap::new(),
        derived: HashMap::new(),
        json_codecs: HashMap::new(),
        sql_codecs: HashMap::new(),
        query_sql: Vec::new(),
        wrappers: HashMap::new(),
        boxed: HashSet::new(),
        box_names: Vec::new(),
        iter_file: (res.files.iter())
            .map(|f| f.id)
            .find(|id| res.stdlib_files.contains(id) && res.file_modules[*id as usize] == "Iter"),
        iterators: Default::default(),
        values: Vec::new(),
        init: None,
        init_bindings: Vec::new(),
        globals: HashMap::new(),
        top_lazy: HashMap::new(),
        making: Vec::new(),
        uncounted: HashSet::new(),
        inline,
        cover,
        diagnostics: Vec::new(),
    };
    for loaded in &res.files {
        lowerer.index(&loaded.module.items, &res.file_modules[loaded.id as usize]);
    }
    lowerer.index(&module.items, &res.file_modules[0]);
    lowerer.index_tags();
    lowerer.find_boxed();
    lowerer.prepare_values();

    if tests.is_some() {
        lowerer.test_entry();
        lowerer.drain();
        return lowerer.finish();
    }
    let main = module.items.iter().find_map(|item| match &item.kind {
        ItemKind::Let(Let {
            pattern:
                Pattern {
                    kind: PatternKind::Var(name),
                    ..
                },
            ..
        }) if name.text == "main" => res.bindings.get(&name.span).copied(),
        _ => None,
    });
    let Some(main) = main.filter(|id| lowerer.bodies.contains_key(id)) else {
        return Err(vec![Diagnostic::error(
            "this program has no `main` function",
            Span::empty(0),
        )]);
    };
    let main_id = main;
    let at = hex_types::main_at(&checked.def_types[&main]).unwrap_or_default();
    let main = lowerer.instance(main, at.clone(), Span::empty(0));
    lowerer.entry(main, main_id, &at);
    lowerer.drain();
    lowerer.finish()
}

impl Lowerer<'_> {
    /// The C symbol of a generated native binding, or `None` when `id` is
    /// an ordinary function. The symbol string lives for the process.
    fn native_symbol(&mut self, id: DefId) -> Option<&'static str> {
        let def = self.res.def(id);
        let package = self.res.native_crate(def.file)?;
        let symbol = format!("hex_export_{package}_{}", def.name);
        Some(Box::leak(symbol.into_boxed_str()))
    }

    /// The program, with its counts inserted, or the errors.
    fn finish(mut self) -> Result<Program, Vec<Diagnostic>> {
        self.write_query_sql();
        if !self.diagnostics.is_empty() {
            return Err(self.diagnostics);
        }
        let early = self.read_too_early();
        if !early.is_empty() {
            return Err(early);
        }
        if self.recheck {
            let problems = crate::spot::check(&self.program, &self.iterators);
            if !problems.is_empty() {
                return Err(self.not_on_the_spot(problems));
            }
        }
        let mut program = self.program;
        crate::spot::unmark(&mut program);
        program.cover = self.cover.as_ref().map(|plan| crate::ir::Cover {
            counters: plan.counters(),
            counting: plan.counting(),
        });
        if self.inline {
            crate::json::write_through(&mut program, &self.uncounted);
            if program.cover.is_none() {
                crate::once::hoist(&mut program, &self.uncounted);
            }
            crate::inline::inline(&mut program, &self.uncounted);
            crate::checks::remove(&mut program, &self.uncounted, crate::checks::kept());
            crate::unique::hoist(&mut program, &self.uncounted);
        }
        crate::parts::split(&mut program, &self.uncounted);
        rc::insert_all(&mut program, &self.uncounted, self.recheck);
        program.uncounted = self.uncounted;
        if self.recheck {
            let problems = crate::recount::recount(&program);
            if !problems.is_empty() {
                let errors = problems.iter().take(COUNT_ERRORS);
                return Err(errors.map(miscounted).collect());
            }
            let uncounted = std::mem::take(&mut program.uncounted);
            rc::untell(&mut program, &uncounted);
            program.uncounted = uncounted;
        }
        Ok(program)
    }
}

/// How many functions whose reference counts are wrong are reported: one
/// mistake of the compiler shows in many.
const COUNT_ERRORS: usize = 3;

/// The error for a function whose reference counts the compiler itself got
/// wrong ([`crate::recount`]).
fn miscounted(problem: &crate::recount::Problem) -> Diagnostic {
    Diagnostic::error(
        format!(
            "internal error: the reference counts of `{}` are wrong",
            problem.function
        ),
        Span::empty(0),
    )
    .with_label(format!("at `{}`: {}", problem.at, problem.message))
    .with_help(format!(
        "this is a bug in Hex, not in your program: please report it with the code that shows \
         it, and with what the compiler made of the function:\n{}",
        problem.ir
    ))
}

impl Lowerer<'_> {
    /// The errors for top-level values that are read before they are
    /// computed ([`crate::order`]).
    fn read_too_early(&self) -> Vec<Diagnostic> {
        let Some(init) = self.init else {
            return Vec::new();
        };
        let early = crate::order::check(&self.program, init);
        early.iter().map(|early| self.too_early(early)).collect()
    }

    fn too_early(&self, early: &crate::order::Early) -> Diagnostic {
        let full = self.program.globals[early.global.0 as usize].0.as_str();
        let reader = self.program.functions[early.reader.0 as usize]
            .name
            .as_str();
        let later = (self.globals.iter())
            .find(|(_, global)| **global == early.global)
            .map(|(id, _)| self.res.def(*id));
        let declared = later.and_then(|def| def.span);
        // The value that needs it: one, unless some have no name.
        let mut needing = (self.init_bindings.iter()).filter(|(kept, ..)| *kept == early.after);
        let needing = (needing.next(), needing.next());
        // Without the module where both are in one.
        let module = full.rsplit_once('.').map_or("", |(module, _)| module);
        let one_file = matches!(needing, (Some((_, _, file)), None)
            if later.is_some_and(|def| Some(def.file) == *file));
        let short = |name: &str| match name.strip_prefix(module) {
            Some(rest) if one_file => rest.trim_start_matches('.').to_string(),
            _ => name.to_string(),
        };
        let (name, reader) = (short(full), short(reader));
        let error =
            |span| Diagnostic::error(format!("`{name}` is read before it is computed"), span);
        let error = match (needing, declared) {
            ((Some((_, needing, _)), None), Some(declared)) => error(*needing)
                .with_label(format!("this may run `{reader}`, which reads `{name}`"))
                .with_secondary(declared, "this is computed later"),
            _ => error(declared.unwrap_or(Span::empty(0))).with_label(format!(
                "a value computed before this may run `{reader}`, which reads it"
            )),
        };
        error.with_help(format!(
            "top-level values are computed in the order they are written, and those of a module \
             after those of the modules it names: put `{name}` first, or make it a function"
        ))
    }

    /// The errors for closures that change a `let mut` and are kept, which
    /// `hex_types::escape` did not refuse.
    fn not_on_the_spot(&self, problems: Vec<crate::spot::Problem>) -> Vec<Diagnostic> {
        // One for each variable, however many instances its function has.
        let mut told = HashSet::new();
        (problems.into_iter())
            .filter(|problem| {
                let variable = problem.variable.map(|n| self.box_names.get(n as usize));
                variable.is_none() || told.insert(variable)
            })
            .map(|problem| {
                let def = (problem.variable)
                    .and_then(|n| self.box_names.get(n as usize))
                    .map(|id| self.res.def(*id));
                let message = match def {
                    Some(def) => format!("a closure changes `{}`, but {}", def.name, problem.how),
                    None => problem.how,
                };
                hex_types::recheck::compiler_bug(
                    "a closure that changes a variable is kept",
                    message,
                    def.and_then(|def| def.span).unwrap_or(Span::empty(0)),
                )
            })
            .collect()
    }
}

/// An instance waiting to be lowered: its function, the function's
/// definition, the type arguments and the omitted parameters.
type Queued = (FuncId, DefId, HashMap<TyVar, Type>, Vec<String>);

struct Lowerer<'a> {
    /// The blocks `hex test -cover` measures (T164), if it does.
    cover: Option<crate::cover::Plan>,
    res: &'a Resolution,
    checked: &'a Checked,
    /// The attributes whose arguments are being lowered, innermost last:
    /// the code there has types of its own for each type the attribute is
    /// on ([`AttrRecord::types`]).
    attributes: Vec<&'a AttrRecord>,
    /// Whether the types of each instance are checked again
    /// ([`hex_types::recheck`]).
    recheck: bool,
    /// The traits of the types that code is made for, when they are.
    concrete: hex_types::recheck::Concrete<'a>,
    /// The program's files, to find where a panic happens.
    files: Vec<&'a SourceFile>,
    program: Program,
    /// The function bound by each top-level `let`, with its qualified name.
    bodies: HashMap<DefId, (&'a hex_syntax::ast::Function, String)>,
    /// The tag of each constructor.
    tags: HashMap<DefId, u32>,
    /// The instance for each function and its type arguments.
    instances: HashMap<(DefId, String), FuncId>,
    /// Instances still to lower, with their type arguments and the
    /// defaulted parameters they take as their defaults (see `instance`).
    queue: VecDeque<Queued>,
    strings: HashMap<Vec<u8>, StrId>,
    /// What stands for the functions at types that grow without end, once
    /// that is reported.
    endless: Option<FuncId>,
    /// The drop function for each list of field types.
    drops: HashMap<Vec<Ty>, FuncId>,
    /// The derived Eq, Ord, Show and Hash functions, by kind and type.
    derived: HashMap<(derive::Derive, String), FuncId>,
    /// The JSON writers and readers of `Fuzz` and `Flag` (T61, T413), by
    /// role and type.
    json_codecs: HashMap<(u8, String), FuncId>,
    /// The writers and readers of `@deriving(Sql)` (T132), by role and type.
    sql_codecs: HashMap<(sql::Role, String), FuncId>,
    /// The functions giving the SQL of a query, one per dialect the
    /// program runs queries on (T180), written last.
    query_sql: Vec<(FuncId, query::Dialects)>,
    /// The code of the closures for named functions and constructors used
    /// as values.
    wrappers: HashMap<String, FuncId>,
    /// The variables that live in a box, because a closure changes them.
    boxed: HashSet<DefId>,
    /// The variable of each box made, by the number in its tag
    /// ([`crate::spot::BOX`]).
    box_names: Vec<DefId>,
    /// The file of the stdlib's `Iter`, and the functions made of it, for
    /// [`crate::spot`].
    iter_file: Option<u32>,
    iterators: crate::spot::Iterators,
    /// The top-level values that are not functions, in the order they are
    /// computed (D15), with their module.
    values: Vec<(&'a Let, String)>,
    /// The function that computes them, and each of them with how many
    /// globals were set before it and its file, for [`crate::order`].
    init: Option<FuncId>,
    init_bindings: Vec<(usize, Span, Option<u32>)>,
    /// The global of each top-level value.
    globals: HashMap<DefId, GlobalId>,
    /// The top-level values with a generic type, lowered where used.
    top_lazy: HashMap<DefId, closures::Lazy>,
    /// The generic values being lowered, each inside the one before, with
    /// their types.
    making: Vec<(DefId, String)>,
    /// Functions that count references themselves: drop functions and
    /// derived functions, which only borrow.
    uncounted: HashSet<FuncId>,
    /// Whether calls are replaced by what they call (T200) and bounds
    /// checks that cannot fail removed (T203): `--release`.
    inline: bool,
    diagnostics: Vec<Diagnostic>,
}

impl<'a> Lowerer<'a> {
    /// Finds the functions bound by `let` in `items` and nested modules.
    fn index(&mut self, items: &'a [Item], module: &str) {
        let qualify = |name: &str| {
            if module.is_empty() {
                name.to_string()
            } else {
                format!("{module}.{name}")
            }
        };
        for item in items {
            match &item.kind {
                ItemKind::Let(Let {
                    pattern:
                        Pattern {
                            kind: PatternKind::Var(name),
                            ..
                        },
                    value:
                        Expr {
                            kind: ExprKind::Function(function),
                            ..
                        },
                    ..
                }) => {
                    if let Some(id) = self.res.bindings.get(&name.span) {
                        self.bodies.insert(*id, (function, qualify(&name.text)));
                    }
                }
                ItemKind::LetRec(bindings) => {
                    for binding in bindings {
                        if let ExprKind::Function(function) = &binding.value.kind {
                            if let Some(id) = self.res.bindings.get(&binding.name.span) {
                                self.bodies
                                    .insert(*id, (function, qualify(&binding.name.text)));
                            }
                        }
                    }
                }
                ItemKind::Module { name, items } => self.index(items, &qualify(&name.text)),
                // The operations of an `impl`, named after it: `Describe[point].describe`
                // (T100).
                ItemKind::Impl {
                    trait_ref,
                    for_type,
                    items,
                    ..
                } => {
                    let head = match &for_type.kind {
                        TypeExprKind::Named { path, .. } => path.last().text.clone(),
                        _ => "_".to_string(),
                    };
                    let name = format!("{}[{head}]", trait_ref.path.last().text);
                    self.index(items, &qualify(&name));
                }
                // The operations of a derive written in Hex:
                // `Encode[record].encode` (F1).
                ItemKind::Derive(derive) => {
                    let shape = derive.shape.word();
                    let name = format!("{}[{shape}]", derive.trait_ref.path.last().text);
                    self.index(&derive.items, &qualify(&name));
                }
                ItemKind::Let(binding) => self.values.push((binding, module.to_string())),
                _ => {}
            }
        }
    }

    /// The tag of every constructor: its place in its type, and for the
    /// prelude's types `None`, `Some` and `Ok`, `Error`.
    fn index_tags(&mut self) {
        for decl in self.checked.types.values() {
            if let DeclBody::Variant(ctors) = &decl.body {
                for (tag, ctor) in ctors.iter().enumerate() {
                    self.tags.insert(ctor.id, tag as u32);
                }
            }
        }
        for (i, def) in self.res.defs.iter().enumerate() {
            let tag = match (def.span, def.name.as_str()) {
                (None, "None" | "Ok") => 0,
                (None, "Some" | "Error") => 1,
                _ => continue,
            };
            self.tags.insert(DefId(i as u32), tag);
        }
    }

    /// The instance of the function `id` for the type arguments `subst`,
    /// queued to be lowered the first time.
    fn instance(&mut self, id: DefId, subst: HashMap<TyVar, Type>, at: Span) -> FuncId {
        self.instance_omitting(id, subst, Vec::new(), at)
    }

    /// The instance of the function `id` for the type arguments `subst`
    /// that takes the parameters labeled `omitted` as their defaults: it
    /// does not have them, and the default is a constant of its body, so
    /// that what only it reaches is not (T233, D160). `omitted` is sorted.
    fn instance_omitting(
        &mut self,
        id: DefId,
        subst: HashMap<TyVar, Type>,
        omitted: Vec<String>,
        at: Span,
    ) -> FuncId {
        let scheme = &self.checked.def_types[&id];
        let args: Vec<Type> = scheme
            .vars
            .iter()
            .map(|v| subst.get(v).cloned().unwrap_or(Type::Error))
            .collect();
        let key = (id, format!("{args:?}{omitted:?}"));
        if let Some(func) = self.instances.get(&key) {
            return *func;
        }
        if let Some(func) = self.endless(&args, at) {
            return func;
        }
        let (_, name) = &self.bodies[&id];
        let mut name = name.clone();
        // In every build, so that no mistake of the checker about a type
        // that is still open becomes code that takes one type for another.
        if let Some(unmet) = self.concrete.unmet(scheme, &subst) {
            let message = format!("`{name}` is used where {unmet}");
            self.diagnostics.push(match self.recheck {
                true => hex_types::recheck::internal_error(message, at),
                false => Diagnostic::error("a type here lacks a trait that it needs", at)
                    .with_label(message)
                    .with_help("write an `impl` for the type, or ask for the trait in the `where`"),
            });
        }
        if name == "Flag.parse" && self.in_stdlib_module(id, "Flag") {
            let record = args.first().unwrap_or(&Type::Error);
            let derived = |id| self.checked.flags.contains(id);
            if !matches!(record, Type::Con(TyCon::Named(id), _) if derived(id)) {
                self.derived_record("Flag.parse", "Flag", record, at);
            }
        }
        if !args.is_empty() {
            let shown: Vec<String> = args.iter().map(|t| self.show(t)).collect();
            name = format!("{name}<{}>", shown.join(", "));
        }
        if !omitted.is_empty() {
            name = format!("{name}[{}]", omitted.join(", "));
        }
        let ret = match self.unfold(&substitute(&scheme.ty, &subst)) {
            Type::Fun(_, ret) => self.ty(&ret, at),
            other => self.ty(&other, at),
        };
        let func = self.add(Function {
            name,
            export: None,
            conv: Conv::Hex,
            params: Vec::new(),
            ret,
            vars: Vec::new(),
            body: Vec::new(),
            entry_cleanup: Vec::new(),
            parts: Vec::new(),
            borrowed: Vec::new(),
            boxes: Vec::new(),
        });
        let mut subst = subst;
        let body = self.bodies[&id].0.body.span;
        self.instances.insert(key, func);
        if !self.group_vars(id, body, &mut subst, at) {
            return func;
        }
        self.queue.push_back((func, id, subst, omitted));
        func
    }

    /// Adds to `subst` what the variables of the other functions of the
    /// `let rec ... and` of `id` are in it, where nothing decides them
    /// ([`hex_types::Notes::group_vars`]); `body` is its code, and `at`
    /// uses it. Gives `false`, with an error,
    /// when one of them has to be known.
    fn group_vars(
        &mut self,
        id: DefId,
        body: Span,
        subst: &mut HashMap<TyVar, Type>,
        at: Span,
    ) -> bool {
        let notes = (self.attributes.iter().rev())
            .find(|record| record.names.contains_key(&id))
            .map_or(&self.checked.notes, |record| &record.notes);
        for (var, is) in notes.group_vars.get(&id).into_iter().flatten() {
            if subst.contains_key(var) {
                continue;
            }
            match is {
                Undecided::Unit => drop(subst.insert(*var, Type::unit())),
                Undecided::Needs(needs) => {
                    let Some(used) = self.first_of(*var, body) else {
                        continue;
                    };
                    let name = self.res.def(id).name.clone();
                    self.diagnostics.push(
                        Diagnostic::error("cannot tell which type this is", used)
                            .with_label(format!("this needs {needs}, but nothing says which"))
                            .with_secondary(at, format!("`{name}` is used here"))
                            .with_help(
                                "add a type annotation, such as `(a: int)` or `let x: float = ...`",
                            ),
                    );
                    return false;
                }
            }
        }
        true
    }

    /// The first code of `body` with `var` in its type.
    fn first_of(&self, var: TyVar, body: Span) -> Option<Span> {
        let within = |span: &Span| body.start <= span.start && span.end <= body.end;
        let mentions = |ty: &Type| {
            let mut vars = Vec::new();
            collect_vars(ty, &mut vars);
            vars.contains(&var)
        };
        (self.checked.expr_types.iter())
            .filter(|(span, ty)| within(span) && mentions(ty))
            .map(|(span, _)| *span)
            .min_by_key(|span| (span.start, span.end))
    }

    fn add(&mut self, function: Function) -> FuncId {
        self.program.functions.push(function);
        FuncId(self.program.functions.len() as u32 - 1)
    }

    /// A function that stands for one at the types `args`, if no code is
    /// made at those ([`hex_types::types::code_fits`]): the code for a type
    /// needs the code for a larger one, and so on without end. The build
    /// stops with an error at the first.
    fn endless(&mut self, args: &[Type], at: Span) -> Option<FuncId> {
        if hex_types::types::code_fits(args) {
            return None;
        }
        if let Some(func) = self.endless {
            return Some(func);
        }
        // The error may be in the stdlib, as for `Json.toJson(x)`: the name
        // says which type of the program it is about.
        let mut message = "this needs code for types that grow without end".to_string();
        let named = args.iter().find_map(|ty| match ty {
            Type::Con(TyCon::Named(id), _) => Some(self.res.def(*id).name.as_str()),
            _ => None,
        });
        if let Some(name) = named {
            message += &format!(", from the type `{name}`");
        }
        self.diagnostics.push(
            Diagnostic::error(message, at)
                .with_label("each type here needs the code for a larger one")
                .with_help(
                    "a type or a function that uses itself must do so with the same type \
                     arguments: `nest<'a>`, not `nest<('a, 'a)>` or `nest<array<'a>>`",
                ),
        );
        let func = self.add(Function {
            name: "endless".to_string(),
            export: None,
            conv: Conv::Hex,
            params: Vec::new(),
            ret: Ty::Unit,
            vars: Vec::new(),
            body: Vec::new(),
            entry_cleanup: Vec::new(),
            parts: Vec::new(),
            borrowed: Vec::new(),
            boxes: Vec::new(),
        });
        self.endless = Some(func);
        Some(func)
    }

    fn drain(&mut self) {
        while let Some((func, id, subst, omitted)) = self.queue.pop_front() {
            let (function, _) = self.bodies[&id];
            let ty = substitute(&self.checked.def_types[&id].ty, &subst);
            let (mut param_types, ret) = match self.unfold(&ty) {
                Type::Fun(params, ret) => (params, *ret),
                _ => (Vec::new(), Type::Error),
            };
            param_types.retain(|p| p.label.as_ref().is_none_or(|l| !omitted.contains(l)));
            let name = self.program.functions[func.0 as usize].name.clone();
            let file = self.res.def(id).file;
            if self.iter_file == Some(file) {
                self.iterators.inside.insert(func);
            }
            let mut builder = Builder::new(self, name, subst);
            builder.file = Some(file);
            builder.ret = ret;
            let params = builder.params(function, &param_types, &omitted);
            builder.cover_body(&function.body);
            builder.tail(&function.body);
            let (vars, body, boxes) = builder.into_parts_and_boxes();
            let target = &mut self.program.functions[func.0 as usize];
            target.params = params;
            target.boxes = boxes;
            target.vars = vars;
            target.body = body;
        }
    }

    /// The drop function for an object with fields of types `fields`, if
    /// any of them is an object.
    fn drop_for(&mut self, fields: &[Ty]) -> Option<FuncId> {
        if !fields.contains(&Ty::Obj) {
            return None;
        }
        if let Some(func) = self.drops.get(fields) {
            return Some(*func);
        }
        // `mode` is `hex_runtime::object::RELEASE`, to release the fields
        // as the object is freed, `SHARE`, to share them (D41, T65), or
        // `PROMOTE`, to replace them in a copy out of an arena (T87).
        let (object, mode, unit, release) = (VarId(0), VarId(1), VarId(2), VarId(3));
        let mode_ty = Ty::Int {
            bits: 64,
            signed: false,
        };
        let (zero, one, share) = (VarId(4), VarId(5), VarId(6));
        let mut vars = vec![
            Ty::Obj,
            mode_ty,
            Ty::Unit,
            Ty::Bool,
            mode_ty,
            mode_ty,
            Ty::Bool,
        ];
        let mut released = Vec::new();
        let mut shared = Vec::new();
        let mut promoted = Vec::new();
        for (ty, slot) in fields.iter().zip(slots(fields)) {
            if let (Ty::Obj, Some(slot)) = (ty, slot) {
                released.push(Stmt::DecField(object, slot));
                let field = VarId(vars.len() as u32);
                vars.push(Ty::Obj);
                shared.push(Stmt::Let(field, Value::Peek(object, slot)));
                promoted.push(Stmt::Let(field, Value::Peek(object, slot)));
                let done = VarId(vars.len() as u32);
                vars.push(Ty::Unit);
                shared.push(Stmt::Let(done, Value::Runtime("hex_share", vec![field])));
                let copy = VarId(vars.len() as u32);
                vars.push(Ty::Obj);
                promoted.push(Stmt::Let(
                    copy,
                    Value::Runtime("hex_promote_field", vec![field]),
                ));
                promoted.push(Stmt::Store(object, slot, copy));
            }
        }
        let body = vec![
            Stmt::Let(zero, Value::Const(Const::Int(0))),
            Stmt::Let(release, Value::Compare(CmpOp::Eq, mode, zero)),
            Stmt::If {
                cond: release,
                then: released,
                else_: vec![
                    Stmt::Let(one, Value::Const(Const::Int(1))),
                    Stmt::Let(share, Value::Compare(CmpOp::Eq, mode, one)),
                    Stmt::If {
                        cond: share,
                        then: shared,
                        else_: promoted,
                    },
                ],
            },
            Stmt::Let(unit, Value::Const(Const::Unit)),
            Stmt::Return(unit),
        ];
        let shown: Vec<String> = fields.iter().map(Ty::to_string).collect();
        let func = self.add(Function {
            name: format!("drop({})", shown.join(", ")),
            export: None,
            conv: Conv::C,
            params: vec![object, mode],
            ret: Ty::Unit,
            vars,
            body,
            entry_cleanup: Vec::new(),
            parts: Vec::new(),
            borrowed: Vec::new(),
            boxes: Vec::new(),
        });
        self.drops.insert(fields.to_vec(), func);
        self.uncounted.insert(func);
        Some(func)
    }

    /// The type the checker found for the expression at `span`.
    fn expr_type(&self, span: Span) -> Type {
        (self.attributes.iter().rev())
            .find_map(|record| record.types.get(&span))
            .or_else(|| self.checked.expr_types.get(&span))
            .cloned()
            .unwrap_or(Type::Error)
    }

    /// What the checker noted of the expression at `span`.
    fn notes(&self, span: Span) -> &'a hex_types::Notes {
        (self.attributes.iter().rev())
            .find(|record| record.types.contains_key(&span))
            .map_or(&self.checked.notes, |record| &record.notes)
    }

    /// The type the checker found for the local name `id`.
    fn local_type(&self, id: DefId) -> Option<&'a Scheme> {
        (self.attributes.iter().rev())
            .find_map(|record| record.names.get(&id))
            .or_else(|| self.checked.def_types.get(&id))
    }

    /// Fills `subst` with the types that the variables of `general` stand
    /// for in `used`, the type of a use of it at `at`. When types are
    /// checked again ([`hex_types::recheck`]), `general` must then be
    /// `used`: a variable that is two types at once would make code for one
    /// of them read the other.
    fn bind_at(&mut self, general: &Type, used: &Type, subst: &mut HashMap<TyVar, Type>, at: Span) {
        let fits = self.bind(general, used, subst);
        if self.recheck || !fits {
            self.same_type(&substitute(general, subst), used, at);
        }
    }

    /// Fills `subst` with the types that the variables of `general` stand for
    /// in `concrete`, the same type with those variables replaced. Gives
    /// whether it can be: an alias is the type it names, and its arguments
    /// are not those of that type.
    fn bind(&self, general: &Type, concrete: &Type, subst: &mut HashMap<TyVar, Type>) -> bool {
        match (general, concrete) {
            (Type::Var(var), _) => {
                subst.entry(*var).or_insert_with(|| concrete.clone());
                true
            }
            (Type::Error, _) | (_, Type::Error) => true,
            (Type::Con(x, xs), Type::Con(y, ys)) if x == y => {
                (xs.iter().zip(ys)).fold(true, |fits, (x, y)| self.bind(x, y, subst) && fits)
            }
            (Type::Tuple(xs), Type::Tuple(ys)) => (xs.iter().zip(ys))
                .fold(xs.len() == ys.len(), |fits, (x, y)| {
                    self.bind(x, y, subst) && fits
                }),
            // Labeled parameters are the same in any order.
            (Type::Fun(ps, r), Type::Fun(qs, s)) => {
                let pairs = calls::canonical(ps).into_iter().zip(calls::canonical(qs));
                let fits = pairs.fold(ps.len() == qs.len(), |fits, (p, q)| {
                    self.bind(&ps[p].ty, &qs[q].ty, subst) && fits
                });
                self.bind(r, s, subst) && fits
            }
            _ => {
                if let Some(named) = self.named_by(concrete) {
                    return self.bind(general, &named, subst);
                }
                let named = self.named_by(general);
                named.is_some_and(|named| self.bind(&named, concrete, subst))
            }
        }
    }

    /// Reports `a` and `b`, two types for the value at `at`, when they are
    /// not one type.
    fn same_type(&mut self, a: &Type, b: &Type, at: Span) {
        if !self.agree(a, b) {
            let message = format!("compiled as `{}`, used as `{}`", self.show(a), self.show(b));
            (self.diagnostics).push(hex_types::recheck::internal_error(message, at));
        }
    }

    /// Whether `a` and `b` are one type, with every alias expanded. A call
    /// the compiler writes itself, as those of `Flag.parse`, leaves out the
    /// parts of a type that choose nothing: they are [`Type::Error`], and
    /// one left where it matters is reported by [`Lowerer::ty`].
    fn agree(&self, a: &Type, b: &Type) -> bool {
        match (a, b) {
            (Type::Error, _) | (_, Type::Error) => true,
            (Type::Con(x, xs), Type::Con(y, ys)) if x == y && xs.len() == ys.len() => {
                xs.iter().zip(ys).all(|(x, y)| self.agree(x, y))
            }
            (Type::Tuple(xs), Type::Tuple(ys)) => {
                xs.len() == ys.len() && xs.iter().zip(ys).all(|(x, y)| self.agree(x, y))
            }
            (Type::Fun(ps, r), Type::Fun(qs, s)) => {
                let pairs = calls::canonical(ps).into_iter().zip(calls::canonical(qs));
                ps.len() == qs.len()
                    && (pairs.into_iter()).all(|(p, q)| {
                        ps[p].label == qs[q].label
                            && ps[p].optional == qs[q].optional
                            && self.agree(&ps[p].ty, &qs[q].ty)
                    })
                    && self.agree(r, s)
            }
            (Type::Var(x), Type::Var(y)) => x == y,
            _ => {
                let (x, y) = (self.unfold(a), self.unfold(b));
                (x != *a || y != *b) && self.agree(&x, &y)
            }
        }
    }

    /// The file `span` is in.
    fn file_of(&self, span: Span) -> &'a SourceFile {
        self.files
            .iter()
            .find(|f| f.contains(span.start))
            .unwrap_or(&self.files[0])
    }

    /// The line and column where `span` starts.
    fn line_col(&self, span: Span) -> (u32, u32) {
        let at = self.file_of(span).line_col(span.start);
        (at.line, at.col)
    }

    /// The location of `span`, for a panic message (D7).
    fn loc(&mut self, span: Span) -> LocId {
        let file = self.file_of(span);
        let at = file.line_col(span.start);
        let location = Location {
            file: file.name().to_string(),
            line: at.line,
            col: at.col,
        };
        let id = LocId(self.program.locations.len() as u32);
        self.program.locations.push(location);
        id
    }

    /// Where `span` is, as a panic shows it: `src/x.test.hex:3:5`.
    fn place_text(&mut self, span: Span) -> String {
        let file = self.file_of(span);
        let at = file.line_col(span.start);
        format!("{}:{}:{}", file.name(), at.line, at.col)
    }

    fn string(&mut self, text: &str) -> StrId {
        self.blob(text.as_bytes())
    }

    /// A static object with the layout of a string and the bytes `bytes`,
    /// which need not be UTF-8: a string's text, or the contents of a file
    /// for `Fs.embedBytes` (T447).
    fn blob(&mut self, bytes: &[u8]) -> StrId {
        if let Some(id) = self.strings.get(bytes) {
            return *id;
        }
        let id = StrId(self.program.strings.len() as u32);
        self.program.strings.push(bytes.to_vec());
        self.strings.insert(bytes.to_vec(), id);
        id
    }

    /// How a value of the concrete type `ty` is stored.
    fn ty(&mut self, ty: &Type, at: Span) -> Ty {
        let int = |bits, signed| Ty::Int { bits, signed };
        match &self.unfold(ty) {
            Type::Con(con, _) => match con {
                TyCon::Int | TyCon::I64 => int(64, true),
                TyCon::I8 => int(8, true),
                TyCon::I16 => int(16, true),
                TyCon::I32 => int(32, true),
                TyCon::I128 => int(128, true),
                TyCon::U8 => int(8, false),
                TyCon::U16 => int(16, false),
                TyCon::U32 => int(32, false),
                TyCon::U64 => int(64, false),
                TyCon::U128 => int(128, false),
                TyCon::Float => Ty::F64,
                TyCon::F32 => Ty::F32,
                TyCon::Bool => Ty::Bool,
                TyCon::Char => Ty::Char,
                TyCon::Unit => Ty::Unit,
                // M1 keeps every compound value in an object; storing small
                // ones inline comes later (§7).
                TyCon::String
                | TyCon::Bytes
                | TyCon::Array
                | TyCon::Option
                | TyCon::Result
                | TyCon::Named(_) => Ty::Obj,
            },
            Type::Tuple(_) | Type::Fun(..) => Ty::Obj,
            Type::Var(_) | Type::Error => {
                self.diagnostics.push(
                    Diagnostic::error("internal error: a type is not known here", at)
                        .with_label("every type is concrete after type checking"),
                );
                Ty::Unit
            }
        }
    }

    /// For an `option` of what is stored as an object, the value of its
    /// `None` (D132): such an `option` is no object of its own, `Some(x)`
    /// is `x` itself, and `None` a value no `x` can be. `None` (of Rust)
    /// for any other type, whose `Some` is an object with one field.
    ///
    /// The `None` of `option<option<string>>` differs from that of the
    /// `option<string>` inside it, by how deep the options go, so that
    /// `Some(None)` is not `None`.
    fn bare_none(&mut self, ty: &Type, at: Span) -> Option<u64> {
        let Type::Con(TyCon::Option, args) = self.unfold(ty) else {
            return None;
        };
        let inner = args.first()?;
        if matches!(inner, Type::Var(_) | Type::Error) || self.ty(inner, at) != Ty::Obj {
            return None;
        }
        let depth = match self.bare_none(inner, at) {
            Some(none) => (none >> 8) + 1,
            None => 0,
        };
        Some(hex_runtime::object::bare_none(depth))
    }

    /// `ty` with the aliases at its top expanded: an `opaque` alias is
    /// still one outside its file (D29), but stored as what it stands for.
    fn unfold(&self, ty: &Type) -> Type {
        let mut ty = ty.clone();
        while let Some(named) = self.named_by(&ty) {
            ty = named;
        }
        ty
    }

    /// The type that `ty` names, if it is an alias: that may be one too.
    fn named_by(&self, ty: &Type) -> Option<Type> {
        let Type::Con(TyCon::Named(id), args) = ty else {
            return None;
        };
        let decl = self.checked.types.get(id)?;
        let DeclBody::Alias(target) = &decl.body else {
            return None;
        };
        Some(substitute(target, &decl.args_map(args)))
    }

    /// Whether Show prints `ty` as `<hidden>` (T102). The attribute sticks
    /// to the named type, and to an alias of one, including an `opaque`
    /// alias seen as its representation. An `impl Show` is tried first.
    pub(super) fn is_hidden(&self, ty: &Type) -> bool {
        let mut ty = ty.clone();
        let mut seen = HashSet::new();
        loop {
            let Type::Con(TyCon::Named(id), args) = &ty else {
                return false;
            };
            let (id, args) = (*id, args.clone());
            if !seen.insert(id) {
                return false;
            }
            let Some(decl) = self.checked.types.get(&id) else {
                return false;
            };
            if decl.no_show {
                return true;
            }
            let target = match &decl.body {
                DeclBody::Alias(target) => target.clone(),
                _ => return false,
            };
            ty = substitute(&target, &decl.args_map(&args));
        }
    }

    /// The operation `member` of the `impl` of the built-in trait
    /// `trait_name` for the concrete type `ty` (T101), as the instance for
    /// `ty`; `None` when `ty` has no such `impl`, so the structural one
    /// applies. An alias is followed, and an `opaque` type is tried before
    /// its representation.
    pub(super) fn builtin_impl(
        &mut self,
        trait_name: &str,
        member: &str,
        ty: &Type,
        at: Span,
    ) -> Option<FuncId> {
        let found = (self.builtin_operation(trait_name, member, ty, at)).map(|(func, _)| func);
        // §8, which the type checker sees to: a type with its own `Eq` is
        // neither ordered nor a key by the structural trait.
        if self.recheck
            && found.is_none()
            && matches!(trait_name, "Ord" | "Hash")
            && self.builtin_operation("Eq", "equal", ty, at).is_some()
        {
            let shown = self.show(ty);
            self.diagnostics.push(hex_types::recheck::internal_error(
                format!("`{shown}` has its own `Eq` and no `{trait_name}` of its own"),
                at,
            ));
        }
        found
    }

    /// [`Lowerer::builtin_impl`], with the operation's concrete type.
    pub(super) fn builtin_operation(
        &mut self,
        trait_name: &str,
        member: &str,
        ty: &Type,
        at: Span,
    ) -> Option<(FuncId, Type)> {
        let checked = self.checked;
        let (_, sig) = checked.traits.iter().find(|(id, _)| {
            let def = self.res.def(**id);
            def.name == trait_name
                && self.res.stdlib_files.contains(&def.file)
                && self.res.file_modules[def.file as usize].is_empty()
        })?;
        let (member_id, _) = *sig
            .members
            .iter()
            .find(|(id, _)| self.res.def(*id).name == member)?;
        let mut ty = ty.clone();
        loop {
            let found = checked.impls.iter().find_map(|record| {
                let (_, operation) = *record.members.iter().find(|(m, _)| *m == member_id)?;
                let subst = self.head_seen(record, &ty, &[], None)?;
                Some((record, operation, subst))
            });
            // The operations of an `impl` are generic in the variables of
            // its type (T99).
            if let Some((record, operation, mut subst)) = found {
                // A derive's operations are generic in its `self` (F1).
                if let Some(var) = record.self_var {
                    subst.insert(var, ty.clone());
                }
                let scheme = &checked.def_types[&operation];
                self.bind_declared(scheme, &mut subst, None);
                let concrete = substitute(&scheme.ty, &subst);
                let func = self.operation_function(operation, subst, &concrete, at);
                return Some((func, concrete));
            }
            let Type::Con(TyCon::Named(id), args) = &ty else {
                return None;
            };
            let decl = checked.types.get(id)?;
            let DeclBody::Alias(target) = &decl.body else {
                return None;
            };
            // What `@noShow` hides is not shown by the type behind it.
            if decl.no_show && trait_name == "Show" {
                return None;
            }
            ty = substitute(target, &decl.args_map(args));
        }
    }

    /// The types that the variables of `record` stand for when it is the
    /// `impl` for `ty` with the trait's arguments `args`, those known; or
    /// `None` when it is not. `file` is that of the code, which sees what
    /// its `opaque` aliases stand for; another file may have chosen the
    /// types of generic code, so the others are tried after it.
    fn head_at(
        &self,
        record: &ImplRecord,
        ty: &Type,
        args: &[Option<&Type>],
        file: Option<u32>,
    ) -> Option<HashMap<TyVar, Type>> {
        (self.views(file)).find_map(|view| self.head_seen(record, ty, args, view))
    }

    /// The files whose `opaque` aliases to see through, one after the other:
    /// none, that of the code, and the others with one.
    fn views(&self, file: Option<u32>) -> impl Iterator<Item = Option<u32>> + '_ {
        let others = move || {
            let opaque = (self.checked.types.iter())
                .filter(|(_, decl)| decl.opaque && matches!(decl.body, DeclBody::Alias(_)));
            let files: BTreeSet<u32> = opaque.map(|(id, _)| self.res.def(*id).file).collect();
            files.into_iter().filter(move |other| Some(*other) != file)
        };
        [None]
            .into_iter()
            .chain(file.map(Some))
            .chain(std::iter::once_with(others).flatten().map(Some))
    }

    /// [`Lowerer::head_at`], seeing through the `opaque` aliases of `view`.
    fn head_seen(
        &self,
        record: &ImplRecord,
        ty: &Type,
        args: &[Option<&Type>],
        view: Option<u32>,
    ) -> Option<HashMap<TyVar, Type>> {
        let mut subst = HashMap::new();
        let fits = self.fits(&record.for_type, ty, view, &mut subst)
            && (record.args.iter().zip(args))
                .all(|(arg, given)| given.is_none_or(|ty| self.fits(arg, ty, view, &mut subst)));
        fits.then_some(subst)
    }

    /// The `impl` of the trait `trait_id` for `ty`, with the types its
    /// variables stand for. A type has one, except of `From`, where the
    /// trait's arguments `args` say which.
    fn impl_for(
        &self,
        trait_id: DefId,
        ty: &Type,
        args: &[Option<&Type>],
        file: Option<u32>,
    ) -> Option<(&'a ImplRecord, HashMap<TyVar, Type>)> {
        self.impls_for(trait_id, ty, args, file).next()
    }

    /// Each `impl` that could be the one of [`Lowerer::impl_for`], the likely
    /// ones first, and more than once if several files see it so.
    fn impls_for<'s>(
        &'s self,
        trait_id: DefId,
        ty: &'s Type,
        args: &'s [Option<&Type>],
        file: Option<u32>,
    ) -> impl Iterator<Item = (&'a ImplRecord, HashMap<TyVar, Type>)> + 's {
        let checked = self.checked;
        let of_trait: Vec<&'a ImplRecord> = (checked.impls.iter())
            .filter(|record| record.trait_def == trait_id)
            .collect();
        let views = (!of_trait.is_empty()).then(|| self.views(file));
        views.into_iter().flatten().flat_map(move |view| {
            let fitting = (of_trait.iter()).filter_map(|record| {
                (self.head_seen(record, ty, args, view)).map(|subst| (*record, subst))
            });
            fitting.collect::<Vec<_>>()
        })
    }

    /// Whether `concrete` is `general` with its variables replaced, the same
    /// one everywhere, by what `subst` has or gets for them. An `opaque`
    /// alias of the file `view` is also what it stands for.
    fn fits(
        &self,
        general: &Type,
        concrete: &Type,
        view: Option<u32>,
        subst: &mut HashMap<TyVar, Type>,
    ) -> bool {
        let mut all = |xs: &[Type], ys: &[Type]| {
            xs.len() == ys.len() && (xs.iter().zip(ys)).all(|(x, y)| self.fits(x, y, view, subst))
        };
        match (general, concrete) {
            (Type::Var(var), _) => {
                if let Some(known) = subst.get(var).cloned() {
                    return self.fits(&known, concrete, view, &mut HashMap::new());
                }
                subst.insert(*var, concrete.clone());
                return true;
            }
            (Type::Con(x, xs), Type::Con(y, ys)) if x == y => return all(xs, ys),
            (Type::Tuple(xs), Type::Tuple(ys)) => return all(xs, ys),
            (Type::Fun(ps, r), Type::Fun(qs, s)) => {
                return ps.len() == qs.len()
                    && (calls::canonical(ps).into_iter().zip(calls::canonical(qs))).all(
                        |(p, q)| {
                            ps[p].label == qs[q].label
                                && ps[p].optional == qs[q].optional
                                && self.fits(&ps[p].ty, &qs[q].ty, view, subst)
                        },
                    )
                    && self.fits(r, s, view, subst);
            }
            _ => {}
        }
        let seen = |ty: &Type| {
            let Type::Con(TyCon::Named(id), args) = ty else {
                return None;
            };
            let decl = self.checked.types.get(id)?;
            let DeclBody::Alias(body) = &decl.body else {
                return None;
            };
            (!decl.opaque || Some(self.res.def(*id).file) == view)
                .then(|| substitute(body, &decl.args_map(args)))
        };
        match (seen(general), seen(concrete)) {
            (Some(general), _) => self.fits(&general, concrete, view, subst),
            (None, Some(concrete)) => self.fits(general, &concrete, view, subst),
            (None, None) => false,
        }
    }

    /// The types that the variables of `scheme` stand for where the value it
    /// is of has the type `used`, added to `subst`. One that the type does
    /// not name is an argument of a trait, as the `'b` of `'a: First<'b>`:
    /// the `impl` for the type decides it.
    fn bind_scheme(
        &mut self,
        scheme: &Scheme,
        used: &Type,
        subst: &mut HashMap<TyVar, Type>,
        (at, file): (Span, Option<u32>),
    ) {
        self.bind_at(&scheme.ty, used, subst, at);
        self.bind_declared(scheme, subst, file);
    }

    /// Adds to `subst` the types that only the arguments of a trait in the
    /// `where` of `scheme` name.
    fn bind_declared(&self, scheme: &Scheme, subst: &mut HashMap<TyVar, Type>, file: Option<u32>) {
        // One may decide the next, and which of several `impl`s it is: those
        // with one to choose from are first, as in whatever order the type
        // checker met them.
        loop {
            let open = |ty: &Type, subst: &HashMap<TyVar, Type>| {
                let mut vars = Vec::new();
                collect_vars(ty, &mut vars);
                (vars.iter()).any(|v| scheme.vars.contains(v) && !subst.contains_key(v))
            };
            let mut several = None;
            let mut one = None;
            for (var, trait_id, args) in &scheme.declared {
                let Some(ty) = subst.get(var).cloned() else {
                    continue;
                };
                if !args.iter().any(|arg| open(arg, subst)) {
                    continue;
                }
                let known: Vec<Option<Type>> = (args.iter())
                    .map(|arg| (!open(arg, subst)).then(|| substitute(arg, subst)))
                    .collect();
                let known: Vec<Option<&Type>> = known.iter().map(Option::as_ref).collect();
                let mut fitting: Vec<(&ImplRecord, Vec<Type>)> = (self
                    .impls_for(*trait_id, &ty, &known, file))
                .map(|(record, of)| {
                    let given = record.args.iter().map(|a| substitute(a, &of));
                    (record, given.collect())
                })
                .collect();
                // An argument known in part, as the `array<'b>` of
                // `From.from([])`, leaves out the `impl`s for another type.
                let asked: Vec<Type> = args.iter().map(|arg| substitute(arg, subst)).collect();
                let meets =
                    |(_, given): &(&ImplRecord, Vec<Type>)| overlap(asked.iter().zip(given));
                if fitting.iter().any(meets) {
                    fitting.retain(meets);
                }
                let mut fitting = fitting.into_iter();
                let Some((record, given)) = fitting.next() else {
                    continue;
                };
                if fitting.all(|(other, _)| std::ptr::eq(other, record)) {
                    one = Some((args, given));
                    break;
                }
                several.get_or_insert((args, given));
            }
            let Some((args, given)) = one.or(several) else {
                return;
            };
            for (arg, given) in args.iter().zip(&given) {
                self.bind(arg, given, subst);
            }
            // What a wrong type leaves open is asked no more.
            if args.iter().any(|arg| open(arg, subst)) {
                return;
            }
        }
    }

    /// The function for the operation `operation` of an `impl`, of the
    /// concrete type `concrete`: its instance, or for one bound to another
    /// value (`let toArray = walk`), a function that calls that value.
    fn operation_function(
        &mut self,
        operation: DefId,
        subst: HashMap<TyVar, Type>,
        concrete: &Type,
        at: Span,
    ) -> FuncId {
        if self.bodies.contains_key(&operation) {
            return self.instance(operation, subst, at);
        }
        let key = format!("operation {operation:?} {concrete:?}");
        if let Some(func) = self.wrappers.get(&key) {
            return *func;
        }
        let Type::Fun(params, ret) = self.unfold(concrete) else {
            unreachable!("an operation of a built-in trait is a function");
        };
        let param_tys = self.param_tys(&params, at);
        let ret_ty = self.ty(&ret, at);
        let name = format!("{}<value>", self.res.def(operation).name);
        let func = self.add(Function {
            name,
            export: None,
            conv: Conv::Hex,
            params: (0..param_tys.len() as u32).map(VarId).collect(),
            ret: ret_ty,
            vars: Vec::new(),
            body: Vec::new(),
            entry_cleanup: Vec::new(),
            parts: Vec::new(),
            borrowed: Vec::new(),
            boxes: Vec::new(),
        });
        self.wrappers.insert(key, func);
        let global = self.globals.get(&operation).copied();
        let lazy = self.top_lazy.get(&operation).cloned();
        let tag = self.tags.get(&operation).copied();
        let file = self.res.def(operation).file;
        let mut b = Builder::new(self, String::new(), subst);
        b.file = Some(file);
        b.vars = param_tys.clone();
        let args: Vec<VarId> = (0..param_tys.len() as u32).map(VarId).collect();
        let result = if let Some(tag) = tag {
            // The `from` that `@deriving(From)` gives is a constructor.
            b.construct_fields(tag, args)
        } else {
            let closure = match (global, lazy) {
                (Some(global), _) => b.let_(Ty::Obj, Value::Global(global)),
                (None, Some(lazy)) => b.expr(&lazy.value),
                (None, None) => unreachable!("an operation is a function or a value"),
            };
            b.let_(ret_ty, Value::CallClosure(closure, args))
        };
        b.leave(Stmt::Return(result));
        let (vars, body) = b.into_parts();
        let target = &mut self.program.functions[func.0 as usize];
        target.vars = vars;
        target.body = body;
        func
    }

    /// The tag and fields of the record type `ty`, in declaration order.
    /// An inline record is stored as its variant's object (§7), so it has
    /// its constructor's tag; any other record has tag 0.
    fn record(&self, ty: &Type) -> Option<(u32, Vec<FieldInfo>)> {
        let Type::Con(TyCon::Named(id), args) = self.unfold(ty) else {
            return None;
        };
        let decl = self.checked.types.get(&id)?;
        let DeclBody::Record(fields) = &decl.body else {
            return None;
        };
        let map = decl.args_map(&args);
        let fields = fields
            .iter()
            .map(|f| {
                let ty = substitute(&f.ty, &map);
                FieldInfo {
                    name: f.name.clone(),
                    optional: f.optional,
                    // An optional field is stored as an `option`.
                    ty: if f.optional {
                        Type::Con(TyCon::Option, vec![ty])
                    } else {
                        ty
                    },
                }
            })
            .collect();
        Some((self.tags.get(&id).copied().unwrap_or(0), fields))
    }

    /// The modules the type `id` is in, as its own package names it: its
    /// file's module, then those it is nested in. With its package before
    /// it, `Utils.Kinds`, when another file of the program is a module of
    /// that name: two types may not have one name. When they still would, as
    /// a type of the `Kinds` in `src/utils.hex` and one of the
    /// `src/kinds.hex` beside it, a number tells them apart: `Utils.Kinds_2`.
    fn module_of(&self, id: DefId) -> String {
        let module = self.module_path(id);
        if !module.contains('.') {
            return module;
        }
        let name = &self.res.def(id).name;
        let before = (0..id.0).map(DefId).filter(|&other| {
            let def = self.res.def(other);
            def.kind == DefKind::Type && def.name == *name && self.module_path(other) == module
        });
        match before.count() {
            0 => module,
            n => format!("{module}_{}", n + 1),
        }
    }

    fn module_path(&self, id: DefId) -> String {
        let file = self.res.def(id).file;
        let own = match self.res.own_module(file) {
            own if self.res.has_other_module(own, file) => {
                self.res.file_modules[file as usize].as_str()
            }
            own => own,
        };
        let nested = self.res.type_path(id, file);
        let nested = nested.rsplit_once('.').map(|(m, _)| m);
        match (own, nested) {
            ("", nested) => nested.unwrap_or_default().to_string(),
            (own, Some(nested)) => format!("{own}.{nested}"),
            (own, None) => own.to_string(),
        }
    }

    fn show(&self, ty: &Type) -> String {
        let res = self.res;
        let type_name = |id: DefId| res.def(id).name.clone();
        Printer::new(&type_name).print(ty)
    }

    /// Says that `what`, called in a generic function, got a type that is no
    /// record with `@deriving(derive)`. The type checker says it of a call
    /// where the type is written or follows from the code around it.
    fn derived_record(&mut self, what: &str, derive: &str, ty: &Type, at: Span) {
        let unit = Type::Con(TyCon::Unit, Vec::new());
        let (label, help) = match ty {
            // What nothing decides is `unit` here.
            Type::Con(..) | Type::Tuple(_) | Type::Fun(..) if *ty != unit => (
                format!("the function around it is called with `{}`", self.show(ty)),
                format!("call it with a record that has `@deriving({derive})`"),
            ),
            _ => (
                "a call of the function around it does not say which record".to_string(),
                "write the type of the parameter that says which record it is".to_string(),
            ),
        };
        self.diagnostics.push(
            Diagnostic::error(
                format!("{what} needs a record with `@deriving({derive})`"),
                at,
            )
            .with_label(label)
            .with_help(help),
        );
    }

    fn unsupported(&mut self, what: &str, task: &str, at: Span) {
        self.diagnostics.push(
            Diagnostic::error(format!("{what} cannot be compiled yet"), at)
                .with_label(format!("comes with {task}"))
                .with_help("the compiler is still being built; see docs/plan-m2.md"),
        );
    }
}

/// A field of a record type, at a concrete type.
#[derive(Clone)]
struct FieldInfo {
    name: String,
    optional: bool,
    /// The type it is stored as: `option<t>` for an optional field.
    ty: Type,
}

/// A part of a template string, as text.
#[derive(Clone, Copy)]
enum Part {
    /// A string.
    Text(VarId),
    /// A number, a bool or a char: the runtime function that gives its
    /// text and the one that writes it after a string's, and the bytes it
    /// usually takes.
    Scalar {
        show: &'static str,
        append: &'static str,
        value: VarId,
        room: u64,
    },
}

/// One step into a place (see `Builder::assign`).
enum Step {
    /// A field of a record: its slot, or `None` for a `unit` field, and how
    /// it is stored.
    Field(Option<u32>, Ty),
    /// An element of an array: the index, where the indexing is written,
    /// and how the element is stored.
    Index(VarId, Span, flat::Element),
}

/// What a slot holds while its object is taken out to be changed: the
/// value of the empty short string (`hex_runtime::string::inline`), which
/// is no object, so nothing counts it.
const HOLE: i128 = 1;

/// Where each field starts, in 8-byte slots, for fields stored as `tys`:
/// one slot each, two for a 128-bit integer, none for a `unit`.
fn slots(tys: &[Ty]) -> Vec<Option<u32>> {
    let mut next = 0;
    tys.iter()
        .map(|ty| match ty {
            Ty::Unit => None,
            Ty::Int { bits: 128, .. } => {
                next += 2;
                Some(next - 2)
            }
            _ => {
                next += 1;
                Some(next - 1)
            }
        })
        .collect()
}

/// Lowers the body of one function instance.
struct Builder<'a, 'b> {
    cx: &'b mut Lowerer<'a>,
    /// The function's name, which its closures' names start with.
    name: String,
    /// The function's return type, which `try` converts errors to.
    ret: Type,
    /// The concrete type of each type variable of the function.
    subst: HashMap<TyVar, Type>,
    vars: Vec<Ty>,
    body: Vec<Stmt>,
    /// The variable of each local binding.
    locals: HashMap<DefId, VarId>,
    /// The locals whose variable holds their box (see `closures`).
    boxes: HashSet<DefId>,
    /// The variables that hold a box, for [`Function::boxes`].
    box_vars: Vec<VarId>,
    /// The local generic functions, lowered where they are used.
    lazy: HashMap<DefId, closures::Lazy>,
    /// Set after a `return`, `break`, `continue` or `panic`: the code after
    /// it in the same block never runs, so it is left out.
    dead: bool,
    /// How many block labels are taken.
    labels: u32,
    /// In a closure given to `Shared.modify`, its `mut` parameter, whose
    /// last value it returns with its result (D56).
    gives_back: Option<DefId>,
    /// The shapes told so far in the list being built and the lists around
    /// it, for `switch` to tell them again in its cases' bodies (T84).
    shapes: Vec<Shape>,
    /// Whether [`crate::rc`] counts the function's references; a derived
    /// function counts its own (see `derive`).
    counted: bool,
    /// In a derived function of an `option` that is what it holds (D132):
    /// the one part of its `Some` is the value itself.
    bare: bool,
    /// The source file of the code being lowered, where its `opaque` types
    /// are their representation (D29); none for generated functions.
    file: Option<u32>,
    /// Whether the value being worked on has a type variable as its type in
    /// the code ([`Builder::as_written`]), and whether an alias around that
    /// variable has `@noShow`.
    variable: bool,
    hidden: bool,
    /// Each copy a read of a `let mut` variable set, with the variable
    /// (see `copies`).
    copies: Vec<(VarId, VarId)>,
    /// The `f` of each function given to an intrinsic of `Fields` being
    /// inlined, with the field at hand (see `fields`).
    field_at: HashMap<DefId, fields::FieldAt>,
    /// The `c` of each function given to an intrinsic of `Constructors`
    /// being inlined, with the constructor at hand.
    ctor_at: HashMap<DefId, fields::CtorAt>,
    /// Inside such a function that may leave early: the block a `return`
    /// leaves, and the variable it sets.
    exit: Option<(u32, VarId)>,
}

/// A variable whose object has a known shape, as [`Stmt::Shape`] tells it.
type Shape = (VarId, Option<u32>, Vec<Ty>);

/// A place to assign or change in place: the variable at its root, and the
/// steps from it, as [`Builder::place`] finds them.
type Place = (VarId, Vec<(Step, Type)>);

impl<'a, 'b> Builder<'a, 'b> {
    /// A builder for the body of the function `name`, with the type
    /// arguments `subst`.
    fn new(cx: &'b mut Lowerer<'a>, name: String, subst: HashMap<TyVar, Type>) -> Self {
        let lazy = cx.top_lazy.clone();
        Builder {
            cx,
            name,
            ret: Type::Error,
            subst,
            vars: Vec::new(),
            body: Vec::new(),
            locals: HashMap::new(),
            boxes: HashSet::new(),
            box_vars: Vec::new(),
            lazy,
            dead: false,
            labels: 0,
            gives_back: None,
            shapes: Vec::new(),
            counted: true,
            bare: false,
            file: None,
            variable: false,
            hidden: false,
            copies: Vec::new(),
            field_at: HashMap::new(),
            ctor_at: HashMap::new(),
            exit: None,
        }
    }

    /// The function's variables and statements, without the copies of
    /// `let mut` variables nothing needs (see `copies`).
    fn into_parts(self) -> (Vec<Ty>, Vec<Stmt>) {
        let (vars, body, boxes) = self.into_parts_and_boxes();
        debug_assert!(boxes.is_empty(), "no one is told of the boxes");
        (vars, body)
    }

    /// The same, and which variables hold a box
    /// ([`crate::ir::Function::boxes`]).
    fn into_parts_and_boxes(mut self) -> (Vec<Ty>, Vec<Stmt>, Vec<VarId>) {
        let boxes = &mut self.box_vars;
        copies::settle(&mut self.vars, &mut self.body, boxes, &self.copies);
        (self.vars, self.body, self.box_vars)
    }

    /// The value of the `let mut` variable `var` here: a copy, which later
    /// writes of `var` do not change (B1–B3).
    fn read_mut(&mut self, var: VarId) -> VarId {
        let copy = self.var(self.vars[var.0 as usize]);
        self.push(Stmt::Assign(copy, var));
        self.copies.push((copy, var));
        copy
    }

    /// `ty` as an operator in this code takes it. In the file of an
    /// `opaque` alias that is its representation (D29), as the type checker
    /// has it: there `+` on the type is the representation's. A record or a
    /// variant has no other type behind it, and code that says `'a` does
    /// not see what the type is made of ([`Builder::written_at`]).
    fn seen(&self, ty: &Type) -> Type {
        let mut ty = ty.clone();
        while let (Some(body), false) = (self.behind(&ty), self.variable) {
            ty = body;
        }
        ty
    }

    /// Whether `ty` is an alias with `@noShow` that this code sees through:
    /// it is hidden here too, whatever `impl` the type behind it has. Code
    /// that says `'a` does not see through it, so its own `impl Show` counts.
    fn hides(&self, ty: &Type) -> bool {
        self.hidden || !self.variable && self.behind(ty).is_some() && self.cx.is_hidden(ty)
    }

    /// What the `opaque` alias `ty` stands for, if this code sees that.
    fn behind(&self, ty: &Type) -> Option<Type> {
        let (Type::Con(TyCon::Named(id), args), Some(file)) = (ty, self.file) else {
            return None;
        };
        let decl = self.cx.checked.types.get(id)?;
        let DeclBody::Alias(target) = &decl.body else {
            return None;
        };
        (decl.opaque && self.cx.res.sees_inside(file, self.cx.res.def(*id).file))
            .then(|| substitute(target, &decl.args_map(args)))
    }

    /// The operation `member` of the `impl` of `trait_name` for `ty`, as
    /// [`Lowerer::builtin_operation`] finds it for the type that this code
    /// sees ([`Builder::seen`]).
    fn own_operation(
        &mut self,
        trait_name: &str,
        member: &str,
        ty: &Type,
        at: Span,
    ) -> Option<(FuncId, Type)> {
        let ty = self.seen(ty);
        self.cx.builtin_operation(trait_name, member, &ty, at)
    }

    /// What `f` gives, for a value the code wrote at `span`, with its type
    /// as [`Builder::seen`] takes it there ([`Builder::as_written`]).
    fn written_at<T>(&mut self, span: Span, f: impl FnOnce(&mut Self, &Type) -> T) -> T {
        let written = self.cx.expr_type(span);
        self.as_written(&written, f)
    }

    /// What `f` gives for the type `written` in the code. Where it is a type
    /// variable, or stands for one in this file, as `box<'a>` of `opaque type
    /// box<'a> = 'a` does, the type the variable has here is taken as every
    /// other file sees it: what the code sees of it is `'a`.
    fn as_written<T>(&mut self, written: &Type, f: impl FnOnce(&mut Self, &Type) -> T) -> T {
        let mut ty = substitute(written, &self.subst);
        let mut behind = written.clone();
        while let Some(body) = self.behind(&behind) {
            behind = body;
        }
        let variable = matches!(behind, Type::Var(_));
        let mut hidden = false;
        if variable && behind != *written {
            hidden = self.cx.is_hidden(&ty);
            ty = substitute(&behind, &self.subst);
        }
        let outer = std::mem::replace(&mut self.variable, variable);
        let outer_hidden = std::mem::replace(&mut self.hidden, hidden);
        let result = f(self, &ty);
        self.variable = outer;
        self.hidden = outer_hidden;
        result
    }

    /// The function of the operation `member` of the `impl` of `trait_name`
    /// for `ty`, as [`Builder::own_operation`] finds it.
    fn own_impl(&mut self, trait_name: &str, member: &str, ty: &Type, at: Span) -> Option<FuncId> {
        self.own_operation(trait_name, member, ty, at)
            .map(|(func, _)| func)
    }

    fn var(&mut self, ty: Ty) -> VarId {
        self.vars.push(ty);
        VarId(self.vars.len() as u32 - 1)
    }

    fn let_(&mut self, ty: Ty, value: Value) -> VarId {
        let var = self.var(ty);
        self.push(Stmt::Let(var, value));
        var
    }

    fn push(&mut self, stmt: Stmt) {
        if !self.dead {
            self.body.push(stmt);
        }
    }

    /// Marks the coverage block that starts with `stmt`, if one does
    /// (T164).
    fn cover_stmt(&mut self, stmt: &hex_syntax::ast::Stmt) {
        if let Some(index) = self.cx.cover.as_ref().and_then(|plan| plan.at_stmt(stmt)) {
            self.push(Stmt::Cover(index));
        }
    }

    /// Marks the coverage block of the body `expr`, if it is one that is
    /// not a block (T164).
    fn cover_body(&mut self, expr: &Expr) {
        if let Some(index) = self.cx.cover.as_ref().and_then(|plan| plan.at_body(expr)) {
            self.push(Stmt::Cover(index));
        }
    }

    /// Pushes a statement that leaves the block: `return`, `break`,
    /// `continue`, `panic`. Gives a variable for the expression's value,
    /// which no code reads.
    fn leave(&mut self, stmt: Stmt) -> VarId {
        self.push(stmt);
        self.dead = true;
        self.var(Ty::Unit)
    }

    /// `value`, from [`Self::leave`], as the value of the expression at
    /// `span`: stored as its type says, for the code around it, which is
    /// lowered too and never runs.
    fn never(&mut self, value: VarId, span: Span) -> VarId {
        if let Some(ty) = self.stored_at(span) {
            self.vars[value.0 as usize] = ty;
        }
        value
    }

    /// The statements `f` emits, in a block of their own, and whether they
    /// leave it. A block in code that never runs has none.
    fn nested(&mut self, f: impl FnOnce(&mut Self)) -> (Vec<Stmt>, bool) {
        let outer = std::mem::take(&mut self.body);
        let outer_dead = self.dead;
        let shapes = self.shapes.len();
        f(self);
        self.shapes.truncate(shapes);
        let dead = std::mem::replace(&mut self.dead, outer_dead);
        let body = std::mem::replace(&mut self.body, outer);
        (body, dead)
    }

    /// An expression whose value the function returns: a call here is a
    /// tail call, also in the branches of an `if` or a `switch`, and on
    /// the right of `&&` and `||` (§5).
    fn tail(&mut self, expr: &Expr) {
        match &expr.kind {
            // `a && b` returns `b` when `a` is true, and `a || b` when it is
            // false: `n == 0 || isOdd(n - 1)` calls `isOdd` last (§4).
            ExprKind::Binary {
                op: op @ (BinaryOp::And | BinaryOp::Or),
                lhs,
                rhs,
                ..
            } => {
                let and = *op == BinaryOp::And;
                let cond = self.expr(lhs);
                let (decided, _) = self.nested(|s| {
                    let value = s.let_(Ty::Bool, Value::Const(Const::Bool(!and)));
                    s.return_(value);
                });
                let (other, _) = self.nested(|s| s.tail(rhs));
                let (then, else_) = if and {
                    (other, decided)
                } else {
                    (decided, other)
                };
                self.push(Stmt::If { cond, then, else_ });
                self.dead = true;
            }
            // `a ?? f(x)` calls `f` last, when `a` is `None`.
            ExprKind::Binary {
                op: BinaryOp::Coalesce,
                lhs,
                rhs,
                ..
            } => {
                self.coalesce(
                    lhs,
                    |s, value| {
                        s.return_(value);
                    },
                    |s| s.tail(rhs),
                );
                self.dead = true;
            }
            ExprKind::If {
                cond,
                then_block,
                else_branch,
            } => {
                let cond = self.expr(cond);
                let (then, _) = self.nested(|s| s.tail(then_block));
                let (else_, _) = self.nested(|s| match else_branch {
                    Some(e) => {
                        s.cover_body(e);
                        s.tail(e)
                    }
                    None => {
                        let unit = s.unit();
                        s.return_(unit);
                    }
                });
                self.push(Stmt::If { cond, then, else_ });
                self.dead = true;
            }
            ExprKind::Switch { value, arms } => {
                self.switch(expr, value, arms, true);
            }
            ExprKind::TryCatch { value, arms } => {
                self.catch(expr, value, arms, true);
            }
            ExprKind::Block(stmts) if matches!(stmts.last(), Some(s) if matches!(s.kind, StmtKind::Expr(_))) =>
            {
                let (last, init) = stmts.split_last().expect("not empty");
                self.stmts(init);
                self.cover_stmt(last);
                if let StmtKind::Expr(e) = &last.kind {
                    self.tail(e);
                }
            }
            _ => {
                let value = self.expr(expr);
                self.return_(value);
            }
        }
    }

    /// Returns `value`; a closure given to `Shared.modify` returns it with
    /// the last value of its `mut` parameter (D56).
    fn return_(&mut self, value: VarId) -> VarId {
        if let Some((label, result)) = self.exit {
            self.push(Stmt::Assign(result, value));
            return self.leave(Stmt::Exit(label));
        }
        let Some(id) = self.gives_back else {
            return self.leave(Stmt::Return(value));
        };
        let var = self.locals[&id];
        let current = if self.boxes.contains(&id) {
            self.read_box(var, id)
        } else {
            var
        };
        let pair = self.construct_fields(0, vec![value, current]);
        self.leave(Stmt::Return(pair))
    }

    fn unit(&mut self) -> VarId {
        self.let_(Ty::Unit, Value::Const(Const::Unit))
    }

    /// The concrete type of the expression at `span`.
    fn type_at(&self, span: Span) -> Type {
        substitute(&self.cx.expr_type(span), &self.subst)
    }

    fn ty_at(&mut self, span: Span) -> Ty {
        let ty = self.type_at(span);
        self.cx.ty(&ty, span)
    }

    /// Binds the names in `pattern`, which always matches, to the parts of
    /// `value`, of type `ty`.
    fn bind_pattern(&mut self, pattern: &Pattern, value: VarId, ty: &Type) {
        match &pattern.kind {
            PatternKind::Var(name) => self.bind_name(name, value),
            PatternKind::Wildcard | PatternKind::Unit => {}
            _ => {
                let case = Case {
                    pattern,
                    guard: None,
                };
                self.match_cases(value, ty, &[case], &mut |_, _| {}, None);
            }
        }
    }

    fn bind_name(&mut self, name: &Name, var: VarId) {
        if let Some(&id) = self.cx.res.bindings.get(&name.span) {
            self.bind_local(id, var);
        }
    }

    /// Tells [`crate::rc`] that the object in `var` was built with the tag
    /// `tag` and holds fields stored as `storage` from here on (T83), so it
    /// can be released without its drop function.
    pub(super) fn shape(&mut self, var: VarId, tag: u32, storage: &[Ty]) {
        let fields = storage.iter().copied().filter(|t| *t != Ty::Unit);
        self.tell_shape((var, Some(tag), fields.collect()));
    }

    /// Tells the shape of an object (see [`Stmt::Shape`]).
    fn tell_shape(&mut self, shape: Shape) {
        self.shapes.push(shape.clone());
        let (var, tag, fields) = shape;
        self.push(Stmt::Shape(var, tag, fields));
    }

    /// The tag of the record type `ty`, and the storage of its fields.
    fn record_storage(&mut self, ty: &Type, at: Span) -> Option<(u32, Vec<Ty>)> {
        let (tag, fields) = self.cx.record(ty)?;
        Some((tag, fields.iter().map(|f| self.cx.ty(&f.ty, at)).collect()))
    }

    /// The field at `slot` of an object, or `()` for a `unit` field, which
    /// takes no room.
    fn field(&mut self, object: VarId, slot: Option<u32>, storage: Ty) -> VarId {
        match slot {
            Some(slot) => self.let_(storage, Value::Field(object, slot)),
            None => self.unit(),
        }
    }

    /// The slot, storage and type of field `name` of the record type `ty`.
    fn field_of(&mut self, ty: &Type, name: &str, at: Span) -> Option<(Option<u32>, Ty, Type)> {
        let (_, fields) = self.cx.record(ty)?;
        let storage: Vec<Ty> = fields.iter().map(|f| self.cx.ty(&f.ty, at)).collect();
        let i = fields.iter().position(|f| f.name == name)?;
        Some((slots(&storage)[i], storage[i], fields[i].ty.clone()))
    }

    fn expr(&mut self, expr: &Expr) -> VarId {
        let value = self.any_expr(expr);
        if self.cx.recheck && !self.dead {
            self.stored_as_typed(value, expr);
        }
        value
    }

    /// How the type of the expression at `span` is stored, if it is known:
    /// it may not be in code the compiler writes, and in code with an error.
    fn stored_at(&mut self, span: Span) -> Option<Ty> {
        let ty = self.type_at(span);
        let mut vars = Vec::new();
        collect_vars(&ty, &mut vars);
        (ty != Type::Error && vars.is_empty()).then(|| self.cx.ty(&ty, span))
    }

    /// When types are checked again ([`hex_types::recheck`]): `value`, the
    /// code for `expr`, is stored as its type says.
    fn stored_as_typed(&mut self, value: VarId, expr: &Expr) {
        if !self.cx.diagnostics.is_empty() {
            return;
        }
        let Some(typed) = self.stored_at(expr.span) else {
            return;
        };
        let stored = self.vars[value.0 as usize];
        if stored != typed {
            let shown = self.cx.show(&self.type_at(expr.span));
            let message = format!("compiled to `{stored:?}`, with the type `{shown}`");
            (self.cx.diagnostics).push(hex_types::recheck::internal_error(message, expr.span));
        }
    }

    fn any_expr(&mut self, expr: &Expr) -> VarId {
        match &expr.kind {
            ExprKind::String(text) => {
                let id = self.cx.string(text);
                self.let_(Ty::Obj, Value::Const(Const::Str(id)))
            }
            ExprKind::Int { digits, .. } => {
                let ty = self.ty_at(expr.span);
                self.let_(ty, Value::Const(Const::Int(int_value(digits))))
            }
            ExprKind::Float { digits, .. } => {
                let ty = self.ty_at(expr.span);
                let value = digits.replace('_', "").parse().unwrap_or(f64::NAN);
                self.let_(ty, Value::Const(Const::Float(value)))
            }
            ExprKind::Bool(b) => self.let_(Ty::Bool, Value::Const(Const::Bool(*b))),
            ExprKind::Unary { op, operand } => self.unary(expr, *op, operand),
            ExprKind::Binary {
                op,
                op_span,
                lhs,
                rhs,
            } => self.binary(expr, *op, *op_span, lhs, rhs),
            ExprKind::Char(c) => self.let_(Ty::Char, Value::Const(Const::Char(*c))),
            ExprKind::Unit => self.unit(),
            // `{}` where a record whose fields are all optional is expected
            // (D331 (1)).
            ExprKind::Block(stmts)
                if self.cx.notes(expr.span).empty_records.contains(&expr.span)
                    && self.cx.record(&self.type_at(expr.span)).is_some() =>
            {
                debug_assert!(stmts.is_empty());
                self.record(expr, None, &[])
            }
            ExprKind::Block(stmts) => self.block(stmts),
            ExprKind::Var(path) => match self.cx.res.uses.get(&path.last().span) {
                Some(&id) => self.value_of(expr, id),
                None => {
                    self.cx
                        .unsupported("this function as a value", "T46", expr.span);
                    self.unit()
                }
            },
            ExprKind::Constructor(path) => {
                let ctor = self.cx.res.uses.get(&path.last().span).copied();
                let tag = ctor.and_then(|c| self.cx.tags.get(&c).copied());
                match (ctor, tag) {
                    (Some(ctor), Some(tag)) if matches!(self.type_at(expr.span), Type::Fun(..)) => {
                        self.constructor_value(expr, ctor, tag)
                    }
                    _ => self.construct(expr, path, &[]),
                }
            }
            ExprKind::Function(function) => {
                let subst = self.subst.clone();
                self.closure(expr.span, function, None, subst)
            }
            ExprKind::Call { .. } | ExprKind::Pipe { .. } if self.embed_at(expr.span).is_some() => {
                self.embed(expr)
            }
            ExprKind::Call { callee, args } => self.call(expr, callee, None, args),
            ExprKind::Pipe { value, func, args } => {
                self.call(expr, func, Some(value), args.as_deref().unwrap_or_default())
            }
            ExprKind::Template(parts) => self.template(parts),
            ExprKind::If {
                cond,
                then_block,
                else_branch,
            } => {
                let cond = self.expr(cond);
                let ty = self.ty_at(expr.span);
                let result = self.var(ty);
                let (then, then_leaves) = self.nested(|s| {
                    let value = s.expr(then_block);
                    s.push(Stmt::Assign(result, value));
                });
                let (else_, else_leaves) = self.nested(|s| {
                    let value = match else_branch {
                        Some(e) => {
                            s.cover_body(e);
                            s.expr(e)
                        }
                        None => s.unit(),
                    };
                    s.push(Stmt::Assign(result, value));
                });
                self.push(Stmt::If { cond, then, else_ });
                self.dead = self.dead || (then_leaves && else_leaves);
                result
            }
            ExprKind::While { cond, body } => {
                let (body, _) = self.nested(|s| {
                    let cond = s.expr(cond);
                    let stop = s.let_(Ty::Bool, Value::Not(cond));
                    let (then, _) = s.nested(|s| {
                        s.leave(Stmt::Break);
                    });
                    s.push(Stmt::If {
                        cond: stop,
                        then,
                        else_: Vec::new(),
                    });
                    s.expr(body);
                });
                self.push(Stmt::Loop {
                    body,
                    step: Vec::new(),
                    held: Vec::new(),
                    charge: Charge::One,
                });
                self.unit()
            }
            ExprKind::For {
                pattern,
                iter: ForIter::Range { start, end, down },
                body,
            } => self.range_loop(pattern, start, end, *down, body),
            ExprKind::For {
                pattern,
                iter: ForIter::Each(items),
                body,
            } => self.each_loop(pattern, items, body),
            ExprKind::Array(elements) => self.array(expr, elements),
            ExprKind::Index { value, index } => self.index(expr, value, index),
            ExprKind::Break => {
                let left = self.leave(Stmt::Break);
                self.never(left, expr.span)
            }
            ExprKind::Continue => {
                let left = self.leave(Stmt::Continue);
                self.never(left, expr.span)
            }
            ExprKind::Return(value) => {
                // The checker may not have meant another function than the
                // one this is the code of.
                if self.cx.recheck {
                    let (given, at) = match value {
                        Some(v) => (self.type_at(v.span), v.span),
                        None => (Type::unit(), expr.span),
                    };
                    let ret = self.ret.clone();
                    self.cx.same_type(&ret, &given, at);
                }
                match value {
                    // A call in it is a tail call too, as in the last
                    // expression of the function (§5).
                    Some(v) => self.tail(v),
                    None => {
                        let unit = self.unit();
                        self.return_(unit);
                    }
                }
                self.dead = true;
                let left = self.var(Ty::Unit);
                self.never(left, expr.span)
            }
            ExprKind::Assign { target, value } => {
                // The indexes of the place, then the value (D203).
                let place = self.place(target);
                let value = self.expr(value);
                self.assign(place, value);
                self.unit()
            }
            ExprKind::Switch { value, arms } => self.switch(expr, value, arms, false),
            ExprKind::Tuple(elements) => {
                let parts = elements.iter().map(|e| self.expr(e)).collect();
                self.construct_fields(0, parts)
            }
            ExprKind::Record { spread, fields } => self.record(expr, spread.as_deref(), fields),
            ExprKind::Field { value, name } => {
                if let Some(&read) = self.cx.checked.derive_attr_reads.get(&expr.span) {
                    return self.attr_read(expr, read);
                }
                if let Some(found) = self.field_property(value, name) {
                    return found;
                }
                if let Some(&var) = self.cx.checked.derive_names.get(&expr.span) {
                    // `self.name` in a derive (T408): the type's name;
                    // `self.moduleName`, the modules it is in (D347); and
                    // `self.arguments`, its arguments with theirs.
                    let name = match self.subst.get(&var).map(|t| self.cx.unfold(t)) {
                        Some(Type::Con(TyCon::Named(id), _)) if name.text == "moduleName" => {
                            self.cx.module_of(id)
                        }
                        Some(Type::Con(TyCon::Named(_), args)) if name.text == "arguments" => {
                            let full = |id: DefId| {
                                let name = &self.cx.res.def(id).name;
                                match self.cx.module_of(id) {
                                    module if module.is_empty() => name.clone(),
                                    module => format!("{module}.{name}"),
                                }
                            };
                            let shown: Vec<String> = (args.iter())
                                .map(|arg| Printer::new(&full).print(arg))
                                .collect();
                            match shown.is_empty() {
                                true => String::new(),
                                false => format!("<{}>", shown.join(", ")),
                            }
                        }
                        Some(Type::Con(TyCon::Named(id), _)) => self.cx.res.def(id).name.clone(),
                        _ => String::new(),
                    };
                    let text = self.cx.string(&name);
                    return self.let_(Ty::Obj, Value::Const(Const::Str(text)));
                }
                let object = self.expr(value);
                let ty = self.type_at(value.span);
                if let Some((tag, storage)) = self.record_storage(&ty, name.span) {
                    self.shape(object, tag, &storage);
                }
                match self.field_of(&ty, &name.text, name.span) {
                    Some((slot, storage, _)) => self.field(object, slot, storage),
                    None => self.unit(),
                }
            }
            ExprKind::Try(value) => self.try_(expr, value),
            ExprKind::TryCatch { value, arms } => self.catch(expr, value, arms, false),
        }
    }

    /// `{a: 1, b}` or `{...base, a: 1}`: the spread, then the given values
    /// in the order written, then the record with its fields in the order
    /// declared. A field not given is the spread's, or `None` (§7).
    fn record(&mut self, expr: &Expr, spread: Option<&Expr>, fields: &[RecordField]) -> VarId {
        let ty = self.type_at(expr.span);
        let Some((tag, declared)) = self.cx.record(&ty) else {
            self.cx.unsupported("this record", "T41", expr.span);
            return self.unit();
        };
        let base = spread.map(|s| self.expr(s));
        let mut given = HashMap::new();
        for field in fields {
            let value = match &field.value {
                Some(value) => self.expr(value),
                // `{name}` is `{name: name}`.
                None => self.expr(&Expr {
                    kind: ExprKind::Var(Path {
                        segments: vec![field.name.clone()],
                        span: field.name.span,
                    }),
                    span: field.name.span,
                }),
            };
            given.insert(field.name.text.as_str(), (value, field.optional));
        }
        let storage: Vec<Ty> = declared
            .iter()
            .map(|f| self.cx.ty(&f.ty, expr.span))
            .collect();
        let slots = slots(&storage);
        if let Some(base) = base {
            self.shape(base, tag, &storage);
        }
        let mut parts = Vec::new();
        for (i, decl) in declared.iter().enumerate() {
            let part = match (given.remove(decl.name.as_str()), base) {
                // `age: 54` stores `Some(54)`; `age: ?x` stores `x`.
                (Some((value, false)), _) if decl.optional => {
                    self.some_of(&decl.ty, value, expr.span)
                }
                (Some((value, _)), _) => value,
                (None, Some(base)) => self.field(base, slots[i], storage[i]),
                (None, None) => self.none_of(&decl.ty, expr.span),
            };
            parts.push(part);
        }
        self.construct_fields(tag, parts)
    }

    /// `x = value`, or `x.a[i].b = value` with copy-on-write (§4, §7): each
    /// record or array on the way is copied unless this is its only
    /// reference, then changed in place. A part taken out of its parent is
    /// put back at the end, so it is still the only reference while it is
    /// changed.
    fn assign(&mut self, place: Option<Place>, value: VarId) {
        let Some((root, mut steps)) = place else {
            return;
        };
        let Some((last, ty)) = steps.pop() else {
            return self.push(Stmt::Assign(root, value));
        };
        self.check_place(root, &steps, Some(&last));
        // `xs[i].f = v` of a record stored flat writes the field where it
        // is.
        if let (Step::Field(Some(slot), _), Some((Step::Index(index, _, element), _))) =
            (&last, steps.last())
        {
            if element.flat.is_some() {
                let (slot, index, element) = (*slot, *index, element.clone());
                let (_, array_ty) = steps.pop().expect("an index");
                let (array, taken) = self.take_all(root, steps);
                self.make_unique(array, &array_ty);
                self.store_part(array, index, &element, slot, value);
                return self.put_back(array, taken);
            }
        }
        let (object, taken) = self.take_all(root, steps);
        self.make_unique(object, &ty);
        match last {
            Step::Field(Some(slot), stored) => {
                if stored == Ty::Obj {
                    self.push(Stmt::DecField(object, slot));
                }
                let value = self.keep_in_box(object, value, stored);
                self.push(Stmt::Store(object, slot, value));
            }
            Step::Field(None, _) => {}
            Step::Index(index, _, element) => {
                if element.is_object() {
                    self.push(Stmt::DecElement(object, index));
                }
                self.store_element(object, index, &element, value);
            }
        }
        self.put_back(object, taken);
    }

    /// Checks every index of the place from `root` through `steps`, and
    /// `last`, before anything is taken out of it (R6): a panic while a
    /// part is out would release it twice, once as the part and once with
    /// its parent. The parts are read here only to find the arrays the
    /// indexes are checked against.
    fn check_place(&mut self, root: VarId, steps: &[(Step, Type)], last: Option<&Step>) {
        let indexed = |step: &Step| matches!(step, Step::Index(..));
        let last_indexed = last.is_some_and(indexed);
        // How many of `steps` lead to an index still to check.
        let needed = if last_indexed {
            steps.len()
        } else {
            match steps.iter().rposition(|(step, _)| indexed(step)) {
                Some(at) => at + 1,
                None => return,
            }
        };
        let mut object = root;
        for (i, (step, _)) in steps.iter().take(needed).enumerate() {
            let more = i + 1 < needed || last_indexed;
            match step {
                Step::Field(Some(slot), stored) => {
                    object = self.let_(*stored, Value::Field(object, *slot));
                }
                Step::Field(None, _) => return,
                Step::Index(index, span, element) => {
                    self.check_bounds(object, *index, *span);
                    // No array is under a record stored flat.
                    if element.flat.is_some() {
                        return;
                    }
                    if more {
                        object = self.element(object, *index, element);
                    }
                }
            }
        }
        if let Some(Step::Index(index, span, _)) = last {
            self.check_bounds(object, *index, *span);
        }
    }

    /// Runs `change` on the value at the place `target`, as an inout
    /// argument (D9): the parts on the way are taken out as in `assign`,
    /// and `change` gets the variable holding the value, and its type.
    /// `place` is [`Self::place`] of `target`, computed before the other
    /// arguments, as the first argument is (D203).
    fn modify(
        &mut self,
        target: &Expr,
        place: Option<Place>,
        change: &mut dyn FnMut(&mut Self, VarId, &Type),
    ) {
        let Some((root, steps)) = place else {
            return;
        };
        self.check_place(root, &steps, None);
        let (object, taken) = self.take_all(root, steps);
        let ty = self.type_at(target.span);
        change(self, object, &ty);
        self.put_back(object, taken);
    }

    /// The variable at the root of the place `target`, such as `u` in
    /// `u.tags[i]`, and the steps from it, each with the type of the value
    /// it starts from. The indexes are computed here, left to right.
    fn place(&mut self, target: &Expr) -> Option<Place> {
        let mut parts = Vec::new();
        let mut root = target;
        while let ExprKind::Field { value, .. } | ExprKind::Index { value, .. } = &root.kind {
            parts.push(root);
            root = value;
        }
        let local = match &root.kind {
            ExprKind::Var(path) => self.cx.res.uses.get(&path.last().span).copied(),
            _ => None,
        };
        let id = local?;
        let var = *self.locals.get(&id)?;
        let mut steps = Vec::new();
        if self.boxes.contains(&id) {
            // The variable is the box's field. A box is shared on purpose,
            // so it is never copied: no record or array type is given.
            let stored = self.box_type(id);
            steps.push((Step::Field(slots(&[stored])[0], stored), Type::Error));
        }
        for part in parts.into_iter().rev() {
            let step = match &part.kind {
                ExprKind::Field { value, name } => {
                    let ty = self.type_at(value.span);
                    let (slot, stored, _) = self.field_of(&ty, &name.text, name.span)?;
                    (Step::Field(slot, stored), ty)
                }
                ExprKind::Index { value, index } => {
                    let ty = self.type_at(value.span);
                    let index = self.expr(index);
                    let element = self.type_at(part.span);
                    let element = self.cx.element(&element, part.span);
                    (Step::Index(index, part.span, element), ty)
                }
                _ => unreachable!("only fields and indexes are collected"),
            };
            steps.push(step);
        }
        Some((var, steps))
    }

    /// Takes the part at each step out of the value before it, made unique
    /// first, starting from `root`: the last part, and the parents with
    /// their steps, to put back with [`Self::put_back`]. The indexes were
    /// checked by [`Self::check_place`].
    ///
    /// The hole a part leaves holds no object until it is put back (R6),
    /// which releasing skips: a panic meanwhile, in the code that changes
    /// the part or as a cancelled task stops, releases the part only as
    /// the variable that holds it, not again with its parent. What it
    /// holds is the value of an empty short string ([`HOLE`], D131), so
    /// the one test compiled code makes before it counts covers both.
    fn take_all(&mut self, root: VarId, steps: Vec<(Step, Type)>) -> (VarId, Vec<(VarId, Step)>) {
        let mut object = root;
        let mut taken = Vec::new();
        for (step, ty) in steps {
            self.make_unique(object, &ty);
            // A part with more steps after it is a record or an array.
            let part = match step {
                Step::Field(Some(slot), stored) => {
                    let part = self.let_(stored, Value::Field(object, slot));
                    self.push(Stmt::DecField(object, slot));
                    if stored == Ty::Obj {
                        let hole = self.let_(arrays::U64, Value::Const(Const::Int(HOLE)));
                        self.push(Stmt::Store(object, slot, hole));
                    }
                    part
                }
                Step::Field(None, _) => self.unit(),
                Step::Index(index, _, ref element) => {
                    let part = self.element(object, index, element);
                    // A record stored flat is made here, so `object` holds
                    // nothing of it.
                    if element.flat.is_none() {
                        self.push(Stmt::DecElement(object, index));
                    }
                    if element.is_object() {
                        let hole = self.let_(arrays::U64, Value::Const(Const::Int(HOLE)));
                        self.push(Stmt::StoreElement(object, index, hole));
                    }
                    part
                }
            };
            taken.push((object, step));
            object = part;
        }
        (object, taken)
    }

    /// What a box, `object` when it is one, may hold of `value`: a box is
    /// changed in place without a copy, so a value from an arena younger
    /// than the box is copied out to where the box is (T87, D65).
    fn keep_in_box(&mut self, object: VarId, value: VarId, stored: Ty) -> VarId {
        let boxed = self
            .boxes
            .iter()
            .any(|id| self.locals.get(id) == Some(&object));
        if stored != Ty::Obj || !boxed {
            return value;
        }
        self.let_(
            Ty::Obj,
            Value::Runtime("hex_arena_keep", vec![object, value]),
        )
    }

    /// Puts the parts [`Self::take_all`] took back where they were.
    fn put_back(&mut self, mut object: VarId, taken: Vec<(VarId, Step)>) {
        for (parent, step) in taken.into_iter().rev() {
            match step {
                Step::Field(Some(slot), stored) => {
                    let object = self.keep_in_box(parent, object, stored);
                    self.push(Stmt::Store(parent, slot, object));
                }
                Step::Field(None, _) => {}
                Step::Index(index, _, element) => {
                    self.store_element(parent, index, &element, object);
                }
            }
            object = parent;
        }
    }

    /// Replaces the record or array in `var`, of type `ty`, with a copy of
    /// it unless it can be changed in place.
    fn make_unique(&mut self, var: VarId, ty: &Type) {
        if self.cx.element_type(ty).is_some() {
            return self.make_array_unique(var);
        }
        self.make_record_unique(var, ty);
    }

    /// Replaces the record in `var`, of type `ty`, with a copy of it unless
    /// `var` holds its only reference.
    fn make_record_unique(&mut self, var: VarId, ty: &Type) {
        let Some((tag, fields)) = self.cx.record(ty) else {
            return;
        };
        let unique = self.let_(Ty::Bool, Value::Runtime("hex_is_unique", vec![var]));
        let (else_, _) = self.nested(|s| {
            let storage: Vec<Ty> = fields
                .iter()
                .map(|f| s.cx.ty(&f.ty, Span::empty(0)))
                .collect();
            let parts = slots(&storage)
                .into_iter()
                .zip(&storage)
                .map(|(slot, t)| s.field(var, slot, *t))
                .collect();
            let copy = s.construct_fields(tag, parts);
            s.push(Stmt::Assign(var, copy));
        });
        self.push(Stmt::If {
            cond: unique,
            then: Vec::new(),
            else_,
        });
    }

    /// `-x` and `!x`. A minus before a number literal is part of it, so
    /// `-128i8` is not a negated `128i8`, which does not fit (D21.11).
    fn unary(&mut self, expr: &Expr, op: UnaryOp, operand: &Expr) -> VarId {
        let ty = self.ty_at(expr.span);
        match (op, &operand.kind) {
            (UnaryOp::Neg, ExprKind::Int { digits, .. }) => self.let_(
                ty,
                Value::Const(Const::Int(int_value(digits).wrapping_neg())),
            ),
            (UnaryOp::Neg, ExprKind::Float { digits, .. }) => {
                let value: f64 = digits.replace('_', "").parse().unwrap_or(f64::NAN);
                self.let_(ty, Value::Const(Const::Float(-value)))
            }
            (UnaryOp::Neg, _) => {
                let value = self.expr(operand);
                let own = self.written_at(expr.span, |s, ty| {
                    s.own_impl("Num", "negate", ty, expr.span)
                });
                if let Some(func) = own {
                    return self.let_(ty, Value::Call(func, vec![value]));
                }
                self.only_numbers(ty, &[value], &self.type_at(expr.span), expr.span);
                let at = self.cx.loc(expr.span);
                self.let_(ty, Value::Neg(value, at))
            }
            (UnaryOp::Not, _) => {
                let value = self.expr(operand);
                self.let_(Ty::Bool, Value::Not(value))
            }
        }
    }

    /// The branches of `lhs ?? rhs` (§3, D409): `some` with what the
    /// option holds, and `none`, which evaluates `rhs`.
    fn coalesce(
        &mut self,
        lhs: &Expr,
        some: impl FnOnce(&mut Self, VarId),
        none: impl FnOnce(&mut Self),
    ) {
        let option = self.expr(lhs);
        let ty = self.type_at(lhs.span);
        let stored = match self.cx.unfold(&ty) {
            Type::Con(TyCon::Option, args) => self.cx.ty(&args[0], lhs.span),
            _ => Ty::Unit,
        };
        let tag = self.tag_of(option, &ty, lhs.span);
        let i32 = Ty::Int {
            bits: 32,
            signed: true,
        };
        let zero = self.let_(i32, Value::Const(Const::Int(0)));
        let missing = self.let_(Ty::Bool, Value::Compare(CmpOp::Eq, tag, zero));
        let (then, _) = self.nested(none);
        let (else_, _) = self.nested(|s| {
            let value = s.payload_of(option, &ty, stored, lhs.span);
            some(s, value);
        });
        self.push(Stmt::If {
            cond: missing,
            then,
            else_,
        });
    }

    /// Whether arithmetic that gives a `ty` has numbers to work with. The
    /// type checker saw to it; if it did not, as for a type that another
    /// file found (D468), this stops with an error instead of adding two
    /// addresses. It is asked in every build, as it costs nothing.
    pub(super) fn only_numbers(&mut self, ty: Ty, values: &[VarId], typed: &Type, at: Span) {
        let number = matches!(ty, Ty::Int { .. } | Ty::F32 | Ty::F64);
        let alike = values.iter().all(|v| self.vars[v.0 as usize] == ty);
        if (number && alike) || self.dead || !self.cx.diagnostics.is_empty() {
            return;
        }
        let shown = self.cx.show(typed);
        let message = format!("arithmetic on what is not a number: `{shown}`");
        (self.cx.diagnostics).push(hex_types::recheck::internal_error(message, at));
    }

    /// Arithmetic and comparisons; `&&` and `||` come with control flow.
    fn binary(
        &mut self,
        expr: &Expr,
        op: BinaryOp,
        op_span: Span,
        lhs: &Expr,
        rhs: &Expr,
    ) -> VarId {
        let arith = match op {
            BinaryOp::Add => Some(ArithOp::Add),
            BinaryOp::Sub => Some(ArithOp::Sub),
            BinaryOp::Mul => Some(ArithOp::Mul),
            BinaryOp::Div => Some(ArithOp::Div),
            BinaryOp::Rem => Some(ArithOp::Rem),
            BinaryOp::WrappingAdd => Some(ArithOp::WrappingAdd),
            BinaryOp::WrappingSub => Some(ArithOp::WrappingSub),
            BinaryOp::WrappingMul => Some(ArithOp::WrappingMul),
            _ => None,
        };
        let cmp = match op {
            BinaryOp::Eq => Some(CmpOp::Eq),
            BinaryOp::NotEq => Some(CmpOp::Ne),
            BinaryOp::Lt => Some(CmpOp::Lt),
            BinaryOp::LtEq => Some(CmpOp::Le),
            BinaryOp::Gt => Some(CmpOp::Gt),
            BinaryOp::GtEq => Some(CmpOp::Ge),
            _ => None,
        };
        if op == BinaryOp::Coalesce {
            let ty = self.ty_at(expr.span);
            let result = self.var(ty);
            self.coalesce(
                lhs,
                |s, value| s.push(Stmt::Assign(result, value)),
                |s| {
                    let value = s.expr(rhs);
                    s.push(Stmt::Assign(result, value));
                },
            );
            return result;
        }
        if arith.is_none() && cmp.is_none() {
            // `a && b` is `if a { b } else { false }`, `a || b` is
            // `if a { true } else { b }`.
            let a = self.expr(lhs);
            let result = self.var(Ty::Bool);
            let and = op == BinaryOp::And;
            let (evaluate, constant) = (
                self.nested(|s| {
                    let b = s.expr(rhs);
                    s.push(Stmt::Assign(result, b));
                })
                .0,
                self.nested(|s| {
                    let c = s.let_(Ty::Bool, Value::Const(Const::Bool(!and)));
                    s.push(Stmt::Assign(result, c));
                })
                .0,
            );
            let (then, else_) = if and {
                (evaluate, constant)
            } else {
                (constant, evaluate)
            };
            self.push(Stmt::If {
                cond: a,
                then,
                else_,
            });
            return result;
        }
        let a = self.expr(lhs);
        let b = self.expr(rhs);
        // Strings and compound values compare structurally (§8), and a
        // type with an `impl` of Eq or Ord through it (T101).
        let structural = cmp.and_then(|op| {
            let kind = match op {
                CmpOp::Eq | CmpOp::Ne => derive::Derive::Eq,
                _ => derive::Derive::Compare,
            };
            let own = self.written_at(lhs.span, |s, ty| s.operation(kind, ty, op_span).is_some());
            (own || self.vars[a.0 as usize] == Ty::Obj).then_some(op)
        });
        if let Some(op) = structural {
            return self.written_at(lhs.span, |s, ty| match op {
                CmpOp::Eq => s.equal(a, b, ty, op_span),
                CmpOp::Ne => {
                    let same = s.equal(a, b, ty, op_span);
                    s.let_(Ty::Bool, Value::Not(same))
                }
                _ => {
                    let order = s.ordering(a, b, ty, op_span);
                    let zero = s.let_(order_ty(), Value::Const(Const::Int(0)));
                    s.let_(Ty::Bool, Value::Compare(op, order, zero))
                }
            });
        }
        // `+`, `-`, `*`, `/` and `%` through an `impl Num` (T101).
        let member = match op {
            BinaryOp::Add => Some("add"),
            BinaryOp::Sub => Some("subtract"),
            BinaryOp::Mul => Some("multiply"),
            BinaryOp::Div => Some("divide"),
            BinaryOp::Rem => Some("remainder"),
            _ => None,
        };
        if let Some(member) = member {
            let own = self.written_at(expr.span, |s, ty| s.own_impl("Num", member, ty, op_span));
            if let Some(func) = own {
                let ty = self.ty_at(expr.span);
                return self.let_(ty, Value::Call(func, vec![a, b]));
            }
        }
        match (arith, cmp) {
            (Some(op), _) => {
                let ty = self.ty_at(expr.span);
                self.only_numbers(ty, &[a, b], &self.type_at(expr.span), op_span);
                let at = self.cx.loc(op_span);
                self.let_(ty, Value::Arith(op, a, b, at))
            }
            (_, Some(op)) => self.let_(Ty::Bool, Value::Compare(op, a, b)),
            _ => unreachable!("checked above"),
        }
    }

    /// The call of `Fs.embedText` or `Fs.embedBytes` at `span`, if it is
    /// one (T447).
    fn embed_at(&self, span: Span) -> Option<&'a hex_types::check::Embed> {
        let checked: &'a Checked = self.cx.checked;
        checked.embeds.iter().find(|embed| embed.call == span)
    }

    /// `Fs.embedText("x")` and `Fs.embedBytes("x")` (D326, T447): the
    /// contents of the file, which the build read, as a static string, and
    /// for `bytes` a buffer made from it.
    fn embed(&mut self, expr: &Expr) -> VarId {
        let embed = self.embed_at(expr.span).expect("an embed");
        let Some(contents) = &embed.contents else {
            self.cx.unsupported(
                "a file read when building, outside `hex build` and `hex test`",
                "T447",
                expr.span,
            );
            return self.unit();
        };
        let id = self.cx.blob(contents);
        let text = self.let_(Ty::Obj, Value::Const(Const::Str(id)));
        if embed.bytes {
            self.let_(Ty::Obj, Value::Runtime("hex_bytes_from_string", vec![text]))
        } else {
            text
        }
    }

    /// `` `total: ${n}` ``: each part in order. Up to four strings are
    /// joined into one of the size they make (T91). A template of more
    /// parts, or with numbers in it, is written into one string with room
    /// for it: each number straight after the text before it, not made
    /// into a string of its own first (R17).
    ///
    /// Where the first part is a string used for the last time,
    /// [`crate::rc`] hands it over to the runtime, which then writes in it
    /// when nothing else holds it: ``s = `${s}ab` `` grows `s` in place.
    fn template(&mut self, parts: &[TemplatePart]) -> VarId {
        // Each part with the bytes it is expected to take.
        let mut pieces: Vec<(Part, u64)> = Vec::new();
        for part in parts {
            match part {
                TemplatePart::Text(text) if text.is_empty() => continue,
                TemplatePart::Text(text) => {
                    let id = self.cx.string(text);
                    let value = self.let_(Ty::Obj, Value::Const(Const::Str(id)));
                    pieces.push((Part::Text(value), text.len() as u64));
                }
                TemplatePart::Expr(e) => {
                    let value = self.expr(e);
                    match self.written_at(e.span, |s, ty| s.part(value, ty, e.span)) {
                        Some(Part::Text(text)) => pieces.push((Part::Text(text), 16)),
                        Some(scalar @ Part::Scalar { room, .. }) => pieces.push((scalar, room)),
                        None => continue,
                    }
                }
            };
        }
        let texts: Vec<VarId> = (pieces.iter())
            .filter_map(|(part, _)| match part {
                Part::Text(text) => Some(*text),
                Part::Scalar { .. } => None,
            })
            .collect();
        match (&pieces[..], &texts[..]) {
            ([], _) => {
                let id = self.cx.string("");
                return self.let_(Ty::Obj, Value::Const(Const::Str(id)));
            }
            ([_], [text]) => return *text,
            ([(Part::Scalar { show, value, .. }, _)], _) => {
                return self.let_(Ty::Obj, Value::Runtime(show, vec![*value]));
            }
            (_, texts) if texts.len() == pieces.len() && texts.len() <= 4 => {
                let symbol = match texts.len() {
                    2 => "hex_string_concat",
                    3 => "hex_string_concat3",
                    _ => "hex_string_concat4",
                };
                return self.let_(Ty::Obj, Value::Runtime(symbol, texts.to_vec()));
            }
            _ => {}
        }
        let size = Ty::Int {
            bits: 64,
            signed: false,
        };
        let (mut joined, rest) = match pieces[0] {
            (Part::Text(first), _) => {
                let room = pieces[1..].iter().map(|(_, room)| room).sum::<u64>();
                let room = self.let_(size, Value::Const(Const::Int(room as i128)));
                let start = Value::Runtime("hex_string_start", vec![first, room]);
                (self.let_(Ty::Obj, start), &pieces[1..])
            }
            _ => {
                let room = pieces.iter().map(|(_, room)| room).sum::<u64>();
                let room = self.let_(size, Value::Const(Const::Int(room as i128)));
                let empty = Value::Runtime("hex_string_with", vec![room]);
                (self.let_(Ty::Obj, empty), &pieces[..])
            }
        };
        let mut rest = rest.iter().peekable();
        while let Some((part, _)) = rest.next() {
            let value = match part {
                Part::Scalar { append, value, .. } => Value::Runtime(append, vec![joined, *value]),
                Part::Text(text) => {
                    // Up to three strings one after the other at a time.
                    let mut args = vec![joined, *text];
                    while args.len() < 4 {
                        let Some((Part::Text(next), _)) = rest.peek() else {
                            break;
                        };
                        args.push(*next);
                        rest.next();
                    }
                    let symbol = match args.len() {
                        2 => "hex_string_append",
                        3 => "hex_string_append3",
                        _ => "hex_string_append4",
                    };
                    Value::Runtime(symbol, args)
                }
            };
            joined = self.let_(Ty::Obj, value);
        }
        joined
    }

    /// `value` as a string, as Show writes it at the top level: a string
    /// or char as it is, anything else as inside a structure (D6).
    fn show(&mut self, value: VarId, ty: &Type, span: Span) -> Option<VarId> {
        Some(match self.part(value, ty, span)? {
            Part::Text(text) => text,
            Part::Scalar { show, value, .. } => {
                self.let_(Ty::Obj, Value::Runtime(show, vec![value]))
            }
        })
    }

    /// `value` as [`Self::show`] writes it: the string, or for a number,
    /// a bool or a char, the runtime functions that write it.
    fn part(&mut self, value: VarId, ty: &Type, span: Span) -> Option<Part> {
        if self.counted && !self.hides(ty) {
            if let Some(func) = self.own_impl("Show", "show", ty, span) {
                let text = self.let_(Ty::Obj, Value::Call(func, vec![value]));
                return Some(Part::Text(text));
            }
        }
        if self.hidden || self.cx.is_hidden(ty) {
            let id = self.cx.string("<hidden>");
            let text = self.let_(Ty::Obj, Value::Const(Const::Str(id)));
            return Some(Part::Text(text));
        }
        let ty = &self.seen(ty);
        if let Some(text) = self.collection_text(value, ty, span, false) {
            return Some(Part::Text(text));
        }
        let (show, append, room) = match self.vars[value.0 as usize] {
            Ty::Obj if matches!(self.cx.unfold(ty), Type::Con(TyCon::String, _)) => {
                return Some(Part::Text(value))
            }
            Ty::Obj if self.cx.is_error_t(ty) => {
                return Some(Part::Text(self.show_error_t(value, span)))
            }
            Ty::Obj => return Some(Part::Text(self.show_compound(value, ty, span))),
            Ty::Int { bits: 128, signed } => {
                let symbol = if signed {
                    "hex_show_i128"
                } else {
                    "hex_show_u128"
                };
                let text = self.let_(Ty::Obj, Value::Runtime(symbol, vec![value]));
                return Some(Part::Text(text));
            }
            Ty::Int { bits, signed } => {
                // Every narrower integer is shown as a 64-bit one.
                let wide = Ty::Int { bits: 64, signed };
                let value = if bits == 64 {
                    value
                } else {
                    self.let_(wide, Value::IntToInt(value))
                };
                let (show, append) = if signed {
                    ("hex_show_i64", "hex_string_append_i64")
                } else {
                    ("hex_show_u64", "hex_string_append_u64")
                };
                return Some(Part::Scalar {
                    show,
                    append,
                    value,
                    room: 8,
                });
            }
            Ty::F64 => ("hex_show_f64", "hex_string_append_f64", 8),
            Ty::F32 => ("hex_show_f32", "hex_string_append_f32", 8),
            Ty::Bool => ("hex_show_bool", "hex_string_append_bool", 5),
            Ty::Char => ("hex_show_char", "hex_string_append_char", 4),
            Ty::Unit => {
                let text = self.let_(Ty::Obj, Value::Runtime("hex_show_unit", vec![]));
                return Some(Part::Text(text));
            }
        };
        Some(Part::Scalar {
            show,
            append,
            value,
            room,
        })
    }

    /// `for x in start to end` (or `downto`): the bounds are read once, and
    /// the counter stops at `end` without going past it, so it never
    /// overflows (D20).
    fn range_loop(
        &mut self,
        pattern: &Pattern,
        start: &Expr,
        end: &Expr,
        down: bool,
        body: &Expr,
    ) -> VarId {
        let start_span = start.span;
        let start = self.expr(start);
        let end = self.expr(end);
        let ty = self.vars[start.0 as usize];
        let counter = self.var(ty);
        self.push(Stmt::Assign(counter, start));
        let order = if down { CmpOp::Ge } else { CmpOp::Le };
        let any = self.let_(Ty::Bool, Value::Compare(order, start, end));
        let counter_ty = self.type_at(start_span);
        let at = self.cx.loc(pattern.span);
        let (then, _) = self.nested(|s| {
            s.rounds(counter, end, down, at, |s| {
                s.bind_pattern(pattern, counter, &counter_ty);
                s.expr(body);
            });
        });
        self.push(Stmt::If {
            cond: any,
            then,
            else_: Vec::new(),
        });
        self.unit()
    }

    /// Runs `body` with `counter` at each value from the one it has to
    /// `end`, one up each round, or one down; `counter` is not past `end`
    /// when this starts.
    ///
    /// This writes one loop. With a 64-bit counter it is marked to run in
    /// chunks ([`Charge::Chunks`], T197), and [`crate::chunks::split`]
    /// makes two loops of it for a `--release` build. A narrower counter
    /// has too few values for chunks: its loop keeps a budget point each
    /// round.
    pub(super) fn rounds(
        &mut self,
        counter: VarId,
        end: VarId,
        down: bool,
        at: LocId,
        body: impl FnOnce(&mut Self),
    ) {
        let ty = self.vars[counter.0 as usize];
        let charge = if matches!(ty, Ty::Int { bits: 64, .. }) {
            Charge::Chunks(Chunks {
                counter,
                end,
                down,
                label: self.label(),
                at,
            })
        } else {
            Charge::One
        };
        let (body, _) = self.nested(body);
        // `chunks::split` reads this step: the test for the last round,
        // then the count to the next.
        let (step, _) = self.nested(|s| {
            let last = s.let_(Ty::Bool, Value::Compare(CmpOp::Eq, counter, end));
            let (stop, _) = s.nested(|s| {
                s.leave(Stmt::Break);
            });
            s.push(Stmt::If {
                cond: last,
                then: stop,
                else_: Vec::new(),
            });
            let one = s.let_(ty, Value::Const(Const::Int(1)));
            let op = if down {
                ArithOp::WrappingSub
            } else {
                ArithOp::WrappingAdd
            };
            let next = s.let_(ty, Value::Arith(op, counter, one, at));
            s.push(Stmt::Assign(counter, next));
        });
        self.push(Stmt::Loop {
            body,
            step,
            held: Vec::new(),
            charge,
        });
    }

    /// The statements of a block, and the value of the last one if it is
    /// an expression.
    fn stmts(&mut self, stmts: &[hex_syntax::ast::Stmt]) -> Option<VarId> {
        let mut result = None;
        for stmt in stmts {
            self.cover_stmt(stmt);
            result = match &stmt.kind {
                StmtKind::Let(binding) => {
                    self.let_binding(binding);
                    None
                }
                // A line of an example in a doc comment (D114).
                StmtKind::Expr(e) if self.cx.res.doc_lines.contains(&e.span) => {
                    self.doc_line(e);
                    None
                }
                StmtKind::Expr(e) => Some(self.expr(e)),
                StmtKind::LetRec(bindings) => {
                    self.local_rec(bindings);
                    None
                }
                StmtKind::Open(_) => None,
            };
        }
        result
    }

    fn block(&mut self, stmts: &[hex_syntax::ast::Stmt]) -> VarId {
        match self.stmts(stmts) {
            Some(var) => var,
            None => self.unit(),
        }
    }

    fn let_binding(&mut self, binding: &Let) {
        let generic = self.cx.generic_names(binding);
        if let Some(others) =
            (self.cx.notes(binding.value.span).taken_apart).get(&binding.value.span)
        {
            // `let (none, n) = (None, 1)`: `n` is made here, and `none` at
            // each use, at the types of that use.
            let mut subst = self.subst.clone();
            subst.extend(others.iter().cloned());
            let outer = std::mem::replace(&mut self.subst, subst);
            for (pattern, value) in hex_types::pairs(&binding.pattern, &binding.value) {
                let one_type = values::names(pattern).into_iter().any(|name| {
                    let id = self.cx.res.bindings.get(&name.span);
                    id.is_some_and(|id| !self.generic(*id))
                });
                if one_type {
                    let made = self.expr(value);
                    self.bind_value(pattern, value, made, false);
                }
            }
            self.subst = outer;
            for (id, lazy) in generic {
                self.locals.remove(&id);
                self.lazy.insert(id, lazy);
            }
            return;
        }
        if let [(id, lazy)] = generic.as_slice() {
            self.lazy.insert(*id, lazy.clone());
            return;
        }
        let value = self.expr(&binding.value);
        if let Some(else_block) = &binding.else_block {
            return self.let_else(binding, value, else_block);
        }
        self.bind_value(&binding.pattern, &binding.value, value, binding.mutable);
    }

    /// Binds the names of `pattern` to `value`, made from `written`.
    pub(super) fn bind_value(
        &mut self,
        pattern: &Pattern,
        written: &Expr,
        value: VarId,
        mutable: bool,
    ) {
        match &pattern.kind {
            PatternKind::Var(name) => {
                // A variable of its own when the value may be another
                // variable that changes later: `let b = a` with `let mut a`.
                let fresh = mutable || matches!(written.kind, ExprKind::Var(_));
                let var = if fresh {
                    let ty = self.vars[value.0 as usize];
                    let var = self.var(ty);
                    self.push(Stmt::Assign(var, value));
                    var
                } else {
                    value
                };
                self.bind_name(name, var);
            }
            _ => {
                let ty = self.type_at(written.span);
                self.bind_pattern(pattern, value, &ty);
            }
        }
    }

    /// Whether the binding `id` has a generic type, with variables of its
    /// own.
    fn generic(&self, id: DefId) -> bool {
        (self.cx.local_type(id)).is_some_and(|scheme| !scheme.vars.is_empty())
    }

    /// A local `let rec f = ... and g = ...`: functions that call each
    /// other, and themselves, through their closures.
    fn local_rec(&mut self, bindings: &[RecBinding]) {
        let group: Option<std::rc::Rc<[_]>> = bindings
            .iter()
            .map(|binding| {
                let id = self.cx.res.bindings.get(&binding.name.span)?;
                Some((*id, std::rc::Rc::new(binding.value.clone())))
            })
            .collect();
        let Some(group) = group else { return };
        let Some(members) = closures::members(&group) else {
            return;
        };
        // The types of all of them are found together, so a use of one with
        // a generic type makes the others at its types too.
        if group.iter().any(|(id, _)| self.generic(*id)) {
            for (id, value) in group.iter() {
                let lazy = closures::Lazy {
                    value: value.clone(),
                    itself: Some(*id),
                    group: match group.len() {
                        1 => std::rc::Rc::new([]),
                        _ => group.clone(),
                    },
                    part_of: None,
                };
                self.lazy.insert(*id, lazy);
            }
            return;
        }
        let subst = self.subst.clone();
        let made = self.closures(&members, subst);
        for ((id, _), closure) in group.iter().zip(made) {
            self.locals.insert(*id, closure);
        }
    }

    /// `let pattern = value else { ... }`: the names are bound after it.
    fn let_else(&mut self, binding: &Let, value: VarId, else_block: &Expr) {
        let ty = self.type_at(binding.value.span);
        let case = Case {
            pattern: &binding.pattern,
            guard: None,
        };
        let mut otherwise = |s: &mut Self| {
            s.expr(else_block);
        };
        self.match_cases(value, &ty, &[case], &mut |_, _| {}, Some(&mut otherwise));
    }

    /// `switch value { | pattern if guard => body ... }`; in tail position
    /// each body is too (§5).
    fn switch(&mut self, expr: &Expr, value: &Expr, arms: &[Arm], tail: bool) -> VarId {
        let scrutinee = self.expr(value);
        let ty = self.type_at(value.span);
        let result_ty = if tail {
            Ty::Unit
        } else {
            self.ty_at(expr.span)
        };
        let result = self.var(result_ty);
        self.arms(scrutinee, &ty, arms, (!tail).then_some(result));
        result
    }

    /// The arms of a `switch` or a `catch`, matched against `scrutinee`:
    /// the value of each is assigned to `result`, or returned without one.
    pub(super) fn arms(
        &mut self,
        scrutinee: VarId,
        ty: &Type,
        arms: &[Arm],
        result: Option<VarId>,
    ) {
        let cases: Vec<Case> = arms
            .iter()
            .map(|arm| Case {
                pattern: &arm.pattern,
                guard: arm.guard.as_ref(),
            })
            .collect();
        self.match_cases(
            scrutinee,
            ty,
            &cases,
            &mut |s, i| {
                s.cover_body(&arms[i].body);
                match result {
                    None => s.tail(&arms[i].body),
                    Some(result) => {
                        let value = s.expr(&arms[i].body);
                        s.push(Stmt::Assign(result, value));
                    }
                }
            },
            None,
        );
    }

    /// A constructor with its payload: `Ok()`, `Some(x)`, `None`,
    /// `Circle({radius: 1.0})`.
    fn construct(&mut self, expr: &Expr, path: &Path, args: &[&Expr]) -> VarId {
        let Some(&ctor) = self.cx.res.uses.get(&path.last().span) else {
            return self.unit();
        };
        let Some(&tag) = self.cx.tags.get(&ctor) else {
            self.cx.unsupported("this constructor", "T46", expr.span);
            return self.unit();
        };
        if let (true, [record]) = (self.cx.checked.types.contains_key(&ctor), args) {
            // An inline record is built with the constructor's tag, as the
            // variant's object (see `Lowerer::record`).
            return self.expr(record);
        }
        let ty = self.type_at(expr.span);
        if self.cx.bare_none(&ty, expr.span).is_some() {
            // `Some(x)` is `x`, and `None` a value of its own (D132).
            return match args {
                [value] => {
                    let value = self.expr(value);
                    self.some_of(&ty, value, expr.span)
                }
                _ => self.none_of(&ty, expr.span),
            };
        }
        let parts = args.iter().map(|arg| self.expr(arg)).collect();
        self.construct_fields(tag, parts)
    }

    /// The tag of the variant or `option` in `value`, of type `ty`.
    fn tag_of(&mut self, value: VarId, ty: &Type, at: Span) -> VarId {
        let i32 = Ty::Int {
            bits: 32,
            signed: true,
        };
        match self.cx.bare_none(ty, at) {
            Some(none) => self.let_(i32, Value::Bare(value, none)),
            None => self.let_(i32, Value::Tag(value)),
        }
    }

    /// `Some(value)` of the `option` type `ty`: `value` itself, in a
    /// variable of its own, when the type holds what is stored as an
    /// object (D132), else an object with it.
    fn some_of(&mut self, ty: &Type, value: VarId, at: Span) -> VarId {
        if self.cx.bare_none(ty, at).is_none() {
            return self.construct_fields(1, vec![value]);
        }
        let some = self.var(Ty::Obj);
        self.push(Stmt::Assign(some, value));
        some
    }

    /// `None` of the `option` type `ty`.
    fn none_of(&mut self, ty: &Type, at: Span) -> VarId {
        match self.cx.bare_none(ty, at) {
            Some(none) => self.let_(Ty::Obj, Value::Const(Const::Int(none.into()))),
            None => self.construct_fields(0, Vec::new()),
        }
    }

    /// What `option`, a `Some` of the `option` type `ty`, holds, stored
    /// as `stored`.
    fn payload_of(&mut self, option: VarId, ty: &Type, stored: Ty, at: Span) -> VarId {
        if self.cx.bare_none(ty, at).is_some() {
            // The value itself, counted as a field read out is.
            let value = self.var(Ty::Obj);
            self.push(Stmt::Assign(value, option));
            return value;
        }
        self.shape(option, 1, &[stored]);
        self.field(option, (stored != Ty::Unit).then_some(0), stored)
    }

    /// A new object with tag `tag` holding `parts`; a `unit` takes no
    /// room: `Ok()`.
    fn construct_fields(&mut self, tag: u32, parts: Vec<VarId>) -> VarId {
        let fields: Vec<VarId> = parts
            .into_iter()
            .filter(|v| self.vars[v.0 as usize] != Ty::Unit)
            .collect();
        let tys: Vec<Ty> = fields.iter().map(|v| self.vars[v.0 as usize]).collect();
        let drop = self.cx.drop_for(&tys);
        self.let_(
            Ty::Obj,
            Value::Construct {
                tag,
                fields,
                drop,
                alloc: Alloc::Heap,
            },
        )
    }

    /// `callee(args)`, or `piped->callee(args)`.
    fn call(&mut self, expr: &Expr, callee: &Expr, piped: Option<&Expr>, args: &[Arg]) -> VarId {
        if let Some(used) = self.cx.notes(expr.span).query_uses.get(&expr.span) {
            // A chain of `Query.*` calls, which the checker read (T180).
            return self.built_query(expr, used);
        }
        if let Some(schema) = (self.cx.checked.schemas.iter()).find(|s| s.call == expr.span) {
            // `Postgres.schema(...)`, with the migrations of the build
            // (T228).
            return self.schema_value(expr, schema);
        }
        if let Some(call) = self.cx.checked.derive_calls.get(&expr.span) {
            // An intrinsic of `Fields`, unrolled for each field (F1).
            return self.derive_call(expr, call, piped, args);
        }
        if let Some(value) = self.call_with_labels(expr, callee, piped, args) {
            return value;
        }
        let mut values: Vec<&Expr> = piped.into_iter().collect();
        values.extend(args.iter().filter_map(|arg| match &arg.kind {
            ArgKind::Positional(value) => Some(value),
            _ => None,
        }));
        let path = match &callee.kind {
            ExprKind::Constructor(path) => return self.construct(expr, path, &values),
            ExprKind::Var(path) => path,
            _ => return self.call_value(expr, callee, &values),
        };
        let Some(&id) = self.cx.res.uses.get(&path.last().span) else {
            self.cx.unsupported("this function", "T46", callee.span);
            return self.unit();
        };
        let id = self.through_trait(id, callee.span);
        if self.locals.contains_key(&id) || self.lazy.contains_key(&id) {
            return self.call_value(expr, callee, &values);
        }
        if let Some(&tag) = self.cx.tags.get(&id) {
            // `From.from` of `@deriving(From)`: the constructor.
            let parts = values.iter().map(|v| self.expr(v)).collect();
            return self.construct_fields(tag, parts);
        }
        let def = self.cx.res.def(id);
        if self.cx.in_stdlib_module(id, "Array") && def.name == "length" {
            // `Array.length(Fields.list(c, f => f.index))`: the number of
            // fields, with no array built (T413).
            if let [list] = values[..] {
                if let Some(count) = self.derive_length(list) {
                    let ret = self.ty_at(expr.span);
                    return self.let_(ret, Value::Const(Const::Int(count as i128)));
                }
            }
        }
        if def.span.is_none() && def.name == "panic" {
            // `panic(message)` never returns (D21.6).
            let message = self.expr(values[0]);
            let at = self.cx.loc(expr.span);
            let left = self.leave(Stmt::Panic(message, at));
            return self.never(left, expr.span);
        }
        if self.cx.in_stdlib_module(id, "Query")
            && self.query_without_dialect(&def.name.clone(), &values, expr.span)
        {
            return self.unit();
        }
        let ret = self.ty_at(expr.span);
        if self.cx.bodies.contains_key(&id) {
            if let Some(value) = self.atomic_update(callee, id, &values) {
                return value;
            }
            let func = self.instance_at(callee, id);
            let args: Vec<VarId> = values.iter().map(|v| self.expr(v)).collect();
            return self.let_(ret, Value::Call(func, args));
        }
        if let Some(symbol) = self.cx.native_symbol(id) {
            let args: Vec<VarId> = values.iter().map(|v| self.expr(v)).collect();
            return self.native_call(symbol, args, ret);
        }
        if let Some(&(ty, writes)) = self.cx.checked.sql_values.get(&id) {
            // `toSql` or `fromSql` of a record with `@deriving(Sql)`.
            let func = self.cx.sql_function(ty, writes, callee.span);
            let args: Vec<VarId> = values.iter().map(|v| self.expr(v)).collect();
            return self.let_(ret, Value::Call(func, args));
        }
        if self.cx.res.stdlib_files.contains(&def.file) {
            let module = self.cx.res.file_modules[def.file as usize].clone();
            let name = def.name.clone();
            if let (("Array", "push"), [place, value]) =
                ((module.as_str(), name.as_str()), &values[..])
            {
                return self.push_element(place, value);
            }
            if module == "Array" {
                let ret = self.type_at(expr.span);
                if let Some(value) = self.array_inout(&name, &values, &ret, expr.span) {
                    return value;
                }
            }
            if module == "Bytes" {
                if let Some(value) = self.bytes_inout(&name, &values, expr.span) {
                    return value;
                }
            }
            if module == "Url" {
                let helper = arrays::URL_INOUT.iter().find(|(n, _)| *n == name);
                if let (Some((_, helper)), [place, args @ ..]) = (helper, &values[..]) {
                    return self.replace_with("Url", place, helper, args, expr.span);
                }
            }
            if module == "Date" {
                let helper = arrays::DATE_INOUT.iter().find(|(n, _)| *n == name);
                if let (Some((_, helper)), [place, args @ ..]) = (helper, &values[..]) {
                    return self.replace_with("Date", place, helper, args, expr.span);
                }
            }
            if module == "Http" {
                let helper = arrays::HTTP_INOUT.iter().find(|(n, _)| *n == name);
                if let (Some((_, helper)), [place, args @ ..]) = (helper, &values[..]) {
                    return self.replace_with("Http", place, helper, args, expr.span);
                }
            }
            if let Some(value) = self.collection_inout(&module, &name, &values, expr.span) {
                return value;
            }
            let args: Vec<VarId> = values.iter().map(|v| self.expr(v)).collect();
            let mut types: Vec<Type> = values.iter().map(|v| self.type_at(v.span)).collect();
            let ret = self.type_at(expr.span);
            let first = values.first().map_or(expr.span, |v| v.span);
            let lowered = self.written_at(first, |s, ty| {
                if let Some(first) = types.first_mut() {
                    *first = ty.clone();
                }
                s.intrinsic((&module, &name), &args, &types, &ret, expr.span)
            });
            return lowered.unwrap_or_else(|| {
                self.cx
                    .unsupported(&format!("`{module}.{name}`"), "T47–T50", callee.span);
                self.unit()
            });
        }
        self.call_value(expr, callee, &values)
    }
}

impl Builder<'_, '_> {
    /// For an operation of a trait used at `span`, the operation of the
    /// `impl` that covers the type `self` is there; that is what a call
    /// through a trait calls, directly (D70, T100). Other ids as they are.
    pub(super) fn through_trait(&mut self, id: DefId, span: Span) -> DefId {
        let checked = self.cx.checked;
        let Some((trait_id, sig)) = checked
            .traits
            .iter()
            .find(|(_, sig)| sig.members.iter().any(|(m, _)| *m == id))
        else {
            return id;
        };
        // `Ord.compare` is `compare`, which gives -1, 0 or 1 (D12), and
        // `Hash.hash` is `hash`, never negative (D40): their intrinsics,
        // like those of `Eq` and `Show`, call an `impl` themselves (T101).
        let def = self.cx.res.def(*trait_id);
        if self.cx.res.stdlib_files.contains(&def.file)
            && self.cx.res.file_modules[def.file as usize].is_empty()
            && matches!(def.name.as_str(), "Eq" | "Ord" | "Hash" | "Show")
        {
            return id;
        }
        let used = self.type_at(span);
        let mut subst = HashMap::new();
        self.cx
            .bind_at(&checked.def_types[&id].ty, &used, &mut subst, span);
        let Some(self_ty) = subst.get(&sig.self_var) else {
            return id;
        };
        let args: Vec<Option<&Type>> = sig.params.iter().map(|p| subst.get(p)).collect();
        (self.cx.impl_for(*trait_id, self_ty, &args, self.file))
            .and_then(|(record, _)| record.members.iter().find(|(m, _)| *m == id))
            .map_or(id, |(_, operation)| *operation)
    }

    /// Whether `id`, used at `span`, is an operation of a trait: no `impl`
    /// covers the type it is used at, which is told. The type checker finds
    /// that wherever the type is written. What it does not see is what a
    /// field of a type `'a` holds where that is an `option`, which a derive
    /// reads as an optional field (D335).
    pub(super) fn lacks_impl(&mut self, id: DefId, span: Span) -> bool {
        let checked = self.cx.checked;
        let Some((trait_id, sig)) =
            (checked.traits.iter()).find(|(_, sig)| sig.members.iter().any(|(m, _)| *m == id))
        else {
            return false;
        };
        if !self.cx.diagnostics.is_empty() {
            // The type may be unknown for what that says.
            return true;
        }
        let used = self.type_at(span);
        let mut subst = HashMap::new();
        (self.cx).bind_at(&checked.def_types[&id].ty, &used, &mut subst, span);
        let shown = match subst.get(&sig.self_var) {
            Some(ty) => self.cx.show(ty),
            None => return false,
        };
        let name = &self.cx.res.def(*trait_id).name;
        self.cx.diagnostics.push(
            Diagnostic::error("a type here lacks a trait that it needs", span)
                .with_label(format!("`{shown}` does not implement `{name}`"))
                .with_help(format!(
                    "write an `impl {name} for {shown}`. In a derive, the type may be what an \
                     `option` in a field holds, for a type with a field of its parameter"
                )),
        );
        true
    }

    /// A call of `symbol`, a function of a native crate.
    pub(super) fn native_call(&mut self, symbol: &'static str, args: Vec<VarId>, ret: Ty) -> VarId {
        let value = self.let_(ret, Value::Runtime(symbol, args));
        // A Rust panic was caught at the boundary and recorded. Unwind
        // this task; `Task.isolate` then sees it (T110).
        let failed = self.let_(Ty::Bool, Value::Runtime("hex_native_failed", vec![]));
        let (then, _) = self.nested(|s| {
            s.leave(Stmt::Unwind);
        });
        self.push(Stmt::If {
            cond: failed,
            then,
            else_: Vec::new(),
        });
        value
    }

    /// The types of the variables of `id`, of the program's top level, where
    /// it is used at the type `used`.
    pub(super) fn types_of(&mut self, id: DefId, used: &Type, at: Span) -> HashMap<TyVar, Type> {
        let mut subst = HashMap::new();
        let scheme = &self.cx.checked.def_types[&id];
        self.cx
            .bind_scheme(scheme, used, &mut subst, (at, self.file));
        subst
    }

    /// The instance of the function `id` that `callee` calls: the callee's
    /// type at the call gives its type arguments.
    fn instance_at(&mut self, callee: &Expr, id: DefId) -> FuncId {
        let used = self.type_at(callee.span);
        let subst = self.types_of(id, &used, callee.span);
        self.cx.instance(id, subst, callee.span)
    }

    /// `s->Shared.update(n => n + e)`, `e + n` or `n - e` on an `int`,
    /// where `e` calls nothing and does not use `n` ([`Self::call_free`]):
    /// one atomic addition, unless an update holds the lock, which this
    /// then waits for through the stdlib's `update` (D56, D321 (e3)). `e`
    /// is worked out first, before the addition counts itself in the cell,
    /// so its panic changes nothing, as in the closure; overflow panics at
    /// the operator.
    fn atomic_update(&mut self, callee: &Expr, id: DefId, values: &[&Expr]) -> Option<VarId> {
        let def = self.cx.res.def(id);
        let module = self.cx.res.file_modules.get(def.file as usize)?;
        if (module.as_str(), def.name.as_str()) != ("Shared", "update")
            || !self.cx.res.stdlib_files.contains(&def.file)
        {
            return None;
        }
        let [shared, closure] = values else {
            return None;
        };
        let ExprKind::Function(function) = &closure.kind else {
            return None;
        };
        let [Param {
            kind:
                ParamKind::Positional {
                    pattern:
                        Pattern {
                            kind: PatternKind::Var(name),
                            ..
                        },
                    ..
                },
            ..
        }] = function.params.as_slice()
        else {
            return None;
        };
        let body = match &function.body.kind {
            ExprKind::Block(stmts) => match stmts.as_slice() {
                [hex_syntax::ast::Stmt {
                    kind: StmtKind::Expr(e),
                    ..
                }] => e,
                _ => return None,
            },
            _ => &function.body,
        };
        let ExprKind::Binary {
            op,
            op_span,
            lhs,
            rhs,
        } = &body.kind
        else {
            return None;
        };
        let is_param = |e: &Expr| {
            matches!(&e.kind, ExprKind::Var(path)
                if path.segments.len() == 1 && path.last().text == name.text)
        };
        let simple = |e: &Expr| self.call_free(e, &name.text);
        let (delta, op, runtime) = match op {
            BinaryOp::Add if is_param(lhs) && simple(rhs) => (rhs, ArithOp::Add, "hex_shared_add"),
            BinaryOp::Add if is_param(rhs) && simple(lhs) => (lhs, ArithOp::Add, "hex_shared_add"),
            BinaryOp::Sub if is_param(lhs) && simple(rhs) => (rhs, ArithOp::Sub, "hex_shared_sub"),
            _ => return None,
        };
        if self.type_at(body.span) != Type::con(TyCon::Int) {
            return None;
        }
        let int = order_ty();
        let cell = self.expr(shared);
        let delta = self.expr(delta);
        let at = self.cx.loc(*op_span);
        let result = self.var(int);
        let fast = self.let_(Ty::Bool, Value::Runtime("hex_shared_adding", vec![cell]));
        let (then, _) = self.nested(|s| {
            // The closure's body runs here in its place.
            match &function.body.kind {
                ExprKind::Block(stmts) => stmts.iter().for_each(|stmt| s.cover_stmt(stmt)),
                _ => s.cover_body(&function.body),
            }
            let old = s.let_(int, Value::Runtime(runtime, vec![cell, delta]));
            let new = s.let_(int, Value::Arith(op, old, delta, at));
            s.push(Stmt::Assign(result, new));
        });
        let (else_, _) = self.nested(|s| {
            let closure = s.expr(closure);
            let func = s.instance_at(callee, id);
            let new = s.let_(int, Value::Call(func, vec![cell, closure]));
            s.push(Stmt::Assign(result, new));
        });
        self.push(Stmt::If {
            cond: fast,
            then,
            else_,
        });
        Some(result)
    }
}

impl Builder<'_, '_> {
    /// Whether `e` calls no function, Hex's or the stdlib's, and does not
    /// use the variable `param`: literals, variables, fields, indexes of
    /// arrays, `Array.unsafeGet`, operators on numbers, `bool` and `char`,
    /// and `if`. Such an `e` does the same wherever it runs, so an atomic
    /// `update` may work it out before the addition (D321 (e3)).
    fn call_free(&self, e: &Expr, param: &str) -> bool {
        let plain = |e: &Expr| {
            matches!(
                self.type_at(e.span),
                Type::Con(
                    TyCon::Int
                        | TyCon::I8
                        | TyCon::I16
                        | TyCon::I32
                        | TyCon::I64
                        | TyCon::I128
                        | TyCon::U8
                        | TyCon::U16
                        | TyCon::U32
                        | TyCon::U64
                        | TyCon::U128
                        | TyCon::Float
                        | TyCon::F32
                        | TyCon::Bool
                        | TyCon::Char,
                    _,
                )
            )
        };
        match &e.kind {
            ExprKind::Int { .. }
            | ExprKind::Float { .. }
            | ExprKind::Bool(_)
            | ExprKind::Char(_) => true,
            ExprKind::Var(path) => !(path.segments.len() == 1 && path.last().text == param),
            ExprKind::Field { value, .. } => self.call_free(value, param),
            ExprKind::Index { value, index } => {
                matches!(self.type_at(value.span), Type::Con(TyCon::Array, _))
                    && self.call_free(value, param)
                    && self.call_free(index, param)
            }
            ExprKind::Call { callee, args } if self.is_unsafe_get(callee) => {
                self.args_call_free(args, param)
            }
            ExprKind::Pipe { value, func, args } if self.is_unsafe_get(func) => {
                self.call_free(value, param)
                    && args
                        .as_deref()
                        .is_none_or(|args| self.args_call_free(args, param))
            }
            ExprKind::Unary { operand, .. } => plain(operand) && self.call_free(operand, param),
            ExprKind::Binary { lhs, rhs, .. } => {
                plain(lhs) && plain(rhs) && self.call_free(lhs, param) && self.call_free(rhs, param)
            }
            ExprKind::If {
                cond,
                then_block,
                else_branch: Some(else_branch),
            } => {
                self.call_free(cond, param)
                    && self.call_free(then_block, param)
                    && self.call_free(else_branch, param)
            }
            ExprKind::Block(stmts) => match stmts.as_slice() {
                [hex_syntax::ast::Stmt {
                    kind: StmtKind::Expr(e),
                    ..
                }] => self.call_free(e, param),
                _ => false,
            },
            _ => false,
        }
    }

    /// `Array.unsafeGet` reads an element and calls nothing (D343). It is
    /// lowered at the call, so `n + xs->Array.unsafeGet(i)` stays an atomic
    /// add, as `n + xs[i]` was.
    fn is_unsafe_get(&self, func: &Expr) -> bool {
        let ExprKind::Var(path) = &func.kind else {
            return false;
        };
        // Not by the name alone: a program may have an `Array` of its own.
        let res = self.cx.res;
        (res.uses.get(&path.last().span)).is_some_and(|id| {
            let def = res.def(*id);
            def.name == "unsafeGet"
                && res.stdlib_files.contains(&def.file)
                && res.file_modules[def.file as usize] == "Array"
        })
    }

    fn args_call_free(&self, args: &[Arg], param: &str) -> bool {
        args.iter().all(|arg| match &arg.kind {
            ArgKind::Positional(value) => self.call_free(value, param),
            _ => false,
        })
    }
}

/// How `compare` gives its result: an `int`.
fn order_ty() -> Ty {
    Ty::Int {
        bits: 64,
        signed: true,
    }
}

/// The value of an integer literal's digits: `1_000`, `0xff`, `0b1010`.
fn int_value(digits: &str) -> i128 {
    let digits = digits.replace('_', "");
    let (radix, rest) = match digits.get(..2) {
        Some("0x") => (16, &digits[2..]),
        Some("0o") => (8, &digits[2..]),
        Some("0b") => (2, &digits[2..]),
        _ => (10, digits.as_str()),
    };
    // A literal too large for `i128` is a `u128` above `i128::MAX`; its
    // bits are kept.
    u128::from_str_radix(rest, radix).map_or(0, |n| n as i128)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrong_counts_are_an_error_of_the_compiler() {
        let problem = crate::recount::Problem {
            function: "Main.sum".to_string(),
            message: "v0 is never released".to_string(),
            at: "return v1".to_string(),
            ir: "fn Main.sum(v0: obj) -> i64 {\n  v1: i64 = length v0\n  return v1\n}\n"
                .to_string(),
        };
        let file = SourceFile::new("main.hex", "pub let main = args => Ok()\n");
        insta::assert_snapshot!(miscounted(&problem).render(&file), @r"
        error: internal error: the reference counts of `Main.sum` are wrong
         --> main.hex:1:1
          |
        1 | pub let main = args => Ok()
          | ^ at `return v1`: v0 is never released
          |
          = help: this is a bug in Hex, not in your program: please report it with the code that shows it, and with what the compiler made of the function:
        fn Main.sum(v0: obj) -> i64 {
          v1: i64 = length v0
          return v1
        }
        ");
    }
}
