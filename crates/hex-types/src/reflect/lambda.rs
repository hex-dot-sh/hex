//! Tier 4 of the reflection layer (D150 point 4, T180): lambdas read as
//! trees ([`Capability::ReadLambdas`](super::Capability::ReadLambdas)).
//!
//! A [`Reader`] names the functions of its module whose calls it reads
//! (`filter`, `sortBy`, ... of `Query`). The checker gives it each call to
//! one of them that is not itself read as part of another, as a [`Node`]:
//! plain data, after the types are checked, without the syntax tree, a
//! `DefId` or a span.
//!
//! - A lambda given to such a call is a [`Lambda`]: its parameters and its
//!   body, where a parameter is [`NodeKind::Param`].
//! - A part of the tree that names no parameter of the lambdas around it,
//!   and is not a literal, a table or another read call, is
//!   [`NodeKind::Outer`]: the program computes it before the call, as
//!   an ordinary expression, and the reader may take its value as a
//!   parameter ([`Read::params`]).
//! - A call of a function is [`NodeKind::Call`] with the function's name
//!   as the program writes it, and whether it is the standard library's
//!   (`String.startsWith`), so the reader knows which functions it has a
//!   form for.
//! - A part the program computes whose type is the module's own
//!   (`Query.query<'a>`) is [`NodeKind::Built`] instead, with the layout
//!   of its type's argument: the reader may build on that value
//!   ([`Read::source`], T181).
//! - What the layer has no node for (a block, an `if`, a `switch`) is
//!   [`NodeKind::Other`], for the reader to report.
//!
//! The reader answers with what it read ([`Read`]), or reports problems at
//! nodes ([`Report`]), which the layer turns into diagnostics at their
//! expressions. The rules of the reader stay in its own module
//! (`query/lambdas.rs` for `Query`).

use super::TypeShape;

/// A node of a read tree, by its index in the call's [`Node`]s; the layer
/// knows its expression.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeId(pub u32);

#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub id: NodeId,
    /// The type of the expression.
    pub ty: TypeShape,
    pub kind: NodeKind,
}

#[derive(Clone, Debug, PartialEq)]
pub enum NodeKind {
    /// A call of one of the reader's functions, by its name (`filter`),
    /// with its arguments in order, the piped value first.
    Read {
        function: &'static str,
        args: Vec<Node>,
    },
    /// A lambda given to such a call.
    Lambda(Box<Lambda>),
    /// The parameter of a lambda around: how many lambdas out (0 for the
    /// innermost) and its index there.
    Param {
        depth: usize,
        index: usize,
    },
    /// The value a derive of the layer added for a type (D150 tier 3),
    /// with what the derive computed for it: `users`, `Query.table<user>`.
    Derived {
        /// The type the derive ran on, as the program writes it.
        of: String,
        table: Option<Box<crate::query::Table>>,
    },
    /// Computed by the program before the call (see the module's doc).
    Outer,
    /// Computed by the program before the call, as [`NodeKind::Outer`]
    /// is, and a value of the reader module's own type (`Query.query<'a>`;
    /// T181), with what its type's argument holds.
    Built(Layout),
    Literal(Literal),
    /// `value.name`.
    Field(Box<Node>, String),
    /// A record literal, with its fields in the order its type declares
    /// them; a field left out of the literal is `None`.
    Record(Vec<(String, Node)>),
    Tuple(Vec<Node>),
    /// A constructor with its payload: `Some(x)`.
    Constructor {
        name: String,
        args: Vec<Node>,
    },
    Unary(Unary, Box<Node>),
    Binary(Binary, Box<Node>, Box<Node>),
    /// A call of a function, `->` included.
    Call {
        /// As the program writes it: `String.startsWith`, `formatPrice`.
        function: String,
        /// Whether the function is the standard library's; then
        /// `function` is `Module.name` whatever the program calls it.
        stdlib: bool,
        args: Vec<Node>,
    },
    /// Anything else, with what it is: `"an if"`.
    Other(&'static str),
}

/// What a value of a type holds, records and tuples opened up to their
/// leaves (T181).
#[derive(Clone, Debug, PartialEq)]
pub enum Layout {
    /// A value that is not a record or a tuple, `option`s of them
    /// included.
    Leaf(TypeShape),
    /// A record, with its fields in the order its type declares them; an
    /// optional field is an `option`.
    Record(Vec<(String, Layout)>),
    Tuple(Vec<Layout>),
    /// An `option` of a record or a tuple.
    Option(Box<Layout>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Literal {
    Int(i128),
    Float(f64),
    String(String),
    Bool(bool),
    /// A constructor without payload, `None` included.
    Name(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unary {
    Not,
    Neg,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Binary {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
    /// Any operator without a node of its own.
    Other(&'static str),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Lambda {
    /// Each parameter's name and type.
    pub params: Vec<(String, TypeShape)>,
    pub body: Node,
}

/// A problem a reader found, at a node.
#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    pub at: NodeId,
    pub message: String,
    pub label: String,
    pub help: String,
}

impl Report {
    pub fn new(at: NodeId, message: impl Into<String>, label: impl Into<String>) -> Report {
        Report {
            at,
            message: message.into(),
            label: label.into(),
            help: String::new(),
        }
    }

    pub fn help(mut self, help: impl Into<String>) -> Report {
        self.help = help.into();
        self
    }
}

/// What a reader made of a call: its own result, and the values of
/// [`NodeKind::Outer`] nodes it takes, in the order it takes them. The
/// program computes those, where the call is, and hands them over in that
/// order.
#[derive(Clone, Debug, PartialEq)]
pub struct Read<T> {
    pub value: T,
    pub params: Vec<Taken>,
    /// The [`NodeKind::Built`] value it builds on, if any (T181): the
    /// program computes it where the call is and hands it over too.
    pub source: Option<NodeId>,
}

/// A value a reader takes: that of an [`NodeKind::Outer`] node, or of a
/// field of it, by the names of the fields from the outermost (`path`):
/// each column of a row to insert is one (T182).
#[derive(Clone, Debug, PartialEq)]
pub struct Taken {
    pub node: NodeId,
    pub path: Vec<String>,
}

/// A reader of lambdas: what tier 4 gives a module (`Query`).
pub trait Reader {
    type Output;
    /// The module of the standard library whose functions it reads.
    fn module(&self) -> &'static str;
    /// The functions of that module whose calls it reads.
    fn functions(&self) -> &'static [&'static str];
    /// What `call`, a [`NodeKind::Read`], is, or `None` after reporting
    /// why not.
    fn read(&self, call: &Node, reports: &mut Vec<Report>) -> Option<Read<Self::Output>>;
}

impl Node {
    /// Each node of the tree, this one first, then its children in order.
    pub fn walk(&self, f: &mut dyn FnMut(&Node)) {
        f(self);
        match &self.kind {
            NodeKind::Read { args, .. }
            | NodeKind::Tuple(args)
            | NodeKind::Constructor { args, .. }
            | NodeKind::Call { args, .. } => args.iter().for_each(|a| a.walk(f)),
            NodeKind::Lambda(lambda) => lambda.body.walk(f),
            NodeKind::Field(value, _) | NodeKind::Unary(_, value) => value.walk(f),
            NodeKind::Record(fields) => fields.iter().for_each(|(_, v)| v.walk(f)),
            NodeKind::Binary(_, a, b) => {
                a.walk(f);
                b.walk(f);
            }
            NodeKind::Param { .. }
            | NodeKind::Derived { .. }
            | NodeKind::Outer
            | NodeKind::Built(_)
            | NodeKind::Literal(_)
            | NodeKind::Other(_) => {}
        }
    }
}
