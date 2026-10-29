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

use std::collections::{HashMap, HashSet, VecDeque};

use hex_syntax::ast::*;
use hex_syntax::{Diagnostic, SourceFile, Span};
use hex_types::types::substitute;
use hex_types::{Checked, DeclBody, DefId, Printer, Resolution, TyCon, TyVar, Type};

use crate::ir::{
    ArithOp, CmpOp, Const, Conv, FuncId, Function, LocId, Location, Program, Stmt, StrId, Ty,
    Value, VarId,
};
use crate::rc;

/// Lowers the program whose main file is `root`, parsed as `module`, with
/// the files it loaded in `res`.
pub fn lower(
    root: &SourceFile,
    module: &SourceModule,
    res: &Resolution,
    checked: &Checked,
) -> Result<Program, Vec<Diagnostic>> {
    let files = std::iter::once(root)
        .chain(res.files.iter().map(|f| &f.file))
        .collect();
    let mut lowerer = Lowerer {
        res,
        checked,
        files,
        program: Program::default(),
        bodies: HashMap::new(),
        tags: HashMap::new(),
        instances: HashMap::new(),
        queue: VecDeque::new(),
        strings: HashMap::new(),
        drops: HashMap::new(),
        uncounted: HashSet::new(),
        diagnostics: Vec::new(),
    };
    for loaded in &res.files {
        lowerer.index(&loaded.module.items, &res.file_modules[loaded.id as usize]);
    }
    lowerer.index(&module.items, &res.file_modules[0]);
    lowerer.index_tags();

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
    let main = lowerer.instance(main, HashMap::new(), Span::empty(0));
    lowerer.drain();
    lowerer.entry(main);

    if !lowerer.diagnostics.is_empty() {
        return Err(lowerer.diagnostics);
    }
    let mut program = lowerer.program;
    for (i, function) in program.functions.iter_mut().enumerate() {
        if !lowerer.uncounted.contains(&FuncId(i as u32)) {
            rc::insert(function);
        }
    }
    Ok(program)
}

struct Lowerer<'a> {
    res: &'a Resolution,
    checked: &'a Checked,
    /// The program's files, to find where a panic happens.
    files: Vec<&'a SourceFile>,
    program: Program,
    /// The function bound by each top-level `let`, with its qualified name.
    bodies: HashMap<DefId, (&'a hex_syntax::ast::Function, String)>,
    /// The tag of each constructor.
    tags: HashMap<DefId, u32>,
    /// The instance for each function and its type arguments.
    instances: HashMap<(DefId, String), FuncId>,
    /// Instances still to lower, with their type arguments.
    queue: VecDeque<(FuncId, DefId, HashMap<TyVar, Type>)>,
    strings: HashMap<String, StrId>,
    /// The drop function for each list of field types.
    drops: HashMap<Vec<Ty>, FuncId>,
    /// Functions that count references themselves: drop functions.
    uncounted: HashSet<FuncId>,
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
        let scheme = &self.checked.def_types[&id];
        let args: Vec<Type> = scheme
            .vars
            .iter()
            .map(|v| subst.get(v).cloned().unwrap_or(Type::Error))
            .collect();
        let key = (id, format!("{args:?}"));
        if let Some(func) = self.instances.get(&key) {
            return *func;
        }
        let (_, name) = &self.bodies[&id];
        let mut name = name.clone();
        if !args.is_empty() {
            let shown: Vec<String> = args.iter().map(|t| self.show(t)).collect();
            name = format!("{name}<{}>", shown.join(", "));
        }
        let ret = match substitute(&scheme.ty, &subst) {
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
        });
        self.instances.insert(key, func);
        self.queue.push_back((func, id, subst));
        func
    }

    fn add(&mut self, function: Function) -> FuncId {
        self.program.functions.push(function);
        FuncId(self.program.functions.len() as u32 - 1)
    }

    fn drain(&mut self) {
        while let Some((func, id, subst)) = self.queue.pop_front() {
            let (function, _) = self.bodies[&id];
            let mut builder = Builder {
                cx: self,
                subst,
                vars: Vec::new(),
                body: Vec::new(),
                locals: HashMap::new(),
                dead: false,
            };
            let params = builder.params(function);
            builder.tail(&function.body);
            let (vars, body) = (builder.vars, builder.body);
            let target = &mut self.program.functions[func.0 as usize];
            target.params = params;
            target.vars = vars;
            target.body = body;
        }
    }

    /// `hex_main`: runs `main`, and returns the tag of its `result`.
    fn entry(&mut self, main: FuncId) {
        let (args, result, status) = (VarId(0), VarId(1), VarId(2));
        self.add(Function {
            name: "hex_main".to_string(),
            export: Some("hex_main"),
            conv: Conv::C,
            params: vec![args],
            ret: Ty::Int {
                bits: 32,
                signed: true,
            },
            vars: vec![
                Ty::Obj,
                Ty::Obj,
                Ty::Int {
                    bits: 32,
                    signed: true,
                },
            ],
            body: vec![
                Stmt::Let(result, Value::Call(main, vec![args])),
                Stmt::Let(status, Value::Tag(result)),
                Stmt::Return(status),
            ],
        });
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
        let object = VarId(0);
        let unit = VarId(1);
        // Fields take one 8-byte slot each, two for 128-bit integers.
        let mut body = Vec::new();
        let mut slot = 0;
        for ty in fields {
            if *ty == Ty::Obj {
                body.push(Stmt::DecField(object, slot));
            }
            slot += match ty {
                Ty::Int { bits: 128, .. } => 2,
                _ => 1,
            };
        }
        body.push(Stmt::Let(unit, Value::Const(Const::Unit)));
        body.push(Stmt::Return(unit));
        let shown: Vec<String> = fields.iter().map(Ty::to_string).collect();
        let func = self.add(Function {
            name: format!("drop({})", shown.join(", ")),
            export: None,
            conv: Conv::C,
            params: vec![object],
            ret: Ty::Unit,
            vars: vec![Ty::Obj, Ty::Unit],
            body,
        });
        self.drops.insert(fields.to_vec(), func);
        self.uncounted.insert(func);
        Some(func)
    }

    /// The location of `span`, for a panic message (D7).
    fn loc(&mut self, span: Span) -> LocId {
        let file = self
            .files
            .iter()
            .find(|f| f.contains(span.start))
            .unwrap_or(&self.files[0]);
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

    fn string(&mut self, text: &str) -> StrId {
        if let Some(id) = self.strings.get(text) {
            return *id;
        }
        let id = StrId(self.program.strings.len() as u32);
        self.program.strings.push(text.to_string());
        self.strings.insert(text.to_string(), id);
        id
    }

    /// How a value of the concrete type `ty` is stored.
    fn ty(&mut self, ty: &Type, at: Span) -> Ty {
        let int = |bits, signed| Ty::Int { bits, signed };
        match ty {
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
                TyCon::String | TyCon::Array | TyCon::Option | TyCon::Result | TyCon::Named(_) => {
                    Ty::Obj
                }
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

    fn show(&self, ty: &Type) -> String {
        let res = self.res;
        let type_name = |id: DefId| res.def(id).name.clone();
        Printer::new(&type_name).print(ty)
    }

    fn unsupported(&mut self, what: &str, task: &str, at: Span) {
        self.diagnostics.push(
            Diagnostic::error(format!("{what} cannot be compiled yet"), at)
                .with_label(format!("comes with {task}"))
                .with_help("the M1 compiler is still being built; see docs/plan.md"),
        );
    }
}

/// Lowers the body of one function instance.
struct Builder<'a, 'b> {
    cx: &'b mut Lowerer<'a>,
    /// The concrete type of each type variable of the function.
    subst: HashMap<TyVar, Type>,
    vars: Vec<Ty>,
    body: Vec<Stmt>,
    /// The variable of each local binding.
    locals: HashMap<DefId, VarId>,
    /// Set after a `return`, `break`, `continue` or `panic`: the code after
    /// it in the same block never runs, so it is left out.
    dead: bool,
}

impl Builder<'_, '_> {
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

    /// Pushes a statement that leaves the block: `return`, `break`,
    /// `continue`, `panic`. Gives a variable for the expression's value,
    /// which no code reads.
    fn leave(&mut self, stmt: Stmt) -> VarId {
        self.push(stmt);
        self.dead = true;
        self.var(Ty::Unit)
    }

    /// The statements `f` emits, in a block of their own, and whether they
    /// leave it.
    fn nested(&mut self, f: impl FnOnce(&mut Self)) -> (Vec<Stmt>, bool) {
        let outer = std::mem::take(&mut self.body);
        let outer_dead = std::mem::replace(&mut self.dead, false);
        f(self);
        let dead = std::mem::replace(&mut self.dead, outer_dead);
        let body = std::mem::replace(&mut self.body, outer);
        (body, dead)
    }

    /// An expression whose value the function returns: a call here is a
    /// tail call, also in the branches of an `if` (§5).
    fn tail(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::If {
                cond,
                then_block,
                else_branch,
            } => {
                let cond = self.expr(cond);
                let (then, _) = self.nested(|s| s.tail(then_block));
                let (else_, _) = self.nested(|s| match else_branch {
                    Some(e) => s.tail(e),
                    None => {
                        let unit = s.unit();
                        s.leave(Stmt::Return(unit));
                    }
                });
                self.push(Stmt::If { cond, then, else_ });
                self.dead = true;
            }
            ExprKind::Block(stmts) if matches!(stmts.last(), Some(s) if matches!(s.kind, StmtKind::Expr(_))) =>
            {
                let (last, init) = stmts.split_last().expect("not empty");
                self.stmts(init);
                if let StmtKind::Expr(e) = &last.kind {
                    self.tail(e);
                }
            }
            _ => {
                let value = self.expr(expr);
                self.leave(Stmt::Return(value));
            }
        }
    }

    fn unit(&mut self) -> VarId {
        self.let_(Ty::Unit, Value::Const(Const::Unit))
    }

    /// The concrete type of the expression at `span`.
    fn type_at(&self, span: Span) -> Type {
        let ty = self
            .cx
            .checked
            .expr_types
            .get(&span)
            .cloned()
            .unwrap_or(Type::Error);
        substitute(&ty, &self.subst)
    }

    fn ty_at(&mut self, span: Span) -> Ty {
        let ty = self.type_at(span);
        self.cx.ty(&ty, span)
    }

    fn params(&mut self, function: &hex_syntax::ast::Function) -> Vec<VarId> {
        let mut params = Vec::new();
        for param in &function.params {
            match &param.kind {
                ParamKind::Positional { pattern, .. } => {
                    let ty = match &pattern.kind {
                        PatternKind::Var(name) => self.binding_ty(name.span),
                        _ => self.ty_at(pattern.span),
                    };
                    let var = self.var(ty);
                    match &pattern.kind {
                        PatternKind::Var(name) => {
                            if let Some(id) = self.cx.res.bindings.get(&name.span) {
                                self.locals.insert(*id, var);
                            }
                        }
                        PatternKind::Wildcard => {}
                        _ => self
                            .cx
                            .unsupported("a pattern in a parameter", "T42", pattern.span),
                    }
                    params.push(var);
                }
                ParamKind::Labeled { label, .. } => {
                    self.cx
                        .unsupported("a labeled parameter", "T52", label.span);
                }
            }
        }
        params
    }

    /// The storage of the binding whose name is at `span`.
    fn binding_ty(&mut self, span: Span) -> Ty {
        let ty = self
            .cx
            .res
            .bindings
            .get(&span)
            .and_then(|id| self.cx.checked.def_types.get(id))
            .map(|scheme| substitute(&scheme.ty, &self.subst))
            .unwrap_or(Type::Error);
        self.cx.ty(&ty, span)
    }

    fn expr(&mut self, expr: &Expr) -> VarId {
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
            ExprKind::Block(stmts) => self.block(stmts),
            ExprKind::Var(path) => match self.cx.res.uses.get(&path.last().span) {
                Some(id) if self.locals.contains_key(id) => self.locals[id],
                _ => {
                    self.cx
                        .unsupported("a function used as a value", "T45", expr.span);
                    self.unit()
                }
            },
            ExprKind::Constructor(path) => self.construct(expr, path, &[]),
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
                        Some(e) => s.expr(e),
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
                });
                self.unit()
            }
            ExprKind::For {
                pattern,
                iter: ForIter::Range { start, end, down },
                body,
            } => self.range_loop(pattern, start, end, *down, body),
            ExprKind::Break => self.leave(Stmt::Break),
            ExprKind::Continue => self.leave(Stmt::Continue),
            ExprKind::Return(value) => {
                let value = match value {
                    Some(v) => self.expr(v),
                    None => self.unit(),
                };
                self.leave(Stmt::Return(value))
            }
            ExprKind::Assign { target, value } => {
                let local = match &target.kind {
                    ExprKind::Var(path) => self.cx.res.uses.get(&path.last().span).copied(),
                    _ => None,
                };
                match local.and_then(|id| self.locals.get(&id).copied()) {
                    Some(var) => {
                        let value = self.expr(value);
                        self.push(Stmt::Assign(var, value));
                    }
                    None => self.cx.unsupported(
                        "assigning to a field or an index",
                        "T41 and T44",
                        target.span,
                    ),
                }
                self.unit()
            }
            other => {
                let (what, task) = match other {
                    ExprKind::For { .. } => ("a `for` over an array", "T44"),
                    ExprKind::Tuple(_) | ExprKind::Record { .. } | ExprKind::Field { .. } => {
                        ("a record or tuple", "T41")
                    }
                    ExprKind::Switch { .. } => ("`switch`", "T42"),
                    ExprKind::Array(_) | ExprKind::Index { .. } => ("an array", "T44"),
                    ExprKind::Function(_) => ("a closure", "T45"),
                    _ => ("`?`", "T49"),
                };
                self.cx.unsupported(what, task, expr.span);
                self.unit()
            }
        }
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
                let at = self.cx.loc(expr.span);
                self.let_(ty, Value::Neg(value, at))
            }
            (UnaryOp::Not, _) => {
                let value = self.expr(operand);
                self.let_(Ty::Bool, Value::Not(value))
            }
        }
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
        if cmp.is_some() && self.ty_at(lhs.span) == Ty::Obj {
            self.cx
                .unsupported("comparing strings and compound values", "T43", op_span);
            return self.unit();
        }
        let a = self.expr(lhs);
        let b = self.expr(rhs);
        match (arith, cmp) {
            (Some(op), _) => {
                let ty = self.ty_at(expr.span);
                let at = self.cx.loc(op_span);
                self.let_(ty, Value::Arith(op, a, b, at))
            }
            (_, Some(op)) => self.let_(Ty::Bool, Value::Compare(op, a, b)),
            _ => unreachable!("checked above"),
        }
    }

    /// `` `total: ${n}` ``: each part as text, joined from left to right.
    fn template(&mut self, parts: &[TemplatePart]) -> VarId {
        let mut joined: Option<VarId> = None;
        for part in parts {
            let text = match part {
                TemplatePart::Text(text) if text.is_empty() => continue,
                TemplatePart::Text(text) => {
                    let id = self.cx.string(text);
                    self.let_(Ty::Obj, Value::Const(Const::Str(id)))
                }
                TemplatePart::Expr(e) => {
                    let value = self.expr(e);
                    let ty = self.type_at(e.span);
                    match self.show(value, &ty, e.span) {
                        Some(text) => text,
                        None => continue,
                    }
                }
            };
            joined = Some(match joined {
                None => text,
                Some(before) => self.let_(
                    Ty::Obj,
                    Value::Runtime("hex_string_concat", vec![before, text]),
                ),
            });
        }
        match joined {
            Some(text) => text,
            None => {
                let id = self.cx.string("");
                self.let_(Ty::Obj, Value::Const(Const::Str(id)))
            }
        }
    }

    /// `value` as a string, as Show writes it at the top level: a string
    /// or char as it is (D6). Records, variants and arrays come with T43.
    fn show(&mut self, value: VarId, ty: &Type, span: Span) -> Option<VarId> {
        let symbol = match self.vars[value.0 as usize] {
            Ty::Obj if matches!(ty, Type::Con(TyCon::String, _)) => return Some(value),
            Ty::Obj => {
                self.cx
                    .unsupported("showing records, variants and arrays", "T43", span);
                return None;
            }
            Ty::Int { bits: 128, signed } => {
                let symbol = if signed {
                    "hex_show_i128"
                } else {
                    "hex_show_u128"
                };
                return Some(self.let_(Ty::Obj, Value::Runtime(symbol, vec![value])));
            }
            Ty::Int { bits, signed } => {
                // Every narrower integer is shown as a 64-bit one.
                let wide = Ty::Int { bits: 64, signed };
                let value = if bits == 64 {
                    value
                } else {
                    self.let_(wide, Value::IntToInt(value))
                };
                let symbol = if signed {
                    "hex_show_i64"
                } else {
                    "hex_show_u64"
                };
                return Some(self.let_(Ty::Obj, Value::Runtime(symbol, vec![value])));
            }
            Ty::F64 => "hex_show_f64",
            Ty::F32 => "hex_show_f32",
            Ty::Bool => "hex_show_bool",
            Ty::Char => "hex_show_char",
            Ty::Unit => return Some(self.let_(Ty::Obj, Value::Runtime("hex_show_unit", vec![]))),
        };
        Some(self.let_(Ty::Obj, Value::Runtime(symbol, vec![value])))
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
        let start = self.expr(start);
        let end = self.expr(end);
        let ty = self.vars[start.0 as usize];
        let counter = self.var(ty);
        self.push(Stmt::Assign(counter, start));
        let order = if down { CmpOp::Ge } else { CmpOp::Le };
        let any = self.let_(Ty::Bool, Value::Compare(order, start, end));
        match &pattern.kind {
            PatternKind::Var(name) => {
                if let Some(id) = self.cx.res.bindings.get(&name.span) {
                    self.locals.insert(*id, counter);
                }
            }
            PatternKind::Wildcard => {}
            _ => self
                .cx
                .unsupported("a pattern in `for`", "T42", pattern.span),
        }
        let at = self.cx.loc(pattern.span);
        let (then, _) = self.nested(|s| {
            let (body, _) = s.nested(|s| {
                s.expr(body);
            });
            let (step, _) = s.nested(|s| {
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
            s.push(Stmt::Loop { body, step });
        });
        self.push(Stmt::If {
            cond: any,
            then,
            else_: Vec::new(),
        });
        self.unit()
    }

    /// The statements of a block, and the value of the last one if it is
    /// an expression.
    fn stmts(&mut self, stmts: &[hex_syntax::ast::Stmt]) -> Option<VarId> {
        let mut result = None;
        for stmt in stmts {
            result = match &stmt.kind {
                StmtKind::Let(binding) => {
                    self.let_binding(binding);
                    None
                }
                StmtKind::Expr(e) => Some(self.expr(e)),
                StmtKind::LetRec(_) => {
                    self.cx.unsupported("a local function", "T45", stmt.span);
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
        let value = self.expr(&binding.value);
        if let Some(else_block) = &binding.else_block {
            return self.let_else(binding, value, else_block);
        }
        match &binding.pattern.kind {
            PatternKind::Var(name) => {
                // A variable of its own when the value may be another
                // variable that changes later: `let b = a` with `let mut a`.
                let fresh = binding.mutable || matches!(binding.value.kind, ExprKind::Var(_));
                let var = if fresh {
                    let ty = self.vars[value.0 as usize];
                    let var = self.var(ty);
                    self.push(Stmt::Assign(var, value));
                    var
                } else {
                    value
                };
                if let Some(id) = self.cx.res.bindings.get(&name.span) {
                    self.locals.insert(*id, var);
                }
            }
            PatternKind::Wildcard => {}
            _ => self
                .cx
                .unsupported("a pattern in `let`", "T42", binding.pattern.span),
        }
    }

    /// `let C(x, _) = value else { ... }`: other patterns come with T42.
    fn let_else(&mut self, binding: &Let, value: VarId, else_block: &Expr) {
        let PatternKind::Constructor { path, args } = &binding.pattern.kind else {
            return self.cx.unsupported(
                "this pattern in `let ... else`",
                "T42",
                binding.pattern.span,
            );
        };
        let Some(&ctor) = self.cx.res.uses.get(&path.last().span) else {
            return;
        };
        let Some(&tag) = self.cx.tags.get(&ctor) else {
            return self.cx.unsupported("this constructor", "T41", path.span);
        };
        let i32_ = Ty::Int {
            bits: 32,
            signed: true,
        };
        let actual = self.let_(i32_, Value::Tag(value));
        let wanted = self.let_(i32_, Value::Const(Const::Int(i128::from(tag))));
        let matches = self.let_(Ty::Bool, Value::Compare(CmpOp::Eq, actual, wanted));
        let fails = self.let_(Ty::Bool, Value::Not(matches));
        let (then, _) = self.nested(|s| {
            s.expr(else_block);
        });
        self.push(Stmt::If {
            cond: fails,
            then,
            else_: Vec::new(),
        });
        // The payload's fields, as the constructor stores them.
        let fields = self.payload_types(ctor, binding.value.span);
        let mut slot = 0;
        for (arg, ty) in args.iter().flatten().zip(fields) {
            if ty == Ty::Unit {
                continue;
            }
            match &arg.kind {
                PatternKind::Var(name) => {
                    let field = self.let_(ty, Value::Field(value, slot));
                    if let Some(id) = self.cx.res.bindings.get(&name.span) {
                        self.locals.insert(*id, field);
                    }
                }
                PatternKind::Wildcard => {}
                _ => self.cx.unsupported("a nested pattern", "T42", arg.span),
            }
            slot += match ty {
                Ty::Int { bits: 128, .. } => 2,
                _ => 1,
            };
        }
    }

    /// The storage of each payload value of constructor `ctor`, for a
    /// value of the type at `span`.
    fn payload_types(&mut self, ctor: DefId, span: Span) -> Vec<Ty> {
        let scheme = self.cx.checked.def_types[&ctor].clone();
        let Type::Fun(params, ret) = &scheme.ty else {
            return Vec::new();
        };
        let mut subst = HashMap::new();
        bind(ret, &self.type_at(span), &mut subst);
        params
            .iter()
            .map(|p| {
                let ty = substitute(&p.ty, &subst);
                self.cx.ty(&ty, span)
            })
            .collect()
    }

    /// A constructor with its payload: `Ok()`, `Some(x)`, `None`.
    fn construct(&mut self, expr: &Expr, path: &Path, args: &[&Expr]) -> VarId {
        let Some(tag) = self
            .cx
            .res
            .uses
            .get(&path.last().span)
            .and_then(|id| self.cx.tags.get(id))
            .copied()
        else {
            self.cx.unsupported("this constructor", "T41", expr.span);
            return self.unit();
        };
        let mut fields = Vec::new();
        for arg in args {
            let var = self.expr(arg);
            // A `unit` payload takes no room: `Ok()`.
            if self.vars[var.0 as usize] != Ty::Unit {
                fields.push(var);
            }
        }
        let tys: Vec<Ty> = fields.iter().map(|v| self.vars[v.0 as usize]).collect();
        let drop = self.cx.drop_for(&tys);
        self.let_(Ty::Obj, Value::Construct { tag, fields, drop })
    }

    /// `callee(args)`, or `piped->callee(args)`.
    fn call(&mut self, expr: &Expr, callee: &Expr, piped: Option<&Expr>, args: &[Arg]) -> VarId {
        let mut values: Vec<&Expr> = piped.into_iter().collect();
        for arg in args {
            match &arg.kind {
                ArgKind::Positional(value) => values.push(value),
                ArgKind::Labeled { label, .. } => {
                    self.cx.unsupported("a labeled argument", "T52", label.span);
                }
                ArgKind::Placeholder | ArgKind::Partial => {
                    self.cx.unsupported("partial application", "T52", arg.span);
                }
            }
        }
        let path = match &callee.kind {
            ExprKind::Constructor(path) => return self.construct(expr, path, &values),
            ExprKind::Var(path) => path,
            _ => {
                self.cx
                    .unsupported("calling a function value", "T45", callee.span);
                return self.unit();
            }
        };
        let Some(&id) = self.cx.res.uses.get(&path.last().span) else {
            self.cx.unsupported("this function", "T46", callee.span);
            return self.unit();
        };
        let def = self.cx.res.def(id);
        if def.span.is_none() && def.name == "panic" {
            // `panic(message)` never returns (D21.6).
            let message = self.expr(values[0]);
            let at = self.cx.loc(expr.span);
            return self.leave(Stmt::Panic(message, at));
        }
        let ret = self.ty_at(expr.span);
        if self.cx.bodies.contains_key(&id) {
            // The callee's type at this call gives its type arguments.
            let scheme = self.cx.checked.def_types[&id].clone();
            let used = self.type_at(callee.span);
            let mut subst = HashMap::new();
            bind(&scheme.ty, &used, &mut subst);
            let func = self.cx.instance(id, subst, callee.span);
            let args: Vec<VarId> = values.iter().map(|v| self.expr(v)).collect();
            return self.let_(ret, Value::Call(func, args));
        }
        if self.cx.res.stdlib_files.contains(&def.file) {
            let module = self.cx.res.file_modules[def.file as usize].clone();
            // Conversions are single instructions (§2).
            if (module.as_str(), def.name.as_str()) == ("Int", "toFloat") {
                let value = self.expr(values[0]);
                return self.let_(ret, Value::IntToFloat(value));
            }
            // Any value with Show, as text (D12).
            if let ("Console", "log" | "error", [arg]) =
                (module.as_str(), def.name.as_str(), &values[..])
            {
                let symbol = if def.name == "log" {
                    "hex_console_log_string"
                } else {
                    "hex_console_error_string"
                };
                let value = self.expr(arg);
                let ty = self.type_at(arg.span);
                let Some(text) = self.show(value, &ty, arg.span) else {
                    return self.unit();
                };
                return self.let_(ret, Value::Runtime(symbol, vec![text]));
            }
            let name = format!("`{module}.{}`", def.name);
            self.cx.unsupported(&name, "T46–T50", callee.span);
            return self.unit();
        }
        self.cx.unsupported("calling this", "T45", callee.span);
        self.unit()
    }
}

/// Fills `subst` with the types that the variables of `general` stand for
/// in `concrete`, the same type with those variables replaced.
fn bind(general: &Type, concrete: &Type, subst: &mut HashMap<TyVar, Type>) {
    match (general, concrete) {
        (Type::Var(var), _) => {
            subst.entry(*var).or_insert_with(|| concrete.clone());
        }
        (Type::Con(_, xs), Type::Con(_, ys)) | (Type::Tuple(xs), Type::Tuple(ys)) => {
            for (x, y) in xs.iter().zip(ys) {
                bind(x, y, subst);
            }
        }
        (Type::Fun(ps, r), Type::Fun(qs, s)) => {
            for (p, q) in ps.iter().zip(qs) {
                bind(&p.ty, &q.ty, subst);
            }
            bind(r, s, subst);
        }
        _ => {}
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
