//! Name resolution: connects every name to its definition.
//!
//! Values, types, constructors and modules live in separate namespaces, so
//! the type `user` and the value `user`, or the constructor `Error` and the
//! module `Error`, never clash. Like OCaml, a file is read from top to
//! bottom: a `let` or `type` sees only what is defined above it, plus
//! itself and its partners when written `let rec ... and` or
//! `type rec ... and` (reference §4, §7).
//!
//! Modules (§9, D29): `module` items, and files that are loaded the first
//! time another file names their module (a module is named by its file
//! alone, whatever folder it is in), each resolved before the
//! file that uses it; a cycle between files is an error. Items without
//! `pub` are visible only in their own file, `pub(package)` only in their
//! package (T103), and the constructors and fields of an `opaque` type
//! stay in their file. `open` brings a module's items into scope until
//! the end of the block or module, and `include` also makes them members.
//! Names in stdlib modules (`Float.pi`) are left for T33 and not reported.

use std::collections::{BTreeSet, HashMap, HashSet};

use hex_syntax::ast::*;
use hex_syntax::fast::FastMap;
use hex_syntax::{parse, Diagnostic, SourceFile, Span};

use crate::loader::{module_name, Loader, NoFiles};
use crate::reflect::{is_language_decorator, ArgKind as AttrArg, Attr, AttrSchema, NewKind, Value};
use crate::stdlib;
use crate::suggest::closest;

/// The modules of the standard library (stdlib §3–6). Until T33 reads
/// their signatures, names in them are not checked. Kept in rows: one
/// name longer than eight letters would put rustfmt in one per line.
#[rustfmt::skip]
pub const STDLIB_MODULES: &[&str] = &[
    "Int", "Float", "I8", "I16", "I32", "I64", "I128", "U8", "U16", "U32", "U64", "U128", "F32",
    "Char", "String", "Bytes", "Math", "Option", "Result", "Array", "Map", "Set", "Iter", "Error",
    "Fs", "File", "Path", "Env", "Process", "Time", "Duration", "Console", "Log", "Net", "Dns",
    "Dgram", "Http", "Tls", "Url", "Html", "Attr", "Form", "Json", "Toml", "Mime", "Regex",
    "Compress", "Crypto", "Flag", "Test", "Bench", "Sql", "Task", "Shared", "Channel", "Arena",
    "SharedMap", "Type", "Fields", "Constructors", "Values", "Symmetry", "Doc", "Jwt",
];

/// The modules of the standard library that only a test file may name:
/// what `hex test` runs is written with them (stdlib §7).
pub const TEST_MODULES: &[&str] = &[
    "Test",
    "Bench",
    "Fuzz",
    "Formal",
    "FormalPlay",
    "FormalHtml",
    "PageTest",
];

/// The file `file_name` without its folders, and its test file:
/// `store.hex` and `store.test.hex` for `src/store.hex`.
fn test_file_name(file_name: &str) -> (&str, String) {
    let file = file_name.rsplit(['/', '\\']).next().unwrap_or(file_name);
    let stem = file.strip_suffix(".hex").unwrap_or(file);
    (file, format!("{stem}.test.hex"))
}

/// Standard modules that D92 renamed or removed: the old name, its
/// replacement (if any), and the help shown when a program names it.
const RENAMED_MODULES: &[(&str, Option<&str>, &str)] = &[
    (
        "HashMap",
        Some("Map"),
        "`HashMap` is now `Map`, with JavaScript's names: `has`, `delete`, `size`, `fromEntries`",
    ),
    (
        "HashSet",
        Some("Set"),
        "`HashSet` is now `Set`, with JavaScript's names: `has`, `delete`, `size`, `values`",
    ),
    (
        "Encoding",
        Some("Bytes"),
        "base64 and hex are in `Bytes`, with JavaScript's names: `Bytes.toBase64`, \
         `Bytes.fromBase64`, `Bytes.toHex`, `Bytes.fromHex`",
    ),
    (
        "List",
        None,
        "there is no `List`; use an array, whose `[first, ...rest]` pattern shares memory",
    ),
    (
        "Htmx",
        None,
        "`Htmx` is a package now: add it with `hex add github.com/hex-dot-sh/htmx`",
    ),
    (
        "Turso",
        None,
        "`Turso` is a package now: add it with `hex add github.com/hex-dot-sh/turso-replica`",
    ),
];

/// Members of standard modules that D92 renamed: module, old name, and the
/// new name, with its module when it moved to another one.
const RENAMED_MEMBERS: &[(&str, &str, &str)] = &[
    ("Array", "sortBy", "toSorted"),
    ("Float", "pi", "Math.pi"),
    ("Float", "sqrt", "Math.sqrt"),
    ("Map", "fromArray", "fromEntries"),
    ("Map", "length", "size"),
    ("Map", "remove", "delete"),
    ("Map", "toArray", "entries"),
    ("Map", "empty", "make"),
    ("Set", "length", "size"),
    ("Set", "remove", "delete"),
    ("Set", "toArray", "values"),
];

/// The error types that every file saw by their bare names before they
/// moved to their modules: the built-in module, the type, and the type's
/// constructors, which moved with it.
pub(crate) const MOVED_ERRORS: &[(&str, &str, &[&str])] = &[
    ("Fs", "fsError", &["NotFound", "PermissionDenied", "Other"]),
    (
        "Flag",
        "flagError",
        &[
            "UnknownFlag",
            "MissingFlag",
            "MissingValue",
            "InvalidValue",
            "UnexpectedArgument",
            "Help",
        ],
    ),
    (
        "Http",
        "httpError",
        &[
            "InvalidJson",
            "BodyTooLarge",
            "ReadTimeout",
            "ConnectionClosed",
            "Bind",
            "Io",
            "Network",
            "Tls",
            "TimedOut",
            "TooManyRedirects",
            "RedirectNotAllowed",
            "InvalidUrl",
            "InvalidResponse",
            "InvalidForm",
            "UnsupportedMediaType",
            "TooManyFiles",
            "JsonBody",
        ],
    ),
];

/// The first segment of the key of a stdlib module read apart from the
/// module that has its name in the program (a file, a directory or a
/// dependency); not a name a module can have.
const STD_COPY: &str = "#std";

/// The file id of the prelude's definitions.
pub const PRELUDE_FILE: u32 = u32::MAX;

/// A checked example (T112): the function, and its expected output when
/// the `// Output:` comment was found.
#[derive(Clone, Debug)]
pub struct Example {
    pub id: DefId,
    /// The comment text, and where the `// Output:` line is.
    pub output: Option<(String, Span)>,
}

/// The package id of the standard library. The program being built is `0`,
/// and each dependency is some other id (T103).
const STDLIB_PACKAGE: u32 = u32::MAX - 1;

/// Index of a definition in [`Resolution::defs`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DefId(pub u32);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Def {
    pub name: String,
    pub kind: DefKind,
    /// Where the name is bound, or `None` for the prelude and for the
    /// module of a file.
    pub span: Option<Span>,
    /// The file it is in: an index into [`Resolution::file_names`], or
    /// [`PRELUDE_FILE`].
    pub file: u32,
    pub visibility: Visibility,
}

/// A trait declared in a program (T98): its type parameters and `self`,
/// the type that implements it, then its operations in order.
#[derive(Clone, Debug)]
pub struct TraitInfo {
    pub params: Vec<DefId>,
    pub self_type: DefId,
    pub members: Vec<DefId>,
}

/// An `impl` (T99): what `self` stands for in it, the type it is for, and
/// the `module` it is in, or `None` at the top of its file.
#[derive(Clone, Debug)]
pub struct ImplInfo {
    pub self_type: DefId,
    pub module: Option<DefId>,
}

/// A derive written in Hex (D329, T406): `derive Encode for record =
/// { ... }`, a block of one shape for the trait it names.
#[derive(Clone, Debug)]
pub struct DeriveDecl {
    /// The trait it implements, once found.
    pub trait_def: Option<DefId>,
    pub shape: DeriveShape,
    /// What `self` stands for in it: the type that asks for the derive.
    pub self_type: DefId,
    /// `'field`: the type of the field at hand.
    pub field_type: DefId,
    /// The `module` it is in, or `None` at the top of its file.
    pub module: Option<DefId>,
    pub file: u32,
    /// The package of its file, for who may read its attributes.
    pub package: u32,
    pub visibility: Visibility,
    /// Its head, `derive Encode for record`, for messages.
    pub span: Span,
    /// The `let`s of its block, by name: the operations of the trait and
    /// its attributes.
    pub members: Vec<(String, DefId)>,
    /// The traits its `where` asks of `'field`.
    pub bounds: Vec<DefId>,
    /// Its attributes: the `let`s marked `@attribute(...)` (T409).
    pub attributes: Vec<DeriveAttr>,
}

/// An attribute of a derive written in Hex: a function of its block, or a
/// value, marked `@attribute(...)` with the places it goes (D329 point 4).
#[derive(Clone, Debug)]
pub struct DeriveAttr {
    pub name: String,
    pub def: DefId,
    pub places: Vec<AttrPlace>,
    /// Its name where it is declared.
    pub span: Span,
}

/// Where an attribute of a derive written in Hex goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttrPlace {
    Type,
    Constructor,
    Field,
    /// A field written `name?: t` or of an `option` type, where `'field`
    /// is the type inside it.
    OptionalField,
}

impl AttrPlace {
    fn of(name: &str) -> Option<AttrPlace> {
        Some(match name {
            "Type" => AttrPlace::Type,
            "Constructor" => AttrPlace::Constructor,
            "Field" => AttrPlace::Field,
            "OptionalField" => AttrPlace::OptionalField,
            _ => return None,
        })
    }

    pub fn word(self) -> &'static str {
        match self {
            AttrPlace::Type => "Type",
            AttrPlace::Constructor => "Constructor",
            AttrPlace::Field => "Field",
            AttrPlace::OptionalField => "OptionalField",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DefKind {
    /// A value bound by `let`, a parameter or a pattern. `mutable` for
    /// `let mut` and `mut` parameters.
    Value {
        mutable: bool,
        top_level: bool,
    },
    Constructor,
    Type,
    /// `'a`, declared by a type or introduced by an annotation (D5).
    TypeVar,
    Module,
    /// A trait declared in a program (M4, T98). Like a module, it has
    /// members: its operations, `Describe.describe` (D70).
    Trait,
}

/// What a module name stands for where it is written (reference §9): a
/// name is looked for in the package's own files and its `hex.toml`, then
/// among the built-in modules, then among the core modules.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModuleOrigin {
    /// A file of the package the name is written in, as that package
    /// names it: `src/web/Http.hex`.
    Own { file: String },
    /// A dependency, by the name its package has in `hex.toml`: the
    /// package itself (`Postgres` in `Postgres.Pool`), or with `module`
    /// one of its modules (`Pool`).
    Dependency { package: String, module: bool },
    /// A built-in module: its path, `hex/http`, and its usual name,
    /// `Http`, which `[modules]` of `hex.toml` may have changed.
    BuiltIn { path: String, module: String },
    /// A core module, which has no path.
    Core,
    /// `Test`, `Bench`, `Fuzz` or `Formal`: built in, for test files alone.
    Tests,
    /// A `module X = { ... }` or a trait, which its definition describes.
    Nested,
}

impl ModuleOrigin {
    /// What the standard library's module `module` is, by its usual name.
    pub fn of_stdlib(module: &str) -> ModuleOrigin {
        if TEST_MODULES.contains(&module) {
            return ModuleOrigin::Tests;
        }
        match stdlib::path(module) {
            Some(path) => ModuleOrigin::BuiltIn {
                path: path.to_string(),
                module: module.to_string(),
            },
            None => ModuleOrigin::Core,
        }
    }

    /// One line for an editor, for a module written as `name`; `None` for
    /// a nested module, whose definition says what it is.
    pub fn describe(&self, name: &str) -> Option<String> {
        Some(match self {
            ModuleOrigin::Own { file } => format!("module of this package, `{file}`"),
            ModuleOrigin::Dependency {
                package,
                module: false,
            } => format!("dependency `{package}`"),
            ModuleOrigin::Dependency {
                package,
                module: true,
            } => format!("module of the dependency `{package}`"),
            ModuleOrigin::BuiltIn { path, module } if module == name => {
                format!("built-in module `{path}`")
            }
            ModuleOrigin::BuiltIn { path, module } => {
                format!("built-in module `{path}`, usually named `{module}`")
            }
            ModuleOrigin::Core => "core module".to_string(),
            ModuleOrigin::Tests => "built-in module, for test files only".to_string(),
            ModuleOrigin::Nested => return None,
        })
    }
}

/// A module name in a path, for an editor: `Http` in `Http.serve`, in
/// `open Http` and in `Http.Response.t`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModuleUse {
    /// The module's definition; `None` for the name of a dependency alone,
    /// which is a package of modules.
    pub def: Option<DefId>,
    pub origin: ModuleOrigin,
}

#[derive(Debug, Default)]
pub struct Resolution {
    pub defs: Vec<Def>,
    /// The definition each resolved name refers to, by the span of the
    /// name: values and constructors in expressions and patterns, types and
    /// type variables. Names left for module resolution are absent.
    pub uses: FastMap<Span, DefId>,
    /// What each module name that starts a path in the main file stands
    /// for, by the span of the name: the file modules and the names in
    /// scope that [`Resolution::uses`] leaves out, and the name of a
    /// dependency. Kept apart from `uses`, so that the uses of a value or
    /// a type are what they were; an editor reads it for hover and go to
    /// definition.
    pub module_uses: FastMap<Span, ModuleUse>,
    /// The definition each binding creates, by the span of the bound name.
    pub bindings: FastMap<Span, DefId>,
    /// The `/** */` comment of a definition, markers included (T111, D103).
    pub docs: HashMap<DefId, Span>,
    /// The members of each module, by the module's definition, and of
    /// each trait.
    pub modules: HashMap<DefId, Members>,
    /// Each trait declared in the program, by its definition (T98).
    pub traits: HashMap<DefId, TraitInfo>,
    /// Each `impl`, by the span of its trait (T99).
    pub impls: HashMap<Span, ImplInfo>,
    /// Each `derive` item, by the span of its trait (D329, T406).
    pub user_derives: HashMap<Span, DeriveDecl>,
    /// The `module` that each type, trait and module is declared in, or
    /// `None` at the top of its file: where an `impl` of it may go (§8,
    /// T99), and how a type in a nested module is named (T257).
    pub enclosing: HashMap<DefId, Option<DefId>>,
    /// The files loaded for the modules the program uses, each after the
    /// files it uses, so they can be checked in this order (D14).
    pub files: Vec<LoadedFile>,
    /// The name of each file by id; 0 is the file given to [`resolve`].
    pub file_names: Vec<String>,
    /// The package of each file, by file id. `0` is the program being
    /// built (T103).
    pub file_packages: Vec<u32>,
    /// The module name of each file by id, such as `Geometry`; empty for a
    /// file resolved alone and for the prelude.
    pub file_modules: Vec<String>,
    /// The files each file names a module of, and the files that name one
    /// of its own, by id: how near a type is to a file (D411).
    pub file_uses: HashMap<u32, BTreeSet<u32>>,
    pub file_used_by: HashMap<u32, BTreeSet<u32>>,
    /// The files of the stdlib (T33), by id.
    pub stdlib_files: HashSet<u32>,
    /// The parameters of stdlib functions that change the caller's
    /// variable, by index (D9).
    pub inout: FastMap<DefId, Vec<usize>>,
    /// The closure parameters of stdlib functions that keep the closure or
    /// run it on another task, by index (§5).
    pub closure_marks: HashMap<DefId, Vec<(usize, ClosureMark)>>,
    /// The same for closures passed by label: `@stores(onError)` (T74).
    pub label_marks: HashMap<DefId, Vec<(String, ClosureMark)>>,
    /// The parameters of stdlib functions typed as a type variable alone,
    /// by index and by label: what they are given is a value to them,
    /// which they may keep, as `Array.push` keeps its element and
    /// `Channel.send` hands its value to another task. A closure passed to
    /// one is kept.
    pub value_params: HashMap<DefId, (Vec<usize>, Vec<String>)>,
    /// The closure parameter of a stdlib function whose closure gives back
    /// the last value of its `mut` parameter, by index (D56).
    pub gives_back: HashMap<DefId, usize>,
    /// `Error.t`, once the program uses the `Error` module (D16).
    pub error_type: Option<DefId>,
    /// What each name in `@deriving(...)` stands for, by the span of its
    /// path (D151): a trait, or a module that may declare a derive. A name
    /// that is not found is absent, and was reported.
    pub derive_uses: FastMap<Span, DefId>,
    /// `Json` in `f.attrs.Json.key` in a derive block: the derive whose
    /// attributes are read, by the span of its name (T409).
    pub attr_derive_uses: FastMap<Span, DefId>,
    /// The derive that each attribute named after one, such as
    /// `@Json.key`, belongs to, by the span of the attribute (D151); also
    /// each short one, such as `@key`, that one derive of its type has
    /// (D177).
    pub attribute_uses: HashMap<Span, DefId>,
    /// The derive each attribute of the file being analyzed belongs to, by
    /// the span of its name: `Json` for `key` in `@key` (D177) and in
    /// `@Json.key` (T411). For an editor, as `module_uses` has the `Json`
    /// of `@Json.key`.
    pub short_attributes: HashMap<Span, DefId>,
    /// The functions `@deriving(Sql)` writes (T132): `toSql` and `fromSql`,
    /// with the span of their type's name and whether they write SQL
    /// (`toSql`) or read it (`fromSql`).
    pub sql_values: HashMap<DefId, (Span, bool)>,
    /// The `Sql` module, once a type derives `Sql`.
    pub sql_module: Option<DefId>,
    /// The names a derive of the reflection layer adds to the module of a
    /// type (D150 tier 3, T179): `users` and `userInsert` of
    /// `@deriving(Query.Table)`, which the checker gives their types.
    pub derived_names: HashMap<DefId, DerivedName>,
    /// The type variables first named in the annotations of a local
    /// `let`, which are that `let`'s own and generic with it (D220), each
    /// with where the (first) value of the `let` is.
    pub local_type_vars: HashMap<DefId, Span>,
    /// The test functions of `.test.hex` files, in order, for `hex test`
    /// (stdlib §7, T76): top-level functions named `test...`.
    pub tests: Vec<DefId>,
    /// The module a test file given as the main file tests (the editor
    /// opens `x.test.hex` as a root): its items are in scope there as
    /// they are for `hex test`, and the test file sees inside its `opaque`
    /// types (§9, D268).
    pub tested: Option<DefId>,
    /// Checked examples, `example...`, with the text of their `// Output:`
    /// comment (stdlib §7, T112). `None` when that comment is missing or
    /// not at the end; the diagnostic is already recorded.
    pub examples: Vec<Example>,
    /// The examples in doc comments that `hex test` runs (stdlib §7,
    /// D114): the function each was read as, and the name it runs under,
    /// which is its item's (`Array.length`). See [`crate::examples`].
    pub doc_examples: Vec<(DefId, String)>,
    /// The statements of those examples that are expressions, by span:
    /// each one that is a `bool` must be `true`.
    pub doc_lines: HashSet<Span>,
    /// Benchmarks, `bench...`, for `hex test -bench` (stdlib §7, T137).
    pub benches: Vec<DefId>,
    /// Fuzz targets, `fuzz...`, for `hex test -fuzz` (stdlib §7, T138).
    pub fuzzes: Vec<DefId>,
    /// Model checks, `verify...`: tests that return a `Formal.report` and
    /// fail when it has a problem (stdlib §7, D267 (c), FV7).
    pub verifies: Vec<DefId>,
    pub diagnostics: Vec<Diagnostic>,
    /// For completion (T114): the names in scope where the name at the
    /// probe offset of [`resolve_program_at`] is used, innermost first,
    /// once each.
    pub scope_at: Option<Vec<(String, DefId)>>,
    /// For completion: the module that the path at the probe offset goes
    /// through, as this file names it, which may not be the name its file
    /// has: a dependency, or a built-in module that `[modules]` renames.
    pub module_at: Option<DefId>,
    /// The constructors a bare constructor name could be, by the span of
    /// the name, when more than one is visible with the same rank (own
    /// definitions, else those of the last `open`): two types of one
    /// module, or of one opened module, may each have a `Center` (D331
    /// (2)). The checker picks one from the expected type, or reports the
    /// candidates; it writes its pick into [`Resolution::uses`].
    pub ctor_candidates: HashMap<Span, Vec<DefId>>,
    /// The bare constructor names that are not visible, by span, with the
    /// index of their "cannot find" or "defined later" error in
    /// [`Resolution::diagnostics`]: the checker takes back the error when
    /// the expected type has a constructor of that name (D331 (2) (i)).
    pub ctor_unresolved: HashMap<Span, usize>,
    /// The constructor names that more than one visible constructor has in
    /// each file, by file: a missing case of a `switch` names its type
    /// beside it (D331 (2)).
    pub shared_ctor_names: HashMap<u32, HashSet<String>>,
    /// The uses of a value that an `open` brought, by span, where the
    /// scope defines its own value of that name further down (or the use
    /// is inside that definition): the `open`'s path, and the span of the
    /// own name. An error at such a use names both (T449, WEB12).
    pub open_before_own: HashMap<Span, (OpenPath, Span)>,
    /// The bare constructors that are the scope's own where an `open` also
    /// brings constructors of the name, by span: those, and the path of
    /// the last such `open`. A type error at such a use names the `open`
    /// (T449, WEB7, D331 (2) (ii)).
    pub ctor_shadowed: HashMap<Span, (Vec<DefId>, OpenPath)>,
    /// For completion: the offset in the main file that
    /// [`resolve_program_at`] probes, where the checker notes the expected
    /// type ([`crate::check::Checked::expected_at`]).
    pub probe: Option<u32>,
}

/// A derive the compiler writes (reference §8, D151). Each is named by
/// what declares it, resolved like any other name: the trait `From` of the
/// prelude, or the module `Json`, `Sql` or `Flag` of the stdlib.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Derive {
    From,
    Sql,
    Flag,
    /// `@deriving(Http.Route)` (T172), written on the reflection layer
    /// (`crate::reflect`, D150).
    Route,
    /// `@deriving(Query.Table)` (T179), on the reflection layer too: the
    /// trait `Table` of `hex/query` (D151, D179).
    Table,
    /// `@deriving(Http.Contract)` (T425, D330): the trait `Contract` of
    /// `hex/http`, a record as the contract of routes.
    Contract,
    /// A derive written in Hex (D329, T406), by the trait it implements:
    /// the blocks of [`Resolution::user_derives`] for that trait.
    User(DefId),
}

/// A name a derive added to the module of a type ([`Resolution::derived_names`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DerivedName {
    /// The span of the name of the type it was added for.
    pub type_span: Span,
    pub derive: Derive,
    /// What it is for the derive: `"table"`, `"insert"`.
    pub role: &'static str,
    pub kind: NewKind,
}

/// Where an attribute of a derive goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Type,
    /// A constructor of a variant, as `@Http.Route.get("/") Home` (T172).
    Constructor,
    Field,
}

impl Derive {
    /// The names of the derives that come with Hex, as `@deriving(...)`
    /// writes them: those below, and `Json`, written in Hex (T413).
    pub const NAMES: [&'static str; 7] = [
        "From",
        "Json",
        "Sql",
        "Flag",
        "Http.Route",
        "Query.Table",
        "Http.Contract",
    ];

    /// The derive that was written `old` before D151 (`json`), by its name
    /// now.
    pub fn renamed(old: &str) -> Option<&'static str> {
        match old {
            "json" => Some("Json"),
            _ => (Derive::ALL.into_iter())
                .find(|d| d.old_name() == old)
                .map(Derive::name),
        }
    }

    /// The derive whose attributes were in the namespace `old` before
    /// D151 (`@json.key`), by its name now.
    pub fn renamed_namespace(old: &str) -> Option<&'static str> {
        match old {
            "json" => Some("Json"),
            _ => (Derive::ALL.into_iter())
                .find(|d| d.old_namespace() == old)
                .map(Derive::name),
        }
    }

    pub const ALL: [Derive; 6] = [
        Derive::From,
        Derive::Sql,
        Derive::Flag,
        Derive::Route,
        Derive::Table,
        Derive::Contract,
    ];

    /// The name it is declared with, and written with in `@deriving(...)`.
    pub fn name(self) -> &'static str {
        match self {
            Derive::From => "From",
            Derive::Sql => "Sql",
            Derive::Flag => "Flag",
            Derive::Route => "Http.Route",
            Derive::Table => "Query.Table",
            Derive::Contract => "Http.Contract",
            // Named by where it is declared and from where it is named:
            // `Resolution::derive_name`, never here.
            Derive::User(_) => "",
        }
    }

    /// Its spelling before D151: `@deriving(Json)`, `@Json.key`.
    pub fn old_name(self) -> &'static str {
        match self {
            Derive::From => "from",
            Derive::Sql => "sql",
            Derive::Flag => "flags",
            Derive::Route => "route",
            Derive::Table => "table",
            // Came after D151: no older spelling.
            Derive::Contract => "",
            Derive::User(_) => "",
        }
    }

    /// The namespace its attributes had before D151: `@Flag.name`.
    pub fn old_namespace(self) -> &'static str {
        match self {
            Derive::Flag => "flag",
            other => other.old_name(),
        }
    }

    /// Its attributes, each with where it goes and, for a derive on the
    /// reflection layer, its arguments (D150 point 5: a schema per
    /// derive). The older derives check their arguments themselves.
    pub fn attributes(self) -> &'static [AttrSchema] {
        match self {
            Derive::From => &[],
            Derive::Sql => SQL_ATTRIBUTES,
            Derive::Flag => FLAG_ATTRIBUTES,
            Derive::Route => crate::reflect::route::ATTRIBUTES,
            Derive::Table => crate::query::table::ATTRIBUTES,
            Derive::Contract => crate::reflect::contract::ATTRIBUTES,
            // Its attributes are functions of its block (T409).
            Derive::User(_) => &[],
        }
    }

    /// Whether it has an attribute named `name`, wherever it goes.
    pub fn has_attribute(self, name: &str) -> bool {
        self.attributes().iter().any(|schema| schema.name == name)
    }
}

const fn on(name: &'static str, place: Place) -> AttrSchema {
    AttrSchema::unchecked(name, place)
}

const SQL_ATTRIBUTES: &[AttrSchema] = &[on("case", Place::Type), on("column", Place::Field)];
const FLAG_ATTRIBUTES: &[AttrSchema] = &[
    on("name", Place::Field),
    on("short", Place::Field),
    on("help", Place::Field),
    on("rest", Place::Field),
];

// No derive has an attribute named like a decorator of the language, so
// `@noShow` on a type with derives is always the language's (D177).
const _: () = {
    use crate::reflect::language_name_in;
    assert!(language_name_in(SQL_ATTRIBUTES).is_none());
    assert!(language_name_in(FLAG_ATTRIBUTES).is_none());
    assert!(language_name_in(crate::reflect::route::ATTRIBUTES).is_none());
    assert!(language_name_in(crate::query::table::ATTRIBUTES).is_none());
    assert!(language_name_in(crate::reflect::contract::ATTRIBUTES).is_none());
};

impl Resolution {
    /// The file whose text is at `at`; 0 is the main file.
    pub fn file_at(&self, at: Span) -> u32 {
        (self.files.iter())
            .find(|loaded| loaded.file.contains(at.start))
            .map_or(0, |loaded| loaded.id)
    }

    /// The file that what is defined at `at` is of, as in [`Def::file`]: for
    /// a test file read with its module, the module's.
    pub fn home_at(&self, at: Span) -> u32 {
        let id = self.file_at(at);
        let Some(test) =
            (self.files.iter()).find(|f| f.id == id && crate::loader::is_test_file(f.file.name()))
        else {
            return id;
        };
        (self.files.iter())
            .find(|f| f.def == test.def && f.id != id)
            .map_or(id, |module| module.id)
    }

    /// The derive that `id` declares: the stdlib's own trait `From` and
    /// modules `Json`, `Sql` and `Flag`, and the traits `Http.Route` (T172)
    /// and `Query.Table` (T179), whatever name a program gives them
    /// (`[modules]` in `hex.toml`). A module of the program with one of
    /// those names declares none.
    pub fn derive_of(&self, id: DefId) -> Option<Derive> {
        let def = self.def(id);
        let stdlib = def.file == PRELUDE_FILE || self.stdlib_files.contains(&def.file);
        if !stdlib {
            return self.user_derive_of(id);
        }
        match (def.kind, def.name.as_str()) {
            (DefKind::Trait, "From") => Some(Derive::From),
            (DefKind::Module, "Sql") if def.span.is_none() => Some(Derive::Sql),
            (DefKind::Module, "Flag") if def.span.is_none() => Some(Derive::Flag),
            (DefKind::Trait, "Route")
                if self.file_modules.get(def.file as usize).map(String::as_str) == Some("Http") =>
            {
                Some(Derive::Route)
            }
            (DefKind::Trait, "Table")
                if self.file_modules.get(def.file as usize).map(String::as_str)
                    == Some("Query") =>
            {
                Some(Derive::Table)
            }
            (DefKind::Module, "Contract")
                if self.file_modules.get(def.file as usize).map(String::as_str) == Some("Http") =>
            {
                Some(Derive::Contract)
            }
            _ => self.user_derive_of(id),
        }
    }

    /// Whether `t` is `Json.Codec`, whose derive is `@deriving(Json)`
    /// (T413).
    pub fn is_json_codec(&self, t: DefId) -> bool {
        let def = self.def(t);
        def.kind == DefKind::Trait
            && def.name == "Codec"
            && self.stdlib_files.contains(&def.file)
            && self.file_modules.get(def.file as usize).map(String::as_str) == Some("Json")
    }

    /// How a message names the trait `t`: `Json.Codec` for the trait of
    /// `@deriving(Json)`, whose bare name says little (T413), and its name
    /// otherwise.
    pub fn trait_label(&self, t: DefId) -> String {
        if self.is_json_codec(t) {
            "Json.Codec".to_string()
        } else {
            self.def(t).name.clone()
        }
    }

    /// How `@deriving(...)` names the derive of the trait `t`: `Json` for
    /// `Json.Codec`, and the trait's name otherwise.
    pub fn deriving_label(&self, t: DefId) -> String {
        if self.is_json_codec(t) {
            "Json".to_string()
        } else {
            self.def(t).name.clone()
        }
    }

    /// The derive written in Hex that `id` names (D329): a trait with a
    /// `derive`, or a module that declares the derives of exactly one
    /// trait.
    pub fn user_derive_of(&self, id: DefId) -> Option<Derive> {
        let def = self.def(id);
        match def.kind {
            DefKind::Trait => (self.user_derives.values())
                .any(|d| d.trait_def == Some(id))
                .then_some(Derive::User(id)),
            DefKind::Module => {
                let mut traits: Vec<DefId> = (self.user_derives.values())
                    .filter(|d| match def.span {
                        // The module of a file: its top-level derives.
                        None => d.file == def.file && d.module.is_none(),
                        Some(_) => d.module == Some(id),
                    })
                    .filter_map(|d| d.trait_def)
                    .collect();
                traits.sort();
                traits.dedup();
                match traits[..] {
                    [one] => Some(Derive::User(one)),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// The derive written in Hex of `trait_def` as `@deriving(...)` in
    /// `file` names it, for messages (§8 "Naming it", D329). The rule:
    ///
    /// - When the module that declares the derive declares the derives of
    ///   no other trait, the module names it (see
    ///   [`Resolution::user_derive_of`]): `Symmetry` for `Symmetry.Rename`,
    ///   `Codec` for a derive of `codec.hex`, `Slugify.Encode` for the
    ///   module `Encode` of the package `Slugify`. A module is named by its
    ///   path from `file`, as [`Resolution::type_path`] writes it: its file
    ///   module, unless that is `file`, and the modules around it.
    /// - Otherwise, and for a derive at the top of `file` itself, which has
    ///   no module name there, the trait names it, by its path from `file`
    ///   in the same way: `Encode`, `Two.A`, `Codec.Encode.Encode`.
    pub fn derive_name(&self, trait_def: DefId, file: u32) -> String {
        let Some(block) = self.derive_blocks(trait_def).into_iter().next() else {
            return self.type_path(trait_def, file);
        };
        let (home_file, home_module) = (block.file, block.module);
        let alone = (self.user_derives.values())
            .filter(|d| d.file == home_file && d.module == home_module)
            .filter_map(|d| d.trait_def)
            .all(|t| t == trait_def);
        if alone {
            match home_module {
                Some(module) => return self.type_path(module, file),
                None if home_file != file => {
                    let module = self.file_modules.get(home_file as usize);
                    if let Some(module) = module.filter(|m| !m.is_empty()) {
                        return module.clone();
                    }
                }
                None => {}
            }
        }
        self.type_path(trait_def, file)
    }

    /// The blocks of the derive of `trait_def`, the record one first.
    pub fn derive_blocks(&self, trait_def: DefId) -> Vec<&DeriveDecl> {
        let mut blocks: Vec<&DeriveDecl> = (self.user_derives.values())
            .filter(|d| d.trait_def == Some(trait_def))
            .collect();
        blocks.sort_by_key(|d| (d.shape == DeriveShape::Variant, d.span.start));
        blocks
    }

    /// The derives `@deriving(...)` lists in `decorators`, with the span of
    /// each name, in order; names that are not derives are left out.
    pub fn derives(&self, decorators: &[Decorator]) -> Vec<(DefId, Derive, Span)> {
        let mut out = Vec::new();
        for path in deriving_paths(decorators) {
            let Some(&id) = self.derive_uses.get(&path.span) else {
                continue;
            };
            if let Some(derive) = self.derive_of(id) {
                out.push((id, derive, path.span));
            }
        }
        out
    }

    /// The derives among `derives` (as [`Resolution::derives`] gives them)
    /// that have an attribute named `name`, each once: those a short
    /// attribute such as `@key` may belong to (D177). One is its owner;
    /// more is ambiguous, and the checker says so.
    pub fn short_owners(
        &self,
        derives: &[(DefId, Derive, Span)],
        name: &str,
    ) -> Vec<(DefId, Derive, Span)> {
        let mut out: Vec<(DefId, Derive, Span)> = Vec::new();
        for &(id, derive, span) in derives {
            if self.derive_has_attribute(derive, name) && !out.iter().any(|(_, d, _)| *d == derive)
            {
                out.push((id, derive, span));
            }
        }
        out
    }

    /// Whether `derive` has an attribute named `name`: in its schema, or
    /// among the attributes of its blocks for a derive written in Hex.
    pub fn derive_has_attribute(&self, derive: Derive, name: &str) -> bool {
        match derive {
            Derive::User(trait_def) => (self.derive_blocks(trait_def).iter())
                .any(|b| b.attributes.iter().any(|a| a.name == name)),
            _ => derive.has_attribute(name),
        }
    }

    /// The attributes named `name` of the derive written in Hex for
    /// `trait_def`, one per block that has it.
    pub fn user_attributes(&self, trait_def: DefId, name: &str) -> Vec<(DeriveShape, DeriveAttr)> {
        (self.derive_blocks(trait_def).into_iter())
            .flat_map(|b| {
                (b.attributes.iter())
                    .filter(|a| a.name == name)
                    .map(|a| (b.shape, a.clone()))
            })
            .collect()
    }

    /// The derive and the name of the attribute `decorator`, as in
    /// `(Json, "key")` for `@Json.key`, or for `@key` on a type that
    /// derives `Json` (D177), when it is one of a derive.
    pub fn attribute<'d>(&self, decorator: &'d Decorator) -> Option<(Derive, &'d str)> {
        let id = self.attribute_uses.get(&decorator.span)?;
        Some((self.derive_of(*id)?, decorator.name.last().text.as_str()))
    }

    /// How a type is named from code in `file`: `t` in its own module,
    /// `Store.t` from another file, and `Http.Route.t` for one in a nested
    /// module, with every module it is in: `Html.Css.Selector.t` (T257).
    pub fn type_path(&self, id: DefId, file: u32) -> String {
        let def = self.def(id);
        let mut nested: Vec<&str> = Vec::new();
        let mut at = self.enclosing.get(&id).copied().flatten();
        while let Some(module) = at {
            nested.push(&self.def(module).name);
            at = self.enclosing.get(&module).copied().flatten();
        }
        let module = self
            .file_modules
            .get(def.file as usize)
            .filter(|m| def.file != file && !m.is_empty());
        let mut parts: Vec<&str> = Vec::new();
        if let Some(module) = module {
            parts.push(module);
        }
        parts.extend(nested.into_iter().rev());
        parts.push(&def.name);
        parts.join(".")
    }

    /// The module of `file` as its own package names it: `Pool` for the
    /// `Postgres.Pool` of a dependency, and `Turso` for the main module of
    /// `turso`, whatever `as` calls it. Empty for the main file.
    pub fn own_module(&self, file: u32) -> &str {
        let loaded = self.files.iter().find(|loaded| loaded.id == file);
        (loaded.and_then(|loaded| loaded.path.last()))
            .or_else(|| self.file_modules.get(file as usize))
            .map_or("", |module| module.rsplit('.').next().unwrap_or_default())
    }

    /// Whether `file` sees inside the `opaque` types declared in `other`: it
    /// is that file, or the test file of its module, which sees its private
    /// items (§9, stdlib §7, D268). What an `opaque` type of a native crate
    /// is made of is in Rust, so nobody sees inside one.
    pub fn sees_inside(&self, file: u32, other: u32) -> bool {
        if other == file {
            return true;
        }
        if self.native_crate(other).is_some() {
            return false;
        }
        let tests = (self.file_names.get(file as usize))
            .is_some_and(|name| crate::loader::is_test_file(name));
        let module = |id: u32| self.files.iter().find(|f| f.id == id).map(|f| f.def);
        // A test file that is the main file (the editor's) has no entry in
        // `files`: `tested` is the module it tests.
        let own = |id: u32| match id == 0 {
            true => self.tested,
            false => module(id),
        };
        tests && own(file).is_some_and(|tested| own(other) == Some(tested))
    }

    /// The native crate whose functions `file` names, as it is in their
    /// symbols, when it is the bindings to one.
    pub fn native_crate(&self, file: u32) -> Option<&str> {
        let loaded = self.files.iter().find(|loaded| loaded.id == file)?;
        loaded.native.as_deref()
    }

    /// Whether a file of the program other than `file` is the module `own`
    /// of its package too, as two packages may each have a `Kinds`.
    pub fn has_other_module(&self, own: &str, file: u32) -> bool {
        !own.is_empty()
            && (0..self.file_modules.len() as u32)
                .any(|other| other != file && self.own_module(other) == own)
    }

    pub fn def(&self, id: DefId) -> &Def {
        &self.defs[id.0 as usize]
    }
}

/// What a stdlib function does with a closure it is given (§5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClosureMark {
    /// Keeps it, and may call it after the call returns: `@stores(i)`.
    Stores,
    /// Runs it on another task: `@onTask(i)`.
    OnTask,
    /// Runs it before the call returns, on the same task, though its body
    /// looks as if it did not: `@runsHere(i)`, for a function that runs the
    /// closure through `Task.isolate` and lets its panic go on.
    Here,
}

/// A file read for a module.
#[derive(Debug)]
pub struct LoadedFile {
    /// The file id, as in [`Def::file`].
    pub id: u32,
    /// The module path: `["Http"]`, or `["Postgres", "Pool"]` for a
    /// module of a dependency.
    pub path: Vec<String>,
    pub file: SourceFile,
    pub module: SourceModule,
    /// The module's definition.
    pub def: DefId,
    /// The native crate, as it is in symbols, when this is the bindings that
    /// `hex build` wrote for one ([`crate::loader::Loader::is_native`]).
    pub native: Option<String>,
}

/// The items of a module, in order; a later item with the same name hides
/// an earlier one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Members {
    pub values: Vec<(String, DefId)>,
    pub types: Vec<(String, DefId)>,
    pub constructors: Vec<(String, DefId)>,
    pub modules: Vec<(String, DefId)>,
}

impl Members {
    pub(crate) fn get(&self, ns: Ns, name: &str) -> Option<DefId> {
        let names = match ns {
            Ns::Value => &self.values,
            Ns::Type => &self.types,
            Ns::Constructor => &self.constructors,
            Ns::Module => &self.modules,
        };
        names
            .iter()
            .rev()
            .find(|(n, _)| n == name)
            .map(|(_, id)| *id)
    }
}

/// Resolves one file on its own: every module it names must be nested in
/// it or in the stdlib.
pub fn resolve(module: &SourceModule) -> Resolution {
    let mut loader = NoFiles;
    // Stdlib files start after the last item of this one.
    let end = module.items.iter().map(|i| i.span.end).max().unwrap_or(0);
    let mut resolver = Resolver::new(&mut loader, "this file".to_string(), end + 1);
    resolver.res.file_modules.push(String::new());
    resolver.prelude();
    resolver.items(&module.items, true);
    resolver.done()
}

/// Resolves the program whose main file is `root`, loading the files of
/// the modules it uses through `loader`, which looks in the package of
/// `root`.
pub fn resolve_program(
    root: &SourceFile,
    module: &SourceModule,
    loader: &mut dyn Loader,
) -> Resolution {
    resolve_program_at(root, module, loader, None, &[])
}

/// [`resolve_program`], recording the names in scope at `probe`, an
/// offset in `root` on a name ([`Resolution::scope_at`], T114).
pub fn resolve_program_at(
    root: &SourceFile,
    module: &SourceModule,
    loader: &mut dyn Loader,
    probe: Option<u32>,
    preload: &[Vec<String>],
) -> Resolution {
    let base = root.full_span().end + 1;
    let mut resolver = Resolver::new(loader, root.name().to_string(), base);
    resolver.probe = probe;
    resolver.res.probe = probe;
    let name = module_name(root.name());
    // `lib/core/Bytes.hex` and the other embedded sources are the standard
    // library, including when an editor opens them. `lib/core/prelude.hex`
    // is the prelude itself: its module path stays empty so its traits
    // stay the built-in ones.
    let editing_prelude = stdlib::is_prelude_source(root.name());
    let editing_stdlib = editing_prelude || stdlib::is_source(root.name());
    resolver.root_is_prelude = editing_prelude;
    resolver.root_is_test = crate::loader::is_test_file(root.name());
    if editing_prelude {
        resolver.res.file_modules.push(String::new());
    } else {
        resolver.res.file_modules.push(name.clone());
    }
    if editing_stdlib {
        resolver.res.stdlib_files.insert(0);
        resolver.res.file_packages[0] = STDLIB_PACKAGE;
    }
    // The main file is a module too, so a file it uses cannot use it back.
    // The prelude has no such module name. Known before the prelude is
    // read, so that a stdlib file open in an editor (`Map.hex`) is not
    // read a second time for the modules the prelude names.
    if !editing_prelude {
        let root_def = resolver.new_def(&name, DefKind::Module, None);
        resolver
            .file_state
            .insert(vec![name.clone()], FileState::Loading(root_def));
        resolver.stack.push((vec![name], None));
    }
    resolver.prelude();
    for path in preload {
        resolver.file_module(path, Span::empty(0));
    }
    // The prelude open in an editor names modules as the embedded one does.
    resolver.loading_prelude = editing_prelude;
    if resolver.root_is_test {
        resolver.tested_module(root);
    }
    resolver.items(&module.items, true);
    resolver.loading_prelude = false;
    resolver.done()
}

/// Resolves every module in `modules` without its tests, and every module
/// that ships with the compiler, for `hex doc`. A module's own
/// dependencies are loaded when its items name them. A built-in or core
/// module whose name a module of the package has is read apart from that
/// one, so both are in [`Resolution::files`] with the same path.
pub fn resolve_modules(
    root: &SourceFile,
    loader: &mut dyn Loader,
    modules: &[Vec<String>],
) -> Resolution {
    let base = root.full_span().end + 1;
    let mut resolver = Resolver::new(loader, root.name().to_string(), base);
    resolver.res.file_modules.push(String::new());
    resolver.prelude();
    let at = Span::empty(0);
    for module in modules {
        resolver.file_module(module, at);
    }
    for module in stdlib::names() {
        resolver.stdlib_module(module, at);
    }
    resolver.done()
}

/// Resolves the modules at `modules` for `hex test`, each with its tests
/// (its `.test.hex` file), which see its private items, and with the
/// examples in its doc comments, which do not (D114). `root` is an empty
/// file that stands for the test program itself.
pub fn resolve_tests(
    root: &SourceFile,
    loader: &mut dyn Loader,
    modules: &[Vec<String>],
) -> Resolution {
    resolve_tests_with(root, loader, modules, &[])
}

/// [`resolve_tests`], with the examples in the doc comments of the
/// standard library's modules `library` too: what keeps the library's own
/// documentation true. A package's `hex test` never asks for them.
pub fn resolve_tests_with(
    root: &SourceFile,
    loader: &mut dyn Loader,
    modules: &[Vec<String>],
    library: &[String],
) -> Resolution {
    let base = root.full_span().end + 1;
    let mut resolver = Resolver::new(loader, root.name().to_string(), base);
    resolver.res.file_modules.push(String::new());
    resolver.prelude();
    resolver.tests = true;
    resolver.library = library.to_vec();
    let at = Span::empty(0);
    // The runner needs `Test`, and tests without an annotation return
    // `Error.t` (D42): the compiler's own, whatever the package names so.
    for module in ["Test", "Error"] {
        resolver.stdlib_module(module, at);
    }
    for module in modules {
        resolver.file_module(module, at);
    }
    for module in library {
        resolver.stdlib_module(module, at);
    }
    // The examples are read last, when no file is half read: each may
    // name any module, one that uses the module it documents too. Reading
    // one may load a module that has examples of its own.
    let mut next = 0;
    while let Some(&index) = resolver.with_examples.get(next) {
        resolver.load_examples(index);
        next += 1;
    }
    // Fuzz targets are registered through `Fuzz`, and read their inputs
    // with `Json` (T138).
    if !resolver.res.fuzzes.is_empty() {
        for module in ["Fuzz", "Json"] {
            resolver.stdlib_module(module, at);
        }
    }
    // A model check is registered through `Formal` (D267 (c)).
    if !resolver.res.verifies.is_empty() {
        resolver.stdlib_module("Formal", at);
    }
    // A test opens a database through the package's drivers, as the
    // program does.
    resolver.done()
}

/// Whether `name` names a test: `test`, then nothing or an uppercase
/// letter, a digit or `_`, as in `testSplit`.
pub fn is_test_name(name: &str) -> bool {
    prefixed(name, "test")
}

/// The usual name of the module at `path`: its last part.
fn loaded_module_name(path: &[String]) -> &str {
    path.last().map_or("", String::as_str)
}

/// Whether `name` names a checked example: `example`, then nothing or an
/// uppercase letter, a digit or `_`, as in `exampleSplit` (stdlib §7, T112).
pub fn is_example_name(name: &str) -> bool {
    prefixed(name, "example")
}

/// Whether `name` names a benchmark: `bench`, then nothing or an uppercase
/// letter, a digit or `_`, as in `benchSplit` (stdlib §7, T137).
pub fn is_bench_name(name: &str) -> bool {
    prefixed(name, "bench")
}

/// Whether `name` names a fuzz target: `fuzz`, then nothing or an
/// uppercase letter, a digit or `_`, as in `fuzzSplitJoin` (T138).
pub fn is_fuzz_name(name: &str) -> bool {
    prefixed(name, "fuzz")
}

/// Whether `name` names a model check: `verify`, then nothing or an
/// uppercase letter, a digit or `_`, as in `verifyDoorRules` (stdlib §7,
/// D267 (c)).
pub fn is_verify_name(name: &str) -> bool {
    prefixed(name, "verify")
}

fn prefixed(name: &str, prefix: &str) -> bool {
    name.strip_prefix(prefix)
        .is_some_and(|rest| rest.chars().next().is_none_or(|c| !c.is_ascii_lowercase()))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Ns {
    Value,
    Type,
    Constructor,
    Module,
}

impl Ns {
    fn word(self) -> &'static str {
        match self {
            Ns::Value => "value",
            Ns::Type => "type",
            Ns::Constructor => "constructor",
            Ns::Module => "module",
        }
    }
}

/// What a module name is in the package being resolved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FileState {
    /// Being resolved: a use now closes a cycle.
    Loading(DefId),
    Done(DefId),
    /// A package of modules: a dependency, such as `Postgres` for
    /// `Postgres.Pool`.
    Dir,
    Missing,
}

/// The path of an `open`, as written: `Html.Css.Selector`.
#[derive(Clone, Debug)]
pub struct OpenPath {
    pub span: Span,
    pub text: String,
}

/// A name defined further down a file or block, for "defined later" errors.
struct Later {
    ns: Ns,
    name: String,
    /// The bound name.
    span: Span,
    /// The whole `let` or `type`, to tell a use inside its own definition.
    item: Span,
    /// Whether the `let` binds a function, which `let rec` would let call
    /// itself.
    function: bool,
    /// The `else` block of a `let ... else`, where the names are not bound.
    else_block: Option<Span>,
}

#[derive(Default)]
struct Scope {
    values: Vec<(String, DefId)>,
    types: Vec<(String, DefId)>,
    constructors: Vec<(String, DefId)>,
    modules: Vec<(String, DefId)>,
    later: Vec<Later>,
    /// The names brought in by `open`, which are not members of the module
    /// this scope belongs to, by their place in the list of their namespace,
    /// each with the number of its `open` in the scope: a later `open` wins
    /// over an earlier one (D331 (2) (ii)). By place and not by definition:
    /// `include` may bring the same one, which is a member then.
    opened_names: HashMap<(Ns, usize), u32>,
    /// How many `open`s this scope has seen.
    opens: u32,
    /// The path of each `open` here, in order: that of number `n` is at
    /// `n - 1`.
    open_paths: Vec<OpenPath>,
    /// An `open` of a stdlib module here brings in names that are not known
    /// until T33.
    opened: bool,
}

impl Scope {
    fn names(&mut self, ns: Ns) -> &mut Vec<(String, DefId)> {
        match ns {
            Ns::Value => &mut self.values,
            Ns::Type => &mut self.types,
            Ns::Constructor => &mut self.constructors,
            Ns::Module => &mut self.modules,
        }
    }

    fn get(&self, ns: Ns) -> &Vec<(String, DefId)> {
        match ns {
            Ns::Value => &self.values,
            Ns::Type => &self.types,
            Ns::Constructor => &self.constructors,
            Ns::Module => &self.modules,
        }
    }

    /// The definitions of `name`, in order, each with the number of the
    /// `open` that brought it, if one did.
    fn all<'s>(
        &'s self,
        ns: Ns,
        name: &'s str,
    ) -> impl DoubleEndedIterator<Item = (DefId, Option<u32>)> + 's {
        (self.get(ns).iter().enumerate())
            .filter(move |(_, (n, _))| n == name)
            .map(move |(at, (_, id))| (*id, self.opened_names.get(&(ns, at)).copied()))
    }

    /// The first definition of `name` that is of this module: written here
    /// or included, not one that `open` brought.
    fn own(&self, ns: Ns, name: &str) -> Option<DefId> {
        self.all(ns, name)
            .find(|(_, opened)| opened.is_none())
            .map(|(id, _)| id)
    }

    /// The names defined or included here, without those `open` brought.
    fn members(&self) -> Members {
        let own = |ns: Ns| {
            (self.get(ns).iter().enumerate())
                .filter(|(at, _)| !self.opened_names.contains_key(&(ns, *at)))
                .map(|(_, name)| name.clone())
                .collect()
        };
        Members {
            values: own(Ns::Value),
            types: own(Ns::Type),
            constructors: own(Ns::Constructor),
            modules: own(Ns::Module),
        }
    }
}

/// Where `'a` comes from.
enum TypeVars {
    /// In a type declaration: only its parameters exist.
    Declared(Vec<(String, DefId)>),
    /// In annotations of a top-level item: a new name introduces a variable
    /// for the whole item (D5).
    Implicit(Vec<(String, DefId)>),
}

/// The names bound by one pattern, or by all parameters of a function.
#[derive(Default)]
struct Binder {
    names: Vec<(String, DefId, Span)>,
    /// Where a later alternative of an or-pattern binds one of them again.
    later: Vec<(Span, DefId)>,
}

struct Resolver<'a> {
    res: Resolution,
    scopes: Vec<Scope>,
    type_vars: TypeVars,
    loader: &'a mut dyn Loader,
    /// The file being resolved.
    file: u32,
    /// The visibility of the item being resolved, for its definitions.
    visibility: Visibility,
    /// What each module path in the root directory turned out to be.
    file_state: HashMap<Vec<String>, FileState>,
    /// The files being resolved, outermost first, with where each was
    /// named.
    stack: Vec<(Vec<String>, Option<Span>)>,
    /// Where the next loaded file starts, so spans never collide.
    next_base: u32,
    /// The constructors of `opaque` types.
    opaque_constructors: HashSet<DefId>,
    /// Set while resolving the type of a type spread (D28).
    spreading: bool,
    /// Whether each module's tests are read with it, for `hex test`.
    tests: bool,
    /// The test file being resolved and its module: in it, `Api.routes`
    /// names the module's own `routes` (T77).
    test_file: Option<(Span, Vec<String>)>,
    /// Every test file read with its module, as its whole span and its
    /// file id: its `pub` items are for test files alone (D267 (ad)).
    test_files: Vec<(Span, u32)>,
    /// The modules of the standard library whose examples run too, as
    /// those of the package's own modules do (D114).
    library: Vec<String>,
    /// The files in [`Resolution::files`] whose doc comments have
    /// examples to read, once every module asked for is loaded.
    with_examples: Vec<usize>,
    /// The examples of the standard library's modules for test files
    /// (`PageTest`), which name those modules as a test file does (T424).
    test_examples: Vec<u32>,
    /// Where `self` may name a type: in a trait, the trait's `self`; in an
    /// `impl`, the type it is for (T99).
    self_type: SelfType,
    /// Inside a derive block, where `self.name` reads the name of the type
    /// that asks for the derive (T408).
    in_derive: bool,
    /// The `module` items being resolved, innermost last.
    module_stack: Vec<DefId>,
    /// The offset in the main file whose scope completion asks for.
    probe: Option<u32>,
    /// The file being resolved is `lib/core/prelude.hex` itself, so its
    /// items are the prelude and the embedded copy is not read again.
    root_is_prelude: bool,
    /// Whether the root file is a test file, `x.test.hex`: an editor has
    /// it open, and it may name `Test`, `Bench` and `Fuzz`.
    root_is_test: bool,
    /// The items of the module a root test file tests, for the first
    /// `items` call to put in scope.
    preset: Option<Members>,
    /// The prelude file is being read: a module it names sees the prelude
    /// items above that name.
    loading_prelude: bool,
    /// A stdlib module is being read for the stdlib while the program has
    /// a module of the same name (`net.hex` and `Net`): it is kept apart.
    std_copy: bool,
    /// For each list of items being resolved, the types the attributes of
    /// its derives name (`@Query.Table.references(team)`), resolved after
    /// the last item, so a table may name one declared below it in the
    /// same file (D186).
    deferred_types: Vec<Vec<Path>>,
    /// `Json` of `f.attrs.Json.key` in the derive block being read, named
    /// once the list of items around the block is read, so the derive may
    /// be declared below (T409).
    deferred_derives: Vec<Name>,
    /// Those names, for each list of items being read.
    later_derives: Vec<Vec<Name>>,
    /// The decorators whose labeled arguments were read as those of an
    /// attribute of a derive written in Hex (T458); any other decorator
    /// with one is an error.
    labeled_ok: HashSet<Span>,
    /// The short attributes that no derive had when their type was read:
    /// the block that has them may be declared below it, or in a file read
    /// later ([`Resolver::done`]).
    late_attributes: Vec<LateAttribute>,
}

/// A short attribute, as `@key`, whose derive is not known yet.
struct LateAttribute {
    /// The names in `@deriving(...)` of its type, and what each names.
    derives: Vec<(DefId, Span)>,
    name: Name,
    /// The whole attribute.
    span: Span,
    /// Whether it is in the file being analyzed.
    root: bool,
}

/// What `self` names in a type.
#[derive(Clone, Copy)]
enum SelfType {
    Nothing,
    /// The trait's `self` variable.
    Trait(DefId),
    /// What the `impl` names `self`, which the checker makes its type.
    Impl(DefId),
}

/// Built-in names (D21.6 for `panic`). The error types of the built-in
/// modules are in their modules (`Fs.fsError`, `Http.httpError`); the
/// prelude's own items are in `lib/core/prelude.hex`.
const PRELUDE_TYPES: &[&str] = &[
    "int",
    "i8",
    "i16",
    "i32",
    "i64",
    "i128",
    "u8",
    "u16",
    "u32",
    "u64",
    "u128",
    "float",
    "f32",
    "bool",
    "char",
    "string",
    "bytes",
    "unit",
    "array",
    "option",
    "result",
    "processError",
    "timeError",
    "netError",
    "tlsError",
    "urlError",
];
const PRELUDE_CONSTRUCTORS: &[&str] = &["Some", "None", "Ok", "Error"];
const PRELUDE_VALUES: &[&str] = &["panic"];

impl<'a> Resolver<'a> {
    fn new(loader: &'a mut dyn Loader, file_name: String, next_base: u32) -> Resolver<'a> {
        let res = Resolution {
            file_names: vec![file_name],
            file_packages: vec![0],
            ..Resolution::default()
        };
        Resolver {
            labeled_ok: HashSet::new(),
            late_attributes: Vec::new(),
            res,
            scopes: Vec::new(),
            type_vars: TypeVars::Implicit(Vec::new()),
            loader,
            file: 0,
            visibility: Visibility::Private,
            file_state: HashMap::new(),
            stack: Vec::new(),
            next_base,
            opaque_constructors: HashSet::new(),
            spreading: false,
            tests: false,
            test_file: None,
            test_files: Vec::new(),
            library: Vec::new(),
            with_examples: Vec::new(),
            test_examples: Vec::new(),
            self_type: SelfType::Nothing,
            in_derive: false,
            module_stack: Vec::new(),
            probe: None,
            root_is_prelude: false,
            root_is_test: false,
            preset: None,
            loading_prelude: false,
            std_copy: false,
            deferred_types: Vec::new(),
            deferred_derives: Vec::new(),
            later_derives: Vec::new(),
        }
    }

    fn prelude(&mut self) {
        let file = std::mem::replace(&mut self.file, PRELUDE_FILE);
        self.visibility = Visibility::Public;
        self.scopes.push(Scope::default());
        for (names, ns, kind) in [
            (PRELUDE_TYPES, Ns::Type, DefKind::Type),
            (PRELUDE_CONSTRUCTORS, Ns::Constructor, DefKind::Constructor),
            (
                PRELUDE_VALUES,
                Ns::Value,
                DefKind::Value {
                    mutable: false,
                    top_level: true,
                },
            ),
        ] {
            for name in names {
                let id = self.new_def(name, kind, None);
                self.scope().names(ns).push((name.to_string(), id));
            }
        }
        self.file = file;
        self.visibility = Visibility::Private;
        // The open file is the prelude, so its own items are checked
        // instead of this embedded copy.
        if self.root_is_prelude {
            return;
        }
        // The stdlib's prelude file: its items join the prelude scope.
        let (file_name, text) = stdlib::PRELUDE;
        self.loading_prelude = true;
        let first = self.res.files.len();
        let def = self.load(&[], None, file_name.to_string(), text.to_string(), true);
        self.loading_prelude = false;
        // The prelude is checked before the modules it names, which use it.
        if let Some(prelude) = self.res.files.pop() {
            self.res.files.insert(first, prelude);
        }
        let members = self.res.modules[&def].clone();
        let scope = &mut self.scopes[0];
        scope.values.extend(members.values);
        scope.types.extend(members.types);
        scope.constructors.extend(members.constructors);
        // The built-in traits (D77).
        scope.modules.extend(members.modules);
    }

    fn scope(&mut self) -> &mut Scope {
        self.scopes
            .last_mut()
            .expect("the prelude scope is never popped")
    }

    fn new_def(&mut self, name: &str, kind: DefKind, span: Option<Span>) -> DefId {
        let id = DefId(self.res.defs.len() as u32);
        self.res.defs.push(Def {
            name: name.to_string(),
            kind,
            span,
            file: self.file,
            visibility: self.visibility,
        });
        if let Some(span) = span {
            self.res.bindings.insert(span, id);
        }
        if matches!(kind, DefKind::Type | DefKind::Trait | DefKind::Module) {
            let module = self.module_stack.last().copied();
            self.res.enclosing.insert(id, module);
        }
        id
    }

    /// Defines `name` in the innermost scope, shadowing earlier ones.
    fn define(&mut self, ns: Ns, name: &Name, kind: DefKind) -> DefId {
        let id = self.new_def(&name.text, kind, Some(name.span));
        self.scope().names(ns).push((name.text.clone(), id));
        id
    }

    /// Defines a type, which unlike a value cannot be defined twice in one
    /// scope (D27): a later definition would hide the earlier one from code
    /// that still uses it. Constructors are unique per type instead (D331
    /// (2)), which [`Resolver::type_item`] checks.
    fn define_unique(&mut self, ns: Ns, name: &Name, kind: DefKind) -> DefId {
        let earlier = self.scope().own(ns, &name.text);
        if let Some(derived) = earlier.and_then(|id| self.res.derived_names.get(&id)) {
            let by = derived.derive.name();
            let text = &name.text;
            self.report(
                Diagnostic::error(
                    format!("the type `{text}` is already written by `@deriving({by})`"),
                    name.span,
                )
                .with_label("defined again here")
                .with_help(format!(
                    "rename this one; `@deriving({by})` writes `{text}` for its type"
                )),
            );
        }
        let earlier = earlier.and_then(|id| self.res.defs[id.0 as usize].span);
        if let Some(first) = earlier {
            let text = &name.text;
            self.report(
                Diagnostic::error(format!("type `{text}` is defined twice"), name.span)
                    .with_label("defined again here")
                    .with_secondary(first, "first defined here")
                    .with_help("rename one of them"),
            );
        }
        self.define(ns, name, kind)
    }

    fn report(&mut self, diagnostic: Diagnostic) {
        self.res.diagnostics.push(diagnostic);
    }

    // Lookup.

    /// Every name the current scopes give, innermost first, once each.
    fn visible_names(&self) -> Vec<(String, DefId)> {
        let mut out: Vec<(String, DefId)> = Vec::new();
        for scope in self.scopes.iter().rev() {
            for ns in [Ns::Value, Ns::Constructor, Ns::Module, Ns::Type] {
                for (name, id) in scope.get(ns).iter().rev() {
                    if !out.iter().any(|(n, _)| n == name) {
                        out.push((name.clone(), *id));
                    }
                }
            }
        }
        out
    }

    fn find(&self, ns: Ns, name: &str) -> Option<DefId> {
        self.scopes.iter().rev().find_map(|scope| {
            scope
                .get(ns)
                .iter()
                .rev()
                .find(|(n, _)| n == name)
                .map(|(_, id)| *id)
        })
    }

    /// The constructors a bare `name` could be (D331 (2)): in the innermost
    /// scope that has one, the scope's own definitions, else those of its
    /// last `open`. More than one when two types share the name.
    /// With them, the constructors of the name that an `open` brought and
    /// the scope's own hide, and the path of the last such `open`.
    fn ctor_candidates(&self, name: &str) -> (Vec<DefId>, Option<(Vec<DefId>, OpenPath)>) {
        for scope in self.scopes.iter().rev() {
            let found: Vec<_> = scope.all(Ns::Constructor, name).collect();
            // Those the scope has itself (`None`), else of the last `open`.
            let of = |open: Option<u32>| {
                let mut ids: Vec<DefId> = Vec::new();
                for (id, _) in found.iter().filter(|(_, opened)| *opened == open) {
                    if !ids.contains(id) {
                        ids.push(*id);
                    }
                }
                ids
            };
            let own = of(None);
            if !own.is_empty() {
                return (own, shadowed_by(scope, &found));
            }
            if let Some(last) = found.iter().map(|(_, opened)| *opened).max() {
                return (of(last), None);
            }
        }
        (Vec::new(), None)
    }

    /// Where the value `id`, found for a use of `name` at `span`, came from
    /// an `open` while its scope defines its own `name` below the use, or
    /// is defining it around the use: the span of the `open`'s path and of
    /// the own name (T449).
    fn open_before_own(&self, name: &str, id: DefId, span: Span) -> Option<(OpenPath, Span)> {
        let (scope, seq) = (self.scopes.iter().rev()).find_map(|scope| {
            let (_, seq) = (scope.all(Ns::Value, name).rev()).find(|(i, _)| *i == id)?;
            Some((scope, seq))
        })?;
        let seq = seq?;
        let open = scope.open_paths.get(seq as usize - 1)?.clone();
        let own = scope.later.iter().find(|l| {
            let inside = l.item.start <= span.start && span.end <= l.item.end;
            l.ns == Ns::Value && l.name == name && (l.span.start > span.start || inside)
        })?;
        Some((open, own.span))
    }

    /// Resolves a use of `name`, or reports why it cannot be found.
    fn use_name(&mut self, ns: Ns, name: &str, span: Span) {
        if ns == Ns::Constructor {
            let (candidates, shadowed) = self.ctor_candidates(name);
            if let Some(shadowed) = shadowed {
                self.res.ctor_shadowed.insert(span, shadowed);
            }
            match candidates.as_slice() {
                [] => {
                    // Not visible here, or defined further down: an error
                    // the checker takes back when the expected type has a
                    // constructor of the name (D331 (2) rule 1).
                    let before = self.res.diagnostics.len();
                    self.unresolved(ns, name, span);
                    if self.res.diagnostics.len() == before + 1 {
                        self.res.ctor_unresolved.insert(span, before);
                    }
                }
                [id] => {
                    if let Some(diagnostic) = self.test_item(*id, ns, name, span) {
                        return self.report(diagnostic);
                    }
                    self.res.uses.insert(span, *id);
                }
                _ => {
                    self.res.ctor_candidates.insert(span, candidates);
                }
            }
            return;
        }
        match self.find(ns, name) {
            Some(id) => {
                if let Some(diagnostic) = self.test_item(id, ns, name, span) {
                    return self.report(diagnostic);
                }
                if ns == Ns::Value {
                    if let Some(found) = self.open_before_own(name, id, span) {
                        self.res.open_before_own.insert(span, found);
                    }
                }
                self.res.uses.insert(span, id);
            }
            None => self.unresolved(ns, name, span),
        }
    }

    /// Resolves a use of `path`, which may go through modules.
    fn use_path(&mut self, ns: Ns, path: &Path) {
        let probed = self.file == 0
            && self
                .probe
                .is_some_and(|at| path.span.start <= at && at <= path.span.end);
        if probed {
            self.res.scope_at = Some(self.visible_names());
        }
        let Some((name, modules)) = path.segments.split_last() else {
            return;
        };
        if modules.is_empty() {
            return self.use_name(ns, &name.text, name.span);
        }
        // A test file may name its own module, as a test in Go's `_test`
        // package names the package it tests (T77).
        if let Some((file, module)) = &self.test_file {
            let own = module.len() == modules.len()
                && module.iter().zip(modules).all(|(m, n)| *m == n.text);
            if own && file.start <= path.span.start && path.span.end <= file.end {
                if let (Some(tested), true) = (self.res.tested, self.file == 0) {
                    // The editor's root test file: the module name is
                    // still the module's, for hover and definition.
                    if let Some(last) = modules.last() {
                        self.note_module(last, tested);
                    }
                    if probed && self.probe.is_some_and(|at| name.span.start <= at) {
                        self.res.module_at = Some(tested);
                    }
                }
                return self.use_name(ns, &name.text, name.span);
            }
        }
        if let Some(module) = self.module(modules) {
            // The probe is on the member, so `modules` is what is asked.
            if probed && self.probe.is_some_and(|at| name.span.start <= at) {
                self.res.module_at = Some(module);
            }
            self.member(module, modules, ns, name);
        }
    }

    /// The module that `segments` names, or `None` when it is in the stdlib
    /// (not known until T33) or an error was reported.
    fn module(&mut self, segments: &[Name]) -> Option<DefId> {
        let first = segments.first()?;
        let (mut module, consumed) = match self.find(Ns::Module, &first.text) {
            Some(id) => {
                let diagnostic = (self.test_item(id, Ns::Module, &first.text, first.span))
                    .or_else(|| self.trait_or_module(id, first));
                if let Some(diagnostic) = diagnostic {
                    self.report(diagnostic);
                    return None;
                }
                (id, 1)
            }
            None => self.root_module(segments)?,
        };
        self.note_module(&segments[consumed - 1], module);
        if consumed == 1 {
            if let Some(diagnostic) = self.outside_tests(module, first) {
                self.report(diagnostic);
                return None;
            }
            // The members of modules below are used as names already.
            if self.res.def(module).kind == DefKind::Trait {
                self.res.uses.insert(first.span, module);
            }
        }
        for (index, name) in segments.iter().enumerate().skip(consumed) {
            module = self.member(module, &segments[..index], Ns::Module, name)?;
        }
        Some(module)
    }

    /// The error for `name`, found as a trait of the prelude, when a module
    /// of the package or a dependency has the name too. Every file sees the
    /// trait without naming its module, so `Hash.hash` would be the trait's
    /// in spite of a `Hash.hex` beside the file, and nothing would say so.
    fn trait_or_module(&mut self, id: DefId, name: &Name) -> Option<Diagnostic> {
        let importer = self.package_of(self.file);
        let prelude = self.scopes.first()?.modules.iter().any(|(_, m)| *m == id);
        if !prelude || importer == STDLIB_PACKAGE {
            return None;
        }
        let named = self.loader.dependency(importer, &name.text).is_some()
            || self.loader.built_in(importer, &name.text).is_some();
        let (label, help) = if named {
            (
                "a dependency or a module in `hex.toml` has this name too".to_string(),
                "give it another name in `hex.toml`".to_string(),
            )
        } else {
            let path: Vec<String> = (self.package_prefix().into_iter())
                .chain([name.text.clone()])
                .collect();
            let (file, _) = self.loader.file(&path)?;
            if stdlib::is_source(&file) {
                return None;
            }
            let file = file.strip_prefix("./").unwrap_or(&file).to_string();
            (
                format!("`{file}` has this name too"),
                "rename the file: every file sees the trait by this name".to_string(),
            )
        };
        let message = format!("`{}` is both a built-in trait and a module", name.text);
        Some(
            Diagnostic::error(message, name.span)
                .with_label(label)
                .with_help(help),
        )
    }

    /// Records what the module name `name` stands for, for an editor. Only
    /// the main file is asked about, so only its names are kept.
    fn note_module(&mut self, name: &Name, module: DefId) {
        if self.file != 0 {
            return;
        }
        let origin = self.module_origin(module);
        let noted = ModuleUse {
            def: Some(module),
            origin,
        };
        self.res.module_uses.insert(name.span, noted);
    }

    /// The same for `name`, a dependency: a package of modules.
    fn note_package(&mut self, name: &Name) {
        if self.file != 0 {
            return;
        }
        let importer = self.package_of(self.file);
        let mounted =
            (self.loader.dependency(importer, &name.text)).unwrap_or_else(|| name.text.clone());
        let package = self.loader.package(&[mounted]);
        let package = (self.loader.package_name(package)).unwrap_or_else(|| name.text.clone());
        let origin = ModuleOrigin::Dependency {
            package,
            module: false,
        };
        self.res
            .module_uses
            .insert(name.span, ModuleUse { def: None, origin });
    }

    /// What `module` is to the file being resolved.
    fn module_origin(&mut self, module: DefId) -> ModuleOrigin {
        let def = self.res.def(module);
        // The module of a file has no name of its own in that file.
        if def.kind != DefKind::Module || def.span.is_some() {
            return ModuleOrigin::Nested;
        }
        let file = def.file;
        let name = (self.res.file_modules.get(file as usize))
            .cloned()
            .unwrap_or_default();
        if self.res.stdlib_files.contains(&file) {
            return ModuleOrigin::of_stdlib(&name);
        }
        let package = self.package_of(file);
        if package != self.package_of(self.file) {
            let mounted = name.split('.').next().unwrap_or_default().to_string();
            let package = self.loader.package_name(package).unwrap_or(mounted);
            return ModuleOrigin::Dependency {
                package,
                module: true,
            };
        }
        let path: Vec<String> = name.split('.').map(str::to_string).collect();
        let file = self.loader.shown_file(&path).unwrap_or_else(|| {
            let file = (self.res.file_names.get(file as usize)).map_or("", String::as_str);
            file.strip_prefix("./").unwrap_or(file).to_string()
        });
        ModuleOrigin::Own { file }
    }

    /// The error for naming `module` as `name` when it is `Test`, `Bench`
    /// or `Fuzz` of the standard library and `name` is not in a test file.
    /// The standard library's own files may name them, and a package's own
    /// module named `Test` is no module of the standard library.
    fn outside_tests(&self, module: DefId, name: &Name) -> Option<Diagnostic> {
        let file = self.res.def(module).file;
        if !self.res.stdlib_files.contains(&file) {
            return None;
        }
        let built_in = self.res.file_modules.get(file as usize)?;
        if !TEST_MODULES.contains(&built_in.as_str()) {
            return None;
        }
        if self.package_of(self.file) == STDLIB_PACKAGE
            || self.in_test_file(name.span)
            || self.test_examples.contains(&self.file)
        {
            return None;
        }
        let current = (self.res.file_names.get(self.file as usize)).map_or("", String::as_str);
        let help = match crate::loader::renamed_test_file(current) {
            Some(new) => crate::loader::renamed_test_help(&new),
            None => {
                let (file, tests) = test_file_name(current);
                format!(
                    "move the code that uses `{built_in}` to a test file: `{tests}` holds the \
                     tests of `{file}`, and only `hex test` builds it"
                )
            }
        };
        let text = &name.text;
        let message = match text == built_in {
            true => format!("`{text}` is only available in `.test.hex` files"),
            false => {
                format!("`{text}` is `{built_in}`, which is only available in `.test.hex` files")
            }
        };
        Some(
            Diagnostic::error(message, name.span)
                .with_label("not in a test file")
                .with_help(help),
        )
    }

    /// Whether `span` is in a test file: the tests read with a module for
    /// `hex test`, or a test file that is itself what is resolved.
    fn in_test_file(&self, span: Span) -> bool {
        if self.file == 0 && self.root_is_test {
            return true;
        }
        (self.test_file.as_ref())
            .is_some_and(|(file, _)| file.start <= span.start && span.end <= file.end)
    }

    /// The module prefix of the file being resolved, when that file belongs
    /// to a dependency. Sibling modules are `Right.Answer`, not `Answer`
    /// (T103). The standard library and the program itself have none.
    fn package_prefix(&self) -> Option<String> {
        let package = self.package_of(self.file);
        if package == 0 || package == STDLIB_PACKAGE {
            return None;
        }
        let name = self.res.file_modules.get(self.file as usize)?;
        let prefix = name.split('.').next()?;
        if prefix.is_empty() {
            None
        } else {
            Some(prefix.to_string())
        }
    }

    /// The module `path` names from the current file: a module of its own
    /// package or a name from its `hex.toml` (a dependency, or a built-in
    /// module that `[modules]` names), and only then a module of the
    /// stdlib by its usual name (D138). A package sees only its own
    /// `hex.toml` (D80).
    fn rooted(&mut self, path: &[String], at: Span) -> FileState {
        let importer = self.package_of(self.file);
        let Some(first) = path.first() else {
            return FileState::Missing;
        };
        let ships = path.len() == 1 && stdlib::module(first).is_some();
        // The stdlib names its own modules, whatever the program's are.
        if importer == STDLIB_PACKAGE && ships {
            return self.stdlib_module(first, at);
        }
        if importer != STDLIB_PACKAGE {
            if let Some(mounted) = self.loader.dependency(importer, first) {
                let mut mapped = path.to_vec();
                mapped[0] = mounted;
                return self.file_module(&mapped, at);
            }
            if let Some(module) = self.loader.built_in(importer, first) {
                return match path.len() {
                    1 => self.stdlib_module(&module, at),
                    _ => FileState::Missing,
                };
            }
        }
        let prefix = self.package_prefix();
        if let Some(prefix) = &prefix {
            // A module of the package named like the package is found here
            // too: `Turso` in the other files of `turso` (D382).
            let mut nested = Vec::with_capacity(path.len() + 1);
            nested.push(prefix.clone());
            nested.extend(path.iter().cloned());
            let state = self.file_module(&nested, at);
            if !matches!(state, FileState::Missing) {
                return state;
            }
        }
        // What is left is the stdlib, by its usual name: neither the name
        // another package gives a dependency, nor, from a dependency, a
        // file of the program that uses it. A dependency that a package
        // names `Http` is `Http` in that package only; in its own files
        // the name is still the built-in module.
        let own = prefix.as_ref() == Some(first);
        if ships && (prefix.is_some() || self.loader.is_dependency(first)) {
            return self.stdlib_module(first, at);
        }
        if !own && (prefix.is_some() || self.loader.is_dependency(first)) {
            return FileState::Missing;
        }
        self.file_module(path, at)
    }

    /// The main module of the dependency that `name` names here: the one
    /// named like its package, whose items are the package's own (D382).
    fn main_module(&mut self, name: &Name) -> Option<DefId> {
        let importer = self.package_of(self.file);
        let mounted =
            (self.loader.dependency(importer, &name.text)).unwrap_or_else(|| name.text.clone());
        let main = self.loader.main_module(&mounted)?;
        match self.file_module(&[mounted, main], name.span) {
            FileState::Done(id) => Some(id),
            _ => None,
        }
    }

    /// The module at `path` as code names it. The main module of a
    /// dependency is the package: `Turso.t`, not `Turso.Turso.t` (D382).
    fn shown_path(&mut self, path: &[String]) -> String {
        match path {
            [mounted, name] if self.loader.main_module(mounted).as_ref() == Some(name) => {
                mounted.clone()
            }
            _ => path.join("."),
        }
    }

    /// The file module that `segments` starts with, and how many segments
    /// name it: one for a module of the package or the main module of a
    /// dependency, two for another module of a dependency, which is under
    /// the dependency's name.
    fn root_module(&mut self, segments: &[Name]) -> Option<(DefId, usize)> {
        let (first, mut rest) = segments.split_first()?;
        let mut path = vec![first.text.clone()];
        let mut at = first.span;
        loop {
            match self.rooted(&path, at) {
                FileState::Loading(_) => return None,
                FileState::Done(id) => return Some((id, path.len())),
                FileState::Dir => {
                    if path.len() == 1 {
                        self.note_package(first);
                    }
                    let Some((next, more)) = rest.split_first() else {
                        if let Some(id) = self.main_module(first) {
                            return Some((id, 1));
                        }
                        let text = path.join(".");
                        self.report(
                            Diagnostic::error(format!("`{text}` is a package of modules"), at)
                                .with_label("not a module")
                                .with_help(format!(
                                    "name one of the modules in it, such as `{text}.Name`"
                                )),
                        );
                        return None;
                    };
                    path.push(next.text.clone());
                    at = next.span;
                    rest = more;
                }
                FileState::Missing if path.len() == 1 => {
                    let counts = 1..segments.len();
                    if let Some(diagnostic) = self.folder_in_name(None, &[], segments, counts) {
                        self.report(diagnostic);
                        return None;
                    }
                    if STDLIB_MODULES.contains(&first.text.as_str()) {
                        return None;
                    }
                    let diagnostic = self.no_module(first);
                    self.report(diagnostic);
                    return None;
                }
                FileState::Missing => {
                    // A module of a dependency: `Postgres.Pool`.
                    let package = &path[0];
                    let importer = self.package_of(self.file);
                    let mounted = (self.loader.dependency(importer, package))
                        .unwrap_or_else(|| package.clone());
                    let (outer, inner) = segments.split_at(1);
                    let found = self.folder_in_name(Some(mounted), outer, inner, 1..inner.len());
                    if let Some(diagnostic) = found {
                        self.report(diagnostic);
                        return None;
                    }
                    // Not a file of the package: a module in its main one.
                    if let Some(id) = self.main_module(first) {
                        return Some((id, 1));
                    }
                    let text = path.join(".");
                    let name = &path[path.len() - 1];
                    self.report(
                        Diagnostic::error(format!("cannot find module `{text}`"), at)
                            .with_label("not found")
                            .with_help(format!(
                                "the package `{package}` has no file `{name}.hex` in its `src/`"
                            )),
                    );
                    return None;
                }
            }
        }
    }

    /// The error for a path that names a folder before a module, as in
    /// `Net.Http` for `net/Http.hex`: `written` starts with the folders
    /// the file of a module is in, then names that module. `counts` is
    /// how many folders there may be. `package` is the dependency the
    /// path is in, which `outer` names before `written`; it is `None`
    /// for the package of the file being resolved.
    fn folder_in_name(
        &mut self,
        package: Option<String>,
        outer: &[Name],
        written: &[Name],
        counts: std::ops::Range<usize>,
    ) -> Option<Diagnostic> {
        let package = package.or_else(|| self.package_prefix());
        // A folder is written as it is named, or as it was before folders
        // left the names of modules: `http_client/` as `HttpClient`.
        let plain = |name: &str| name.replace('_', "").to_ascii_lowercase();
        for count in counts {
            let module = written.get(count)?;
            let path: Vec<String> = (package.iter().cloned())
                .chain([module.text.clone()])
                .collect();
            let Some(folders) = self.loader.folders(&path) else {
                continue;
            };
            let named = folders.len() >= count
                && (folders[folders.len() - count..].iter())
                    .zip(written)
                    .all(|(folder, name)| plain(folder) == plain(&name.text));
            if !named {
                continue;
            }
            let start = outer.first().unwrap_or(&written[0]).span.start;
            let span = Span::new(start, module.span.end);
            let text = |names: &[Name]| -> Vec<String> {
                names.iter().map(|name| name.text.clone()).collect()
            };
            let all = [text(outer), text(&written[..=count])].concat().join(".");
            let name = &[text(outer), vec![module.text.clone()]].concat().join(".");
            let folder = folders[folders.len() - count..].join("/");
            return Some(
                Diagnostic::error(
                    format!(
                        "`{all}` is the module `{name}`: a folder is no part of a module's name"
                    ),
                    span,
                )
                .with_label(format!("`{folder}/` is a folder"))
                .with_fix(format!("Change to `{name}`"), vec![(span, name.clone())])
                .with_help(format!(
                    "a module is named by its file alone, whatever folder the file is in; \
                     write `{name}`"
                )),
            );
        }
        None
    }

    /// What to say when a name is not found in `module`, a file of the
    /// package being resolved that hides a module of the standard library
    /// with the same name: the package's own module comes first.
    fn hides(&self, module: DefId) -> Option<String> {
        let def = self.res.def(module);
        let file = def.file;
        if file == 0 || self.res.stdlib_files.contains(&file) {
            return None;
        }
        if self.package_of(file) != self.package_of(self.file) {
            return None;
        }
        // The module of a file, not a `module X = { ... }` inside one.
        let path: Vec<String> = (self.res.file_modules.get(file as usize)?.split('.'))
            .map(str::to_string)
            .collect();
        let whole = matches!(
            self.file_state.get(&path),
            Some(FileState::Done(id) | FileState::Loading(id)) if *id == module
        );
        let name = path.last()?;
        if !whole {
            return None;
        }
        stdlib::module(name)?;
        let file_name = self.res.file_names.get(file as usize)?;
        let file_name = file_name.strip_prefix("./").unwrap_or(file_name);
        Some(match stdlib::path(name) {
            Some(built_in) if !stdlib::is_core(name) => format!(
                "`{name}` here is `{file_name}`, which hides the built-in module `{name}`; to \
                 use both, give the built-in module another name in `[modules]` of `hex.toml`, \
                 as in `Hex{name} = \"{built_in}\"`"
            ),
            // `Test`, `Bench` and `Fuzz` have no path to rename them by.
            None if TEST_MODULES.contains(&name.as_str()) => format!(
                "`{name}` here is `{file_name}`, which hides the built-in module `{name}` of \
                 test files; to use the built-in module, rename the file"
            ),
            _ => format!(
                "`{name}` here is `{file_name}`, which hides the core module `{name}`; to use \
                 the core module, rename the file"
            ),
        })
    }

    fn no_module(&mut self, name: &Name) -> Diagnostic {
        let text = &name.text;
        if let Some((_, new, help)) = RENAMED_MODULES.iter().find(|(old, ..)| old == text) {
            let mut diagnostic =
                Diagnostic::error(format!("cannot find module `{text}`"), name.span);
            diagnostic = match new {
                Some(new) => diagnostic
                    .with_label(format!("renamed to `{new}`"))
                    .with_fix(
                        format!("Change to `{new}`"),
                        vec![(name.span, new.to_string())],
                    ),
                None => diagnostic.with_label("removed"),
            };
            return diagnostic.with_help(*help);
        }
        // `HttpClient` for `http_client.hex`, which is `Http_client`.
        let own: Vec<String> = (self.package_prefix().into_iter())
            .chain([text.clone()])
            .collect();
        // `Store_test` for `store_test.hex`, as test files were named.
        if let Some(old) = self.loader.old_test(&own) {
            let old = old.strip_prefix("./").unwrap_or(&old);
            if let Some(new) = crate::loader::renamed_test_file(old) {
                return Diagnostic::error(format!("cannot find module `{text}`"), name.span)
                    .with_label(format!("`{old}` is not a module"))
                    .with_help(format!(
                        "`{old}` is neither a module nor a test file: {}",
                        crate::loader::renamed_test_help(&new)
                    ));
            }
        }
        if let Some(near) = self.loader.similar(&own) {
            return Diagnostic::error(format!("cannot find module `{text}`"), name.span)
                .with_label(format!("the file is the module `{near}`"))
                .with_fix(
                    format!("Change to `{near}`"),
                    vec![(name.span, near.clone())],
                )
                .with_help(format!(
                    "a module is named by its file, with only the first letter raised; write \
                     `{near}`, or rename the file to `{text}.hex`"
                ));
        }
        // A file in no package does not see `web/Http.hex` below it.
        if let Some(below) = self.loader.below(&own) {
            let below = below.strip_prefix("./").unwrap_or(&below);
            let main = &self.res.file_names[0];
            return Diagnostic::error(format!("cannot find module `{text}`"), name.span)
                .with_label(format!("`{below}` is in a folder below"))
                .with_help(format!(
                    "a file without `hex.toml` sees only the files beside it: move that file \
                     next to `{main}`, or make a package (a `hex.toml`, and the files in \
                     `src/`), where a module can be in any folder"
                ));
        }
        // `Test` is no module to an ordinary file.
        let tests = self.in_test_file(name.span);
        let mut candidates: Vec<&str> = (STDLIB_MODULES.iter().copied())
            .filter(|module| tests || !TEST_MODULES.contains(module))
            .collect();
        for scope in &self.scopes {
            candidates.extend(scope.modules.iter().map(|(n, _)| n.as_str()));
        }
        let elsewhere = self.loader.is_dependency(text);
        let help = match closest(text, candidates) {
            _ if elsewhere => format!(
                "`{text}` is a dependency of another package; add it to `[dependencies]` in \
                 this package's `hex.toml` to use it here"
            ),
            Some(c) => format!("did you mean `{c}`?"),
            None => format!(
                "define it with `module {text} = {{ ... }}`, or create `{text}.hex` next to `{}`",
                // `hex test` has no main file: the file that names it.
                match self.tests {
                    true => &self.res.file_names[self.file as usize],
                    false => &self.res.file_names[0],
                }
            ),
        };
        let mut diagnostic = Diagnostic::error(format!("cannot find module `{text}`"), name.span)
            .with_label("not found");
        if let Some(near) = suggested_name(&help) {
            diagnostic =
                diagnostic.with_fix(format!("Change to `{near}`"), vec![(name.span, near)]);
        }
        diagnostic.with_help(help)
    }

    /// The member `name` of `module`, which `path` named.
    fn member(&mut self, module: DefId, path: &[Name], ns: Ns, name: &Name) -> Option<DefId> {
        let members = self.res.modules.get(&module).cloned().unwrap_or_default();
        let module_text: Vec<&str> = path.iter().map(|n| n.text.as_str()).collect();
        let module_text = module_text.join(".");
        let Some(id) = members.get(ns, &name.text) else {
            let word = ns.word();
            let text = &name.text;
            let mut diagnostic =
                Diagnostic::error(format!("`{module_text}` has no {word} `{text}`"), name.span)
                    .with_label(format!("not found in `{module_text}`"));
            let stdlib = self.res.stdlib_files.contains(&self.res.def(module).file);
            let renamed = RENAMED_MEMBERS
                .iter()
                .find(|(m, old, _)| stdlib && *m == module_text && old == text);
            if let Some((_, _, new)) = renamed {
                // A member that moved to another module replaces the whole
                // path; a renamed one, only its name.
                let (span, full) = if new.contains('.') {
                    let start = path.first().map_or(name.span.start, |m| m.span.start);
                    (Span::new(start, name.span.end), new.to_string())
                } else {
                    (name.span, format!("{module_text}.{new}"))
                };
                let diagnostic = diagnostic
                    .with_fix(format!("Change to `{full}`"), vec![(span, new.to_string())])
                    .with_help(format!(
                        "`{module_text}.{text}` is now `{full}`, as in JavaScript"
                    ));
                self.report(diagnostic);
                return None;
            }
            if stdlib && module_text == "Bytes" && text == "Builder" {
                // `Bytes.Builder.push` becomes `Bytes.push`: the fix drops
                // `.Builder`.
                let start = path.last().map_or(name.span.start, |m| m.span.end);
                let diagnostic = diagnostic
                    .with_fix(
                        "Change to `Bytes`".to_string(),
                        vec![(Span::new(start, name.span.end), String::new())],
                    )
                    .with_help(
                        "`Bytes.Builder` is gone: `withCapacity`, `push` and `append` are in \
                         `Bytes`, and change a `let mut` buffer in place, as `Array.push` does",
                    );
                self.report(diagnostic);
                return None;
            }
            if ns == Ns::Value {
                if let Some(diagnostic) = removed_json(text, name.span) {
                    // `Todo.toJson` (D329): the fix replaces the whole path.
                    let start = path.first().map_or(name.span.start, |m| m.span.start);
                    let whole = Span::new(start, name.span.end);
                    self.report(diagnostic.with_whole(whole));
                    return None;
                }
            }
            if stdlib && module_text == "Math" && text == "random" {
                let diagnostic = diagnostic.with_help(
                    "there is no `Math.random`: use `Crypto.randomInt(min, max)`, which is \
                     secure, or `Crypto.randomBytes(n)`",
                );
                self.report(diagnostic);
                return None;
            }
            // `Sql.connect` and `Postgres.Driver.connect` (D140, T226): the
            // built-in module itself, whatever the program calls it.
            let built_in = (stdlib.then(|| self.res.def(module).file as usize))
                .and_then(|file| self.res.file_modules.get(file))
                .map(String::as_str);
            if built_in == Some("Sql") && text == "connect" {
                let diagnostic = diagnostic.with_help(
                    "there is no `Sql.connect`: a database is opened by its driver, whose \
                     type carries the dialect; write `Postgres.connect(url)` or \
                     `Sqlite.connect(url)`",
                );
                self.report(diagnostic);
                return None;
            }
            if matches!(built_in, Some("Postgres" | "Sqlite")) && text == "Driver" {
                // The fix drops `.Driver`.
                let start = path.last().map_or(name.span.start, |m| m.span.end);
                let diagnostic = diagnostic
                    .with_fix(
                        format!("Change to `{module_text}`"),
                        vec![(Span::new(start, name.span.end), String::new())],
                    )
                    .with_help(format!(
                        "the driver is built in, and `connect` is in the module itself: \
                         write `{module_text}.connect(url)`"
                    ));
                self.report(diagnostic);
                return None;
            }
            // `Net.Http`, where `Net` is a module and `net/` a folder too.
            let written: Vec<Name> = path.iter().chain([name]).cloned().collect();
            let folders = path.len()..path.len() + 1;
            if let Some(diagnostic) = self.folder_in_name(None, &[], &written, folders) {
                self.report(diagnostic);
                return None;
            }
            let hides = self.hides(module);
            let candidates: Vec<&str> = match ns {
                Ns::Value => &members.values,
                Ns::Type => &members.types,
                Ns::Constructor => &members.constructors,
                Ns::Module => &members.modules,
            }
            .iter()
            .filter(|(_, id)| self.visible(*id))
            .map(|(n, _)| n.as_str())
            .collect();
            if let Some(c) = closest(text, candidates) {
                diagnostic = diagnostic
                    .with_fix(
                        format!("Change to `{module_text}.{c}`"),
                        vec![(name.span, c.to_string())],
                    )
                    .with_help(match &hides {
                        Some(hides) => format!("{hides}; or did you mean `{module_text}.{c}`?"),
                        None => format!("did you mean `{module_text}.{c}`?"),
                    });
            } else if let Some(hides) = hides {
                diagnostic = diagnostic.with_help(hides);
            }
            self.report(diagnostic);
            return None;
        };
        if !self.visible(id) {
            let diagnostic = self.private(id, ns, name);
            self.report(diagnostic);
            return None;
        }
        if let Some(diagnostic) = self.test_item(id, ns, &name.text, name.span) {
            self.report(diagnostic);
            return None;
        }
        self.res.uses.insert(name.span, id);
        Some(id)
    }

    /// The error for naming `id` as `text` at `span` when it is an item of
    /// a test file read with its module and `span` is in no test file:
    /// only test files see it, as a build has no test files (D267 (ad)).
    fn test_item(&self, id: DefId, ns: Ns, text: &str, span: Span) -> Option<Diagnostic> {
        let def = self.res.def(id);
        self.test_only(def.span?, def.file, ns, text, span)
    }

    /// [`Self::test_item`] for an item defined at `at`, in the module of
    /// the file `module`.
    fn test_only(
        &self,
        at: Span,
        module: u32,
        ns: Ns,
        text: &str,
        span: Span,
    ) -> Option<Diagnostic> {
        let within =
            |outer: &Span, inner: Span| outer.start <= inner.start && inner.end <= outer.end;
        let &(_, test_id) = self.test_files.iter().find(|(file, _)| within(file, at))?;
        let in_tests = self.file == 0 && self.root_is_test;
        if in_tests || self.test_files.iter().any(|(file, _)| within(file, span)) {
            return None;
        }
        let shown = |file: u32| {
            let name = (self.res.file_names.get(file as usize)).map_or("", String::as_str);
            name.strip_prefix("./").unwrap_or(name).to_string()
        };
        let (tests, module) = (shown(test_id), shown(module));
        let word = ns.word();
        Some(
            Diagnostic::error(
                format!("{word} `{text}` is an item of the test file `{tests}`"),
                span,
            )
            .with_label("only test files see it")
            .with_secondary(at, "defined in a test file")
            .with_help(format!(
                "move it to `{module}` to use it here, or use it from a test file; a build \
                 leaves test files out"
            )),
        )
    }

    /// Whether the current file may use `id` (§9, D29, T103).
    fn visible(&self, id: DefId) -> bool {
        let def = self.res.def(id);
        if def.file == self.file {
            return true;
        }
        match def.visibility {
            Visibility::Private => false,
            Visibility::Public => true,
            Visibility::Package => self.package_of(def.file) == self.package_of(self.file),
        }
    }

    fn package_of(&self, file: u32) -> u32 {
        if file == PRELUDE_FILE {
            return STDLIB_PACKAGE;
        }
        self.res
            .file_packages
            .get(file as usize)
            .copied()
            .unwrap_or(0)
    }

    fn private(&self, id: DefId, ns: Ns, name: &Name) -> Diagnostic {
        let def = self.res.def(id);
        // An item of a test file is private to that file, not its module's.
        let tests = (def.span).and_then(|at| {
            (self.test_files.iter())
                .find(|(file, _)| file.start <= at.start && at.end <= file.end)
                .map(|&(_, test_id)| test_id)
        });
        let file = &self.res.file_names[tests.unwrap_or(def.file) as usize];
        let text = &name.text;
        let word = ns.word();
        let (secondary, help) = if self.opaque_constructors.contains(&id) {
            (
                "its type is `opaque`",
                format!(
                    "only `{file}` can build or match `{text}`; use the functions of its module"
                ),
            )
        } else if def.visibility == Visibility::Package {
            (
                "marked `pub(package)`",
                "only modules in its package can use it; mark it `pub` to export it".to_string(),
            )
        } else {
            let keyword = match ns {
                Ns::Value => "pub let",
                Ns::Type | Ns::Constructor => "pub type",
                Ns::Module => "pub module",
            };
            (
                "defined here without `pub`",
                format!("to use it from other files, mark it `{keyword}`"),
            )
        };
        let mut diagnostic =
            Diagnostic::error(format!("{word} `{text}` is private to `{file}`"), name.span)
                .with_label("private");
        if let Some(span) = def.span {
            diagnostic = diagnostic.with_secondary(span, secondary);
        }
        diagnostic.with_help(help)
    }

    /// What the module path `path` is in the root directory, loading and
    /// resolving its file the first time. `at` is where it is named.
    /// Whether the prelude, being read, names the open file's own module:
    /// a stdlib file open in an editor. Its items are not known yet, which
    /// is no cycle of the program's.
    fn prelude_names_root(&self, path: &[String]) -> bool {
        self.loading_prelude
            && self
                .stack
                .first()
                .is_some_and(|(root, at)| at.is_none() && root.as_slice() == path)
    }

    /// The stdlib module `name` itself: what the stdlib means by the name,
    /// what `[modules]` renames, and what the compiler's own code uses
    /// (`@deriving(Sql)`, the test runner). It is loaded under its name
    /// when nothing else in the program has it, and apart from the
    /// program's module otherwise: a file or directory of the program, or
    /// a dependency mounted under that name.
    fn stdlib_module(&mut self, name: &str, at: Span) -> FileState {
        let state = self.find_stdlib_module(name, at);
        self.note_use(state, at);
        state
    }

    fn find_stdlib_module(&mut self, name: &str, at: Span) -> FileState {
        let key = vec![STD_COPY.to_string(), name.to_string()];
        if let Some(&state) = self.file_state.get(&key) {
            if let FileState::Loading(_) = state {
                self.cycle(&key, at);
            }
            return state;
        }
        let path = vec![name.to_string()];
        let shadowed = match self.loader.file(&path) {
            Some((file_name, _)) => !stdlib::is_source(&file_name),
            // A dependency is a directory under its name; a module with
            // only tests has no file.
            None => {
                self.loader.dir(&path) || (self.tests && self.loader.test_file(&path).is_some())
            }
        };
        if !shadowed {
            return self.file_module(&path, at);
        }
        let Some((file_name, text)) = stdlib::module(name) else {
            return FileState::Missing;
        };
        self.std_copy = true;
        let def = self.load(
            &path,
            Some(at),
            file_name.to_string(),
            text.to_string(),
            true,
        );
        FileState::Done(def)
    }

    fn file_module(&mut self, path: &[String], at: Span) -> FileState {
        let state = self.find_file_module(path, at);
        self.note_use(state, at);
        state
    }

    /// Notes that the code at `at` uses the file of a module.
    fn note_use(&mut self, state: FileState, at: Span) {
        let FileState::Done(def) = state else {
            return;
        };
        // The code of a test file is read as its module's.
        let test = |(span, _): &&(Span, u32)| span.start <= at.start && at.end <= span.end;
        let from = (self.test_files.iter().find(test)).map_or(self.file, |(_, id)| *id);
        let used = self.res.def(def).file;
        if from != used {
            self.res.file_uses.entry(from).or_default().insert(used);
            self.res.file_used_by.entry(used).or_default().insert(from);
        }
    }

    fn find_file_module(&mut self, path: &[String], at: Span) -> FileState {
        if let Some(&state) = self.file_state.get(path) {
            if let FileState::Loading(_) = state {
                if !self.prelude_names_root(path) {
                    self.cycle(path, at);
                }
            }
            return state;
        }
        if let Some((first, second)) = self.loader.twice(path) {
            let name = path.last().map_or("", String::as_str);
            let first = first.strip_prefix("./").unwrap_or(&first);
            let second = second.strip_prefix("./").unwrap_or(&second);
            self.report(
                Diagnostic::error(
                    format!("`{first}` and `{second}` are both the module `{name}`"),
                    at,
                )
                .with_label("two files have this name")
                .with_help(crate::loader::twice_help(first, second, name)),
            );
        }
        // A file of the package comes first, then the stdlib (D29, D144).
        let (file_name, text, stdlib) = match self.loader.file(path) {
            // A sibling read from `lib/core` or `lib/hex` is the same embedded
            // source, so it keeps the stdlib's rules.
            // `float.hex` there is the template of `Float`, filled in.
            Some((file_name, text)) => {
                let stdlib = stdlib::is_source(&file_name);
                let text = stdlib::template_instance(&file_name, &text).unwrap_or(text);
                (file_name, text, stdlib)
            }
            // A module that has only tests.
            None if self.tests && self.loader.test_file(path).is_some() => (
                format!("{}.hex", path.last().map_or("", String::as_str)),
                String::new(),
                false,
            ),
            None if self.loader.dir(path) => {
                self.file_state.insert(path.to_vec(), FileState::Dir);
                return FileState::Dir;
            }
            None => match path {
                [name] => match stdlib::module(name) {
                    Some((file_name, text)) => (file_name.to_string(), text.to_string(), true),
                    None => {
                        self.file_state.insert(path.to_vec(), FileState::Missing);
                        return FileState::Missing;
                    }
                },
                _ => {
                    self.file_state.insert(path.to_vec(), FileState::Missing);
                    return FileState::Missing;
                }
            },
        };
        let def = self.load(path, Some(at), file_name, text, stdlib);
        FileState::Done(def)
    }

    /// Reads and resolves the file of the module at `path`, named at `at`;
    /// the prelude has an empty path. Returns the module's definition.
    fn load(
        &mut self,
        path: &[String],
        at: Option<Span>,
        file_name: String,
        text: String,
        stdlib: bool,
    ) -> DefId {
        let id = self.res.file_names.len() as u32;
        let native = (crate::native::package_of(&text).map(str::to_string))
            .filter(|_| !stdlib && self.loader.is_native(path));
        let file = SourceFile::with_base(file_name.clone(), text, self.next_base);
        self.next_base = file.full_span().end + 1;
        self.res.file_names.push(file_name);
        let shown = self.shown_path(path);
        self.res.file_modules.push(shown.clone());
        let package = if stdlib {
            STDLIB_PACKAGE
        } else {
            self.loader.package(path)
        };
        self.res.file_packages.push(package);
        if stdlib {
            self.res.stdlib_files.insert(id);
        }

        // The module of a file is public: its items say what others see.
        let outer_file = std::mem::replace(&mut self.file, id);
        let outer_visibility = std::mem::replace(&mut self.visibility, Visibility::Public);
        let name = path.last().map_or("Prelude", String::as_str);
        let def = self.new_def(name, DefKind::Module, None);
        self.visibility = Visibility::Private;
        // The key it is known by: its path, or apart for a stdlib copy.
        let key = if std::mem::take(&mut self.std_copy) {
            let mut key = vec![STD_COPY.to_string()];
            key.extend(path.iter().cloned());
            key
        } else {
            path.to_vec()
        };
        if !path.is_empty() {
            self.file_state.insert(key.clone(), FileState::Loading(def));
            self.stack.push((key.clone(), at));
        }

        let parsed = parse(&file);
        self.res.diagnostics.extend(parsed.diagnostics);
        // For `hex test`, the module's tests are read with it, in its scope,
        // so they see its private items (stdlib §7).
        let tests = match self.tests && !stdlib {
            true => self.loader.test_file(path),
            false => None,
        }
        .map(|(name, text)| {
            let test_id = self.res.file_names.len() as u32;
            let test_file = SourceFile::with_base(name.clone(), text, self.next_base);
            self.next_base = test_file.full_span().end + 1;
            self.res.file_names.push(name);
            self.res.file_modules.push(shown.clone());
            // Its module's package: every file id has one.
            self.res.file_packages.push(package);
            self.test_files.push((test_file.full_span(), test_id));
            let parsed = parse(&test_file);
            self.res.diagnostics.extend(parsed.diagnostics);
            (test_id, test_file, parsed.module)
        });
        let mut items = parsed.module.items.clone();
        if let Some((_, _, module)) = &tests {
            items.extend(module.items.iter().cloned());
        }
        // A file sees only the prelude, not the scopes of the file using it.
        let outer_scopes = self.scopes.split_off(1);
        // While the prelude is read, what it has defined so far.
        if self.loading_prelude && !path.is_empty() {
            if let Some(prelude) = outer_scopes.first() {
                self.scopes.push(Scope {
                    values: prelude.values.clone(),
                    types: prelude.types.clone(),
                    constructors: prelude.constructors.clone(),
                    modules: prelude.modules.clone(),
                    ..Scope::default()
                });
            }
        }
        let outer_type_vars =
            std::mem::replace(&mut self.type_vars, TypeVars::Implicit(Vec::new()));
        // Nor is it in the nested module that named it.
        let outer_modules = std::mem::take(&mut self.module_stack);
        let outer_test = std::mem::replace(
            &mut self.test_file,
            tests
                .as_ref()
                .map(|(_, file, _)| (file.full_span(), path.to_vec())),
        );
        let members = self.items(&items, true);
        self.test_file = outer_test;
        self.scopes.truncate(1);
        self.scopes.extend(outer_scopes);
        self.type_vars = outer_type_vars;
        self.module_stack = outer_modules;
        self.file = outer_file;
        self.visibility = outer_visibility;

        if stdlib && path == ["Error"] {
            self.res.error_type = members.get(Ns::Type, "t");
        }
        self.res.modules.insert(def, members);
        // The examples in its doc comments run with the tests of the
        // package's own modules, not with those of what it depends on.
        let runs = match stdlib {
            true => self.library.iter().any(|module| path == [module.as_str()]),
            false => package == 0,
        };
        if self.tests && runs && crate::examples::any(&file, &parsed.module) {
            self.with_examples.push(self.res.files.len());
        }
        // `hex test -std -bench` measures `Bench.loop`. A `bench...` in that
        // module is a benchmark only for the library's own run (T239): a
        // package's `hex test -bench` does not load it.
        if self.tests && runs && path == ["Bench"] {
            for item in &parsed.module.items {
                let ItemKind::Let(binding) = &item.kind else {
                    continue;
                };
                let PatternKind::Var(name) = &binding.pattern.kind else {
                    continue;
                };
                if is_function(binding) && is_bench_name(&name.text) {
                    if let Some(&id) = self.res.bindings.get(&name.span) {
                        self.res.benches.push(id);
                    }
                }
            }
        }
        self.res.files.push(LoadedFile {
            id,
            path: path.to_vec(),
            file,
            module: parsed.module,
            def,
            native,
        });
        if let Some((test_id, test_file, module)) = tests {
            let comments = hex_syntax::lex(&test_file).comments;
            for item in &module.items {
                if let ItemKind::Let(binding) = &item.kind {
                    if let PatternKind::Var(name) = &binding.pattern.kind {
                        if !is_function(binding) {
                            continue;
                        }
                        let Some(&id) = self.res.bindings.get(&name.span) else {
                            continue;
                        };
                        if is_test_name(&name.text) {
                            self.res.tests.push(id);
                        } else if is_example_name(&name.text) {
                            let output = match example_output(&test_file, &comments, binding, name)
                            {
                                Ok(output) => Some(output),
                                Err(diagnostic) => {
                                    self.report(diagnostic);
                                    None
                                }
                            };
                            self.res.examples.push(Example { id, output });
                        } else if is_bench_name(&name.text) {
                            self.res.benches.push(id);
                        } else if is_fuzz_name(&name.text) {
                            self.res.fuzzes.push(id);
                        } else if is_verify_name(&name.text) {
                            self.res.verifies.push(id);
                        }
                    }
                }
            }
            self.res.files.push(LoadedFile {
                id: test_id,
                path: path.to_vec(),
                file: test_file,
                module,
                def,
                native: None,
            });
        }
        if !path.is_empty() {
            self.stack.pop();
            self.file_state.insert(key, FileState::Done(def));
        }
        def
    }

    /// For a root test file `x.test.hex`: loads the module `X` and puts its
    /// items in the scope of the root, as `hex test` does by reading the
    /// two files as one (§9). Nothing is reported when there is no `X`.
    fn tested_module(&mut self, root: &SourceFile) {
        let Some(name) = crate::loader::tested_module(root.name()) else {
            return;
        };
        let path = vec![name];
        let FileState::Done(def) = self.file_module(&path, Span::empty(0)) else {
            return;
        };
        self.res.tested = Some(def);
        self.preset = self.res.modules.get(&def).cloned();
        self.test_file = Some((root.full_span(), path));
    }

    /// Reads the examples in the doc comments of the file at `index` of
    /// [`Resolution::files`] as a module of their own, in the package
    /// being tested: they see the module they document as another file
    /// does, by its name and its `pub` items alone (D114).
    fn load_examples(&mut self, index: usize) {
        let loaded = &self.res.files[index];
        let path = loaded.path.clone();
        let name = path.join(".");
        // The same text at another place: a span in an example is a place
        // in the doc comment, in a file that is not the module's own.
        let copy = SourceFile::with_base(loaded.file.name(), loaded.file.text(), self.next_base);
        let found = crate::examples::of_module(&copy, &loaded.module, loaded.file.base(), &name);
        self.next_base = copy.full_span().end + 1;
        let id = self.res.file_names.len() as u32;
        self.res.file_names.push(copy.name().to_string());
        self.res.file_modules.push(format!("{name}.examples"));
        self.res.file_packages.push(0);
        let of_tests = self.res.stdlib_files.contains(&self.res.files[index].id)
            && TEST_MODULES.contains(&loaded_module_name(&path));
        if of_tests {
            self.test_examples.push(id);
        }
        self.res.diagnostics.extend(found.diagnostics);

        let outer_file = std::mem::replace(&mut self.file, id);
        let outer_visibility = std::mem::replace(&mut self.visibility, Visibility::Public);
        let def = self.new_def(&name, DefKind::Module, None);
        self.visibility = Visibility::Private;
        let outer_scopes = self.scopes.split_off(1);
        let outer_type_vars =
            std::mem::replace(&mut self.type_vars, TypeVars::Implicit(Vec::new()));
        let outer_modules = std::mem::take(&mut self.module_stack);
        let outer_test = self.test_file.take();
        let members = self.items(&found.items, true);
        self.test_file = outer_test;
        self.scopes.truncate(1);
        self.scopes.extend(outer_scopes);
        self.type_vars = outer_type_vars;
        self.module_stack = outer_modules;
        self.file = outer_file;
        self.visibility = outer_visibility;

        self.res.modules.insert(def, members);
        for (span, shown) in found.names {
            if let Some(&id) = self.res.bindings.get(&span) {
                self.res.doc_examples.push((id, shown));
            }
        }
        self.res.doc_lines.extend(found.lines);
        self.res.files.push(LoadedFile {
            id,
            path,
            file: copy,
            module: SourceModule {
                doc: None,
                items: found.items,
            },
            def,
            native: None,
        });
    }

    /// Reports that naming `path` at `at` closes a cycle of files.
    fn cycle(&mut self, path: &[String], at: Span) {
        let Some(start) = self.stack.iter().position(|(p, _)| p == path) else {
            return;
        };
        let chain: Vec<(Vec<String>, Option<Span>)> = self.stack[start..].to_vec();
        let chain: Vec<(String, Option<Span>)> = (chain.iter())
            .map(|(p, span)| (self.shown_path(p), *span))
            .collect();
        let names: Vec<String> = chain.iter().map(|(n, _)| format!("`{n}`")).collect();
        let current = &chain.last().expect("the current file").0;
        let target = self.shown_path(path);
        if chain.len() == 1 {
            let file = &self.res.file_names[self.file as usize];
            self.report(
                Diagnostic::error(format!("`{target}` is this file's own module"), at)
                    .with_label(format!("`{file}` is `{target}`"))
                    .with_help(format!("refer to its items without `{target}.`")),
            );
            return;
        }
        let message = match names.as_slice() {
            [a, b] => format!("modules {a} and {b} use each other"),
            [init @ .., last] => {
                format!(
                    "modules {} and {last} use each other in a cycle",
                    init.join(", ")
                )
            }
            [] => unreachable!("the chain has the current file"),
        };
        let mut diagnostic = Diagnostic::error(message, at)
            .with_label(format!("`{current}` uses `{target}` here"))
            .with_help(
                "a module is checked after the modules it uses, so they cannot form a cycle; \
                 move what they share into another module",
            );
        for window in chain.windows(2) {
            let ((user, _), (used, span)) = (&window[0], &window[1]);
            if let Some(span) = span {
                diagnostic =
                    diagnostic.with_secondary(*span, format!("`{user}` uses `{used}` here"));
            }
        }
        self.report(diagnostic);
    }

    fn unresolved(&mut self, ns: Ns, name: &str, span: Span) {
        if self.scopes.iter().any(|scope| scope.opened) {
            return;
        }
        // Defined further down, or by the very `let` or `type` this use is
        // in (as in `let x = x + 1`, where the pattern comes first).
        let later = self.scopes.iter().rev().find_map(|scope| {
            scope.later.iter().find(|l| {
                let inside = l.item.start <= span.start && span.end <= l.item.end;
                l.ns == ns && l.name == name && (l.span.start > span.start || inside)
            })
        });
        if let Some(later) = later {
            let diagnostic = self.later_error(ns, name, span, later);
            self.report(diagnostic);
            return;
        }
        let word = ns.word();
        if let Some(diagnostic) = self.moved_error(ns, name, span) {
            self.report(diagnostic);
            return;
        }
        if ns == Ns::Value {
            if let Some(diagnostic) = removed_json(name, span) {
                self.report(diagnostic.with_whole(span));
                return;
            }
        }
        let mut diagnostic = Diagnostic::error(format!("cannot find {word} `{name}`"), span)
            .with_label("not found in this scope");
        if let Some(help) = self.suggestion(ns, name) {
            if let Some(near) = suggested_name(&help) {
                diagnostic = diagnostic.with_fix(format!("Change to `{near}`"), vec![(span, near)]);
            }
            diagnostic = diagnostic.with_help(help);
        }
        self.report(diagnostic);
    }

    /// What to say of `name`, not found, when it is one of the error types
    /// that were global before they moved to `Fs`, `Flag` and `Http`, or
    /// one of their constructors: where it is now, as this file names it.
    fn moved_error(&mut self, ns: Ns, name: &str, span: Span) -> Option<Diagnostic> {
        let (module, ty, _) = MOVED_ERRORS.iter().find(|(_, ty, constructors)| match ns {
            Ns::Type => *ty == name,
            Ns::Constructor => constructors.contains(&name),
            Ns::Value | Ns::Module => false,
        })?;
        let word = ns.word();
        let moved = match ns {
            Ns::Type => format!("`{name}` moved to the built-in module `{module}`"),
            _ => format!("`{name}` moved to the built-in module `{module}` with its type, `{ty}`"),
        };
        let diagnostic = Diagnostic::error(format!("cannot find {word} `{name}`"), span);
        Some(match self.built_in_here(module) {
            Some(here) => {
                let full = format!("{here}.{name}");
                let open = match ns {
                    Ns::Constructor => format!(", or put `open {here}` above"),
                    _ => String::new(),
                };
                diagnostic
                    .with_label(format!("now in `{here}`"))
                    .with_fix(format!("Change to `{full}`"), vec![(span, full.clone())])
                    .with_help(format!("{moved}: write `{full}`{open}"))
            }
            None => {
                let path = stdlib::path(module).unwrap_or_default();
                diagnostic
                    .with_label(format!("now in the built-in module `{module}`"))
                    .with_help(format!(
                        "{moved}, and `{module}` here is another module; give the built-in one \
                         a name in `[modules]` of `hex.toml`, as in `Hex{module} = \"{path}\"`, \
                         and write `Hex{module}.{name}`"
                    ))
            }
        })
    }

    /// The name by which the file being resolved reaches the built-in
    /// module `module`: its usual name, or the one `[modules]` of the
    /// package's `hex.toml` gives it when the usual name is another
    /// module here. Nothing is loaded to find out.
    fn built_in_here(&mut self, module: &str) -> Option<String> {
        let importer = self.package_of(self.file);
        if importer == STDLIB_PACKAGE {
            return Some(module.to_string());
        }
        let own: Vec<String> = (self.package_prefix().into_iter())
            .chain([module.to_string()])
            .collect();
        let hidden = self.find(Ns::Module, module).is_some()
            || self.loader.dependency(importer, module).is_some()
            || (self.loader.built_in(importer, module)).is_some_and(|other| other != module)
            || match self.loader.file(&own) {
                Some((file_name, _)) => !stdlib::is_source(&file_name),
                None => self.loader.dir(&own),
            };
        if hidden {
            return self.loader.built_in_name(importer, module);
        }
        Some(module.to_string())
    }

    fn later_error(&self, ns: Ns, name: &str, span: Span, later: &Later) -> Diagnostic {
        // A module's own file names an item of its test file (D267 (ad)).
        if let Some(diagnostic) = self.test_only(later.span, self.file, ns, name, span) {
            return diagnostic;
        }
        let inside = later.item.start <= span.start && span.end <= later.item.end;
        let in_else = later
            .else_block
            .is_some_and(|block| block.start <= span.start && span.end <= block.end);
        match (ns, inside) {
            (Ns::Value, true) if in_else => {
                Diagnostic::error(format!("`{name}` is not bound in the `else` block"), span)
                    .with_label("not bound here")
                    .with_secondary(later.span, "bound only when the pattern matches")
                    .with_help("the `else` block runs when the pattern does not match")
            }
            (Ns::Value, true) if !later.function => {
                Diagnostic::error(format!("`{name}` is used in its own definition"), span)
                    .with_label("not defined yet")
                    .with_secondary(later.span, "defined here")
                    .with_help("only functions can refer to themselves, with `let rec`")
            }
            (Ns::Value, true) => {
                Diagnostic::error(format!("`{name}` is used in its own definition"), span)
                    .with_label("not defined yet")
                    .with_secondary(later.span, "defined here")
                    .with_help(format!(
                        "to let `{name}` call itself, write `let rec {name} = ...`"
                    ))
            }
            (Ns::Type, true) if self.spreading => {
                Diagnostic::error(format!("type `{name}` spreads itself"), span)
                    .with_label(format!("copies the fields of `{name}` into `{name}`"))
                    .with_secondary(later.span, "defined here")
                    .with_help("a record cannot include its own fields; remove this spread")
            }
            (Ns::Type, true) => Diagnostic::error(format!("type `{name}` refers to itself"), span)
                .with_label("not defined yet")
                .with_secondary(later.span, "defined here")
                .with_help(format!(
                    "recursive types need `rec`: `type rec {name} = ...`"
                )),
            _ => {
                let help = match ns {
                    Ns::Value => format!(
                        "move `{name}` above this use, or define both together with \
                         `let rec ... and ...`"
                    ),
                    Ns::Type => format!(
                        "move `{name}` above this use, or define both together with \
                         `type rec ... and ...`"
                    ),
                    Ns::Constructor => {
                        format!("move the type that defines `{name}` above this use")
                    }
                    Ns::Module => format!("move module `{name}` above this use"),
                };
                Diagnostic::error(format!("`{name}` is defined later in this file"), span)
                    .with_label("used before its definition")
                    .with_secondary(later.span, "defined here")
                    .with_help(help)
            }
        }
    }

    /// A likely intended name: a near spelling in the same namespace, or
    /// the same name in another namespace.
    fn suggestion(&self, ns: Ns, name: &str) -> Option<String> {
        let mut capitalized = name.to_string();
        if let Some(first) = capitalized.get_mut(0..1) {
            first.make_ascii_uppercase();
        }
        match ns {
            Ns::Value if self.find(Ns::Constructor, &capitalized).is_some() => {
                return Some(format!(
                    "constructors start with an uppercase letter: `{capitalized}`"
                ));
            }
            Ns::Value if self.find(Ns::Type, name).is_some() => {
                return Some(format!("`{name}` is a type, not a value"));
            }
            Ns::Type if self.find(Ns::Value, name).is_some() => {
                return Some(format!("`{name}` is a value, not a type"));
            }
            _ => {}
        }
        let file_module = matches!(
            self.file_state.get(&vec![name.to_string()]),
            Some(FileState::Done(_) | FileState::Dir)
        );
        if ns != Ns::Module
            && (file_module
                || self.find(Ns::Module, name).is_some()
                || STDLIB_MODULES.contains(&name))
        {
            let word = ns.word();
            return Some(format!(
                "`{name}` is a module, not a {word}; name one of its items, as in `{name}.x`"
            ));
        }
        let mut candidates: Vec<&str> = Vec::new();
        for scope in &self.scopes {
            candidates.extend(scope.get(ns).iter().map(|(n, _)| n.as_str()));
        }
        closest(name, candidates).map(|c| format!("did you mean `{c}`?"))
    }

    // Items.

    /// The items of a file or `module`, which are its members.
    fn items(&mut self, items: &[Item], top_level: bool) -> Members {
        let mut scope = Scope::default();
        if let Some(tested) = self.preset.take() {
            scope.values = tested.values;
            scope.types = tested.types;
            scope.constructors = tested.constructors;
            scope.modules = tested.modules;
        }
        self.scopes.push(scope);
        for item in items {
            self.collect_later(item);
        }
        self.deferred_types.push(Vec::new());
        self.later_derives.push(Vec::new());
        for item in items {
            self.item(item, top_level);
        }
        for path in self.deferred_types.pop().expect("pushed above") {
            self.use_path(Ns::Type, &path);
        }
        for name in self.later_derives.pop().expect("pushed above") {
            if let Some(id) = self.derive_name(std::slice::from_ref(&name)) {
                self.res.attr_derive_uses.insert(name.span, id);
            }
        }
        self.note_shared_ctor_names();
        self.scopes.pop().expect("pushed above").members()
    }

    /// Records the constructor names that more than one visible
    /// constructor has here (D331 (2)).
    fn note_shared_ctor_names(&mut self) {
        let mut seen: HashMap<&str, DefId> = HashMap::new();
        let mut shared: Vec<String> = Vec::new();
        for scope in &self.scopes {
            for (name, id) in &scope.constructors {
                match seen.get(name.as_str()) {
                    Some(other) if other != id => shared.push(name.clone()),
                    Some(_) => {}
                    None => {
                        seen.insert(name, *id);
                    }
                }
            }
        }
        if !shared.is_empty() {
            let file = self.file;
            self.res
                .shared_ctor_names
                .entry(file)
                .or_default()
                .extend(shared);
        }
    }

    /// Records the names `item` defines, so that a use above it can say
    /// "defined later" instead of "cannot find".
    fn collect_later(&mut self, item: &Item) {
        let mut later = Vec::new();
        let mut function = false;
        let mut else_block = None;
        match &item.kind {
            ItemKind::Let(binding) => {
                function = is_function(binding);
                else_block = binding.else_block.as_ref().map(|block| block.span);
                for name in pattern_names(&binding.pattern) {
                    later.push((Ns::Value, name));
                }
            }
            ItemKind::LetRec(bindings) => {
                later.extend(bindings.iter().map(|b| (Ns::Value, b.name.clone())));
            }
            ItemKind::LetDecl { name, .. } => later.push((Ns::Value, name.clone())),
            ItemKind::Type(type_item) => {
                for def in &type_item.defs {
                    later.push((Ns::Type, def.name.clone()));
                    if let TypeBody::Variant(constructors) = &def.body {
                        later.extend(
                            constructors
                                .iter()
                                .map(|c| (Ns::Constructor, c.name.clone())),
                        );
                    }
                }
            }
            _ => {}
        }
        let scope = self.scope();
        for (ns, name) in later {
            scope.later.push(Later {
                ns,
                span: name.span,
                name: name.text,
                item: item.span,
                function,
                else_block,
            });
        }
    }

    fn item(&mut self, item: &Item, top_level: bool) {
        // Each top-level item gets its own implicit type variables (D5);
        // the operations of an `impl` share those of its type (T99).
        if !matches!(self.self_type, SelfType::Impl(_)) {
            self.type_vars = TypeVars::Implicit(Vec::new());
        }
        let outer = std::mem::replace(&mut self.visibility, item.visibility);
        match &item.kind {
            ItemKind::Let(binding) => {
                self.let_binding(binding, top_level, item.doc);
                // A stdlib function written in Hex may mark its parameters
                // too, as `Task.spawn` does.
                if self.res.stdlib_files.contains(&self.file) {
                    if let PatternKind::Var(name) = &binding.pattern.kind {
                        if let Some(&id) = self.res.bindings.get(&name.span) {
                            self.stdlib_marks(item, id);
                        }
                    }
                }
            }
            ItemKind::LetRec(bindings) => {
                self.let_rec(bindings, top_level);
                let stdlib = self.res.stdlib_files.contains(&self.file);
                for binding in bindings {
                    if let Some(&id) = self.res.bindings.get(&binding.name.span) {
                        self.note_doc(id, item.doc);
                        if stdlib {
                            self.value_params(id, None, Some(&binding.value));
                        }
                    }
                }
            }
            ItemKind::LetDecl {
                name,
                annotation,
                bounds,
            } => {
                self.type_expr(annotation);
                for bound in bounds {
                    self.type_var(&bound.var);
                    self.trait_use(&bound.trait_name);
                }
                let id = self.define(
                    Ns::Value,
                    name,
                    DefKind::Value {
                        mutable: false,
                        top_level,
                    },
                );
                self.note_doc(id, item.doc);
                if self.res.stdlib_files.contains(&self.file) {
                    self.stdlib_marks(item, id);
                }
            }
            ItemKind::Type(type_item) => {
                self.type_item(type_item);
                // Each type of a `type rec` with its own derives (R25,
                // D368).
                for view in item.type_views() {
                    if let ItemKind::Type(type_item) = &view.kind {
                        // An argument of an attribute may name the type's
                        // own `'a`.
                        let params = (type_item.defs.iter().flat_map(|def| &def.params))
                            .filter_map(|p| {
                                Some((p.text.clone(), *self.res.bindings.get(&p.span)?))
                            })
                            .collect();
                        self.type_vars = TypeVars::Implicit(params);
                        self.derive_names(&view, type_item);
                        self.type_vars = TypeVars::Implicit(Vec::new());
                        self.derived_values(&view, type_item);
                    }
                }
                for def in &type_item.defs {
                    if let Some(&id) = self.res.bindings.get(&def.name.span) {
                        self.note_doc(id, item.doc);
                    }
                }
            }
            ItemKind::Module { name, items } => {
                let id = self.new_def(&name.text, DefKind::Module, Some(name.span));
                self.note_doc(id, item.doc);
                self.module_stack.push(id);
                let members = self.items(items, top_level);
                self.module_stack.pop();
                self.res.modules.insert(id, members);
                self.scope().modules.push((name.text.clone(), id));
            }
            ItemKind::Trait {
                name,
                params,
                members,
            } => {
                self.trait_item(name, params, members);
                if let Some(&id) = self.res.bindings.get(&name.span) {
                    self.note_doc(id, item.doc);
                }
            }
            ItemKind::Impl {
                trait_ref,
                for_type,
                bounds,
                items,
            } => {
                self.trait_use(&trait_ref.path);
                trait_ref.args.iter().for_each(|arg| self.type_expr(arg));
                self.type_expr(for_type);
                for bound in bounds {
                    self.type_var(&bound.var);
                    self.trait_use(&bound.trait_name);
                }
                // `self` is written without a declaration, so it has no span.
                let self_id = self.new_def("self", DefKind::TypeVar, None);
                self.res.impls.insert(
                    trait_ref.span,
                    ImplInfo {
                        self_type: self_id,
                        module: self.module_stack.last().copied(),
                    },
                );
                let outer = std::mem::replace(&mut self.self_type, SelfType::Impl(self_id));
                self.items(items, top_level);
                self.self_type = outer;
            }
            ItemKind::Derive(derive) => self.derive_item(derive, item.visibility, top_level),
            ItemKind::Open(path) => self.open(path, false),
            ItemKind::Include(path) => self.open(path, true),
        }
        self.labeled_args(item);
        self.visibility = outer;
    }

    /// `derive Trait for record where 'field: Trait = { ... }` (D329,
    /// T406): `self` and `'field` are its type variables, shared by its
    /// items as an `impl`'s are; its items are not members of the module.
    /// It is written in the module of its trait, one block per shape.
    fn derive_item(&mut self, derive: &DeriveItem, visibility: Visibility, top_level: bool) {
        let trait_ref = &derive.trait_ref;
        self.trait_use(&trait_ref.path);
        trait_ref.args.iter().for_each(|arg| self.type_expr(arg));
        let trait_def = self.res.uses.get(&trait_ref.path.last().span).copied();
        // Written without a declaration, so without a span.
        let self_id = self.new_def("self", DefKind::TypeVar, None);
        let field_id = self.new_def("'field", DefKind::TypeVar, None);
        let outer_vars = std::mem::replace(
            &mut self.type_vars,
            TypeVars::Implicit(vec![("'field".to_string(), field_id)]),
        );
        for bound in &derive.bounds {
            if bound.var.text != "'field" {
                let var = &bound.var.text;
                self.report(
                    Diagnostic::error(
                        format!("`{var}` is not a variable of a derive"),
                        bound.var.span,
                    )
                    .with_label("a derive has only `'field`")
                    .with_help(
                        "a derive's `where` says what each field's type needs, as in \
                         `where 'field: Encode`",
                    ),
                );
                self.trait_use(&bound.trait_name);
                continue;
            }
            self.type_var(&bound.var);
            self.trait_use(&bound.trait_name);
        }
        let head = derive.head;
        let module = self.module_stack.last().copied();
        // One written away from its trait counts for no trait.
        let trait_def = trait_def.filter(|t| self.derive_place(*t, derive, module, head));
        let outer = std::mem::replace(&mut self.self_type, SelfType::Impl(self_id));
        let outer_derive = std::mem::replace(&mut self.in_derive, true);
        let outer_names = std::mem::take(&mut self.deferred_derives);
        self.items(&derive.items, top_level);
        self.in_derive = outer_derive;
        let names = std::mem::replace(&mut self.deferred_derives, outer_names);
        if let Some(deferred) = self.later_derives.last_mut() {
            deferred.extend(names);
        }
        self.self_type = outer;
        self.type_vars = outer_vars;
        let members = (derive.items.iter())
            .filter_map(|item| match &item.kind {
                ItemKind::Let(Let {
                    pattern:
                        Pattern {
                            kind: PatternKind::Var(name),
                            ..
                        },
                    ..
                }) => (self.res.bindings.get(&name.span)).map(|id| (name.text.clone(), *id)),
                _ => None,
            })
            .collect();
        let bounds = (derive.bounds.iter())
            .filter(|b| b.var.text == "'field")
            .filter_map(|b| self.res.uses.get(&b.trait_name.last().span).copied())
            .collect();
        let attributes = self.derive_attributes(derive);
        self.res.user_derives.insert(
            trait_ref.span,
            DeriveDecl {
                trait_def,
                shape: derive.shape,
                self_type: self_id,
                field_type: field_id,
                module,
                file: self.file,
                package: self.package_of(self.file),
                visibility,
                span: head,
                members,
                bounds,
                attributes,
            },
        );
    }

    /// The attributes of a derive block: its `let`s marked
    /// `@attribute(Type)`, `Constructor`, `Field` or `OptionalField`
    /// (D329 point 4), none named like a decorator of the language (D178).
    fn derive_attributes(&mut self, derive: &DeriveItem) -> Vec<DeriveAttr> {
        let mut out: Vec<DeriveAttr> = Vec::new();
        for item in &derive.items {
            let Some(marker) = (item.decorators.iter())
                .find(|d| matches!(d.name.segments.as_slice(), [n] if n.text == "attribute"))
            else {
                continue;
            };
            let ItemKind::Let(Let {
                pattern:
                    Pattern {
                        kind: PatternKind::Var(name),
                        ..
                    },
                ..
            }) = &item.kind
            else {
                continue;
            };
            let Some(&def) = self.res.bindings.get(&name.span) else {
                continue;
            };
            let mut places = Vec::new();
            for arg in marker.args.iter().flatten() {
                let place = match &arg.kind {
                    ExprKind::Constructor(path) if path.segments.len() == 1 => {
                        AttrPlace::of(&path.last().text)
                    }
                    _ => None,
                };
                match place {
                    Some(place) if !places.contains(&place) => places.push(place),
                    Some(_) => {}
                    None => self.report(
                        Diagnostic::error("`@attribute` names the places it goes", arg.span)
                            .with_label("not a place")
                            .with_help(
                                "write `Type`, `Constructor`, `Field` or `OptionalField`, as in \
                                 `@attribute(Field)`",
                            ),
                    ),
                }
            }
            if marker.args.as_ref().is_none_or(|a| a.is_empty()) {
                self.report(
                    Diagnostic::error("`@attribute` needs the places it goes", marker.span)
                        .with_label("no place given")
                        .with_help("write `@attribute(Field)`, or `Type`, `Constructor` or `OptionalField`"),
                );
                continue;
            }
            let text = &name.text;
            if is_language_decorator(text) {
                self.report(
                    Diagnostic::error(
                        format!("an attribute cannot be named `{text}`"),
                        name.span,
                    )
                    .with_label(format!("`@{text}` is a decorator of the language"))
                    .with_help("give the attribute another name: `@` with this name always means the language's (D178)"),
                );
                continue;
            }
            out.push(DeriveAttr {
                name: text.clone(),
                def,
                places,
                span: name.span,
            });
        }
        out
    }

    /// A derive goes in the module of its trait (D329 point 6), so two
    /// derives never implement one trait; and it has one block per shape.
    /// `false` when it is written away from its trait.
    fn derive_place(
        &mut self,
        trait_def: DefId,
        derive: &DeriveItem,
        module: Option<DefId>,
        head: Span,
    ) -> bool {
        let def = self.res.def(trait_def).clone();
        let name = &derive.trait_ref.path.last().text;
        let home = def.file == self.file && self.res.enclosing.get(&trait_def) == Some(&module);
        if !home {
            let mut diagnostic = Diagnostic::error(
                format!("a derive of `{name}` is written beside its trait"),
                head,
            )
            .with_label(format!("`{name}` is declared in another module"))
            .with_help(format!(
                "move this derive into the module of `trait {name}`; for one type, write \
                 `impl {name} for ... = {{ ... }}` instead"
            ));
            if let Some(span) = def.span {
                diagnostic = diagnostic.with_secondary(span, "the trait is declared here");
            }
            self.report(diagnostic);
            return false;
        }
        let shape = derive.shape;
        let earlier = (self.res.user_derives.values())
            .find(|d| d.trait_def == Some(trait_def) && d.shape == shape)
            .map(|d| d.span);
        if let Some(first) = earlier {
            let word = shape.word();
            self.report(
                Diagnostic::error(format!("`{name}` is derived twice for a {word}"), head)
                    .with_label("a second block for the same shape")
                    .with_secondary(first, "the first one")
                    .with_help(format!(
                        "a derive has one block per shape: merge them into one `derive {name} \
                         for {word}`"
                    )),
            );
        }
        true
    }

    /// Resolves the names in `@deriving(...)` of a type and the derives its
    /// attributes are named after, as in `@Json.key` (D151): like any
    /// other name (D144), so a module is loaded because a derive names it
    /// (D138). The checker tells which are derives. An attribute without a
    /// dot, as `@key`, belongs to the one derive of the type that has it
    /// (D177), unless it is a decorator of the language.
    fn derive_names(&mut self, item: &Item, type_item: &TypeItem) {
        for path in deriving_paths(&item.decorators) {
            if let Some(id) = self.derive_name(&path.segments) {
                if self.derive_visible(id, path) {
                    self.res.derive_uses.insert(path.span, id);
                }
            }
        }
        let fields = type_item.defs.iter().flat_map(|def| match &def.body {
            TypeBody::Record(entries) => entries.iter().collect::<Vec<_>>(),
            TypeBody::Variant(constructors) => constructors
                .iter()
                .filter_map(|c| match &c.payload {
                    Some(Payload::Record(entries)) => Some(entries),
                    _ => None,
                })
                .flatten()
                .collect(),
            TypeBody::Alias(_) => Vec::new(),
        });
        let field_decorators = fields.filter_map(|entry| match entry {
            RecordEntry::Field(field) => Some(&field.decorators),
            _ => None,
        });
        let constructor_decorators = type_item.defs.iter().flat_map(|def| match &def.body {
            TypeBody::Variant(constructors) => {
                constructors.iter().flat_map(|c| &c.decorators).collect()
            }
            _ => Vec::new(),
        });
        let decorators: Vec<&Decorator> = item
            .decorators
            .iter()
            .chain(constructor_decorators)
            .chain(field_decorators.flatten())
            .collect();
        let derives = self.res.derives(&item.decorators);
        // A derive written in Hex, or one not known yet: its attributes
        // are calls, whose arguments are expressions (T409).
        let user = (deriving_paths(&item.decorators))
            .filter_map(|path| self.res.derive_uses.get(&path.span))
            .any(|id| matches!(self.res.derive_of(*id), None | Some(Derive::User(_))));
        for decorator in decorators {
            let segments = &decorator.name.segments;
            if is_namespaced(decorator) {
                let namespace = &segments[..segments.len() - 1];
                if let Some(id) = self.derive_name(namespace) {
                    self.res.attribute_uses.insert(decorator.span, id);
                    self.type_args(decorator, id);
                    if matches!(self.res.derive_of(id), None | Some(Derive::User(_))) {
                        self.attribute_args(decorator);
                    }
                    if self.file == 0 {
                        let name = segments.last().expect("namespaced");
                        self.res.short_attributes.insert(name.span, id);
                    }
                }
                continue;
            }
            // A short attribute (D177): the one derive of the type that
            // has it. None, or more than one, the checker reports.
            let [name] = segments.as_slice() else {
                continue;
            };
            if is_language_decorator(&name.text) {
                continue;
            }
            let owners = self.res.short_owners(&derives, &name.text);
            let builtin = (owners.iter()).any(|(_, d, _)| !matches!(d, Derive::User(_)));
            if let [(id, _, _)] = owners[..] {
                self.res.attribute_uses.insert(decorator.span, id);
                self.type_args(decorator, id);
                if self.file == 0 {
                    self.res.short_attributes.insert(name.span, id);
                }
            } else if owners.is_empty() {
                self.late_attributes.push(LateAttribute {
                    derives: (deriving_paths(&item.decorators))
                        .filter_map(|path| {
                            Some((*self.res.derive_uses.get(&path.span)?, path.span))
                        })
                        .collect(),
                    name: name.clone(),
                    span: decorator.span,
                    root: self.file == 0,
                });
            }
            if user && !builtin {
                self.attribute_args(decorator);
            }
        }
    }

    /// What was resolved, once every file is read: the derives written in
    /// Hex are all known then, so each short attribute that had no owner
    /// where its type is gets the one the checker will find.
    fn done(mut self) -> Resolution {
        for late in std::mem::take(&mut self.late_attributes) {
            let derives: Vec<_> = (late.derives.iter())
                .filter_map(|(id, at)| Some((*id, self.res.derive_of(*id)?, *at)))
                .collect();
            let owners = self.res.short_owners(&derives, &late.name.text);
            if let [(id, _, _)] = owners[..] {
                self.res.attribute_uses.insert(late.span, id);
                if late.root {
                    self.res.short_attributes.insert(late.name.span, id);
                }
            }
        }
        self.res
    }

    /// The arguments of an attribute of a derive written in Hex, which is
    /// checked as a call (D329 point 4): names in them are values, as in
    /// `@check(isEmail)`.
    fn attribute_args(&mut self, decorator: &Decorator) {
        for arg in decorator.args.iter().flatten() {
            self.expr(arg);
        }
        for arg in &decorator.labeled {
            self.expr(&arg.value);
        }
        self.labeled_ok.insert(decorator.span);
    }

    /// A labeled argument in a decorator that is not an attribute of a
    /// derive written in Hex (T458): the language's decorators and the
    /// attributes of built-in derives take none.
    fn labeled_args(&mut self, item: &Item) {
        let mut decorators: Vec<&Decorator> = item.decorators.iter().collect();
        if let ItemKind::Type(type_item) = &item.kind {
            for def in &type_item.defs {
                decorators.extend(&def.decorators);
                let entries: Vec<&RecordEntry> = match &def.body {
                    TypeBody::Record(entries) => entries.iter().collect(),
                    TypeBody::Variant(constructors) => {
                        for c in constructors {
                            decorators.extend(&c.decorators);
                        }
                        (constructors.iter())
                            .filter_map(|c| match &c.payload {
                                Some(Payload::Record(entries)) => Some(entries),
                                _ => None,
                            })
                            .flatten()
                            .collect()
                    }
                    TypeBody::Alias(_) => Vec::new(),
                };
                for entry in entries {
                    if let RecordEntry::Field(field) = entry {
                        decorators.extend(&field.decorators);
                    }
                }
            }
        }
        for decorator in decorators {
            let Some(first) = decorator.labeled.first() else {
                continue;
            };
            if self.labeled_ok.contains(&decorator.span) {
                continue;
            }
            let name: Vec<&str> = (decorator.name.segments.iter())
                .map(|n| n.text.as_str())
                .collect();
            let name = name.join(".");
            self.report(
                Diagnostic::error(format!("`@{name}` takes no labeled arguments"), first.span)
                    .with_label("a labeled argument")
                    .with_help(
                        "only an attribute of a derive written in Hex takes labeled arguments; \
                         remove it",
                    ),
            );
        }
    }

    /// Whether this file may ask for the derive written in Hex that `id`
    /// names, if it is one (D329 point 6): a derive is private to its
    /// file unless it is `pub(package)` or `pub`, whatever its trait is.
    /// Reports it when not.
    fn derive_visible(&mut self, id: DefId, path: &Path) -> bool {
        let Some(Derive::User(trait_def)) = self.res.user_derive_of(id) else {
            return true;
        };
        let blocks: Vec<DeriveDecl> = (self.res.derive_blocks(trait_def).into_iter())
            .cloned()
            .collect();
        let seen = |r: &Self, d: &DeriveDecl| match d.visibility {
            _ if d.file == r.file => true,
            Visibility::Private => false,
            Visibility::Public => true,
            Visibility::Package => r.package_of(d.file) == r.package_of(r.file),
        };
        if blocks.iter().any(|d| seen(self, d)) {
            return true;
        }
        let Some(first) = blocks.first() else {
            return true;
        };
        let text: Vec<&str> = path.segments.iter().map(|n| n.text.as_str()).collect();
        let text = text.join(".");
        let name = &self.res.def(trait_def).name;
        let file = &self.res.file_names[first.file as usize];
        let (label, help) = match first.visibility {
            Visibility::Package => (
                "its derive is `pub(package)`".to_string(),
                format!(
                    "only modules of its package can ask for it; `{file}` can mark it \
                     `pub derive {name} for ...` to export it"
                ),
            ),
            _ => (
                "its derive is not `pub`".to_string(),
                format!(
                    "`{file}` can mark it `pub derive {name} for ...`; or implement `{name}` \
                     for this type with `impl`"
                ),
            ),
        };
        self.report(
            Diagnostic::error(
                format!("the derive `{text}` is private to `{file}`"),
                path.span,
            )
            .with_label(label)
            .with_help(help),
        );
        false
    }

    /// What the derive name `segments` stands for: a trait or a module,
    /// looked for as a module name is.
    fn derive_name(&mut self, segments: &[Name]) -> Option<DefId> {
        let [name] = segments else {
            let id = self.module(segments)?;
            let last = segments.last()?;
            self.note_module(last, id);
            if self.res.defs[id.0 as usize].kind == DefKind::Trait {
                self.res.uses.insert(last.span, id);
            }
            return Some(id);
        };
        let id = match self.find(Ns::Module, &name.text) {
            Some(id) => id,
            None => match self.rooted(std::slice::from_ref(&name.text), name.span) {
                FileState::Done(id) | FileState::Loading(id) => id,
                FileState::Dir if self.main_module(name).is_some() => self.main_module(name)?,
                FileState::Dir => {
                    let text = &name.text;
                    self.report(
                        Diagnostic::error(format!("`{text}` is a package of modules"), name.span)
                            .with_label("not a derive")
                            .with_help(
                                "a derive is a trait, or a module that declares one, \
                                 as in `@deriving(Json)`",
                            ),
                    );
                    return None;
                }
                FileState::Missing => {
                    let text = &name.text;
                    let mut candidates: Vec<&str> = Derive::NAMES.to_vec();
                    candidates.extend(
                        self.scopes
                            .iter()
                            .flat_map(|scope| scope.modules.iter())
                            .filter(|(_, id)| self.res.defs[id.0 as usize].kind == DefKind::Trait)
                            .map(|(n, _)| n.as_str()),
                    );
                    let help = match closest(text, candidates) {
                        Some(c) => format!("did you mean `{c}`?"),
                        None => "the derives are `From`, `Json`, `Sql`, `Flag`, `Http.Route`, \
                             `Query.Table` and `Http.Contract` (§8)"
                            .to_string(),
                    };
                    self.report(
                        Diagnostic::error(format!("cannot find derive `{text}`"), name.span)
                            .with_label("not found")
                            .with_help(help),
                    );
                    return None;
                }
            },
        };
        self.note_module(name, id);
        if self.res.defs[id.0 as usize].kind == DefKind::Trait {
            self.res.uses.insert(name.span, id);
        }
        Some(id)
    }

    /// The arguments of `decorator`, an attribute of the derive `derive`,
    /// that name a type (`ArgKind::Type`), as `user` in
    /// `@Query.Table.references(user)`: resolved as types are, after the
    /// last item of the list, so the type may be declared below (D186).
    fn type_args(&mut self, decorator: &Decorator, derive: DefId) {
        let Some(derive) = self.res.derive_of(derive) else {
            return;
        };
        let name = decorator.name.last().text.as_str();
        let Some(kinds) = (derive.attributes().iter())
            .find(|s| s.name == name)
            .and_then(|s| s.args)
        else {
            return;
        };
        for (arg, kind) in decorator.args.iter().flatten().zip(kinds) {
            if let (AttrArg::Type, ExprKind::Var(path)) = (kind, &arg.kind) {
                // Named once the list of items is read (D186).
                match self.deferred_types.last_mut() {
                    Some(deferred) => deferred.push(path.clone()),
                    None => self.use_path(Ns::Type, path),
                }
            }
        }
    }

    /// The names a derive of the reflection layer adds to the module of
    /// each type of `type_item` (D150 tier 3): `users` and `userInsert` of
    /// `@deriving(Query.Table)` (T179). They are declared with the type's
    /// visibility, and the checker gives them their types.
    fn layer_names(
        &mut self,
        item: &Item,
        type_item: &TypeItem,
        derive: Derive,
        id: DefId,
        at: Span,
    ) {
        let Some(deriver) = crate::reflect::deriver(derive) else {
            return;
        };
        // The literal arguments of the derive's attributes on the type.
        let mut attrs = Vec::new();
        for decorator in &item.decorators {
            if self.res.attribute_uses.get(&decorator.span) != Some(&id) {
                continue;
            }
            let args: Option<Vec<Value>> = (decorator.args.iter().flatten())
                .map(|arg| match &arg.kind {
                    ExprKind::String(text) => Some(Value::String(text.clone())),
                    ExprKind::Int { digits, .. } => {
                        digits.replace('_', "").parse().ok().map(Value::Int)
                    }
                    ExprKind::Bool(b) => Some(Value::Bool(*b)),
                    _ => None,
                })
                .collect();
            if let Some(args) = args {
                attrs.push(Attr {
                    name: decorator.name.last().text.clone(),
                    written: String::new(),
                    args,
                });
            }
        }
        for def in &type_item.defs {
            for new in crate::reflect::new_names(deriver, &def.name.text, &attrs) {
                let name = new.name.clone();
                let kind = match new.kind {
                    NewKind::Value { .. } => {
                        self.derived_clash(&name, def.name.span, Some((derive, at)));
                        DefKind::Value {
                            mutable: false,
                            top_level: true,
                        }
                    }
                    NewKind::Type => {
                        self.derived_type_clash(&name, derive, at);
                        DefKind::Type
                    }
                };
                let new_id = self.new_def(&name, kind, None);
                let ns = if kind == DefKind::Type {
                    Ns::Type
                } else {
                    Ns::Value
                };
                self.scope().names(ns).push((name, new_id));
                self.res.derived_names.insert(
                    new_id,
                    DerivedName {
                        type_span: def.name.span,
                        derive,
                        role: new.role,
                        kind: new.kind,
                    },
                );
            }
        }
    }

    /// Reports a type of this scope named as one a derive adds, written
    /// above it.
    fn derived_type_clash(&mut self, name: &str, derive: Derive, at: Span) {
        let found = self.scope().types.iter().rev().find(|(n, _)| n == name);
        let found = found.map(|&(_, id)| id);
        let Some(first) = found.and_then(|id| self.res.defs[id.0 as usize].span) else {
            return;
        };
        let by = derive.name();
        self.report(
            Diagnostic::error(
                format!("`@deriving({by})` writes the type `{name}`, defined above"),
                at,
            )
            .with_label(format!("writes `{name}`"))
            .with_secondary(first, "defined here")
            .with_help(format!(
                "rename that `{name}`: the derive writes it for its type"
            )),
        );
    }

    /// The functions `@deriving(Sql)` writes (T132): `toSql` and `fromSql`
    /// for a type `t`, `createToSql` and `createFromSql` for `create`. The
    /// checker gives them their types. Their module is the one the derive
    /// names, loaded by [`Resolver::derive_names`]. `@deriving(Json)` wrote
    /// such functions too until D329.
    fn derived_values(&mut self, item: &Item, type_item: &TypeItem) {
        let mut done = Vec::new();
        for (id, derive, at) in self.res.derives(&item.decorators) {
            let (to, from) = match derive {
                Derive::Sql => ("ToSql", "FromSql"),
                Derive::Table | Derive::Contract => {
                    self.layer_names(item, type_item, derive, id, at);
                    continue;
                }
                Derive::From | Derive::Flag | Derive::Route | Derive::User(_) => continue,
            };
            // Named twice is an error (D152), and declares them once.
            if done.contains(&derive) {
                continue;
            }
            done.push(derive);
            self.res.sql_module = Some(id);
            for def in &type_item.defs {
                let prefix = if def.name.text == "t" {
                    ""
                } else {
                    &def.name.text
                };
                for (suffix, writes) in [(to, true), (from, false)] {
                    let name = if prefix.is_empty() {
                        let mut s = suffix.to_string();
                        s[..1].make_ascii_lowercase();
                        s
                    } else {
                        format!("{prefix}{suffix}")
                    };
                    let kind = DefKind::Value {
                        mutable: false,
                        top_level: true,
                    };
                    self.derived_clash(&name, def.name.span, Some((derive, at)));
                    let id = self.new_def(&name, kind, None);
                    self.res.sql_values.insert(id, (def.name.span, writes));
                    self.scope().values.push((name, id));
                }
            }
        }
    }

    /// The internal attributes of a stdlib declaration: `@inout(0)`,
    /// `@stores(2)`, `@onTask(0, 1)`, `@runsHere(1)`, `@givesBack(1)` (see
    /// [`crate::stdlib`]).
    fn stdlib_marks(&mut self, item: &Item, id: DefId) {
        match &item.kind {
            ItemKind::LetDecl { annotation, .. } => self.value_params(id, Some(annotation), None),
            ItemKind::Let(binding) => {
                self.value_params(id, binding.annotation.as_ref(), Some(&binding.value))
            }
            _ => {}
        }
        for decorator in &item.decorators {
            let [name] = decorator.name.segments.as_slice() else {
                continue;
            };
            let indices: Vec<usize> = decorator
                .args
                .iter()
                .flatten()
                .filter_map(|arg| match &arg.kind {
                    ExprKind::Int { digits, .. } => digits.parse().ok(),
                    _ => None,
                })
                .collect();
            match name.text.as_str() {
                "inout" => self.res.inout.entry(id).or_default().extend(indices),
                "givesBack" => {
                    if let Some(&index) = indices.first() {
                        self.res.gives_back.insert(id, index);
                    }
                }
                "stores" | "onTask" | "runsHere" => {
                    let mark = match name.text.as_str() {
                        "stores" => ClosureMark::Stores,
                        "onTask" => ClosureMark::OnTask,
                        _ => ClosureMark::Here,
                    };
                    let marks = self.res.closure_marks.entry(id).or_default();
                    marks.extend(indices.into_iter().map(|i| (i, mark)));
                    let labels: Vec<String> = decorator
                        .args
                        .iter()
                        .flatten()
                        .filter_map(|arg| match &arg.kind {
                            ExprKind::Var(path) if path.segments.len() == 1 => {
                                Some(path.last().text.clone())
                            }
                            _ => None,
                        })
                        .collect();
                    let marks = self.res.label_marks.entry(id).or_default();
                    marks.extend(labels.into_iter().map(|l| (l, mark)));
                }
                _ => {}
            }
        }
    }

    /// Records the parameters of the stdlib function `id` that take what
    /// they are given as a value (see [`Resolution::value_params`]): those
    /// typed as a type variable alone, as the element of `let push:
    /// (array<'a>, 'a) => unit`. Only such a parameter can be given a
    /// closure without being typed as a function; one typed `array<'a>` or
    /// `string` cannot. The types are read from the declaration, or from
    /// the annotations of the parameters.
    fn value_params(&mut self, id: DefId, annotation: Option<&TypeExpr>, value: Option<&Expr>) {
        fn is_value(ty: &TypeExpr) -> bool {
            matches!(ty.kind, TypeExprKind::Var(_))
        }
        let mut positional = Vec::new();
        let mut labels = Vec::new();
        match (value.map(|v| &v.kind), annotation.map(|a| &a.kind)) {
            (Some(ExprKind::Function(function)), _) => {
                let mut index = 0;
                for param in &function.params {
                    match &param.kind {
                        ParamKind::Positional { annotation, .. } => {
                            if annotation.as_ref().is_some_and(is_value) {
                                positional.push(index);
                            }
                            index += 1;
                        }
                        ParamKind::Labeled {
                            label, annotation, ..
                        } => {
                            if annotation.as_ref().is_some_and(is_value) {
                                labels.push(label.text.clone());
                            }
                        }
                    }
                }
            }
            (_, Some(TypeExprKind::Function { params, .. })) => {
                positional.extend(
                    (params.iter().enumerate())
                        .filter(|(_, ty)| is_value(ty))
                        .map(|(index, _)| index),
                );
            }
            _ => {}
        }
        if !positional.is_empty() || !labels.is_empty() {
            self.res.value_params.insert(id, (positional, labels));
        }
    }

    /// `open path`, or `include path` when `include` is set.
    fn open(&mut self, path: &Path, include: bool) {
        let Some(module) = self.module(&path.segments) else {
            // A stdlib module, or one already reported.
            self.scope().opened = true;
            return;
        };
        let members = self.res.modules.get(&module).cloned().unwrap_or_default();
        let seq = {
            let scope = self.scope();
            scope.opens += 1;
            scope.open_paths.push(OpenPath {
                span: path.span,
                text: (path.segments.iter())
                    .map(|s| s.text.as_str())
                    .collect::<Vec<_>>()
                    .join("."),
            });
            scope.opens
        };
        for ns in [Ns::Value, Ns::Type, Ns::Constructor, Ns::Module] {
            let names: Vec<(String, DefId)> = match ns {
                Ns::Value => members.values.clone(),
                Ns::Type => members.types.clone(),
                Ns::Constructor => members.constructors.clone(),
                Ns::Module => members.modules.clone(),
            };
            for (name, id) in names {
                if !self.visible(id) {
                    continue;
                }
                let scope = self.scope();
                if !include {
                    let at = scope.names(ns).len();
                    scope.opened_names.insert((ns, at), seq);
                }
                scope.names(ns).push((name, id));
            }
        }
    }

    /// `let pattern = value else { ... }`: the value and the else block
    /// cannot see the names the pattern binds.
    fn note_doc(&mut self, id: DefId, doc: Option<Span>) {
        if let Some(span) = doc {
            self.res.docs.insert(id, span);
        }
    }

    fn let_binding(&mut self, binding: &Let, top_level: bool, doc: Option<Span>) {
        if let Some(annotation) = &binding.annotation {
            self.type_expr(annotation);
        }
        self.expr(&binding.value);
        if let Some(else_block) = &binding.else_block {
            self.expr(else_block);
        }
        let mut binder = Binder::default();
        self.pattern(&binding.pattern, binding.mutable, top_level, &mut binder);
        for (_, id, _) in &binder.names {
            self.note_doc(*id, doc);
        }
        self.bind(binder);
    }

    /// `let rec f = ... and g = ...`: every name is visible in every body.
    fn let_rec(&mut self, bindings: &[RecBinding], top_level: bool) {
        for binding in bindings {
            self.define(
                Ns::Value,
                &binding.name,
                DefKind::Value {
                    mutable: false,
                    top_level,
                },
            );
        }
        for binding in bindings {
            if let Some(annotation) = &binding.annotation {
                self.type_expr(annotation);
            }
            self.expr(&binding.value);
        }
    }

    fn type_item(&mut self, type_item: &TypeItem) {
        if type_item.rec_ {
            for def in &type_item.defs {
                self.define_unique(Ns::Type, &def.name, DefKind::Type);
            }
        }
        for def in &type_item.defs {
            let params = def
                .params
                .iter()
                .map(|p| {
                    let id = self.new_def(&p.text, DefKind::TypeVar, Some(p.span));
                    (p.text.clone(), id)
                })
                .collect();
            self.type_vars = TypeVars::Declared(params);
            match &def.body {
                TypeBody::Alias(ty) => self.type_expr(ty),
                TypeBody::Record(fields) => self.field_types(fields),
                TypeBody::Variant(constructors) => {
                    for constructor in constructors {
                        match &constructor.payload {
                            Some(Payload::Tuple(types)) => {
                                types.iter().for_each(|ty| self.type_expr(ty))
                            }
                            Some(Payload::Record(fields)) => self.field_types(fields),
                            None => {}
                        }
                    }
                }
            }
        }
        self.type_vars = TypeVars::Implicit(Vec::new());
        for def in &type_item.defs {
            if !type_item.rec_ {
                self.define_unique(Ns::Type, &def.name, DefKind::Type);
            }
            if let TypeBody::Variant(constructors) = &def.body {
                // The constructors of an opaque type stay in its file (§9).
                let outer = self.visibility;
                if type_item.opaque {
                    self.visibility = Visibility::Private;
                }
                for (i, constructor) in constructors.iter().enumerate() {
                    // Unique per type, not per module (D331 (2)).
                    let earlier = constructors[..i]
                        .iter()
                        .find(|c| c.name.text == constructor.name.text);
                    if let Some(first) = earlier {
                        let text = &constructor.name.text;
                        self.report(
                            Diagnostic::error(
                                format!("constructor `{text}` is defined twice"),
                                constructor.name.span,
                            )
                            .with_label("defined again here")
                            .with_secondary(first.name.span, "first defined here")
                            .with_help(
                                "rename one of them; the constructors of one type need \
                                 different names",
                            ),
                        );
                    }
                    let id = self.define(Ns::Constructor, &constructor.name, DefKind::Constructor);
                    self.note_doc(id, constructor.doc);
                    if type_item.opaque {
                        self.opaque_constructors.insert(id);
                    }
                }
                self.visibility = outer;
            }
        }
    }

    fn field_types(&mut self, entries: &[RecordEntry]) {
        for entry in entries {
            match entry {
                RecordEntry::Field(field) => self.type_expr(&field.ty),
                RecordEntry::Spread(spread) => {
                    self.spreading = true;
                    self.type_expr(&spread.ty);
                    self.spreading = false;
                }
            }
        }
    }

    // Types.

    fn type_expr(&mut self, ty: &TypeExpr) {
        match &ty.kind {
            TypeExprKind::Var(name) => self.type_var(name),
            TypeExprKind::Named { path, args } => {
                match path.segments.as_slice() {
                    [name] if name.text == "self" => self.self_type_use(name),
                    _ => self.use_path(Ns::Type, path),
                }
                args.iter().for_each(|arg| self.type_expr(arg));
            }
            TypeExprKind::Tuple(elements) => elements.iter().for_each(|e| self.type_expr(e)),
            TypeExprKind::Function { params, ret } => {
                params.iter().for_each(|p| self.type_expr(p));
                self.type_expr(ret);
            }
        }
    }

    /// `self` in a type: the type that implements the trait (§8).
    fn self_type_use(&mut self, name: &Name) {
        match self.self_type {
            SelfType::Trait(id) | SelfType::Impl(id) => {
                self.res.uses.insert(name.span, id);
            }
            SelfType::Nothing => self.report(
                Diagnostic::error("`self` is used outside a trait", name.span)
                    .with_label("no trait here")
                    .with_help(
                        "`self` names the type that implements a trait, inside the trait's \
                         declarations; write the type itself here",
                    ),
            ),
        }
    }

    /// The trait an `impl` or a `where` names (T99): found as a module is.
    /// The built-in traits are the prelude's (D77).
    fn trait_use(&mut self, path: &Path) {
        let last = path.last();
        let id = match path.segments.split_last() {
            Some((_, [])) => match self.find(Ns::Module, &last.text) {
                Some(id) => id,
                None => {
                    let text = &last.text;
                    let traits: Vec<&str> = self
                        .scopes
                        .iter()
                        .flat_map(|scope| scope.modules.iter())
                        .filter(|(_, id)| self.res.defs[id.0 as usize].kind == DefKind::Trait)
                        .map(|(n, _)| n.as_str())
                        .collect();
                    let help = match closest(text, traits) {
                        Some(c) => format!("did you mean `{c}`?"),
                        None => format!(
                            "the built-in traits are `Eq`, `Ord`, `Hash`, `Show` and `Num`; \
                             declare others with `trait {text} = {{ ... }}`"
                        ),
                    };
                    self.report(
                        Diagnostic::error(format!("cannot find trait `{text}`"), last.span)
                            .with_label("not found")
                            .with_help(help),
                    );
                    return;
                }
            },
            Some((_, modules)) => {
                let Some(module) = self.module(modules) else {
                    return;
                };
                let Some(id) = self.member(module, modules, Ns::Module, last) else {
                    return;
                };
                id
            }
            None => return,
        };
        if self.res.defs[id.0 as usize].kind != DefKind::Trait {
            let text = &last.text;
            self.report(
                Diagnostic::error(format!("`{text}` is a module, not a trait"), last.span)
                    .with_label("not a trait")
                    .with_help("an `impl` names a trait, declared with `trait Name = { ... }`"),
            );
            return;
        }
        self.res.uses.insert(last.span, id);
    }

    /// `trait Name<'a> = { let member: type }` (§8, T98): a definition
    /// with its operations as members, as a module has, and its own type
    /// variables: its parameters and `self`. The checker checks the rest.
    fn trait_item(&mut self, name: &Name, params: &[Name], members: &[Item]) {
        let earlier = self.scope().own(Ns::Module, &name.text);
        let earlier = earlier.and_then(|id| self.res.defs[id.0 as usize].span);
        if let Some(first) = earlier {
            let text = &name.text;
            self.report(
                Diagnostic::error(format!("`{text}` is defined twice"), name.span)
                    .with_label("defined again here")
                    .with_secondary(first, "first defined here")
                    .with_help(
                        "rename one of them; traits and modules in one module need different names",
                    ),
            );
        }
        let id = self.new_def(&name.text, DefKind::Trait, Some(name.span));
        let mut vars = Vec::new();
        let mut param_ids = Vec::new();
        for param in params {
            let param_id = self.new_def(&param.text, DefKind::TypeVar, Some(param.span));
            vars.push((param.text.clone(), param_id));
            param_ids.push(param_id);
        }
        // `self` is written without a declaration, so it has no span.
        let self_id = self.new_def("self", DefKind::TypeVar, None);
        let outer_vars = std::mem::replace(&mut self.type_vars, TypeVars::Declared(vars));
        let outer_self = std::mem::replace(&mut self.self_type, SelfType::Trait(self_id));
        self.scopes.push(Scope::default());
        let mut member_ids = Vec::new();
        for member in members {
            let ItemKind::LetDecl {
                name: member_name,
                annotation,
                bounds,
            } = &member.kind
            else {
                // The parser reported it.
                continue;
            };
            self.type_expr(annotation);
            for bound in bounds {
                self.type_var(&bound.var);
                self.trait_use(&bound.trait_name);
            }
            let earlier = self
                .scope()
                .values
                .iter()
                .find(|(n, _)| *n == member_name.text)
                .map(|(_, id)| *id);
            let earlier = earlier.and_then(|id| self.res.defs[id.0 as usize].span);
            if let Some(first) = earlier {
                let (text, trait_name) = (&member_name.text, &name.text);
                self.report(
                    Diagnostic::error(
                        format!("`{text}` is declared twice in trait `{trait_name}`"),
                        member_name.span,
                    )
                    .with_label("declared again here")
                    .with_secondary(first, "first declared here")
                    .with_help("remove one of them, or give it another name"),
                );
            }
            let member_id = self.define(
                Ns::Value,
                member_name,
                DefKind::Value {
                    mutable: false,
                    top_level: true,
                },
            );
            self.note_doc(member_id, member.doc);
            member_ids.push(member_id);
        }
        let scope = self.scopes.pop().expect("pushed above");
        self.self_type = outer_self;
        self.type_vars = outer_vars;
        self.res.modules.insert(id, scope.members());
        self.res.traits.insert(
            id,
            TraitInfo {
                params: param_ids,
                self_type: self_id,
                members: member_ids,
            },
        );
        self.scope().modules.push((name.text.clone(), id));
    }

    fn type_var(&mut self, name: &Name) {
        let found = match &self.type_vars {
            TypeVars::Declared(vars) | TypeVars::Implicit(vars) => vars
                .iter()
                .find(|(n, _)| *n == name.text)
                .map(|(_, id)| *id),
        };
        let id = match (found, &self.type_vars) {
            (Some(id), _) => id,
            (None, TypeVars::Implicit(_)) => {
                let id = self.new_def(&name.text, DefKind::TypeVar, Some(name.span));
                if let TypeVars::Implicit(vars) = &mut self.type_vars {
                    vars.push((name.text.clone(), id));
                }
                id
            }
            (None, TypeVars::Declared(_)) => {
                let text = &name.text;
                let (label, help) = match self.self_type {
                    SelfType::Trait(_) => (
                        "not a parameter of this trait",
                        format!(
                            "an operation of a trait uses only `self` and the trait's \
                             parameters; add it to them, as in `trait Name<{text}> = ...`"
                        ),
                    ),
                    _ => (
                        "not a parameter of this type",
                        format!("add it to the type's parameters, as in `type t<{text}> = ...`"),
                    ),
                };
                self.report(
                    Diagnostic::error(format!("cannot find type variable `{text}`"), name.span)
                        .with_label(label)
                        .with_help(help),
                );
                return;
            }
        };
        self.res.uses.insert(name.span, id);
    }

    // Expressions.

    fn expr(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::Int { .. }
            | ExprKind::Float { .. }
            | ExprKind::String(_)
            | ExprKind::Char(_)
            | ExprKind::Bool(_)
            | ExprKind::Unit
            | ExprKind::Break
            | ExprKind::Continue => {}
            ExprKind::Var(path) => self.use_path(Ns::Value, path),
            ExprKind::Constructor(path) => self.use_path(Ns::Constructor, path),
            ExprKind::Template(parts) => {
                for part in parts {
                    if let TemplatePart::Expr(e) = part {
                        self.expr(e);
                    }
                }
            }
            ExprKind::Block(stmts) => self.block(stmts),
            ExprKind::Record { spread, fields } => {
                if let Some(spread) = spread {
                    self.expr(spread);
                }
                for field in fields {
                    match &field.value {
                        Some(value) => self.expr(value),
                        None => self.use_name(Ns::Value, &field.name.text, field.name.span),
                    }
                }
            }
            ExprKind::Tuple(elements) | ExprKind::Array(elements) => {
                elements.iter().for_each(|e| self.expr(e))
            }
            ExprKind::Call { callee, args } => {
                self.expr(callee);
                self.args(args);
            }
            // `self.name` in a derive: the checker reads it (T408).
            ExprKind::Field { value, .. } if self.in_derive && is_self(value) => {}
            // `f.attrs.Json.key` in a derive: the attributes of another
            // derive, named like it is in `@deriving` (T409).
            ExprKind::Field { value, .. } if self.in_derive && attrs_of_derive(value).is_some() => {
                let (base, name) = attrs_of_derive(value).expect("checked");
                if !is_self(base) {
                    self.expr(base);
                }
                self.deferred_derives.push(name.clone());
            }
            ExprKind::Field { value, name } if is_self(value) => {
                let text = &name.text;
                self.report(
                    Diagnostic::error(
                        format!("`self.{text}` is read only in a derive"),
                        value.span,
                    )
                    .with_label("`self` is a type here, not a value")
                    .with_help(
                        "`self.name` is the name of the type that asks for a derive, \
                             inside a `derive` block; elsewhere, write the name itself",
                    ),
                );
            }
            ExprKind::Field { value, .. } | ExprKind::Try(value) => self.expr(value),
            ExprKind::Index { value, index } => {
                self.expr(value);
                self.expr(index);
            }
            ExprKind::Pipe { value, func, args } => {
                self.expr(value);
                self.expr(func);
                if let Some(args) = args {
                    self.args(args);
                }
            }
            ExprKind::Function(function) => self.function(function),
            ExprKind::Unary { operand, .. } => self.expr(operand),
            ExprKind::Binary { lhs, rhs, .. } => {
                self.expr(lhs);
                self.expr(rhs);
            }
            ExprKind::Assign { target, value } => {
                self.expr(target);
                self.expr(value);
            }
            ExprKind::If {
                cond,
                then_block,
                else_branch,
            } => {
                self.expr(cond);
                self.expr(then_block);
                if let Some(else_branch) = else_branch {
                    self.expr(else_branch);
                }
            }
            ExprKind::Switch { value, arms } | ExprKind::TryCatch { value, arms } => {
                self.expr(value);
                for arm in arms {
                    self.scopes.push(Scope::default());
                    let mut binder = Binder::default();
                    self.pattern(&arm.pattern, false, false, &mut binder);
                    self.bind(binder);
                    if let Some(guard) = &arm.guard {
                        self.expr(guard);
                    }
                    self.expr(&arm.body);
                    self.scopes.pop();
                }
            }
            ExprKind::For {
                pattern,
                iter,
                body,
            } => {
                match iter {
                    ForIter::Range { start, end, .. } => {
                        self.expr(start);
                        self.expr(end);
                    }
                    ForIter::Each(items) => self.expr(items),
                }
                self.scopes.push(Scope::default());
                let mut binder = Binder::default();
                self.pattern(pattern, false, false, &mut binder);
                self.bind(binder);
                self.expr(body);
                self.scopes.pop();
            }
            ExprKind::While { cond, body } => {
                self.expr(cond);
                self.expr(body);
            }
            ExprKind::Return(value) => {
                if let Some(value) = value {
                    self.expr(value);
                }
            }
        }
    }

    fn args(&mut self, args: &[Arg]) {
        for arg in args {
            match &arg.kind {
                ArgKind::Positional(value) => self.expr(value),
                ArgKind::Labeled {
                    value: Some(value), ..
                } => self.expr(value),
                // `~name` passes the variable `name`.
                ArgKind::Labeled { label, value: None } => {
                    self.use_name(Ns::Value, &label.text, label.span)
                }
                ArgKind::Placeholder | ArgKind::Partial => {}
            }
        }
    }

    /// Resolves a local `let` (D220): a type variable its annotations name
    /// first is its own, and goes out of scope after it; one an enclosing
    /// annotation named is the enclosing one's.
    fn local_type_vars(&mut self, value: Span, resolve: impl FnOnce(&mut Self)) {
        let known = match &self.type_vars {
            TypeVars::Declared(vars) | TypeVars::Implicit(vars) => vars.len(),
        };
        resolve(self);
        if let TypeVars::Implicit(vars) = &mut self.type_vars {
            let own: Vec<(String, DefId)> = vars.drain(known.min(vars.len())..).collect();
            self.res
                .local_type_vars
                .extend(own.into_iter().map(|(_, id)| (id, value)));
        }
    }

    fn block(&mut self, stmts: &[Stmt]) {
        self.scopes.push(Scope::default());
        for stmt in stmts {
            let (names, function, else_block) = match &stmt.kind {
                StmtKind::Let(binding) => (
                    pattern_names(&binding.pattern),
                    is_function(binding),
                    binding.else_block.as_ref().map(|block| block.span),
                ),
                StmtKind::LetRec(bindings) => (
                    bindings.iter().map(|b| b.name.clone()).collect(),
                    true,
                    None,
                ),
                _ => (Vec::new(), false, None),
            };
            let scope = self.scope();
            for name in names {
                scope.later.push(Later {
                    ns: Ns::Value,
                    span: name.span,
                    name: name.text,
                    item: stmt.span,
                    function,
                    else_block,
                });
            }
        }
        for stmt in stmts {
            match &stmt.kind {
                StmtKind::Let(binding) => {
                    let value = binding.value.span;
                    self.local_type_vars(value, |r| r.let_binding(binding, false, None))
                }
                StmtKind::LetRec(bindings) => {
                    let value = bindings[0].value.span;
                    self.local_type_vars(value, |r| r.let_rec(bindings, false))
                }
                StmtKind::Open(path) => self.open(path, false),
                StmtKind::Expr(e) => self.expr(e),
            }
        }
        self.scopes.pop();
    }

    /// Parameters bind left to right, so a default can use an earlier
    /// parameter; no two parameters may bind the same name.
    fn function(&mut self, function: &Function) {
        self.scopes.push(Scope::default());
        let mut binder = Binder::default();
        for param in &function.params {
            match &param.kind {
                ParamKind::Positional {
                    mutable,
                    pattern,
                    annotation,
                } => {
                    if let Some(annotation) = annotation {
                        self.type_expr(annotation);
                    }
                    let start = binder.names.len();
                    self.pattern(pattern, *mutable, false, &mut binder);
                    self.bind_from(&binder, start);
                }
                ParamKind::Labeled {
                    label,
                    annotation,
                    default,
                } => {
                    if let Some(annotation) = annotation {
                        self.type_expr(annotation);
                    }
                    if let Some(ParamDefault::Value(value)) = default {
                        self.expr(value);
                    }
                    let start = binder.names.len();
                    self.bind_name(label, false, false, &mut binder);
                    self.bind_from(&binder, start);
                }
            }
        }
        if let Some(ty) = &function.return_type {
            self.type_expr(ty);
        }
        for bound in &function.bounds {
            self.type_var(&bound.var);
            self.trait_use(&bound.trait_name);
        }
        self.expr(&function.body);
        self.scopes.pop();
    }

    // Patterns.

    /// Adds every name in `binder` to the innermost scope.
    fn bind(&mut self, binder: Binder) {
        self.bind_from(&binder, 0);
    }

    fn bind_from(&mut self, binder: &Binder, start: usize) {
        for (name, _, span) in &binder.names[start..] {
            self.derived_clash(name, *span, None);
        }
        let names: Vec<(String, DefId)> = binder.names[start..]
            .iter()
            .map(|(name, id, _)| (name.clone(), *id))
            .collect();
        self.scope().values.extend(names);
    }

    /// Reports a value of this scope named as a function a derive writes,
    /// as `toJson` (D152): `name` is bound at `span`, after the derive or,
    /// with `derive`, before it.
    fn derived_clash(&mut self, name: &str, span: Span, derive: Option<(Derive, Span)>) {
        let found = self.scope().values.iter().rev().find(|(n, _)| n == name);
        let Some(&(_, earlier)) = found else {
            return;
        };
        let derived = |id: &DefId| {
            if self.res.sql_values.contains_key(id) {
                Some(Derive::Sql)
            } else {
                self.res.derived_names.get(id).map(|n| n.derive)
            }
        };
        let diagnostic = match derive {
            None => {
                let Some(derive) = derived(&earlier) else {
                    return;
                };
                let by = derive.name();
                Diagnostic::error(
                    format!("`{name}` is already written by `@deriving({by})`"),
                    span,
                )
                .with_label("defined again here")
                .with_help(format!(
                    "rename this one; `@deriving({by})` writes `{name}` for its type"
                ))
            }
            Some((derive, at)) => {
                if derived(&earlier).is_some() {
                    return;
                }
                let Some(first) = self.res.defs[earlier.0 as usize].span else {
                    return;
                };
                let by = derive.name();
                Diagnostic::error(
                    format!("`@deriving({by})` writes `{name}`, defined above"),
                    at,
                )
                .with_label(format!("writes `{name}`"))
                .with_secondary(first, "defined here")
                .with_help(format!(
                    "rename that `{name}`: the derive writes it for its type"
                ))
            }
        };
        self.report(diagnostic);
    }

    fn bind_name(&mut self, name: &Name, mutable: bool, top_level: bool, binder: &mut Binder) {
        if let Some((_, _, first)) = binder.names.iter().find(|(n, ..)| *n == name.text) {
            let text = &name.text;
            let first = *first;
            self.report(
                Diagnostic::error(format!("`{text}` is bound more than once"), name.span)
                    .with_label("bound again here")
                    .with_secondary(first, "first bound here")
                    .with_help("use a different name for one of them"),
            );
            return;
        }
        let id = self.new_def(
            &name.text,
            DefKind::Value { mutable, top_level },
            Some(name.span),
        );
        binder.names.push((name.text.clone(), id, name.span));
    }

    fn pattern(&mut self, pattern: &Pattern, mutable: bool, top_level: bool, binder: &mut Binder) {
        match &pattern.kind {
            PatternKind::Wildcard
            | PatternKind::Literal(_)
            | PatternKind::Range { .. }
            | PatternKind::Unit => {}
            PatternKind::Var(name) => self.bind_name(name, mutable, top_level, binder),
            PatternKind::Constructor { path, args } => {
                self.use_path(Ns::Constructor, path);
                for arg in args.iter().flatten() {
                    self.pattern(arg, mutable, top_level, binder);
                }
            }
            PatternKind::Tuple(elements) => {
                for element in elements {
                    self.pattern(element, mutable, top_level, binder);
                }
            }
            PatternKind::Record(fields) => {
                for field in fields {
                    match &field.pattern {
                        Some(p) => self.pattern(p, mutable, top_level, binder),
                        None => self.bind_name(&field.name, mutable, top_level, binder),
                    }
                }
            }
            PatternKind::Array { elements, rest } => {
                for element in elements {
                    self.pattern(element, mutable, top_level, binder);
                }
                if let Some(rest) = rest {
                    self.pattern(rest, mutable, top_level, binder);
                }
            }
            PatternKind::As { pattern, name } => {
                self.pattern(pattern, mutable, top_level, binder);
                self.bind_name(name, mutable, top_level, binder);
            }
            PatternKind::Or(alternatives) => {
                self.or_pattern(alternatives, mutable, top_level, binder)
            }
        }
    }

    /// Every alternative must bind the same names (reference §6). The
    /// names of later alternatives refer to the definitions made by the
    /// first.
    fn or_pattern(
        &mut self,
        alternatives: &[Pattern],
        mutable: bool,
        top_level: bool,
        binder: &mut Binder,
    ) {
        let start = binder.names.len();
        let Some((first, rest)) = alternatives.split_first() else {
            return;
        };
        self.pattern(first, mutable, top_level, binder);
        let first_names: Vec<(String, DefId, Span)> = binder.names[start..].to_vec();
        for alternative in rest {
            let mut other = Binder::default();
            self.pattern(alternative, mutable, top_level, &mut other);
            // This occurrence binds the same variable as the first
            // alternative's, and so do those of an or-pattern inside this
            // one that bind the same as it.
            let mut same: Vec<(Span, DefId)> = Vec::new();
            for (name, id, span) in &other.names {
                match first_names.iter().find(|(n, ..)| n == name) {
                    Some((_, first_id, _)) => {
                        same.push((*span, *first_id));
                        let later = other.later.iter().filter(|(_, of)| of == id);
                        same.extend(later.map(|(span, _)| (*span, *first_id)));
                    }
                    None => self.missing_in_alternative(name, *span, first.span),
                }
            }
            self.res.bindings.extend(same.iter().copied());
            binder.later.extend(same);
            for (name, _, span) in &first_names {
                if !other.names.iter().any(|(n, ..)| n == name) {
                    self.missing_in_alternative(name, *span, alternative.span);
                }
            }
        }
    }

    fn missing_in_alternative(&mut self, name: &str, bound: Span, missing: Span) {
        self.report(
            Diagnostic::error(format!("`{name}` is not bound in every alternative"), bound)
                .with_label("bound here")
                .with_secondary(missing, format!("`{name}` is missing here"))
                .with_help("every alternative of `|` must bind the same names"),
        );
    }
}

/// The `example...` functions in `text`, each with the item it documents
/// (`exampleSplit` documents `split`; `example` documents the module) and
/// its source (T113).
pub fn doc_examples(text: &str) -> Vec<(String, String)> {
    let file = SourceFile::new("<example>", text.to_string());
    let parsed = parse(&file);
    let mut out = Vec::new();
    fn walk(file: &SourceFile, items: &[Item], out: &mut Vec<(String, String)>) {
        for item in items {
            if let ItemKind::Let(binding) = &item.kind {
                if let PatternKind::Var(name) = &binding.pattern.kind {
                    if is_example_name(&name.text) && is_function(binding) {
                        let documented = example_item_name(&name.text);
                        out.push((documented, file.slice(item.span).to_string()));
                    }
                }
            }
        }
    }
    walk(&file, &parsed.module.items, &mut out);
    out
}

/// `exampleSplit` documents `split`. `example` documents the whole module.
fn example_item_name(name: &str) -> String {
    let Some(rest) = name.strip_prefix("example") else {
        return String::new();
    };
    let mut chars = rest.chars();
    match chars.next() {
        Some(first) => first.to_ascii_lowercase().to_string() + chars.as_str(),
        None => String::new(),
    }
}

/// The text of the example's `// Output:` comment, and where that line is.
/// Following `//` lines with no blank line between them are more output.
fn example_output(
    file: &SourceFile,
    comments: &[hex_syntax::Comment],
    binding: &Let,
    name: &Name,
) -> Result<(String, Span), Diagnostic> {
    let span = binding.value.span;
    let inside: Vec<_> = comments
        .iter()
        .filter(|comment| comment.span.start >= span.start && comment.span.end <= span.end)
        .copied()
        .collect();
    let Some(index) = inside
        .iter()
        .position(|comment| output_comment(file, comment.span))
    else {
        let text = &name.text;
        return Err(Diagnostic::error(
            format!("the example `{text}` needs a `// Output:` comment"),
            name.span,
        )
        .with_label("this example does not say what it prints")
        .with_help("end the function with `// Output:` and the text it should print (stdlib §7)"));
    };
    let mut end = index;
    let mut cursor = inside[index].span.end;
    for (i, comment) in inside.iter().enumerate().skip(index + 1) {
        let line = comment.kind == hex_syntax::CommentKind::Line
            && !output_comment(file, comment.span)
            && tight_comment(file, cursor, comment.span.start);
        if !line {
            break;
        }
        end = i;
        cursor = comment.span.end;
    }
    if !closes_function(file, cursor, span.end) {
        return Err(Diagnostic::error(
            "the `// Output:` comment must end the example",
            inside[index].span,
        )
        .with_label("this is not the last line of the example")
        .with_help("move it to the last line of the function, above the closing `}`"));
    }
    let lines: Vec<String> = inside[index..=end]
        .iter()
        .enumerate()
        .map(|(i, comment)| output_line(file, comment.span, i == 0))
        .collect();
    // `// Output:` alone on its line starts the text on the next one.
    let lines = match lines.split_first() {
        Some((first, rest)) if first.is_empty() && !rest.is_empty() => rest.to_vec(),
        _ => lines,
    };
    Ok((lines.join("\n"), inside[index].span))
}

fn output_comment(file: &SourceFile, span: Span) -> bool {
    file.slice(span).starts_with("// Output:")
}

fn output_line(file: &SourceFile, span: Span, first: bool) -> String {
    let text = file.slice(span);
    let rest = text.strip_prefix("//").unwrap_or(text);
    let rest = rest.strip_prefix(' ').unwrap_or(rest);
    if !first {
        return rest.to_string();
    }
    let rest = rest.strip_prefix("Output:").unwrap_or(rest);
    rest.strip_prefix(' ').unwrap_or(rest).to_string()
}

/// Whitespace with at most one newline, so a blank line breaks the output.
fn tight_comment(file: &SourceFile, from: u32, to: u32) -> bool {
    if from > to {
        return false;
    }
    let gap = file.slice(Span::new(from, to));
    gap.chars().all(char::is_whitespace) && gap.bytes().filter(|byte| *byte == b'\n').count() < 2
}

/// Only whitespace and the function's closing braces after the comment.
fn closes_function(file: &SourceFile, from: u32, to: u32) -> bool {
    if from > to {
        return false;
    }
    file.slice(Span::new(from, to))
        .chars()
        .all(|c| c.is_whitespace() || c == '}' || c == ')')
}

/// Whether `binding` binds a function, as in `let f = x => ...`.
/// The constructors among `found` that an `open` of `scope` brought, and
/// the path of the last such `open`, when there are any (T449).
fn shadowed_by(scope: &Scope, found: &[(DefId, Option<u32>)]) -> Option<(Vec<DefId>, OpenPath)> {
    let own = |id: DefId| found.iter().any(|&(i, opened)| i == id && opened.is_none());
    let hidden: Vec<(DefId, u32)> = (found.iter())
        .filter_map(|&(id, opened)| Some((id, opened?)))
        .filter(|(id, _)| !own(*id))
        .collect();
    let last = hidden.iter().map(|(_, open)| *open).max()?;
    let path = scope.open_paths.get(last as usize - 1)?.clone();
    let mut ids: Vec<DefId> = Vec::new();
    for (id, _) in hidden {
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    Some((ids, path))
}

fn is_function(binding: &Let) -> bool {
    matches!(binding.value.kind, ExprKind::Function(_))
}

/// The names a pattern binds, in order.
pub(crate) fn pattern_names(pattern: &Pattern) -> Vec<Name> {
    let mut names = Vec::new();
    collect_names(pattern, &mut names);
    names
}

fn collect_names(pattern: &Pattern, names: &mut Vec<Name>) {
    match &pattern.kind {
        PatternKind::Var(name) => names.push(name.clone()),
        PatternKind::Constructor { args, .. } => {
            args.iter().flatten().for_each(|p| collect_names(p, names))
        }
        PatternKind::Tuple(elements) => elements.iter().for_each(|p| collect_names(p, names)),
        PatternKind::Record(fields) => {
            for field in fields {
                match &field.pattern {
                    Some(p) => collect_names(p, names),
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
        PatternKind::As { pattern, name } => {
            collect_names(pattern, names);
            names.push(name.clone());
        }
        PatternKind::Or(alternatives) => {
            if let Some(first) = alternatives.first() {
                collect_names(first, names);
            }
        }
        PatternKind::Wildcard
        | PatternKind::Literal(_)
        | PatternKind::Range { .. }
        | PatternKind::Unit => {}
    }
}

/// The name in a help that is exactly "did you mean `name`?", which a
/// quick fix writes in place of the name (T115).
pub(crate) fn suggested_name(help: &str) -> Option<String> {
    let name = help.strip_prefix("did you mean `")?.strip_suffix("`?")?;
    let plain = !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    plain.then(|| name.to_string())
}

/// Whether `decorator` is `@deriving(...)`.
pub fn is_deriving(decorator: &Decorator) -> bool {
    matches!(decorator.name.segments.as_slice(), [n] if n.text == "deriving")
}

/// `f.attrs.Json` in `f.attrs.Json.key`: `f` and `Json`, the name of a
/// derive, which starts with a capital.
pub fn attrs_of_derive(expr: &Expr) -> Option<(&Expr, &Name)> {
    let ExprKind::Field { value, name } = &expr.kind else {
        return None;
    };
    let ExprKind::Field {
        value: base,
        name: attrs,
    } = &value.kind
    else {
        return None;
    };
    let capital = name.text.starts_with(|c: char| c.is_ascii_uppercase());
    (attrs.text == "attrs" && capital).then_some((base, name))
}

/// The names in the `@deriving(...)` of `decorators` that start with a
/// capital, as in `Json` or `Http.Route`: those resolved as derives.
pub fn deriving_paths(decorators: &[Decorator]) -> impl Iterator<Item = &Path> {
    decorators
        .iter()
        .filter(|d| is_deriving(d))
        .flat_map(|d| d.args.iter().flatten())
        .filter_map(|arg| match &arg.kind {
            ExprKind::Constructor(path) => Some(path),
            _ => None,
        })
}

/// Whether `decorator` is named after a derive, as in `@Json.key`: two
/// segments or more, the first with a capital (D151).
pub fn is_namespaced(decorator: &Decorator) -> bool {
    let segments = &decorator.name.segments;
    segments.len() >= 2
        && segments[0]
            .text
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_uppercase())
}

/// Whether `expr` is `self`, as in `self.name` in a derive block.
pub fn is_self(expr: &Expr) -> bool {
    matches!(&expr.kind, ExprKind::Var(path) if path.segments.len() == 1 && path.last().text == "self")
}

/// The error for `toJson`, `userToJson`, `fromJson` or `userFromJson`,
/// which `@deriving(Json)` wrote until D329: they are `Json.toJson` and
/// `Json.fromJson` now. Its fix comes from [`RemovedJson::with_whole`].
fn removed_json(name: &str, span: Span) -> Option<RemovedJson> {
    let writes = if name == "toJson" || name.ends_with("ToJson") {
        true
    } else if name == "fromJson" || name.ends_with("FromJson") {
        false
    } else {
        return None;
    };
    let prefix = name.trim_end_matches(if writes { "ToJson" } else { "FromJson" });
    if !prefix.is_empty() && !prefix.starts_with(|c: char| c.is_ascii_lowercase()) {
        return None;
    }
    let (new, help) = if writes {
        (
            "Json.toJson",
            "write `Json.toJson(value)`, which works for every type with `@deriving(Json)`",
        )
    } else {
        (
            "Json.fromJson",
            "write `Json.fromJson(json)` where the type is known, as in \
             `let user: user = Json.fromJson(json)?`",
        )
    };
    let diagnostic = Diagnostic::error(
        format!("`{name}` is gone: `@deriving(Json)` no longer writes named functions"),
        span,
    )
    .with_label(format!("use `{new}`"))
    .with_help(help);
    Some(RemovedJson { diagnostic, new })
}

/// [`removed_json`]'s error, before its fix knows what it replaces.
struct RemovedJson {
    diagnostic: Diagnostic,
    new: &'static str,
}

impl RemovedJson {
    /// The error, with a fix that writes the new name over `whole`.
    fn with_whole(self, whole: Span) -> Diagnostic {
        let new = self.new;
        (self.diagnostic).with_fix(format!("Change to `{new}`"), vec![(whole, new.to_string())])
    }
}
