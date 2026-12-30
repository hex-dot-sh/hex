//! Syntax tree for Hex source files (reference sections 4–9).
//!
//! Every node keeps the span of the source it came from, so later stages can
//! point errors at it.

use crate::source::Span;
use crate::token::{FloatSuffix, IntSuffix};

/// A name as written in the source: `count`, `Some`, `Http`, `'a`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Name {
    pub text: String,
    pub span: Span,
}

/// Names joined by dots: `Float.pi`, `Net.Http`, `json.key`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Path {
    pub segments: Vec<Name>,
    pub span: Span,
}

impl Path {
    pub fn last(&self) -> &Name {
        self.segments
            .last()
            .expect("a path has at least one segment")
    }
}

/// One source file, which is also a module (reference §9).
#[derive(Clone, Debug, PartialEq)]
pub struct SourceModule {
    /// The `/*** */` comment at the top of the file, markers included:
    /// the documentation of the module (D103).
    pub doc: Option<Span>,
    pub items: Vec<Item>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub decorators: Vec<Decorator>,
    /// The `/** */` comment directly above this item, markers included
    /// (T111, D103). `None` when the item has no doc comment.
    pub doc: Option<Span>,
    pub visibility: Visibility,
    pub kind: ItemKind,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Visibility {
    /// No marker: this file only.
    Private,
    /// `pub(package)`: any module in the same package.
    Package,
    /// `pub`: any package that depends on this one.
    Public,
}

/// `@deriving(From, Json)`, `@Json.key("full_name")`, `@noShow`.
#[derive(Clone, Debug, PartialEq)]
pub struct Decorator {
    pub name: Path,
    /// `None` without parentheses, `Some(vec![])` for `@name()`. The
    /// positional arguments only; the labeled ones are in `labeled`.
    pub args: Option<Vec<Expr>>,
    /// `~message="..."` after the positional arguments, as in
    /// `@min(0, ~message="...")`: only an attribute of a derive written in
    /// Hex takes them (T458, D338).
    pub labeled: Vec<LabeledArg>,
    pub span: Span,
}

/// `~label=value` in the parentheses of a decorator.
#[derive(Clone, Debug, PartialEq)]
pub struct LabeledArg {
    pub label: Name,
    pub value: Expr,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ItemKind {
    Let(Let),
    /// `let rec f = ... and g = ...`
    LetRec(Vec<RecBinding>),
    /// `let name: t` without a value. Only the standard library and
    /// generated bindings (reference §13) may declare values this way; the
    /// type checker rejects it elsewhere.
    LetDecl {
        name: Name,
        annotation: TypeExpr,
        /// `where 'a: Ord` after the type.
        bounds: Vec<Bound>,
    },
    Type(TypeItem),
    /// `module Vec = { ... }`
    Module {
        name: Name,
        items: Vec<Item>,
    },
    /// `trait Show = { let show: self => string }`. The members are
    /// `let name: t` declarations (reference §8).
    Trait {
        name: Name,
        params: Vec<Name>,
        members: Vec<Item>,
    },
    /// `impl Show for point = { let show = ... }`, or for a generic type
    /// with bounds on its variables: `impl Show for box<'a> where 'a: Show`
    /// (D71).
    Impl {
        trait_ref: TraitRef,
        for_type: TypeExpr,
        bounds: Vec<Bound>,
        items: Vec<Item>,
    },
    /// `derive Encode for record where 'field: Encode = { let ... }`: a
    /// trait implemented from the shape of a type, for every type that
    /// asks for it with `@deriving(Encode)` (reference §8, D329).
    Derive(DeriveItem),
    /// `open Geometry`
    Open(Path),
    /// `include Base`
    Include(Path),
}

/// `derive Trait for record where 'field: Trait = { ... }`, or `for
/// variant` (D329).
#[derive(Clone, Debug, PartialEq)]
pub struct DeriveItem {
    pub trait_ref: TraitRef,
    pub shape: DeriveShape,
    /// The word `record` or `variant` after `for`.
    pub shape_span: Span,
    /// From `derive` to the shape: `derive Encode for record`.
    pub head: Span,
    /// `where 'field: Encode`.
    pub bounds: Vec<Bound>,
    /// The operations of the trait, and the attributes of the derive.
    pub items: Vec<Item>,
}

/// The shape a block of a derive is written for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DeriveShape {
    Record,
    Variant,
}

impl DeriveShape {
    pub fn word(self) -> &'static str {
        match self {
            DeriveShape::Record => "record",
            DeriveShape::Variant => "variant",
        }
    }
}

/// `let pattern: t = value`, `let mut name = value`, or
/// `let pattern = value else { ... }`, as an item or a statement.
#[derive(Clone, Debug, PartialEq)]
pub struct Let {
    pub mutable: bool,
    pub pattern: Pattern,
    pub annotation: Option<TypeExpr>,
    pub value: Expr,
    /// The block of `let ... else`, run when the pattern does not match.
    pub else_block: Option<Box<Expr>>,
}

/// One function of `let rec f = ... and g = ...`.
#[derive(Clone, Debug, PartialEq)]
pub struct RecBinding {
    pub name: Name,
    pub annotation: Option<TypeExpr>,
    pub value: Expr,
    pub span: Span,
}

/// `type name<'a> = ...`, `pub opaque type ...`, or
/// `type rec a = ... and b = ...`.
#[derive(Clone, Debug, PartialEq)]
pub struct TypeItem {
    pub opaque: bool,
    pub rec_: bool,
    /// One definition, or several joined by `and` in a `type rec`.
    pub defs: Vec<TypeDef>,
}

impl Item {
    /// The arguments of the attributes on a `type` item, on its types, their
    /// constructors and their fields: code that runs where a derive reads
    /// them. Empty for other items.
    pub fn attribute_args(&self) -> Vec<&Expr> {
        fn of_fields<'a>(entries: &'a [RecordEntry], found: &mut Vec<&'a Decorator>) {
            for entry in entries {
                if let RecordEntry::Field(field) = entry {
                    found.extend(&field.decorators);
                }
            }
        }
        let ItemKind::Type(type_item) = &self.kind else {
            return Vec::new();
        };
        let mut found = Vec::new();
        for (def, decorators) in type_item.each(&self.decorators) {
            found.extend(decorators);
            match &def.body {
                TypeBody::Record(entries) => of_fields(entries, &mut found),
                TypeBody::Variant(constructors) => {
                    for constructor in constructors {
                        found.extend(&constructor.decorators);
                        if let Some(Payload::Record(entries)) = &constructor.payload {
                            of_fields(entries, &mut found);
                        }
                    }
                }
                TypeBody::Alias(_) => {}
            }
        }
        (found.into_iter())
            .flat_map(|d| {
                d.args
                    .iter()
                    .flatten()
                    .chain(d.labeled.iter().map(|a| &a.value))
            })
            .collect()
    }

    /// The types of a `type` item one by one, each as an item of its own
    /// with its own decorators (R25, D368): a `type rec a = ... and @d b =
    /// ...` gives `a` with the item's decorators and `b` with `@d`. One
    /// type is the item itself, not a copy. Empty for other items.
    pub fn type_views(&self) -> Vec<std::borrow::Cow<'_, Item>> {
        let ItemKind::Type(type_item) = &self.kind else {
            return Vec::new();
        };
        if type_item.defs.len() == 1 {
            return vec![std::borrow::Cow::Borrowed(self)];
        }
        (type_item.each(&self.decorators))
            .map(|(def, decorators)| {
                std::borrow::Cow::Owned(Item {
                    decorators: decorators.to_vec(),
                    doc: self.doc,
                    visibility: self.visibility,
                    kind: ItemKind::Type(TypeItem {
                        opaque: type_item.opaque,
                        rec_: type_item.rec_,
                        defs: vec![TypeDef {
                            decorators: Vec::new(),
                            ..def.clone()
                        }],
                    }),
                    span: self.span,
                })
            })
            .collect()
    }
}

impl TypeItem {
    /// Each definition with its decorators (R25, D368): the first has
    /// those written above `type`, `item_decorators`, and each later one
    /// those written after its `and`.
    pub fn each<'a>(
        &'a self,
        item_decorators: &'a [Decorator],
    ) -> impl Iterator<Item = (&'a TypeDef, &'a [Decorator])> {
        self.defs.iter().enumerate().map(move |(i, def)| {
            let decorators = if i == 0 {
                item_decorators
            } else {
                def.decorators.as_slice()
            };
            (def, decorators)
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TypeDef {
    /// The decorators written after `and`, as in `and @deriving(Json) b =
    /// ...` (R25, D368); always empty for the first definition, whose
    /// decorators are the item's. [`TypeItem::each`] pairs them.
    pub decorators: Vec<Decorator>,
    pub name: Name,
    pub params: Vec<Name>,
    pub body: TypeBody,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TypeBody {
    /// `type id = int`
    Alias(TypeExpr),
    /// `type user = {id: int, mut name: string, age?: int}`, or with type
    /// spread: `type admin = {...user, perms: array<string>}`.
    Record(Vec<RecordEntry>),
    /// `type shape = | Circle({radius: float}) | Square(float)`
    Variant(Vec<ConstructorDecl>),
}

/// One entry of a record type: a field, or `...user`, which copies the
/// fields of another record type (D28).
#[derive(Clone, Debug, PartialEq)]
pub enum RecordEntry {
    Field(FieldDecl),
    Spread(TypeSpread),
}

/// `...user` or `...page<'a>` in a record type.
#[derive(Clone, Debug, PartialEq)]
pub struct TypeSpread {
    pub ty: TypeExpr,
    /// The whole spread, `...` included.
    pub span: Span,
}

/// A record field in a type: `@Json.key("id") mut name?: t`.
#[derive(Clone, Debug, PartialEq)]
pub struct FieldDecl {
    pub decorators: Vec<Decorator>,
    pub mutable: bool,
    pub name: Name,
    /// `age?: int` can be left out and is read as `option<int>`.
    pub optional: bool,
    pub ty: TypeExpr,
    pub span: Span,
}

/// A variant case: `Leaf`, `Node(tree<'a>, 'a, tree<'a>)`,
/// `Circle({radius: float})`, with the attributes of a derive before it:
/// `@Http.Route.get("/") Home` (T172).
#[derive(Clone, Debug, PartialEq)]
pub struct ConstructorDecl {
    pub decorators: Vec<Decorator>,
    /// The `/** */` comment directly above this constructor's `|`, or above
    /// its attributes or name when it is first and has no `|`, markers
    /// included. `None` when it has no doc comment.
    pub doc: Option<Span>,
    pub name: Name,
    pub payload: Option<Payload>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Payload {
    Tuple(Vec<TypeExpr>),
    /// An inline record, the only argument: `Circle({radius: float})`.
    Record(Vec<RecordEntry>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct TypeExpr {
    pub kind: TypeExprKind,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TypeExprKind {
    /// `int`, `Error.t`, `result<int, string>`.
    Named { path: Path, args: Vec<TypeExpr> },
    /// `'a`
    Var(Name),
    /// `('a, 'b)`, with at least two elements.
    Tuple(Vec<TypeExpr>),
    /// `a => b`, `(a, b) => c`, `() => c`.
    Function {
        params: Vec<TypeExpr>,
        ret: Box<TypeExpr>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ExprKind {
    /// `42`, `0xff`, `7i32`. `digits` is the source text without the
    /// suffix; its value is checked against its type later.
    Int {
        digits: String,
        suffix: Option<IntSuffix>,
    },
    /// `3.14`, `1e9`, `1.5f32`, with `digits` as for `Int`.
    Float {
        digits: String,
        suffix: Option<FloatSuffix>,
    },
    String(String),
    Char(char),
    Bool(bool),
    /// `()`
    Unit,
    /// A value, possibly inside modules: `x`, `Float.pi`.
    Var(Path),
    /// A variant constructor, possibly inside modules: `None`, `Http.Get`.
    /// With a payload it is the callee of a [`ExprKind::Call`]: `Some(x)`.
    Constructor(Path),
    /// `` `total: ${n}` ``
    Template(Vec<TemplatePart>),
    /// `{ stmt ... }`, whose value is its last statement; `{}` is `()`.
    Block(Vec<Stmt>),
    /// `{a: 1, b}` or `{...u, id: 99}` (reference §7).
    Record {
        spread: Option<Box<Expr>>,
        fields: Vec<RecordField>,
    },
    /// `x => body` or `(params): t where 'a: Ord => body` (reference §5).
    Function(Box<Function>),
    /// `(a, b)`, with at least two elements.
    Tuple(Vec<Expr>),
    /// `[a, b]`
    Array(Vec<Expr>),
    /// `f(a, b)`, `Some(x)`, `Ok()`, `greet(~name="Ada")`.
    Call {
        callee: Box<Expr>,
        args: Vec<Arg>,
    },
    /// `value.name`
    Field {
        value: Box<Expr>,
        name: Name,
    },
    /// `value[index]`
    Index {
        value: Box<Expr>,
        index: Box<Expr>,
    },
    /// `value->func` (`args` is `None`) or `value->func(a, b)`, which call
    /// `func(value)` and `func(value, a, b)`.
    Pipe {
        value: Box<Expr>,
        func: Box<Expr>,
        args: Option<Vec<Arg>>,
    },
    /// `try x`: the `Ok` value of `x`, or a return of its error (§11).
    Try(Box<Expr>),
    /// `try x catch { | E => ... }`: the `Ok` value of `x`, or the case that
    /// matches its error (D410).
    TryCatch {
        value: Box<Expr>,
        arms: Vec<Arm>,
    },
    Unary {
        op: UnaryOp,
        operand: Box<Expr>,
    },
    Binary {
        op: BinaryOp,
        op_span: Span,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
    },
    /// `target = value`, where the target is a variable, or a field or an
    /// index reached from one (reference §3, level 8).
    Assign {
        target: Box<Expr>,
        value: Box<Expr>,
    },
    /// `if cond { ... } else ...`, where the else branch is a block or
    /// another `if`.
    If {
        cond: Box<Expr>,
        then_block: Box<Expr>,
        else_branch: Option<Box<Expr>>,
    },
    /// `switch value { | pattern if guard => body ... }`
    Switch {
        value: Box<Expr>,
        arms: Vec<Arm>,
    },
    /// `for pattern in ... { ... }`
    For {
        pattern: Pattern,
        iter: ForIter,
        body: Box<Expr>,
    },
    /// `while cond { ... }`
    While {
        cond: Box<Expr>,
        body: Box<Expr>,
    },
    Break,
    Continue,
    /// `return value`, or `return` alone, which returns `()` (D21.5).
    Return(Option<Box<Expr>>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Arm {
    pub pattern: Pattern,
    pub guard: Option<Expr>,
    pub body: Expr,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ForIter {
    /// `a to b` (`down` false) or `a downto b`, both inclusive.
    Range {
        start: Box<Expr>,
        end: Box<Expr>,
        down: bool,
    },
    /// Any `Iterable`: `for user in users`.
    Each(Box<Expr>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Function {
    pub params: Vec<Param>,
    pub return_type: Option<TypeExpr>,
    pub bounds: Vec<Bound>,
    pub body: Expr,
}

impl Function {
    /// Everything that runs when it is called: the defaults of its
    /// parameters, then its body. What a function uses or changes is in
    /// all of them.
    pub fn runs(&self) -> impl Iterator<Item = &Expr> {
        (self.params.iter())
            .filter_map(|param| match &param.kind {
                ParamKind::Labeled {
                    default: Some(ParamDefault::Value(value)),
                    ..
                } => Some(value),
                _ => None,
            })
            .chain(std::iter::once(&self.body))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Param {
    pub kind: ParamKind,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ParamKind {
    /// `x`, `_`, `mut v: array<float>`.
    Positional {
        mutable: bool,
        pattern: Pattern,
        annotation: Option<TypeExpr>,
    },
    /// `~name`, `~name: t`, `~greeting="Hello"`, `~port: option<int>=?`.
    Labeled {
        label: Name,
        annotation: Option<TypeExpr>,
        default: Option<ParamDefault>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum ParamDefault {
    /// `~greeting="Hello"`
    Value(Expr),
    /// `~port=?`: the argument arrives as an `option`.
    Optional,
}

/// A trait with its type arguments: `Show`, `From<dbError>`.
#[derive(Clone, Debug, PartialEq)]
pub struct TraitRef {
    pub path: Path,
    pub args: Vec<TypeExpr>,
    pub span: Span,
}

/// `where 'a: Ord`
#[derive(Clone, Debug, PartialEq)]
pub struct Bound {
    pub var: Name,
    pub trait_name: Path,
    pub span: Span,
}

/// One argument of a call.
#[derive(Clone, Debug, PartialEq)]
pub struct Arg {
    pub kind: ArgKind,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ArgKind {
    Positional(Expr),
    /// `~name=value`, or `~name` alone (punning) with `value` `None`.
    Labeled {
        label: Name,
        value: Option<Expr>,
    },
    /// `_`: the call becomes a function of the missing argument, as in
    /// `Tag.apply(_, New)`.
    Placeholder,
    /// `...` as the last argument: explicit partial application.
    Partial,
}

/// A pattern (reference §6), in `switch`, `let`, parameters and `for`.
#[derive(Clone, Debug, PartialEq)]
pub struct Pattern {
    pub kind: PatternKind,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PatternKind {
    /// `_`
    Wildcard,
    /// `x`
    Var(Name),
    /// `0`, `-1`, `"GET"`, `'a'`, `true`.
    Literal(Literal),
    /// `'a'..'z'`, `1..9`: inclusive.
    Range { start: Literal, end: Literal },
    /// `()`
    Unit,
    /// `None`, `Http.Get` (`args` is `None`), `Some(x)`, `Node(l, v, r)`,
    /// `Ok()` (`args` is empty, which means `Ok(())`, D21.4).
    Constructor {
        path: Path,
        args: Option<Vec<Pattern>>,
    },
    /// `(0, y)`, with at least two elements.
    Tuple(Vec<Pattern>),
    /// `{name, age: 18}`: listed fields only; the rest are ignored.
    Record(Vec<FieldPattern>),
    /// `[a, b]` (`rest` is `None`) or `[first, ...rest]`.
    Array {
        elements: Vec<Pattern>,
        rest: Option<Box<Pattern>>,
    },
    /// `A | B`
    Or(Vec<Pattern>),
    /// `Some(x) as whole`
    As { pattern: Box<Pattern>, name: Name },
}

/// One field of a record pattern: `name: pattern`, or `name` alone.
#[derive(Clone, Debug, PartialEq)]
pub struct FieldPattern {
    pub name: Name,
    /// `None` when punned: `{name}` binds the field to `name`.
    pub pattern: Option<Pattern>,
    pub span: Span,
}

/// A literal in a pattern. Numbers keep their source digits, as in
/// [`ExprKind::Int`]; `negative` is set for `-1`.
#[derive(Clone, Debug, PartialEq)]
pub struct Literal {
    pub kind: LiteralKind,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum LiteralKind {
    Int {
        negative: bool,
        digits: String,
        suffix: Option<IntSuffix>,
    },
    Float {
        negative: bool,
        digits: String,
        suffix: Option<FloatSuffix>,
    },
    String(String),
    Char(char),
    Bool(bool),
}

/// One field of a record literal.
#[derive(Clone, Debug, PartialEq)]
pub struct RecordField {
    pub name: Name,
    /// `None` when punned: `{name}` means `{name: name}`.
    pub value: Option<Expr>,
    /// `age: ?x` passes an existing `option` to an optional field.
    pub optional: bool,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stmt {
    pub kind: StmtKind,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum StmtKind {
    Let(Let),
    LetRec(Vec<RecBinding>),
    /// `open Float`, which lasts until the end of the block (reference §9).
    Open(Path),
    Expr(Expr),
}

#[derive(Clone, Debug, PartialEq)]
pub enum TemplatePart {
    Text(String),
    Expr(Expr),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnaryOp {
    /// `-x`
    Neg,
    /// `!x`
    Not,
}

/// Binary operators of reference §3, without the removed bitwise ones (D1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinaryOp {
    Mul,
    Div,
    Rem,
    WrappingMul,
    Add,
    Sub,
    WrappingAdd,
    WrappingSub,
    Eq,
    NotEq,
    Lt,
    LtEq,
    Gt,
    GtEq,
    And,
    Or,
    /// `a ?? b`: what the option `a` holds, or `b` (D409).
    Coalesce,
}

impl BinaryOp {
    pub fn as_str(self) -> &'static str {
        use BinaryOp::*;
        match self {
            Mul => "*",
            Div => "/",
            Rem => "%",
            WrappingMul => "*%",
            Add => "+",
            Sub => "-",
            WrappingAdd => "+%",
            WrappingSub => "-%",
            Eq => "==",
            NotEq => "!=",
            Lt => "<",
            LtEq => "<=",
            Gt => ">",
            GtEq => ">=",
            And => "&&",
            Or => "||",
            Coalesce => "??",
        }
    }

    /// Binding strength: higher binds tighter. Levels 3–8 of reference §3.
    pub fn precedence(self) -> u8 {
        use BinaryOp::*;
        match self {
            Mul | Div | Rem | WrappingMul => 6,
            Add | Sub | WrappingAdd | WrappingSub => 5,
            Eq | NotEq | Lt | LtEq | Gt | GtEq => 4,
            And => 3,
            Or => 2,
            Coalesce => 1,
        }
    }

    /// `&&` and `||`, which need parentheses next to `??` (D409).
    pub fn is_logical(self) -> bool {
        matches!(self, BinaryOp::And | BinaryOp::Or)
    }

    /// Comparisons do not chain: `a < b < c` is an error.
    pub fn is_comparison(self) -> bool {
        self.precedence() == 4
    }
}
