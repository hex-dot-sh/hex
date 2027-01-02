//! Derives written in Hex (D329, D335, F1). A derive block is checked once,
//! where it is written, with `self` and `'field` abstract: each function
//! given to an intrinsic of `Fields` gets a `'field` of its own, which has
//! what the derive's `where` asks and nothing more, and which may not
//! leave the function. In a derive for a variant, the functions given to
//! `Constructors` get a constructor `c`, whose payload `Fields` reads and
//! builds. A type that asks for the derive gets an `impl` of the trait
//! whose operations are the block's, generic in `self`; the code generator
//! unrolls each intrinsic for the fields or constructors of that type.

use std::collections::HashMap;

use hex_syntax::ast::*;
use hex_syntax::fast::FastMap;
use hex_syntax::{Diagnostic, Span};

use super::{Checker, ImplRecord, Notes, ITEM_LEVEL};
use crate::resolve::{AttrPlace, Ns, Place};
use crate::resolve::{Derive, DeriveAttr, DeriveDecl};
use crate::types::{
    collect_vars, substitute, CtorPayload, DeclBody, ImplHead, JsonField, Mismatch, Param, Scheme,
    Traits, Transparent, TyCon, TyVar, Type, TypeDecl,
};
use crate::DefId;

/// An intrinsic of `Fields` or `Constructors` (D329).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Intrinsic {
    Map,
    Fold,
    Build,
    TryBuild,
    List,
    /// `Constructors.match`.
    Match,
    /// `Constructors.find`.
    Find,
    /// `Constructors.list`.
    Each,
}

impl Intrinsic {
    fn of(module: &str, name: &str) -> Option<Intrinsic> {
        Some(match (module, name) {
            ("Fields", "map") => Intrinsic::Map,
            ("Fields", "fold") => Intrinsic::Fold,
            ("Fields", "build") => Intrinsic::Build,
            ("Fields", "tryBuild") => Intrinsic::TryBuild,
            ("Fields", "list") => Intrinsic::List,
            ("Constructors", "match") => Intrinsic::Match,
            ("Constructors", "find") => Intrinsic::Find,
            ("Constructors", "list") => Intrinsic::Each,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Intrinsic::Map => "map",
            Intrinsic::Fold => "fold",
            Intrinsic::Build => "build",
            Intrinsic::TryBuild => "tryBuild",
            Intrinsic::List | Intrinsic::Each => "list",
            Intrinsic::Match => "match",
            Intrinsic::Find => "find",
        }
    }

    /// Whether it is an intrinsic of `Constructors`, which walks the
    /// constructors of a variant.
    pub fn on_constructors(self) -> bool {
        matches!(self, Intrinsic::Match | Intrinsic::Find | Intrinsic::Each)
    }

    fn module(self) -> &'static str {
        if self.on_constructors() {
            "Constructors"
        } else {
            "Fields"
        }
    }

    /// Whether it reads a value, whose fields have `f.value`.
    pub fn reads(self) -> bool {
        matches!(self, Intrinsic::Map | Intrinsic::Fold)
    }

    /// How it is written, for messages: in a derive for a variant, the
    /// intrinsics of `Fields` read the payload of a constructor `c`.
    fn example(self, variant: bool) -> &'static str {
        match (self, variant) {
            (Intrinsic::Map, false) => "Fields.map(value, f => ...)",
            (Intrinsic::Map, true) => "Fields.map(c, f => ...)",
            (Intrinsic::Fold, false) => "Fields.fold(value, init, (acc, f) => ...)",
            (Intrinsic::Fold, true) => "Fields.fold(c, init, (acc, f) => ...)",
            (Intrinsic::Build, false) => "Fields.build(f => ...)",
            (Intrinsic::Build, true) => "Fields.build(c, f => ...)",
            (Intrinsic::TryBuild, false) => "Fields.tryBuild(f => ...)",
            (Intrinsic::TryBuild, true) => "Fields.tryBuild(c, f => ...)",
            (Intrinsic::List, false) => "Fields.list(f => ...)",
            (Intrinsic::List, true) => "Fields.list(c, f => ...)",
            (Intrinsic::Match, _) => "Constructors.match(value, c => ...)",
            (Intrinsic::Find, _) => "Constructors.find(name, c => ...)",
            (Intrinsic::Each, _) => "Constructors.list(c => ...)",
        }
    }

    /// How many positional arguments it takes: in a derive for a variant,
    /// one of `Fields` takes the constructor first.
    fn arity(self, variant: bool) -> usize {
        let given_c = variant && !self.on_constructors() && !self.reads();
        let own = match self {
            Intrinsic::Map | Intrinsic::Match | Intrinsic::Find => 2,
            Intrinsic::Fold => 3,
            Intrinsic::Build | Intrinsic::TryBuild | Intrinsic::List | Intrinsic::Each => 1,
        };
        own + usize::from(given_c)
    }
}

/// The fields that a function given to an intrinsic of `Fields` is unrolled
/// for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Sees {
    /// All of them: the call has no `~optional`, so `'field` of an optional
    /// one is its whole `option`.
    Every,
    /// Those that are not optional.
    Others,
    /// It is the `~optional` one, whose `'field` is what the option holds.
    Optional,
}

/// What a function in a derive block is given to, which the code generator
/// unrolls (T408).
#[derive(Clone, Copy, Debug)]
pub(super) enum Unroll {
    /// An intrinsic of `Fields`, once per field, with its parameter `f`,
    /// its `'field`, and which fields it is given.
    Field {
        param: Option<DefId>,
        var: TyVar,
        sees: Sees,
    },
    /// An intrinsic of `Constructors`, once per constructor, with its
    /// parameter `c`.
    Constructor {
        param: Option<DefId>,
        intrinsic: Intrinsic,
    },
}

/// A call of an intrinsic in a derive block, which the code generator
/// unrolls for each field of the type that asks for the derive.
#[derive(Clone, Debug)]
pub struct DeriveCall {
    pub intrinsic: Intrinsic,
    /// The `self` of the block, which the type that asks replaces.
    pub self_var: TyVar,
    /// The function for each field, by its span, and its `'field`.
    pub each: Option<(Span, TyVar)>,
    /// The function given as `~optional=`, for the optional fields.
    pub optional: Option<(Span, TyVar)>,
    /// In a derive for a variant, the constructor `c` whose payload an
    /// intrinsic of `Fields` reads or builds, and the span of the argument
    /// that names it.
    pub on: Option<(DefId, Span)>,
}

/// The derive block being checked.
#[derive(Clone)]
pub(super) struct DeriveState {
    self_var: TyVar,
    shape: DeriveShape,
    trait_def: DefId,
    /// The definition of its `'field`.
    field_def: DefId,
    /// The traits its `where` asks of `'field`.
    bounds: Vec<DefId>,
    /// The span of its trait, which keys it in `user_derives`.
    key: Span,
    /// The attribute of it that is checked now, whose `'field` is its own.
    pub(super) attribute: Option<String>,
}

/// A type that asks for a derive written in Hex, by `@deriving` at `span`.
pub(super) struct DeriveRequest {
    type_def: DefId,
    trait_def: DefId,
    /// The block that gives its `impl`, by the span of its trait.
    key: Span,
    span: Span,
    /// For a variant, where each constructor's values by position are
    /// written, in order.
    payloads: Vec<Vec<Span>>,
    /// The decorators of the type item, and those on the type's
    /// constructors and fields, with where each is.
    decorators: Vec<Decorator>,
    uses: Vec<(AttrOwner, Decorator)>,
    /// The fields the type writes itself, by constructor; the others come
    /// from a type spread, with their attributes (D28).
    own: Vec<(Option<String>, String)>,
}

/// Where an attribute is written on a type (T409).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum AttrOwner {
    Type,
    Constructor(String),
    /// A field, of the record or of a constructor's inline record.
    Field {
        ctor: Option<String>,
        field: String,
    },
}

/// An attribute of a derive written in Hex on a type, checked as a call
/// (T409): what the code generator evaluates for `f.attrs.x`.
#[derive(Clone, Debug)]
pub struct AttrRecord {
    pub trait_def: DefId,
    pub owner: AttrOwner,
    /// The attribute's definition, a function or a value of the block.
    pub attr: DefId,
    pub span: Span,
    /// The attribute's `'field` and the type it stands for here, which `ty`
    /// need not name; `None` on a constructor.
    pub field: Option<(TyVar, Type)>,
    /// Its arguments, as written.
    pub args: Vec<Expr>,
    /// Its labeled arguments, as written (T458).
    pub labeled: Vec<(String, Expr)>,
    /// The attribute's type at this use: a function's, or the value's.
    pub ty: Type,
    /// Whether it is a function, called with `args`, or a value.
    pub called: bool,
    /// The variables that stand for the type's parameters in `ty` and in
    /// the types of `args`, in order.
    pub params: Vec<TyVar>,
    /// The parameter of the type that is the type of the field it is on, for
    /// an attribute that goes on optional fields too. Where that parameter
    /// is an `option`, the field is an optional one (D335), and `'field` what
    /// it holds.
    pub open_field: Option<TyVar>,
    /// The type of each expression in the arguments, of [`AttrRecord::name`],
    /// and of each name bound there. A spread copies a field with its attributes into other types
    /// (D28), and the arguments, written once, have types of their own for
    /// each: `x` in `@show(x => ...)` is an `int` where `...page<int>` is
    /// written, and a `string` where `...page<string>` is.
    pub types: FastMap<Span, Type>,
    pub names: HashMap<DefId, Scheme>,
    /// What those types decided.
    pub notes: Notes,
}

impl AttrRecord {
    /// The attribute itself, as an expression whose type is that of this use.
    pub fn name(&self) -> Expr {
        Expr {
            kind: ExprKind::Unit,
            span: self.span,
        }
    }
}

/// `f.attrs.x` and the others in a derive block (T409).
#[derive(Clone, Copy, Debug)]
pub struct AttrRead {
    pub attr: DefId,
    pub trait_def: DefId,
    /// The `f` or `c` read from; `None` for `self`.
    pub of: Option<DefId>,
    /// The derive's `self`, the type that asks for it.
    pub self_var: TyVar,
}

/// A field as a derive sees it: of a record, of a constructor's inline
/// record, or a value of a constructor by position.
struct Seen {
    name: String,
    span: Span,
    optional: bool,
    ty: Type,
    /// The constructor it belongs to, and whether it is a value by
    /// position.
    of: Option<(String, bool)>,
}

impl Checker<'_> {
    /// The definition `name` of the core module `module`.
    pub(super) fn core_def(&self, module: &str, ns: Ns, name: &str) -> Option<DefId> {
        let loaded = self.res.files.iter().find(|f| {
            self.res.stdlib_files.contains(&f.id)
                && self.res.file_modules.get(f.id as usize).map(String::as_str) == Some(module)
        })?;
        self.res.modules.get(&loaded.def)?.get(ns, name)
    }

    /// Whether the trait has type parameters, as `From<'e>` has.
    fn takes_a_type(&self, trait_def: DefId) -> bool {
        (self.res.traits.get(&trait_def)).is_some_and(|info| !info.params.is_empty())
    }

    /// The `self` of the derive block whose `self` is `self_def`.
    fn derive_self(&mut self, self_def: DefId) -> TyVar {
        if let Some(var) = self.derive_selves.get(&self_def) {
            return *var;
        }
        let Type::Var(var) = self.subst.fresh_rigid("self", ITEM_LEVEL) else {
            unreachable!("a variable");
        };
        self.derive_selves.insert(self_def, var);
        var
    }

    /// `Fields.map` and the like without a call: there is no function, as a
    /// call is unrolled into the code for each field.
    pub(super) fn intrinsic_value(&mut self, intrinsic: Intrinsic, at: Span) -> Type {
        let variant = (self.derive.as_ref()).is_some_and(|d| d.shape == DeriveShape::Variant);
        let name = format!("{}.{}", intrinsic.module(), intrinsic.name());
        self.report(
            Diagnostic::error(format!("`{name}` must be called directly"), at)
                .with_label("used here as a value")
                .with_help(format!("write `{}`", intrinsic.example(variant))),
        );
        Type::Error
    }

    /// The intrinsic of `Fields` that `callee` names, if it names one.
    pub(super) fn derive_intrinsic(&self, callee: &Expr) -> Option<Intrinsic> {
        let ExprKind::Var(path) = &callee.kind else {
            return None;
        };
        let id = *self.res.uses.get(&path.last().span)?;
        let def = self.res.def(id);
        let module = self.res.file_modules.get(def.file as usize)?;
        if !self.res.stdlib_files.contains(&def.file) {
            return None;
        }
        Intrinsic::of(module, &def.name)
    }

    /// A `derive Trait for record` or `for variant` block (D329): each
    /// operation of the trait is defined, with the trait's type for it and
    /// `self` abstract, as in an `impl`.
    pub(super) fn derive_block(&mut self, derive: &DeriveItem) {
        let decl = self.res.user_derives.get(&derive.trait_ref.span).cloned();
        let trait_def = decl.as_ref().and_then(|d| d.trait_def);
        let sig = trait_def.and_then(|t| self.out.traits.get(&t).cloned());
        let (Some(decl), Some(trait_def), Some(sig)) = (decl, trait_def, sig) else {
            // The resolver reported why; the code is still checked.
            for item in &derive.items {
                if let ItemKind::Let(binding) = &item.kind {
                    self.let_binding(binding);
                }
            }
            return;
        };
        let trait_name = derive.trait_ref.path.last().text.clone();
        if !sig.params.is_empty() {
            // `@deriving(Convert)` has no place to say which type it is.
            self.report(
                Diagnostic::error(
                    format!("a derive cannot implement `{trait_name}`, which has a type parameter"),
                    derive.trait_ref.span,
                )
                .with_label("nothing says which type it takes")
                .with_help(format!(
                    "write an `impl` for each type, as in `impl {trait_name}<string> for user`, \
                     or a trait with no type parameter"
                )),
            );
            return;
        }
        for bound in &derive.bounds {
            let asked = self.res.uses.get(&bound.trait_name.last().span).copied();
            if asked.is_some_and(|t| self.takes_a_type(t)) {
                let name = bound.trait_name.last().text.clone();
                self.report(
                    Diagnostic::error(
                        format!("a derive cannot ask for `{name}`, which has a type parameter"),
                        bound.trait_name.last().span,
                    )
                    .with_label("nothing says which type it takes")
                    .with_help("ask the fields for a trait with no type parameter"),
                );
            }
        }
        let self_var = self.derive_self(decl.self_type);
        self.type_vars.insert(decl.self_type, Type::Var(self_var));
        let args = self.bound_args(trait_def, ITEM_LEVEL);
        match self.builtin_trait(trait_def) {
            Some(t) => self.subst.add_bound(self_var, t),
            None => self.subst.add_declared(self_var, trait_def, args.clone()),
        }
        let mut map: std::collections::HashMap<TyVar, Type> =
            sig.params.iter().copied().zip(args).collect();
        map.insert(sig.self_var, Type::Var(self_var));
        self.derive = Some(DeriveState {
            self_var,
            shape: decl.shape,
            trait_def,
            field_def: decl.field_type,
            bounds: decl.bounds.clone(),
            key: derive.trait_ref.span,
            attribute: None,
        });
        let mut defined: Vec<DefId> = Vec::new();
        let mut attributes: Vec<&str> = Vec::new();
        for item in &derive.items {
            let ItemKind::Let(binding) = &item.kind else {
                continue;
            };
            let PatternKind::Var(name) = &binding.pattern.kind else {
                self.report(
                    Diagnostic::error(
                        "an operation of a derive is defined by name",
                        binding.pattern.span,
                    )
                    .with_label("not a name")
                    .with_help(
                        "write `let name = ...`, with the name of an operation of the trait",
                    ),
                );
                self.let_binding(binding);
                continue;
            };
            let member = (sig.members.iter())
                .find(|(id, _)| self.res.def(*id).name == name.text)
                .cloned();
            let attribute = item
                .decorators
                .iter()
                .any(|d| d.name.segments.len() == 1 && d.name.last().text == "attribute");
            let Some((member, ty)) = member else {
                if attribute {
                    if attributes.contains(&name.text.as_str()) {
                        let text = &name.text;
                        self.report(
                            Diagnostic::error(
                                format!("`{text}` is defined twice in this derive"),
                                name.span,
                            )
                            .with_label("defined again here")
                            .with_help(
                                "an attribute that goes in several places is defined once, \
                                 as in `@attribute(Constructor, Field)`",
                            ),
                        );
                    }
                    attributes.push(&name.text);
                    // Generic in its own `'field`, which a use makes the
                    // field's type (T409).
                    self.type_vars.remove(&decl.field_type);
                    self.attribute_of_derive(Some(&name.text));
                    self.let_binding(binding);
                    self.attribute_of_derive(None);
                    let id = self.res.bindings.get(&name.span).copied();
                    if let (Some(id), Some(Type::Var(var))) =
                        (id, self.type_vars.get(&decl.field_type))
                    {
                        let var = *var;
                        self.attribute_is_made_once(id, name, &binding.value, var);
                        self.attribute_shows_its_field(id, name, &decl, var);
                        self.derive_attr_vars.insert(id, var);
                        // A `where 'field: Size` of an attribute that its
                        // signature does not show is kept in its scheme, so
                        // each use asks it of the field's type.
                        let traits = self.subst.traits(var);
                        let declared = self.subst.declared(var).to_vec();
                        if let Some(scheme) = self.out.def_types.get_mut(&id) {
                            if !scheme.vars.contains(&var) {
                                scheme.vars.push(var);
                                if !traits.is_empty() {
                                    scheme.bounds.push((var, traits));
                                }
                                for (t, args) in declared {
                                    scheme.declared.push((var, t, args));
                                }
                            }
                        }
                    }
                    self.type_vars.remove(&decl.field_type);
                    self.attribute_is_known(id, name);
                    continue;
                }
                if !attribute {
                    let names: Vec<String> = (sig.members.iter())
                        .map(|(id, _)| format!("`{}`", self.res.def(*id).name))
                        .collect();
                    let text = &name.text;
                    self.report(
                        Diagnostic::error(
                            format!("`{text}` is not an operation of `{trait_name}`"),
                            name.span,
                        )
                        .with_label(format!("`{trait_name}` declares no `{text}`"))
                        .with_help(format!(
                            "the operations of `{trait_name}` are {}; mark an attribute with \
                             `@attribute(Field)`, and move a helper outside the derive",
                            names.join(", ")
                        )),
                    );
                }
                self.let_binding(binding);
                continue;
            };
            if defined.contains(&member) {
                let text = &name.text;
                self.report(
                    Diagnostic::error(
                        format!("`{text}` is defined twice in this derive"),
                        name.span,
                    )
                    .with_label("defined again here")
                    .with_help("remove one of them"),
                );
            }
            defined.push(member);
            let expected = substitute(&ty, &map);
            let declared_at = self.res.def(member).span;
            self.impl_member(binding, &expected, &trait_name, declared_at);
        }
        for (member, ty) in &sig.members {
            if defined.contains(member) {
                continue;
            }
            let expected = substitute(ty, &map);
            let [shown] = self.show(&[&expected]).try_into().expect("one type");
            let name = self.res.def(*member).name.clone();
            let shape = decl.shape.word();
            self.report(
                Diagnostic::error(
                    format!("`derive {trait_name} for {shape}` does not define `{name}`"),
                    decl.span,
                )
                .with_label(format!("`{name}` is missing"))
                .with_help(format!("add `let {name} = ...`, of type `{shown}`")),
            );
        }
        self.derive = None;
    }

    /// Reports the attribute `id` of a derive when nothing says yet what it
    /// is, as one that names a value whose type is found further down: it is
    /// written and read in one way as a function, and in another as any other
    /// value.
    fn attribute_is_known(&mut self, id: Option<DefId>, name: &Name) {
        let Some(scheme) = id.and_then(|id| self.out.def_types.get(&id)).cloned() else {
            return;
        };
        let Type::Var(var) = self.subst.shallow(&scheme.ty) else {
            return;
        };
        if scheme.vars.contains(&var) {
            return;
        }
        let text = &name.text;
        self.report(
            Diagnostic::error(
                format!("the type of the attribute `{text}` is not known here"),
                name.span,
            )
            .with_label("nothing before this says what it is")
            .with_help(format!("write its type, as in `let {text}: string = ...`")),
        );
        self.subst.settle(var, Type::Error);
    }

    /// Reports the attribute `id` of a derive when its `value` is computed,
    /// and not a function or a constant, and has the attribute's own
    /// `'field` in its type: it would be made again for each field that
    /// reads it, and what one of them puts in it would be lost.
    fn attribute_is_made_once(&mut self, id: DefId, name: &Name, value: &Expr, field: TyVar) {
        let Some(ty) = self.out.def_types.get(&id).map(|scheme| scheme.ty.clone()) else {
            return;
        };
        let mut vars = Vec::new();
        collect_vars(&self.subst.resolve(&ty), &mut vars);
        if super::is_value(value) || !vars.contains(&field) {
            return;
        }
        let text = &name.text;
        self.report(
            Diagnostic::error(
                format!("the attribute `{text}` cannot be generic in `'field`"),
                name.span,
            )
            .with_label("it is computed, so it has one type")
            .with_help(format!(
                "make it a function, as in `let {text} = () => ...`, or write a concrete type"
            )),
        );
    }

    /// Reports the attribute `id` of `decl` when it goes on a constructor
    /// and names the attribute's own `'field` in its body alone: there is no
    /// field, and no argument either, that says what it is.
    fn attribute_shows_its_field(
        &mut self,
        id: DefId,
        name: &Name,
        decl: &DeriveDecl,
        field: TyVar,
    ) {
        let on_a_constructor = (decl.attributes.iter())
            .any(|a| a.def == id && a.places.contains(&AttrPlace::Constructor));
        let Some(ty) = self.out.def_types.get(&id).map(|scheme| scheme.ty.clone()) else {
            return;
        };
        let mut vars = Vec::new();
        collect_vars(&self.subst.resolve(&ty), &mut vars);
        if !on_a_constructor || vars.contains(&field) {
            return;
        }
        let text = &name.text;
        self.report(
            Diagnostic::error(
                format!("nothing says what the `'field` of the attribute `{text}` is"),
                name.span,
            )
            .with_label("it goes on a constructor, which is no field")
            .with_help("name another type variable in it, as `'a`, or write a concrete type"),
        );
    }

    fn attribute_of_derive(&mut self, attribute: Option<&str>) {
        if let Some(derive) = &mut self.derive {
            derive.attribute = attribute.map(str::to_string);
        }
    }

    /// Reports `what` at `span` if that is in an attribute of a derive, and
    /// asks for the type the derive runs on: an attribute is made once, for
    /// all types that write it, so there is none. Whether it did.
    fn asks_in_attribute(&mut self, what: &str, span: Span) -> bool {
        let Some(name) = self.derive.as_ref().and_then(|d| d.attribute.clone()) else {
            return false;
        };
        self.report(
            Diagnostic::error(format!("the attribute `{name}` cannot use `{what}`"), span)
                .with_label("an attribute is the same for every type that writes it")
                .with_help(
                    "use it in an operation of the derive, which is made for one type; an \
                     attribute has only its arguments",
                ),
        );
        true
    }

    /// Whether `id` is the `self` of the derive around, in an attribute of
    /// it; reported at `span` then.
    pub(super) fn self_of_an_attribute(&mut self, id: DefId, span: Span) -> bool {
        let Some(state) = &self.derive else {
            return false;
        };
        let Some(name) = (state.attribute.clone())
            .filter(|_| self.derive_selves.get(&id) == Some(&state.self_var))
        else {
            return false;
        };
        self.report(
            Diagnostic::error(format!("the attribute `{name}` cannot use `self`"), span)
                .with_label("an attribute is the same for every type that writes it")
                .with_help(
                    "write `'field`: in an attribute on a type it is the type itself, \
                     as in `(f: 'field => bool)`",
                ),
        );
        true
    }

    /// `Fields.map(...)` and the other intrinsics, at `span` (D329).
    pub(super) fn derive_call(
        &mut self,
        span: Span,
        callee: &Expr,
        intrinsic: Intrinsic,
        piped: Option<&Expr>,
        args: &[Arg],
    ) -> Type {
        let name = format!("{}.{}", intrinsic.module(), intrinsic.name());
        let variant = (self.derive.as_ref()).is_some_and(|d| d.shape == DeriveShape::Variant);
        let mut given: Vec<&Expr> = piped.into_iter().collect();
        let mut optional = None;
        let mut wrong = false;
        for arg in args {
            match &arg.kind {
                ArgKind::Positional(value) => given.push(value),
                ArgKind::Labeled {
                    label,
                    value: Some(value),
                } if label.text == "optional"
                    && optional.is_none()
                    && !intrinsic.on_constructors() =>
                {
                    optional = Some(value)
                }
                _ => {
                    let help = if intrinsic.on_constructors() {
                        format!("write `{}`", intrinsic.example(variant))
                    } else {
                        format!(
                            "write `{}`, with `~optional=f => ...` for the optional fields",
                            intrinsic.example(variant)
                        )
                    };
                    self.report(
                        Diagnostic::error(format!("`{name}` takes no such argument"), arg.span)
                            .with_label("not an argument of it")
                            .with_help(help),
                    );
                    wrong = true;
                }
            }
        }
        let Some(state) = self.derive.clone() else {
            let (reads, block) = if intrinsic.on_constructors() {
                ("the constructors", "derive Trait for variant = { ... }")
            } else {
                ("the fields", "derive Trait for record = { ... }")
            };
            self.report(
                Diagnostic::error(format!("`{name}` is written only in a derive"), callee.span)
                    .with_label("not in a `derive` block")
                    .with_help(format!(
                        "it reads {reads} of the type that asks for a derive: write it in \
                         `{block}`, beside the trait"
                    )),
            );
            for value in given.into_iter().chain(optional) {
                self.expr(value);
            }
            return Type::Error;
        };
        if self.asks_in_attribute(&name, callee.span) {
            // Its functions name fields that are none here.
            return Type::Error;
        }
        if intrinsic.on_constructors() && !variant {
            self.report(
                Diagnostic::error(
                    format!("`{name}` is written in a derive for a variant"),
                    callee.span,
                )
                .with_label("this derive is for a record")
                .with_help(
                    "a record has fields and no constructors: read them with \
                     `Fields.map(value, f => ...)`",
                ),
            );
            wrong = true;
        }
        if given.len() != intrinsic.arity(variant) && !wrong {
            let wanted = match intrinsic.arity(variant) {
                1 => "1 argument".to_string(),
                n => format!("{n} arguments"),
            };
            self.report(
                Diagnostic::error(format!("`{name}` takes {wanted}"), span)
                    .with_label(format!("{} given", given.len()))
                    .with_help(format!("write `{}`", intrinsic.example(variant))),
            );
            wrong = true;
        }
        if wrong {
            for value in given.into_iter().chain(optional) {
                self.expr(value);
            }
            return Type::Error;
        }
        let itself = Type::Var(state.self_var);
        let mut rest = given.into_iter();
        if intrinsic.on_constructors() {
            return self.constructors_call(span, callee, intrinsic, &state, &mut rest);
        }
        let mut on = None;
        // Its functions are checked all the same, so that `f` has a type.
        let mut known = true;
        if variant {
            let c = rest.next().expect("counted");
            self.expr(c);
            match self.derive_constructor(c, intrinsic, &name) {
                Some(id) => on = Some((id, c.span)),
                None => known = false,
            }
        } else if intrinsic.reads() {
            let value = rest.next().expect("counted");
            let ty = self.expr(value);
            let origin = super::Origin::new(
                callee.span,
                "an intrinsic reads a value of the type that asks for the derive",
            );
            self.expect(&ty, value.span, &itself, origin);
        }
        let acc = match intrinsic {
            Intrinsic::Fold => {
                let init = rest.next().expect("counted");
                let ty = self.expr(init);
                Some(ty)
            }
            _ => None,
        };
        let each = rest.next().expect("counted");
        // What the functions give: one type for every field.
        let out = match intrinsic {
            Intrinsic::Fold => acc.clone().expect("a fold"),
            _ => self.subst.fresh(),
        };
        let sees = match optional {
            Some(_) => Sees::Others,
            None => Sees::Every,
        };
        let each = (self.field_function(&state, &name, each, intrinsic, &out, sees))
            .map(|var| (each.span, var));
        let optional = optional.and_then(|f| {
            (self.field_function(&state, &name, f, intrinsic, &out, Sees::Optional))
                .map(|var| (f.span, var))
        });
        let entry = self.derive_optional.entry(state.key).or_default();
        if optional.is_some() {
            entry.1 = true;
        } else {
            entry.0 = true;
        }
        if !known {
            return Type::Error;
        }
        self.out.derive_calls.insert(
            span,
            DeriveCall {
                intrinsic,
                self_var: state.self_var,
                each,
                optional,
                on,
            },
        );
        match intrinsic {
            Intrinsic::Map | Intrinsic::List => Type::Con(TyCon::Array, vec![out]),
            Intrinsic::Fold => out,
            Intrinsic::Build => itself,
            Intrinsic::TryBuild => Type::Con(TyCon::Result, vec![itself, out]),
            Intrinsic::Match | Intrinsic::Find | Intrinsic::Each => {
                unreachable!("checked by `constructors_call`")
            }
        }
    }

    /// `Constructors.match(...)` and the others, at `span`, with the
    /// arguments `rest`, counted (T408).
    fn constructors_call<'e>(
        &mut self,
        span: Span,
        callee: &Expr,
        intrinsic: Intrinsic,
        state: &DeriveState,
        rest: &mut impl Iterator<Item = &'e Expr>,
    ) -> Type {
        match intrinsic {
            Intrinsic::Match => {
                let value = rest.next().expect("counted");
                let ty = self.expr(value);
                let origin = super::Origin::new(
                    callee.span,
                    "an intrinsic reads a value of the type that asks for the derive",
                );
                self.expect(&ty, value.span, &Type::Var(state.self_var), origin);
            }
            Intrinsic::Find => {
                let name = rest.next().expect("counted");
                let ty = self.expr(name);
                let origin = super::Origin::new(callee.span, "a constructor is found by its name");
                self.expect(
                    &ty,
                    name.span,
                    &Type::Con(TyCon::String, Vec::new()),
                    origin,
                );
            }
            _ => {}
        }
        let function = rest.next().expect("counted");
        let out = self.subst.fresh();
        let name = format!("Constructors.{}", intrinsic.name());
        let each = if let ExprKind::Function(lambda) = &function.kind {
            let param = self.at_hand(lambda, &name);
            let constructor = match self.core_def("Constructors", Ns::Type, "constructor") {
                Some(id) => Type::Con(TyCon::Named(id), Vec::new()),
                None => Type::Error,
            };
            let expected = Type::Fun(vec![Param::positional(constructor)], Box::new(out.clone()));
            self.derive_next = Some(Unroll::Constructor { param, intrinsic });
            let found = self.expr_hinted(function, &expected);
            self.derive_next = None;
            self.expect(&found, function.span, &expected, None);
            Some((function.span, state.self_var))
        } else {
            self.report(
                Diagnostic::error(
                    format!("the function given to `{name}` is written in place"),
                    function.span,
                )
                .with_label("a function written elsewhere")
                .with_help(format!(
                    "write it here, as in `{}`: it is unrolled for each constructor",
                    intrinsic.example(true)
                )),
            );
            self.expr(function);
            None
        };
        self.out.derive_calls.insert(
            span,
            DeriveCall {
                intrinsic,
                self_var: state.self_var,
                each,
                optional: None,
                on: None,
            },
        );
        match intrinsic {
            Intrinsic::Match => out,
            Intrinsic::Find => Type::Con(TyCon::Option, vec![out]),
            _ => Type::Con(TyCon::Array, vec![out]),
        }
    }

    /// The constructor `c` that an intrinsic of `Fields` reads or builds in
    /// a derive for a variant: the parameter of a function given to
    /// `Constructors`, with no ordinary function between them, so that it
    /// is known where the code is unrolled.
    fn derive_constructor(&mut self, c: &Expr, intrinsic: Intrinsic, name: &str) -> Option<DefId> {
        let id = match &c.kind {
            ExprKind::Var(path) if path.segments.len() == 1 => {
                self.res.uses.get(&path.last().span).copied()
            }
            _ => None,
        };
        let mut found = None;
        for scope in self.derive_scopes.iter().rev() {
            match scope {
                Some(Unroll::Field { .. }) => {}
                Some(Unroll::Constructor { param, intrinsic }) => {
                    if id.is_some() && *param == id {
                        found = Some(*intrinsic);
                        break;
                    }
                }
                None => break,
            }
        }
        let Some(walked) = found else {
            self.report(
                Diagnostic::error(
                    format!("`{name}` reads the payload of a constructor here"),
                    c.span,
                )
                .with_label("not the `c` of a function given to `Constructors`")
                .with_help(format!(
                    "a variant's fields are those of each constructor: write \
                     `Constructors.match(value, c => {})`, with no other function between them",
                    intrinsic.example(true)
                )),
            );
            return None;
        };
        if intrinsic.reads() && walked != Intrinsic::Match {
            self.report(
                Diagnostic::error(
                    format!(
                        "`{name}` reads a value, and the `c` of `Constructors.{}` has none",
                        walked.name()
                    ),
                    c.span,
                )
                .with_label("a constructor without a value")
                .with_help(format!(
                    "read the payload in `Constructors.match(value, c => {})`",
                    intrinsic.example(true)
                )),
            );
            return None;
        }
        id
    }

    /// `self.name` in a derive block: the name of the type that asks for
    /// the derive (T408), `self.moduleName`, the module it is in (D347), and
    /// `self.arguments`, what it is used with: `<int>` of `page<int>`, and
    /// nothing for a type without parameters.
    /// `None` where `value` is not `self` there.
    pub(super) fn derive_self_field(
        &mut self,
        span: Span,
        value: &Expr,
        name: &Name,
    ) -> Option<Type> {
        let state = self.derive.as_ref()?;
        if !crate::resolve::is_self(value) {
            return None;
        }
        let text = &name.text;
        if ["name", "moduleName", "arguments"].contains(&text.as_str()) {
            let of = state.self_var;
            if self.asks_in_attribute(&format!("self.{text}"), span) {
                return Some(Type::Error);
            }
            self.out.derive_names.insert(span, of);
            return Some(Type::Con(TyCon::String, Vec::new()));
        }
        self.report(
            Diagnostic::error(format!("`self` has no `{text}`"), name.span)
                .with_label("not a property of the type")
                .with_help(
                    "`self.name` is the name of the type that asks for the derive, \
                     `self.moduleName` its module and `self.arguments` the types it is used \
                     with; its values are read through `Fields` and `Constructors`",
                ),
        );
        Some(Type::Error)
    }

    /// The last parameter of the function `lambda` given to the intrinsic
    /// `name`: the field or the constructor that it is unrolled for. That is
    /// known while compiling, so it is no variable to give another value.
    fn at_hand(&mut self, lambda: &Function, name: &str) -> Option<DefId> {
        let (pattern, mutable) = lambda.params.iter().rev().find_map(|p| match &p.kind {
            ParamKind::Positional {
                pattern, mutable, ..
            } => Some((pattern, *mutable)),
            _ => None,
        })?;
        let PatternKind::Var(param) = &pattern.kind else {
            return None;
        };
        if mutable {
            let text = &param.text;
            self.report(
                Diagnostic::error(
                    format!("`{text}` cannot be `mut` in the function given to `{name}`"),
                    param.span,
                )
                .with_label("known while compiling, so it cannot change")
                .with_help(format!(
                    "write `{text}` without `mut`, and change a variable of your own: \
                     `let mut other = {text}`"
                )),
            );
        }
        self.res.bindings.get(&param.span).copied()
    }

    /// Whether `id` is the `'field` of a derive in one of its operations,
    /// outside every function given to an intrinsic of `Fields`: no field
    /// would ever say which type it is.
    pub(super) fn no_field_at_hand(&self, id: DefId) -> bool {
        (self.derive.as_ref()).is_some_and(|d| d.field_def == id && d.attribute.is_none())
            && !self.type_vars.contains_key(&id)
    }

    /// Reports the `'field` at `span`, of which `no_field_at_hand` holds.
    pub(super) fn field_out_of_place(&mut self, span: Span) -> Type {
        self.report(
            Diagnostic::error("there is no field here", span)
                .with_label("`'field` is the type of the field at hand")
                .with_help(
                    "use `'field` in a function given to `Fields.map`, `fold`, `build`, \
                     `tryBuild` or `list`, or in an attribute; if the function takes a value \
                     of any type, write `'a`",
                ),
        );
        Type::Error
    }

    /// The function `function` given to an intrinsic, checked with a
    /// `'field` of its own; `out` is what it gives (the error type for
    /// `tryBuild`), and `sees` the fields it is given. Its `'field`, unless
    /// it is not written in place.
    fn field_function(
        &mut self,
        state: &DeriveState,
        name: &str,
        function: &Expr,
        intrinsic: Intrinsic,
        out: &Type,
        sees: Sees,
    ) -> Option<TyVar> {
        if !matches!(function.kind, ExprKind::Function(_)) {
            self.report(
                Diagnostic::error(
                    format!("the function given to `{name}` is written in place"),
                    function.span,
                )
                .with_label("a function written elsewhere")
                .with_help(format!(
                    "write it here, as in `{}`: it is unrolled for each field",
                    intrinsic.example(state.shape == DeriveShape::Variant)
                )),
            );
            self.expr(function);
            return None;
        }
        self.subst.enter();
        let level = self.subst.level();
        let Type::Var(field) = self.subst.fresh_rigid("'field", level) else {
            unreachable!("a variable");
        };
        for &t in &state.bounds {
            match self.builtin_trait(t) {
                Some(builtin) => self.subst.add_bound(field, builtin),
                None => {
                    let args = self.bound_args(t, ITEM_LEVEL);
                    self.subst.add_declared(field, t, args);
                }
            }
        }
        self.derive_fields.insert(field);
        self.generic.insert(field);
        let outer = self.type_vars.insert(state.field_def, Type::Var(field));
        let var = Type::Var(field);
        let held = if sees == Sees::Optional {
            Type::Con(TyCon::Option, vec![var.clone()])
        } else {
            var.clone()
        };
        let param = if intrinsic.reads() {
            self.core_named("field", vec![held.clone(), var.clone()])
        } else {
            self.core_named("slot", vec![var.clone()])
        };
        let ret = match intrinsic {
            Intrinsic::Map | Intrinsic::List | Intrinsic::Fold => out.clone(),
            Intrinsic::Build => held,
            Intrinsic::TryBuild => Type::Con(TyCon::Result, vec![held, out.clone()]),
            Intrinsic::Match | Intrinsic::Find | Intrinsic::Each => {
                unreachable!("a function of `Constructors` takes a constructor")
            }
        };
        let mut params = Vec::new();
        if intrinsic == Intrinsic::Fold {
            params.push(Param::positional(out.clone()));
        }
        params.push(Param::positional(param));
        let expected = Type::Fun(params, Box::new(ret));
        let errors = self.errors();
        let f = match &function.kind {
            ExprKind::Function(lambda) => self.at_hand(lambda, name),
            _ => None,
        };
        self.derive_next = Some(Unroll::Field {
            param: f,
            var: field,
            sees,
        });
        let found = self.expr_hinted(function, &expected);
        self.derive_next = None;
        self.expect(&found, function.span, &expected, None);
        match outer {
            Some(outer) => self.type_vars.insert(state.field_def, outer),
            None => self.type_vars.remove(&state.field_def),
        };
        self.subst.leave();
        // An error inside may have kept it already; that one says why.
        if self.subst.level_of(field) < level && self.errors() == errors {
            self.report(
                Diagnostic::error("the type of a field leaves this function", function.span)
                    .with_label("a `'field` would be kept outside it")
                    .with_help(
                        "each field has its own type, so a `'field` stays inside the function: \
                         turn it into one type through the trait in `where`, as in \
                         `Encode.encode(f.value)`",
                    ),
            );
        }
        Some(field)
    }

    /// The type `name` of the core module `Fields`, with `args`.
    fn core_named(&self, name: &str, args: Vec<Type>) -> Type {
        match self.core_def("Fields", Ns::Type, name) {
            Some(id) => Type::Con(TyCon::Named(id), args),
            None => Type::Error,
        }
    }

    /// `x.name` where the derive block decides: `f.type` of a field, and
    /// any field of `self`, which a derive cannot name. `None` for any
    /// other field.
    pub(super) fn derive_field(&mut self, ty: &Type, name: &Name) -> Option<Type> {
        let ty = self.subst.shallow(ty);
        if let (Some(state), Type::Var(var)) = (&self.derive, &ty) {
            if *var == state.self_var {
                let text = &name.text;
                let diagnostic = if state.shape == DeriveShape::Variant {
                    Diagnostic::error(
                        "a derive is written for every variant, so it cannot name a field",
                        name.span,
                    )
                    .with_label(format!("`{text}` is not a field of a variant"))
                    .with_help(
                        "read each constructor's payload through \
                         `Constructors.match(value, c => Fields.map(c, f => ...))`",
                    )
                } else {
                    Diagnostic::error(
                        "a derive is written for every record, so it cannot name a field",
                        name.span,
                    )
                    .with_label(format!("`{text}` is a field of some records only"))
                    .with_help(
                        "read the fields through `Fields.map(value, f => ...)` or \
                         `Fields.fold`, where `f.name` and `f.value` are each field's",
                    )
                };
                self.report(diagnostic);
                return Some(Type::Error);
            }
        }
        if name.text != "type" {
            return None;
        }
        let Type::Con(TyCon::Named(id), args) = &ty else {
            return None;
        };
        let witness = if Some(*id) == self.core_def("Fields", Ns::Type, "field") {
            args.get(1)?
        } else if Some(*id) == self.core_def("Fields", Ns::Type, "slot") {
            args.first()?
        } else {
            return None;
        };
        let t = self.core_def("Type", Ns::Type, "t")?;
        Some(Type::Con(TyCon::Named(t), vec![witness.clone()]))
    }

    /// The `impl` of `trait_def` that `@deriving` at `span` asks for the
    /// type `def`, from the derive written in Hex: generic in the type's
    /// parameters, which need what the derive's `where` asks (D152).
    pub(super) fn user_derive_head(
        &mut self,
        trait_def: DefId,
        def: &TypeDef,
        decorators: &[Decorator],
        span: Span,
    ) {
        let Some(&id) = self.res.bindings.get(&def.name.span) else {
            return;
        };
        let trait_name = self.res.deriving_label(trait_def);
        let shape = match &def.body {
            TypeBody::Record(_) => DeriveShape::Record,
            TypeBody::Variant(_) => DeriveShape::Variant,
            TypeBody::Alias(_) => {
                let text = &def.name.text;
                self.report(
                    Diagnostic::error(
                        format!("`@deriving({trait_name})` needs a record or a variant"),
                        def.name.span,
                    )
                    .with_label(format!("`{text}` is another name for a type"))
                    .with_help(format!(
                        "derive `{trait_name}` for the type it names instead"
                    )),
                );
                return;
            }
        };
        let blocks = self.res.derive_blocks(trait_def);
        let Some(decl) = blocks
            .iter()
            .find(|d| d.shape == shape)
            .map(|d| (*d).clone())
        else {
            let (word, other) = match shape {
                DeriveShape::Record => ("record", "variants"),
                DeriveShape::Variant => ("variant", "records"),
            };
            let text = &def.name.text;
            self.report(
                Diagnostic::error(format!("`{trait_name}` has no derive for a {word}"), span)
                    .with_label(format!(
                        "`{text}` is a {word}; `{trait_name}` derives {other} only"
                    ))
                    .with_help(format!(
                        "implement it by hand: `impl {trait_name} for {text} = {{ ... }}`"
                    )),
            );
            return;
        };
        let params: Vec<Type> = (def.params.iter())
            .map(|p| self.subst.fresh_rigid(&p.text, ITEM_LEVEL))
            .collect();
        let for_type = Type::Con(TyCon::Named(id), params.clone());
        if (self.out.impls.iter()).any(|i| i.trait_def == trait_def && i.span == span) {
            return;
        }
        let hand = (self.out.impls.iter())
            .find(|i| {
                i.trait_def == trait_def
                    && matches!(&i.for_type, Type::Con(TyCon::Named(t), _) if *t == id)
            })
            .map(|i| i.span);
        // The `impl` of the same derive named twice is no hand's: that is
        // reported as a derive named twice.
        if hand
            .is_some_and(|hand| crate::resolve::deriving_paths(decorators).any(|p| p.span == hand))
        {
            return;
        }
        if let Some(hand) = hand {
            self.report(
                Diagnostic::error(
                    format!(
                        "`{trait_name}` is both derived and implemented by hand for `{}`",
                        def.name.text
                    ),
                    hand,
                )
                .with_label("implemented by hand here")
                .with_secondary(span, "and derived here")
                .with_help(format!(
                    "remove `{trait_name}` from `@deriving(...)`, or remove this `impl`"
                )),
            );
            return;
        }
        let mut vars: Vec<TyVar> = (params.iter())
            .filter_map(|p| match p {
                Type::Var(v) => Some(*v),
                _ => None,
            })
            .collect();
        let mut bounds = Vec::new();
        let mut declared = Vec::new();
        for &var in &vars {
            let mut traits = Traits::default();
            for &t in &decl.bounds {
                match self.builtin_trait(t) {
                    Some(builtin) => traits.insert(builtin),
                    None => declared.push((var, t, self.bound_args(t, ITEM_LEVEL))),
                }
            }
            if !traits.is_empty() {
                bounds.push((var, traits));
            }
        }
        // The parameters of those traits are found at each use.
        for (_, _, args) in &declared {
            args.iter().for_each(|arg| collect_vars(arg, &mut vars));
        }
        let scheme = Scheme {
            vars,
            bounds,
            declared,
            ty: for_type.clone(),
        };
        let args = self.bound_args(trait_def, ITEM_LEVEL);
        match self.builtin_trait(trait_def) {
            Some(t) => self.subst.builtin_impls.push((t, scheme)),
            None => self.subst.impls.push(ImplHead {
                trait_def,
                scheme,
                args: args.clone(),
                record: self.out.impls.len(),
            }),
        }
        let members = (self.out.traits.get(&trait_def).cloned())
            .map(|sig| {
                (sig.members.iter())
                    .filter_map(|(member, _)| {
                        let name = &self.res.def(*member).name;
                        (decl.members.iter())
                            .find(|(n, _)| n == name)
                            .map(|(_, op)| (*member, *op))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let self_var = self.derive_self(decl.self_type);
        self.out.impls.push(ImplRecord {
            trait_def,
            for_type,
            args,
            members,
            span,
            self_var: Some(self_var),
        });
        let payloads = match &def.body {
            TypeBody::Variant(ctors) => (ctors.iter())
                .map(|c| match &c.payload {
                    Some(Payload::Tuple(types)) => types.iter().map(|t| t.span).collect(),
                    _ => Vec::new(),
                })
                .collect(),
            _ => Vec::new(),
        };
        let mut uses: Vec<(AttrOwner, Decorator)> = (decorators.iter())
            .map(|d| (AttrOwner::Type, d.clone()))
            .collect();
        let fields_of = |entries: &[RecordEntry], ctor: Option<String>| {
            (entries.iter())
                .filter_map(|e| match e {
                    RecordEntry::Field(field) => Some(field),
                    _ => None,
                })
                .flat_map(|field| {
                    let ctor = ctor.clone();
                    (field.decorators.iter()).map(move |d| {
                        let owner = AttrOwner::Field {
                            ctor: ctor.clone(),
                            field: field.name.text.clone(),
                        };
                        (owner, d.clone())
                    })
                })
                .collect::<Vec<_>>()
        };
        let names = |entries: &[RecordEntry], ctor: Option<String>| {
            (entries.iter())
                .filter_map(|e| match e {
                    RecordEntry::Field(field) => Some((ctor.clone(), field.name.text.clone())),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let mut own = Vec::new();
        match &def.body {
            TypeBody::Record(entries) => {
                uses.extend(fields_of(entries, None));
                own.extend(names(entries, None));
            }
            TypeBody::Variant(ctors) => {
                for c in ctors {
                    let owner = AttrOwner::Constructor(c.name.text.clone());
                    uses.extend((c.decorators.iter()).map(|d| (owner.clone(), d.clone())));
                    if let Some(Payload::Record(entries)) = &c.payload {
                        uses.extend(fields_of(entries, Some(c.name.text.clone())));
                        own.extend(names(entries, Some(c.name.text.clone())));
                    }
                }
            }
            TypeBody::Alias(_) => {}
        }
        self.derive_requests.push(DeriveRequest {
            payloads,
            decorators: decorators.to_vec(),
            uses,
            own,
            type_def: id,
            trait_def,
            key: (self.res.user_derives.iter())
                .find(|(_, d)| d.span == decl.span)
                .map(|(k, _)| *k)
                .unwrap_or(decl.span),
            span,
        });
    }

    /// Goes on as in the file whose text is at `at`, with the `opaque`
    /// aliases it sees through, in `aliases`.
    pub(super) fn see_as_at(&mut self, at: Span, aliases: &HashMap<u32, Transparent>) {
        self.file = self.res.file_at(at);
        self.subst.transparent = aliases.get(&self.file).cloned().unwrap_or_default();
    }

    /// Once every block is checked: each field of a type that asks for a
    /// derive written in Hex has what the derive's `where` asks, as the
    /// type the derive's functions see it: an optional field whole, as an
    /// `option`, and through `~optional` as what it holds (D335).
    pub(super) fn derive_requests(&mut self, aliases: &HashMap<u32, Transparent>) {
        let requests = std::mem::take(&mut self.derive_requests);
        for request in requests {
            self.see_as_at(request.span, aliases);
            let Some(decl) = self.res.user_derives.get(&request.key).cloned() else {
                continue;
            };
            let Some(type_decl) = self.out.types.get(&request.type_def).cloned() else {
                continue;
            };
            self.attribute_uses(&request, &decl, &type_decl, aliases, false);
            self.spread_attribute_uses(&request, &decl, &type_decl, aliases);
            self.see_as_at(request.span, aliases);
            let fields: Vec<Seen> = match &type_decl.body {
                DeclBody::Record(fields) => (fields.iter())
                    .map(|f| Seen {
                        name: f.name.clone(),
                        span: f.span,
                        optional: f.optional,
                        ty: f.ty.clone(),
                        of: None,
                    })
                    .collect(),
                DeclBody::Variant(ctors) => {
                    let mut seen = Vec::new();
                    for (k, ctor) in ctors.iter().enumerate() {
                        match &ctor.payload {
                            CtorPayload::None => {}
                            CtorPayload::Tuple(types) => {
                                for (i, ty) in types.iter().enumerate() {
                                    let span = (request.payloads.get(k))
                                        .and_then(|spans| spans.get(i).copied())
                                        .unwrap_or(request.span);
                                    seen.push(Seen {
                                        name: i.to_string(),
                                        span,
                                        optional: false,
                                        ty: ty.clone(),
                                        of: Some((ctor.name.clone(), true)),
                                    });
                                }
                            }
                            CtorPayload::Record => {
                                let Some(DeclBody::Record(fields)) =
                                    self.out.types.get(&ctor.id).map(|d| d.body.clone())
                                else {
                                    continue;
                                };
                                for f in fields {
                                    seen.push(Seen {
                                        name: f.name.clone(),
                                        span: f.span,
                                        optional: f.optional,
                                        ty: f.ty.clone(),
                                        of: Some((ctor.name.clone(), false)),
                                    });
                                }
                            }
                        }
                    }
                    seen
                }
                DeclBody::Alias(_) => continue,
            };
            let (whole, inner) = self
                .derive_optional
                .get(&request.key)
                .copied()
                .unwrap_or_default();
            let whole = whole || !inner;
            let snapshot = self.subst.snapshot();
            let map: std::collections::HashMap<TyVar, Type> = (type_decl.params.iter())
                .map(|p| {
                    let [name] = self.show(&[&Type::Var(*p)]).try_into().expect("one");
                    let Type::Var(var) = self.subst.fresh_rigid(&name, ITEM_LEVEL) else {
                        unreachable!("a variable");
                    };
                    for &t in &decl.bounds {
                        match self.builtin_trait(t) {
                            Some(builtin) => self.subst.add_bound(var, builtin),
                            None => {
                                let args = self.bound_args(t, ITEM_LEVEL);
                                self.subst.add_declared(var, t, args);
                            }
                        }
                    }
                    (*p, Type::Var(var))
                })
                .collect();
            let mut missing = Vec::new();
            'fields: for field in &fields {
                let ty = substitute(&field.ty, &map);
                let held = match &ty {
                    Type::Con(TyCon::Option, args) if args.len() == 1 => Some(args[0].clone()),
                    _ if field.optional => Some(ty.clone()),
                    _ => None,
                };
                let stored = if field.optional {
                    Type::Con(TyCon::Option, vec![ty.clone()])
                } else {
                    ty.clone()
                };
                let mut seen = Vec::new();
                match held {
                    Some(held) => {
                        if whole {
                            seen.push(stored);
                        }
                        if inner {
                            seen.push(held);
                        }
                    }
                    None => seen.push(stored),
                }
                for ty in seen {
                    for &t in &decl.bounds {
                        if self.takes_a_type(t) {
                            // Reported where the derive asks for it.
                            continue;
                        }
                        // The type that lacks it: the field's, or one
                        // inside it, as `member` in `Map.t<member, int>`,
                        // whose `impl` asks it of its types inside.
                        let failed = match self.builtin_trait(t) {
                            Some(builtin) => {
                                self.subst.require(&ty, Traits::of(&[builtin]), field.span)
                            }
                            None => {
                                let args = self.bound_args(t, ITEM_LEVEL);
                                self.subst.require_declared(&ty, t, &args, None)
                            }
                        };
                        // The trait that the `impl` of the field's type, or
                        // of one inside it, needs of what that holds.
                        let mut needs = None;
                        let lacking = match failed {
                            Ok(()) => None,
                            Err(Mismatch::Declared { ty: inner, missing }) if missing == t => {
                                Some(inner)
                            }
                            Err(Mismatch::Declared { ty: inner, missing }) => {
                                needs = Some((inner, self.res.def(missing).name.clone()));
                                Some(ty.clone())
                            }
                            Err(Mismatch::Trait { ty: inner, missing })
                                if self.builtin_trait(t) != Some(missing) =>
                            {
                                needs = Some((inner, missing.name().to_string()));
                                Some(ty.clone())
                            }
                            Err(_) => Some(ty.clone()),
                        };
                        if let Some(inner) = lacking {
                            // Shown now: the rollback forgets its variables.
                            let [shown, inner_shown] =
                                self.show(&[&ty, &inner]).try_into().expect("two");
                            let inner = self.subst.resolve(&inner);
                            let needs = needs.map(|(ty, name)| {
                                let [shown] = self.show(&[&ty]).try_into().expect("one");
                                (shown, name)
                            });
                            missing.push((field, shown, inner, inner_shown, t, needs));
                            continue 'fields;
                        }
                    }
                }
            }
            self.subst.rollback(snapshot);
            for (field, shown, ty, inner_shown, t, needs) in missing {
                // A trait with a derive written in Hex is named by its path
                // and the derive as `@deriving` names it (`derive_name`):
                // `Symmetry.Rename` and `Symmetry`.
                let trait_name = match self.res.user_derive_of(t) {
                    Some(_) => self.res.type_path(t, self.file),
                    None => self.res.def(t).name.clone(),
                };
                let derive_name = self.res.derive_name(t, self.file);
                let type_name = type_decl.name.clone();
                let asked = self.res.derive_name(request.trait_def, self.file);
                // The type to change, when it is inside the field's.
                let inside = (inner_shown != shown).then(|| format!(", the type inside `{shown}`"));
                let inside = inside.unwrap_or_default();
                let shown_field = shown;
                let shown = inner_shown;
                // A type of this package, which may ask for the derive; one
                // of the standard library or of another package may not
                // (T412).
                let package = |file: u32| self.res.file_packages.get(file as usize).copied();
                let here = package(self.res.def(request.type_def).file);
                let own = match &ty {
                    Type::Con(TyCon::Named(id), _) => {
                        let file = self.res.def(*id).file;
                        !self.res.stdlib_files.contains(&file)
                            && package(file) == here
                            && self.res.user_derive_of(t).is_some()
                            // `@deriving` is for a record or a variant.
                            && !matches!(
                                self.out.types.get(id).map(|decl| &decl.body),
                                Some(DeclBody::Alias(_))
                            )
                    }
                    _ => false,
                };
                let what = match &field.of {
                    None => format!("field `{}` of `{type_name}`", field.name),
                    Some((ctor, false)) => format!("field `{}` of `{ctor}`", field.name),
                    Some((ctor, true)) => format!("value `{}` of `{ctor}`", field.name),
                };
                // An `impl` lives in the module of the trait or of the type
                // (coherence): with both in other packages, none can be
                // written here.
                let elsewhere = package(self.res.def(t).file) != here
                    && match &ty {
                        Type::Con(TyCon::Named(id), _) => package(self.res.def(*id).file) != here,
                        _ => true,
                    };
                let other = match &field.of {
                    Some((ctor, true)) => format!("`{ctor}`"),
                    _ => format!("`{}`", field.name),
                };
                let help = if let Some((inner, needed)) = needs {
                    format!(
                        "its `impl` of `{trait_name}` is only for a type that holds one with \
                         `{needed}`, which `{inner}` does not have"
                    )
                } else if own {
                    format!("add `@deriving({derive_name})` to `{shown}`{inside}")
                } else if elsewhere && self.res.is_json_codec(t) {
                    // What has a JSON form (D323).
                    "use a number, `bool`, `string`, `option`, `array`, `Map.t<string, ...>`, \
                     `Json.t`, or a type with `@deriving(Json)`"
                        .to_string()
                } else if elsewhere {
                    format!(
                        "give {other} a type that has `{trait_name}`: an `impl` is written in \
                         the module of `{trait_name}` or of `{shown}`{inside}, and both are of \
                         another package"
                    )
                } else {
                    // Written in the module of the trait or of the type,
                    // where the trait is named alone.
                    let head = &self.res.def(t).name;
                    format!(
                        "implement it with `impl {head} for {shown} = {{ ... }}`{inside}, or give \
                         {other} a type that has it"
                    )
                };
                let every = if field.of.is_some() {
                    "every value of every constructor"
                } else {
                    "every field"
                };
                self.report(
                    Diagnostic::error(
                        format!(
                            "{what} is {} `{shown_field}`, which has no `{trait_name}`",
                            article(&shown_field)
                        ),
                        field.span,
                    )
                    .with_label(format!("`{shown}` does not implement `{trait_name}`"))
                    .with_secondary(
                        request.span,
                        format!("`@deriving({asked})` asks it of {every}"),
                    )
                    .with_help(help),
                );
            }
        }
    }

    /// `@written` at `place`, an attribute of the derive written in Hex for
    /// `trait_def` (T409): one of its block has it, for this place. Whether
    /// an `OptionalField` one is on an optional field is checked with the
    /// fields (see `derive_requests`).
    pub(super) fn user_attribute_place(
        &mut self,
        written: &str,
        namespace: &str,
        trait_def: DefId,
        place: Place,
        span: Span,
    ) {
        let attribute = written.rsplit('.').next().unwrap_or(written);
        let found = self.res.user_attributes(trait_def, attribute);
        if found.is_empty() {
            let mut names: Vec<String> = Vec::new();
            for block in self.res.derive_blocks(trait_def) {
                for a in &block.attributes {
                    let name = format!("`@{namespace}.{}`", a.name);
                    if !names.contains(&name) {
                        names.push(name);
                    }
                }
            }
            let help = match names.as_slice() {
                [] => format!("`{namespace}` has no attributes"),
                [one] => format!("its attribute is {one}"),
                [init @ .., last] => format!("its attributes are {} and {last}", init.join(", ")),
            };
            self.report(
                Diagnostic::error(format!("unknown attribute `@{written}`"), span)
                    .with_label(format!("not an attribute of `{namespace}`"))
                    .with_help(help),
            );
            return;
        }
        let fits = |p: &AttrPlace| match place {
            Place::Type => *p == AttrPlace::Type,
            Place::Constructor => *p == AttrPlace::Constructor,
            Place::Field => matches!(p, AttrPlace::Field | AttrPlace::OptionalField),
        };
        if (found.iter()).any(|(_, a)| a.places.iter().any(fits)) {
            return;
        }
        let here = match place {
            Place::Type => "not on the type",
            Place::Constructor => "not on a constructor",
            Place::Field => "not on a field",
        };
        let first = found[0]
            .1
            .places
            .first()
            .copied()
            .unwrap_or(AttrPlace::Field);
        // `(...)` for an attribute that takes values, as `@key(...)`.
        let takes = (self.out.def_types.get(&found[0].1.def)).is_some_and(|scheme| {
            matches!(&scheme.ty, Type::Fun(params, _)
                if params.iter().any(|p| !p.optional && p.label.is_none()))
        });
        let shown = if takes {
            format!("{written}(...)")
        } else {
            written.to_string()
        };
        let (goes, help) = match first {
            AttrPlace::Type => (
                "goes on the type".to_string(),
                format!("write `@{shown}` on the line above the type"),
            ),
            AttrPlace::Constructor => (
                "goes on a constructor".to_string(),
                format!("write it before a constructor, as in `| @{shown} Home`"),
            ),
            AttrPlace::Field | AttrPlace::OptionalField => (
                "goes on a field".to_string(),
                format!("write it before a field, as in `@{shown} name: t`"),
            ),
        };
        self.report(
            Diagnostic::error(format!("`@{written}` {goes}"), span)
                .with_label(here)
                .with_help(help),
        );
    }

    /// The attributes of the derive of `request` on its type (T409): each
    /// is in a place its `@attribute` names, once, and is checked as a
    /// call where it is written, with `'field` the field's type and `self`
    /// the type; the code generator evaluates it for `f.attrs.x`.
    /// Its arguments are read as the file that has them sees types, also
    /// where a type of another file copies the field (`copied`).
    fn attribute_uses(
        &mut self,
        request: &DeriveRequest,
        decl: &DeriveDecl,
        type_decl: &TypeDecl,
        aliases: &HashMap<u32, Transparent>,
        copied: bool,
    ) {
        let trait_def = request.trait_def;
        let params: Vec<TyVar> = (type_decl.params.iter())
            .map(|p| {
                let name = match self.param_defs.get(p) {
                    Some(id) => self.res.def(*id).name.clone(),
                    None => "'a".to_string(),
                };
                let Type::Var(var) = self.subst.fresh_rigid(&name, ITEM_LEVEL) else {
                    unreachable!("a variable");
                };
                var
            })
            .collect();
        let map: std::collections::HashMap<TyVar, Type> = (type_decl.params.iter().copied())
            .zip(params.iter().map(|v| Type::Var(*v)))
            .collect();
        let for_type = Type::Con(
            TyCon::Named(request.type_def),
            params.iter().map(|v| Type::Var(*v)).collect(),
        );
        // An argument may name the type's own `'a`. In a copy, that is the
        // `'a` of the type that has the attribute: what the spread gives it.
        self.type_vars.clear();
        self.copied_attribute = copied;
        self.attribute_vars.clone_from(&params);
        for (param, var) in type_decl.params.iter().zip(&params) {
            if let Some(id) = self.param_defs.get(param) {
                self.type_vars.insert(*id, Type::Var(*var));
            }
        }
        let mut seen: Vec<(AttrOwner, DefId)> = Vec::new();
        for (owner, decorator) in &request.uses {
            if copied {
                self.type_vars.clear();
            }
            let segments = &decorator.name.segments;
            let name = segments.last().map(|n| n.text.as_str()).unwrap_or("");
            // Whose it is where it is written: a short one that a spread
            // copies stays that of the derive it had there, also when this
            // type has another derive with an attribute of the name.
            let owner_of_name = (self.res.attribute_uses.get(&decorator.span))
                .and_then(|id| self.res.derive_of(*id));
            if owner_of_name != Some(Derive::User(trait_def)) {
                continue;
            }
            let Some(attr) = (decl.attributes.iter()).find(|a| a.name == name).cloned() else {
                if self.res.user_attributes(trait_def, name).is_empty() {
                    // No block has it: reported as unknown.
                    continue;
                }
                let trait_name = self.res.trait_label(trait_def);
                let shape = decl.shape.word();
                self.report(
                    Diagnostic::error(
                        format!("`@{name}` is not an attribute of `derive {trait_name} for {shape}`"),
                        decorator.span,
                    )
                    .with_label(format!("`{}` is a {shape}", type_decl.name))
                    .with_help(format!(
                        "the derive of `{trait_name}` for another shape has `@{name}`; remove it here"
                    )),
                );
                continue;
            };
            // In a place where no block has it: reported with the decorators.
            let fits = |a: &DeriveAttr| match owner {
                AttrOwner::Type => a.places.contains(&AttrPlace::Type),
                AttrOwner::Constructor(_) => a.places.contains(&AttrPlace::Constructor),
                AttrOwner::Field { .. } => (a.places.iter())
                    .any(|p| matches!(p, AttrPlace::Field | AttrPlace::OptionalField)),
            };
            if !fits(&attr) {
                let blocks = self.res.user_attributes(trait_def, name);
                if blocks.iter().any(|(_, a)| fits(a)) {
                    let trait_name = self.res.trait_label(trait_def);
                    let shape = decl.shape.word();
                    let here = match owner {
                        AttrOwner::Type => "the type",
                        AttrOwner::Constructor(_) => "a constructor",
                        AttrOwner::Field { .. } => "a field",
                    };
                    let mut said = Diagnostic::error(
                        format!(
                            "`@{name}` does not go on {here} in `derive {trait_name} for {shape}`"
                        ),
                        decorator.span,
                    )
                    .with_label(format!("on {here} of `{}`, a {shape}", type_decl.name))
                    .with_help(format!(
                        "only the derive of `{trait_name}` for the other shape has it there; \
                         remove it here"
                    ));
                    if copied {
                        let whose = format!("`{}` copies {here} that has it", type_decl.name);
                        said = said.with_secondary(request.span, whose);
                    }
                    self.report(said);
                }
                continue;
            }
            // The field's type, as the attribute sees it; on the type, the
            // type itself, as `@Validate.with` takes the whole record.
            let mut field_ty = matches!(owner, AttrOwner::Type).then(|| for_type.clone());
            let mut open_field = None;
            if let AttrOwner::Field { ctor, field } = owner {
                let Some(found) = self.field_of_owner(type_decl, ctor.as_deref(), field) else {
                    continue;
                };
                let ty = substitute(&found.ty, &map);
                let held = match &ty {
                    Type::Con(TyCon::Option, args) if args.len() == 1 && !found.optional => {
                        Some(args[0].clone())
                    }
                    _ if found.optional => Some(ty.clone()),
                    _ => None,
                };
                let whole = if found.optional {
                    Type::Con(TyCon::Option, vec![ty.clone()])
                } else {
                    ty
                };
                open_field = match &whole {
                    Type::Var(var) if attr.places.contains(&AttrPlace::OptionalField) => Some(*var),
                    _ => None,
                };
                let place = match (&held, attr.places.contains(&AttrPlace::OptionalField)) {
                    (Some(_), true) => AttrPlace::OptionalField,
                    _ if attr.places.contains(&AttrPlace::Field) => AttrPlace::Field,
                    _ => AttrPlace::OptionalField,
                };
                // Else it would be written and do nothing (D476).
                if held.is_some() && self.derive_attr_optional.get(&attr.def) == Some(&false) {
                    let written = &decorator.name;
                    let shown: Vec<_> =
                        (written.segments.iter()).map(|n| n.text.as_str()).collect();
                    let shown = shown.join(".");
                    let trait_name = self.res.trait_label(trait_def);
                    let label = if found.optional {
                        format!("`{field}` may be left out")
                    } else {
                        format!("`{field}` is an `option`")
                    };
                    let mut said = Diagnostic::error(
                        format!("`@{shown}` does not go on an optional field"),
                        decorator.span,
                    )
                    .with_label(label)
                    .with_help(format!(
                        "the derive of `{trait_name}` reads it of required fields only: make \
                         `{field}` one, or remove the attribute"
                    ));
                    if copied {
                        let whose = format!("`{}` copies the field", type_decl.name);
                        said = said.with_secondary(request.span, whose);
                    }
                    self.report(said);
                    continue;
                }
                field_ty = match (place, held) {
                    (AttrPlace::OptionalField, Some(held)) => Some(held),
                    (AttrPlace::OptionalField, None) => {
                        self.report(
                            Diagnostic::error(
                                format!("`@{name}` goes on an optional field"),
                                decorator.span,
                            )
                            .with_label(format!("`{field}` is not optional"))
                            .with_help(format!(
                                "write it on a field `{field}?: t` or of an `option` type"
                            )),
                        );
                        continue;
                    }
                    _ => Some(whole),
                };
            }
            if seen.contains(&(owner.clone(), attr.def)) {
                self.report(
                    Diagnostic::error(format!("`@{name}` is written twice here"), decorator.span)
                        .with_label("written again")
                        .with_help("remove one of them"),
                );
                continue;
            }
            seen.push((owner.clone(), attr.def));
            self.see_as_at(decorator.span, aliases);
            let Some(scheme) = self.out.def_types.get(&attr.def).cloned() else {
                continue;
            };
            let mut fresh = self.subst.fresh_map(&scheme, Some(decorator.span));
            if let Some(&self_var) = self.derive_selves.get(&decl.self_type) {
                fresh.insert(self_var, for_type.clone());
            }
            // By its own type, which no file sees more of: an `opaque` alias
            // of a function is a value.
            let own = self.subst.shallow(&scheme.ty);
            if own == Type::Error {
                continue;
            }
            let called = matches!(own, Type::Fun(..));
            let ty = substitute(&scheme.ty, &fresh);
            if let (Some(field_ty), Some(var)) = (&field_ty, self.derive_attr_vars.get(&attr.def)) {
                let wanted = fresh.get(var).cloned().unwrap_or(Type::Var(*var));
                let origin = super::Origin::new(
                    attr.span,
                    match owner {
                        AttrOwner::Type => "on a type, the attribute's `'field` is that type",
                        _ => "the attribute's `'field` is the type of the field it is on",
                    },
                );
                self.expect(field_ty, decorator.span, &wanted, origin);
            }
            // The types of the arguments are kept for this use alone.
            let outer = std::mem::take(&mut self.out.expr_types);
            let noted = std::mem::take(&mut self.out.notes);
            self.attr_names = Some(Vec::new());
            // As deep as the value of a `let`: the type's own `'a` is of that
            // level, and a `let` in an argument is not generic in it.
            self.subst.enter();
            let ok = self.attribute_args(decorator, attr.span, &ty, called);
            self.subst.leave();
            let names = self.attr_names.take().unwrap_or_default();
            let mut types = std::mem::replace(&mut self.out.expr_types, outer);
            let notes = std::mem::replace(&mut self.out.notes, noted);
            self.out.notes.extend(&notes);
            self.out
                .expr_types
                .extend(types.iter().map(|(span, ty)| (*span, ty.clone())));
            if !ok {
                continue;
            }
            let names = (names.into_iter())
                .filter_map(|id| Some((id, self.out.def_types.get(&id)?.clone())))
                .collect();
            let ty = self.subst.resolve(&ty);
            let field_var = (self.derive_attr_vars.get(&attr.def))
                .zip(field_ty.as_ref())
                .map(|(var, ty)| (*var, self.subst.resolve(ty)));
            types.insert(decorator.span, ty.clone());
            self.out
                .derive_attrs
                .entry(request.type_def)
                .or_default()
                .push(AttrRecord {
                    trait_def,
                    owner: owner.clone(),
                    attr: attr.def,
                    span: decorator.span,
                    field: field_var,
                    args: decorator.args.clone().unwrap_or_default(),
                    labeled: (decorator.labeled.iter())
                        .map(|a| (a.label.text.clone(), a.value.clone()))
                        .collect(),
                    ty,
                    called,
                    params: params.clone(),
                    open_field,
                    types,
                    names,
                    notes,
                });
        }
        self.type_vars.clear();
        self.copied_attribute = false;
        self.attribute_vars.clear();
    }

    /// Checks the arguments of the attribute written as `decorator`, whose
    /// type at this use is `ty`, which is declared at `declared` and is a
    /// function if `called`. False when they are wrong, reported.
    fn attribute_args(
        &mut self,
        decorator: &Decorator,
        declared: Span,
        ty: &Type,
        called: bool,
    ) -> bool {
        let name = decorator.name.last().text.as_str();
        let args = decorator.args.as_deref().unwrap_or_default();
        match self.subst.shallow(ty) {
            Type::Fun(params, _) if called => {
                let positional: Vec<&Param> = params.iter().filter(|p| p.label.is_none()).collect();
                let required = params.iter().filter(|p| !p.optional && p.label.is_none());
                // A function with no parameters may be written alone,
                // as `@string` (T413, D336 (4)).
                if (decorator.args.is_none() && !positional.is_empty())
                    || args.len() < required.count()
                    || args.len() > positional.len()
                {
                    let wanted = positional.len();
                    self.report(
                        Diagnostic::error(
                            format!(
                                "`@{name}` takes {wanted} argument{}",
                                if wanted == 1 { "" } else { "s" }
                            ),
                            decorator.span,
                        )
                        .with_label(format!("{} given", args.len()))
                        .with_help(format!(
                            "write `@{name}(...)` with the arguments of `{name}` in the derive"
                        )),
                    );
                    for arg in args {
                        self.expr(arg);
                    }
                    return false;
                }
                for (arg, param) in args.iter().zip(positional) {
                    let found = self.expr_hinted(arg, &param.ty);
                    let origin = super::Origin::new(declared, "the attribute's parameter");
                    self.expect(&found, arg.span, &param.ty, origin);
                }
                if !self.labeled_attribute_args(name, decorator, &params) {
                    return false;
                }
            }
            _ if !args.is_empty() || decorator.args.is_some() => {
                self.report(
                    Diagnostic::error(format!("`@{name}` takes no arguments"), decorator.span)
                        .with_label("nothing goes in the parentheses")
                        .with_help(format!(
                            "write `@{name}` alone: it is a value of the derive"
                        )),
                );
                for arg in args {
                    self.expr(arg);
                }
                return false;
            }
            _ => {}
        }
        true
    }

    /// The labeled arguments of the attribute `name` written as
    /// `decorator`, against the parameters `params` of its function
    /// (T458): each label is one of a parameter, written once, with a value
    /// of its type, and a labeled parameter that is not optional is given.
    /// False when one is wrong, reported.
    fn labeled_attribute_args(
        &mut self,
        name: &str,
        decorator: &Decorator,
        params: &[Param],
    ) -> bool {
        let mut ok = true;
        let mut given: Vec<&str> = Vec::new();
        for arg in &decorator.labeled {
            let label = arg.label.text.as_str();
            let Some(param) = params.iter().find(|p| p.label.as_deref() == Some(label)) else {
                let labels: Vec<String> = (params.iter())
                    .filter_map(|p| p.label.as_ref().map(|l| format!("`~{l}`")))
                    .collect();
                let help = match labels.as_slice() {
                    [] => format!("`@{name}` takes no labeled arguments; remove it"),
                    [one] => format!("its label is {one}"),
                    [init @ .., last] => format!("its labels are {} and {last}", init.join(", ")),
                };
                self.report(
                    Diagnostic::error(format!("`@{name}` has no label `~{label}`"), arg.label.span)
                        .with_label("unknown label")
                        .with_help(help),
                );
                self.expr(&arg.value);
                ok = false;
                continue;
            };
            if given.contains(&label) {
                self.report(
                    Diagnostic::error(format!("`~{label}` is given twice"), arg.span)
                        .with_label("given again")
                        .with_help("remove one of them"),
                );
                ok = false;
                continue;
            }
            given.push(label);
            let found = self.expr_hinted(&arg.value, &param.ty);
            let origin = super::Origin::new(arg.label.span, "the attribute's parameter");
            self.expect(&found, arg.value.span, &param.ty, origin);
        }
        for param in params {
            let Some(label) = &param.label else { continue };
            if !param.optional && !given.contains(&label.as_str()) {
                self.report(
                    Diagnostic::error(format!("`@{name}` needs `~{label}`"), decorator.span)
                        .with_label(format!("`~{label}` is missing"))
                        .with_help(format!("write `~{label}=...` in its parentheses")),
                );
                ok = false;
            }
        }
        ok
    }

    /// The attributes of the fields a type spread copies into the type of
    /// `request` (D28), as the type that declares them writes them: read
    /// by `f.attrs.x` as the type's own. What is wrong with one is
    /// reported where it is written, once.
    fn spread_attribute_uses(
        &mut self,
        request: &DeriveRequest,
        decl: &DeriveDecl,
        type_decl: &TypeDecl,
        aliases: &HashMap<u32, Transparent>,
    ) {
        let mut records: Vec<(Option<String>, Vec<crate::types::FieldType>)> = Vec::new();
        match &type_decl.body {
            DeclBody::Record(fields) => records.push((None, fields.clone())),
            DeclBody::Variant(ctors) => {
                for c in ctors {
                    if let Some(DeclBody::Record(fields)) =
                        self.out.types.get(&c.id).map(|t| &t.body)
                    {
                        records.push((Some(c.name.clone()), fields.clone()));
                    }
                }
            }
            DeclBody::Alias(_) => {}
        }
        let mut uses = Vec::new();
        for (ctor, fields) in records {
            for field in fields {
                if request.own.contains(&(ctor.clone(), field.name.clone())) {
                    continue;
                }
                let owner = AttrOwner::Field {
                    ctor: ctor.clone(),
                    field: field.name.clone(),
                };
                uses.extend(field.attributes.iter().map(|d| (owner.clone(), d.clone())));
            }
        }
        if uses.is_empty() {
            return;
        }
        let copied = DeriveRequest {
            type_def: request.type_def,
            trait_def: request.trait_def,
            key: request.key,
            span: request.span,
            payloads: Vec::new(),
            decorators: request.decorators.clone(),
            uses,
            own: Vec::new(),
        };
        let before = self.out.diagnostics.len();
        self.attribute_uses(&copied, decl, type_decl, aliases, true);
        self.once_from(before);
    }

    /// Of the diagnostics from number `before` on, leaves those that were
    /// not told yet: an attribute that a type spread copies is checked for
    /// each type.
    pub(super) fn once_from(&mut self, before: usize) {
        let added = self.out.diagnostics.split_off(before);
        for diagnostic in added {
            let again = (self.out.diagnostics.iter()).any(|d| {
                d.message == diagnostic.message && d.primary.span == diagnostic.primary.span
            });
            if !again {
                self.out.diagnostics.push(diagnostic);
            }
        }
    }

    /// The field `field` of the type `type_decl`, or of its constructor
    /// `ctor`'s inline record.
    fn field_of_owner(
        &self,
        type_decl: &TypeDecl,
        ctor: Option<&str>,
        field: &str,
    ) -> Option<crate::types::FieldType> {
        let fields = match (ctor, &type_decl.body) {
            (None, DeclBody::Record(fields)) => fields.clone(),
            (Some(ctor), DeclBody::Variant(ctors)) => {
                let id = ctors.iter().find(|c| c.name == ctor)?.id;
                match &self.out.types.get(&id)?.body {
                    DeclBody::Record(fields) => fields.clone(),
                    _ => return None,
                }
            }
            _ => return None,
        };
        fields.into_iter().find(|f| f.name == field)
    }

    /// `f.attrs.x`, `c.attrs.x` or `self.attrs.x` at `span` in a derive
    /// block (T409): an `option` of what the attribute `x` of this derive
    /// gives where it is written, `None` where it is not. `None` (of Rust)
    /// where `value` is not `attrs` of one of them.
    pub(super) fn derive_attr_read(
        &mut self,
        span: Span,
        value: &Expr,
        name: &Name,
    ) -> Option<Type> {
        let state = self.derive.clone()?;
        // `f.attrs.x`, or `f.attrs.Json.x` for the attributes of another
        // derive.
        let (base, other) = match crate::resolve::attrs_of_derive(value) {
            Some((base, derive)) => (base, Some(derive)),
            None => {
                let ExprKind::Field {
                    value: base,
                    name: attrs,
                } = &value.kind
                else {
                    return None;
                };
                if attrs.text != "attrs" {
                    return None;
                }
                (&**base, None)
            }
        };
        // Who reads: `self`, or the `f` or `c` of an unrolled function.
        let (of, place, field) = if crate::resolve::is_self(base) {
            if self.asks_in_attribute(&format!("self.attrs.{}", name.text), span) {
                return Some(Type::Error);
            }
            (None, AttrPlace::Type, None)
        } else {
            let ExprKind::Var(path) = &base.kind else {
                return None;
            };
            let id = *self.res.uses.get(&path.last().span)?;
            let mut found = None;
            let mut within = false;
            for scope in self.derive_scopes.iter().rev() {
                match scope {
                    Some(Unroll::Field { param, var, sees }) if *param == Some(id) => {
                        found = Some((AttrPlace::Field, Some((*var, *sees))));
                        break;
                    }
                    Some(Unroll::Constructor { param, .. }) if *param == Some(id) => {
                        found = Some((AttrPlace::Constructor, None));
                        break;
                    }
                    Some(_) => {}
                    None => within = true,
                }
            }
            let Some((place, field)) = found else {
                // Not the parameter of a function given to an intrinsic:
                // the field lookup says so.
                return None;
            };
            if within {
                let text = path.last().text.clone();
                self.report(
                    Diagnostic::error(
                        format!("`{text}.attrs` cannot be read in another function"),
                        span,
                    )
                    .with_label("this function is not unrolled for each field")
                    .with_help(format!(
                        "read it outside, as in `let {0} = {text}.attrs.{0}`, and use that",
                        name.text
                    )),
                );
                return Some(Type::Error);
            }
            (Some(id), place, field)
        };
        let own = self.res.user_derives.get(&state.key).cloned()?;
        let (decl, trait_def) = match other {
            None => (own, state.trait_def),
            Some(derive) => match self.other_derive(&own, derive) {
                Some(found) => found,
                None => return Some(Type::Error),
            },
        };
        let text = &name.text;
        let Some(attr) = decl.attributes.iter().find(|a| a.name == *text).cloned() else {
            let trait_name = self.res.def(trait_def).name.clone();
            let names: Vec<String> = decl
                .attributes
                .iter()
                .map(|a| format!("`{}`", a.name))
                .collect();
            let help = match names.as_slice() {
                [] => format!(
                    "declare it in this block: `@attribute(Field)` before `let {text} = ...`"
                ),
                [one] => format!("the attribute of this derive is {one}"),
                [init @ .., last] => format!(
                    "the attributes of this derive are {} and {last}",
                    init.join(", ")
                ),
            };
            self.report(
                Diagnostic::error(
                    format!("this derive of `{trait_name}` has no attribute `{text}`"),
                    name.span,
                )
                .with_label("not an attribute of this block")
                .with_help(help),
            );
            return Some(Type::Error);
        };
        let fits = match place {
            AttrPlace::Field => attr
                .places
                .iter()
                .any(|p| matches!(p, AttrPlace::Field | AttrPlace::OptionalField)),
            other => attr.places.contains(&other),
        };
        let only_optional = !attr.places.contains(&AttrPlace::Field)
            && attr.places.contains(&AttrPlace::OptionalField);
        let wrong = if !fits {
            let goes: Vec<&str> = (attr.places.iter())
                .map(|p| match p {
                    AttrPlace::Type => "the type",
                    AttrPlace::Constructor => "a constructor",
                    AttrPlace::Field => "a field",
                    AttrPlace::OptionalField => "an optional field",
                })
                .collect();
            let here = match place {
                AttrPlace::Type => "the type",
                AttrPlace::Constructor => "a constructor",
                _ => "a field",
            };
            Some(format!(
                "`@{text}` goes on {}, not on {here}",
                goes.join(" or ")
            ))
        } else if only_optional && matches!(field, Some((_, sees)) if sees != Sees::Optional) {
            Some(format!(
                "`@{text}` goes on an optional field, which `~optional=f => ...` is given"
            ))
        } else {
            None
        };
        if let Some(label) = wrong {
            self.report(
                Diagnostic::error(format!("`{text}` cannot be read here"), name.span)
                    .with_label(label)
                    .with_help(match attr.places.first() {
                        Some(AttrPlace::Type) => format!("read it as `self.attrs.{text}`"),
                        Some(AttrPlace::Constructor) => format!(
                            "read it as `c.attrs.{text}`, in a function given to `Constructors`"
                        ),
                        Some(AttrPlace::OptionalField) => format!(
                            "read it as `f.attrs.{text}`, in the function given to `~optional=`"
                        ),
                        _ => {
                            format!("read it as `f.attrs.{text}`, in a function given to `Fields`")
                        }
                    }),
            );
            return Some(Type::Error);
        }
        let mut scheme = self.out.def_types.get(&attr.def).cloned()?;
        scheme.ty = self.subst.resolve(&scheme.ty);
        // As where it is written ([`AttrRecord::called`]).
        let called = matches!(scheme.ty, Type::Fun(..));
        let mut chosen = Vec::new();
        collect_vars(
            match &scheme.ty {
                Type::Fun(_, ret) => ret,
                other => other,
            },
            &mut chosen,
        );
        // The variables the place it is read at decides.
        let mut decided = Vec::new();
        let mut fresh = self.subst.fresh_map(&scheme, None);
        if let Some(&var) = self.derive_selves.get(&decl.self_type) {
            fresh.insert(var, Type::Var(state.self_var));
            decided.push(var);
        }
        let attr_var = self.derive_attr_vars.get(&attr.def).copied();
        if let (AttrPlace::Type, Some(attr_var)) = (place, attr_var) {
            // On the type, `'field` is the type itself.
            fresh.insert(attr_var, Type::Var(state.self_var));
            decided.push(attr_var);
        }
        if let (Some((var, sees)), Some(attr_var)) = (field, attr_var) {
            // As where the attribute is written: on an optional field, one
            // that may go there sees the type inside the `option`, and one
            // only for fields the whole `option` (T458).
            let held = Type::Var(var);
            let inside = attr.places.contains(&AttrPlace::OptionalField);
            if inside && sees == Sees::Every && chosen.contains(&attr_var) {
                self.report(
                    Diagnostic::error(format!("`{text}` cannot be read here"), name.span)
                        .with_label(
                            "on an optional field its `'field` is the type inside the `option`, \
                             but here it is the whole field",
                        )
                        .with_help(format!(
                            "give the optional fields a function of their own, which reads \
                             `f.attrs.{text}` too: `~optional=f => ...`"
                        )),
                );
                return Some(Type::Error);
            }
            let seen = if sees == Sees::Optional && !inside {
                Type::Con(TyCon::Option, vec![held])
            } else {
                held
            };
            fresh.insert(attr_var, seen);
            decided.push(attr_var);
        }
        if let (Some((_, sees)), None) = (field, other) {
            *self.derive_attr_optional.entry(attr.def).or_default() |= sees != Sees::Others;
        }
        // Any other is a type each use of the attribute chose, which nothing
        // here tells: read as a type of its own, an `int` would be taken for
        // a `string`.
        let open =
            (chosen.into_iter()).find(|var| scheme.vars.contains(var) && !decided.contains(var));
        if let Some(var) = open {
            let [shown] = self.show(&[&Type::Var(var)]).try_into().expect("one");
            self.report(
                Diagnostic::error(format!("`{text}` cannot be read here"), name.span)
                    .with_label(format!(
                        "its value has a type `{shown}` that is not known here"
                    ))
                    .with_help(
                        "each use of the attribute chooses that type: give the attribute a \
                         result of one type, or, on a field, of the type `'field`",
                    ),
            );
            return Some(Type::Error);
        }
        let ty = substitute(&scheme.ty, &fresh);
        let given = match ty {
            Type::Fun(_, ret) if called => *ret,
            other => other,
        };
        self.out.derive_attr_reads.insert(
            span,
            AttrRead {
                attr: attr.def,
                trait_def,
                of,
                self_var: state.self_var,
            },
        );
        Some(Type::Con(TyCon::Option, vec![given]))
    }

    /// The block of the derive named `name` in `f.attrs.Json.x`, for the
    /// shape of `own`, and its trait (T409): a derive written in Hex that
    /// `own` may see, as it would be seen in `@deriving`.
    fn other_derive(&mut self, own: &DeriveDecl, name: &Name) -> Option<(DeriveDecl, DefId)> {
        // Not found: the resolver reported it.
        let id = *self.res.attr_derive_uses.get(&name.span)?;
        let text = &name.text;
        let Some(Derive::User(trait_def)) = self.res.derive_of(id) else {
            let help = match self.res.derive_of(id) {
                Some(_) => format!(
                    "`{text}` is built into the compiler, and its attributes are read only by it"
                ),
                None => format!("`{text}` declares no derive; name one as `@deriving` does"),
            };
            self.report(
                Diagnostic::error(
                    format!("`{text}` is not a derive written in Hex"),
                    name.span,
                )
                .with_label("its attributes cannot be read here")
                .with_help(help),
            );
            return None;
        };
        let blocks: Vec<DeriveDecl> = (self.res.derive_blocks(trait_def).into_iter())
            .filter(|d| d.shape == own.shape)
            .cloned()
            .collect();
        let Some(block) = blocks.first().cloned() else {
            let shape = own.shape.word();
            self.report(
                Diagnostic::error(format!("`{text}` has no derive for a {shape}"), name.span)
                    .with_label("so no type that asks for this derive has its attributes")
                    .with_help(format!(
                        "read the attributes of a derive with a `for {shape}` block"
                    )),
            );
            return None;
        };
        let seen = block.file == own.file
            || block.visibility == Visibility::Public
            || (block.visibility == Visibility::Package && block.package == own.package);
        if !seen {
            self.report(
                Diagnostic::error(format!("the derive of `{text}` is private"), name.span)
                    .with_label("its attributes are read only where it can be asked for")
                    .with_help(format!(
                        "mark it `pub derive {} for {}` to let other derives read them",
                        self.res.def(trait_def).name,
                        own.shape.word()
                    )),
            );
            return None;
        }
        Some((block, trait_def))
    }
}

/// `a` or `an`, before the name `shown`.
fn article(shown: &str) -> &'static str {
    match shown.chars().next() {
        Some('a' | 'e' | 'i' | 'o' | 'u' | 'A' | 'E' | 'I' | 'O' | 'U') => "an",
        _ => "a",
    }
}

/// The names `@Json.case` accepts.
const JSON_CASES: [&str; 3] = ["snake_case", "camelCase", "kebab-case"];

impl Checker<'_> {
    /// For a type with `@deriving(Json)`, which `lib/core/Json.hex` derives
    /// in Hex (T413): what the compiler still reads of its attributes
    /// (D336 (1)). It reports what a derive written in Hex cannot, a
    /// `@Json.case` it does not know and two fields with one JSON key, and
    /// keeps the key of each field for `Fuzz` and `Flag`.
    pub(super) fn json_keys(&mut self, item: &Item, type_item: &TypeItem) {
        let case = self.json_case(&item.decorators);
        for def in &type_item.defs {
            let Some(&id) = self.res.bindings.get(&def.name.span) else {
                continue;
            };
            let Some(decl) = self.out.types.get(&id).cloned() else {
                continue;
            };
            match &decl.body {
                DeclBody::Record(fields) => {
                    let keys = self.json_fields(fields, case.as_deref());
                    self.out.json.insert(id, keys);
                }
                DeclBody::Variant(ctors) => {
                    self.out.json.insert(id, Vec::new());
                    for ctor in ctors.iter().filter(|c| c.payload == CtorPayload::Record) {
                        let Some(DeclBody::Record(fields)) =
                            self.out.types.get(&ctor.id).map(|d| d.body.clone())
                        else {
                            continue;
                        };
                        let keys = self.json_fields(&fields, case.as_deref());
                        self.out.json.insert(ctor.id, keys);
                    }
                }
                DeclBody::Alias(_) => {}
            }
        }
    }

    /// Whether `decorator` is the attribute `name` of `Json`.
    fn json_attribute(&self, decorator: &Decorator, name: &str) -> bool {
        matches!(
            self.res.attribute(decorator),
            Some((Derive::User(t), n)) if n == name && self.res.is_json_codec(t)
        )
    }

    /// The `@Json.case` of a type, checked.
    fn json_case(&mut self, decorators: &[Decorator]) -> Option<String> {
        let decorator = (decorators.iter()).find(|d| self.json_attribute(d, "case"))?;
        match string_arg(decorator) {
            Some(case) if JSON_CASES.contains(&case.as_str()) => Some(case),
            _ => {
                self.report(
                    Diagnostic::error("`@Json.case` needs a case name", decorator.span)
                        .with_label("expected one string")
                        .with_help(
                            "write `@Json.case(\"snake_case\")`, `\"camelCase\"` or \
                             `\"kebab-case\"`",
                        ),
                );
                None
            }
        }
    }

    /// The JSON key of each field of a record, after `@Json.case` and
    /// `@Json.key`, and whether it has `@Json.skip`; two fields with one
    /// key are an error. A `@Json.key` that is not a string literal is
    /// known only when the program runs: its field keeps its name here.
    fn json_fields(
        &mut self,
        fields: &[crate::types::FieldType],
        case: Option<&str>,
    ) -> Vec<JsonField> {
        let mut out: Vec<JsonField> = Vec::new();
        let mut keys: Vec<(String, Span, String)> = Vec::new();
        for field in fields {
            let mut json = JsonField {
                name: field.name.clone(),
                key: rename(&field.name, case),
                skip: false,
            };
            let mut literal = true;
            for decorator in &field.attributes {
                if self.json_attribute(decorator, "key") {
                    match string_arg(decorator) {
                        Some(key) => json.key = key,
                        None => literal = false,
                    }
                } else if self.json_attribute(decorator, "skip") {
                    json.skip = true;
                }
            }
            let earlier = (keys.iter())
                .find_map(|(key, span, name)| (*key == json.key).then_some((*span, name.clone())));
            if let (true, Some((first, previous))) = (literal, earlier) {
                self.report(
                    Diagnostic::error(
                        format!(
                            "`{previous}` and `{}` both use the JSON key `{}`",
                            field.name, json.key
                        ),
                        field.span,
                    )
                    .with_label("this key is already used")
                    .with_secondary(first, format!("`{previous}` uses `{}` too", json.key))
                    .with_help("give one of them another key with `@Json.key(\"...\")`"),
                );
            }
            if literal {
                keys.push((json.key.clone(), field.span, field.name.clone()));
            }
            out.push(json);
        }
        out
    }
}

/// The only argument of `decorator`, a string literal.
pub(super) fn string_arg(decorator: &Decorator) -> Option<String> {
    match decorator.args.as_deref() {
        Some(
            [Expr {
                kind: ExprKind::String(text),
                ..
            }],
        ) => Some(text.clone()),
        _ => None,
    }
}

/// `name` in the case of `@Json.case` or `@Sql.case`. Field names are
/// camelCase.
pub(super) fn rename(name: &str, case: Option<&str>) -> String {
    let separator = match case {
        Some("snake_case") => '_',
        Some("kebab-case") => '-',
        _ => return name.to_string(),
    };
    let mut out = String::new();
    for (i, c) in name.chars().enumerate() {
        if c.is_ascii_uppercase() && i > 0 {
            out.push(separator);
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}
