//! The types a program writes, held against those the checker found: a
//! `let`, a parameter, a result and a field have the type that is written,
//! and a type variable stands for a type the caller chooses, so for no
//! type in particular and never for that of another variable.
//!
//! The written type is read again from the syntax, without the checker's
//! own reading of it.

use hex_syntax::ast::*;
use hex_syntax::Span;

use super::{Map, Recheck};
use crate::resolve::{DefId, DefKind};
use crate::types::{
    collect_vars, substitute, CtorPayload, DeclBody, FieldType, Param, Scheme, Trait, TyCon, TyVar,
    Type,
};

/// Type variables of an annotation that stand for nothing known yet, each
/// with a variable no other type has.
type Open = Vec<(DefId, TyVar)>;

impl Recheck<'_> {
    /// Checks that `found`, the type of `what`, is what `annotation` says.
    pub(super) fn written(&mut self, what: &str, annotation: &TypeExpr, found: &Type) {
        let mut open = Open::new();
        let Some(general) = self.read(annotation, &mut open) else {
            return;
        };
        let vars: Vec<TyVar> = open.iter().map(|(_, var)| *var).collect();
        let mut map = Map::new();
        if !self.fits(&general, &vars, found, &mut map) {
            let shown = self.show(&[found]);
            let message = format!("{what} is `{}`, not what is written here", shown[0]);
            return self.report(message, annotation.span);
        }
        // Those of an attribute are what each type that copies it has.
        if self.attribute.is_some() {
            return;
        }
        for (id, var) in open {
            let Some(ty) = map.get(&var) else {
                continue;
            };
            let name = self.res.def(id).name.clone();
            // One that the type of no function around it has: no caller can
            // choose it, so it is `unit` wherever it is named.
            let unchosen = *ty == Type::unit()
                && (self.names.get(&id)).is_none_or(|known| *known == Type::unit());
            if unchosen {
                self.names.insert(id, Type::unit());
                continue;
            }
            if !matches!(ty, Type::Var(var) if self.quantified.contains(var)) {
                let shown = self.show(&[ty]);
                let message = format!("`{name}` is any type, but here it is `{}`", shown[0]);
                self.report(message, annotation.span);
                continue;
            }
            // `self` and `'field` of a derive are another at each use.
            if self.of_derive(id) {
                continue;
            }
            if let Some(other) = self.names.iter().find(|(_, known)| *known == ty) {
                let other = self.res.def(*other.0).name.clone();
                let message = format!("`{name}` and `{other}` are one type here");
                self.report(message, annotation.span);
            }
            self.names.insert(id, ty.clone());
        }
    }

    /// The type `ty` says; `None` when a name in it is none of a type's.
    fn read(&self, ty: &TypeExpr, open: &mut Open) -> Option<Type> {
        let mut variable = |id: DefId| {
            if let Some(known) = self.names.get(&id) {
                return known.clone();
            }
            if let Some((_, var)) = open.iter().find(|(of, _)| *of == id) {
                return Type::Var(*var);
            }
            let var = TyVar(u32::MAX - open.len() as u32);
            open.push((id, var));
            Type::Var(var)
        };
        Some(match &ty.kind {
            TypeExprKind::Var(name) => variable(*self.res.uses.get(&name.span)?),
            TypeExprKind::Named { path, args } => {
                let id = *self.res.uses.get(&path.last().span)?;
                let def = self.res.def(id);
                if def.kind == DefKind::TypeVar {
                    return Some(variable(id));
                }
                let args: Option<Vec<Type>> = args.iter().map(|a| self.read(a, open)).collect();
                let built_in = TyCon::builtin(&def.name).filter(|_| def.span.is_none());
                Type::Con(built_in.map_or(TyCon::Named(id), |(con, _)| con), args?)
            }
            TypeExprKind::Tuple(parts) => {
                let parts: Option<_> = parts.iter().map(|part| self.read(part, open)).collect();
                Type::Tuple(parts?)
            }
            TypeExprKind::Function { params, ret } => {
                let params: Option<_> = (params.iter())
                    .map(|p| self.read(p, open).map(Param::positional))
                    .collect();
                Type::Fun(params?, Box::new(self.read(ret, open)?))
            }
        })
    }

    fn of_derive(&self, id: DefId) -> bool {
        (self.res.user_derives.values())
            .any(|derive| derive.self_type == id || derive.field_type == id)
    }

    /// Takes in what a `where` says of the variables it names.
    pub(super) fn wheres(&mut self, bounds: &[Bound]) {
        for bound in bounds {
            let Some(id) = self.res.uses.get(&bound.var.span) else {
                continue;
            };
            let path = &bound.trait_name;
            let declared = self.res.uses.get(&path.last().span).copied();
            let built_in = match declared {
                Some(t) => self.built_in(t),
                None => Trait::from_name(&path.last().text),
            };
            self.wheres.push((*id, built_in, declared));
        }
    }

    /// Checks that a caller is told all that `name` needs of the type
    /// variables it writes: each trait is in a `where`.
    pub(super) fn all_written(&mut self, name: &str, scheme: &Scheme, span: Span) {
        let written = |r: &Self, var: TyVar| {
            (r.names.iter())
                .find(|(_, ty)| **ty == Type::Var(var))
                .map(|(id, _)| *id)
        };
        let mut missing = None;
        for (var, traits) in &scheme.bounds {
            let Some(id) = written(self, *var) else {
                continue;
            };
            for t in traits.minimal() {
                let said = (self.wheres.iter())
                    .any(|(of, has, _)| *of == id && has.is_some_and(|has| super::implied(has, t)));
                if !said {
                    missing = Some((id, t.name().to_string()));
                }
            }
        }
        for (var, t, _) in &scheme.declared {
            let Some(id) = written(self, *var) else {
                continue;
            };
            if !(self.wheres.iter()).any(|(of, _, has)| *of == id && *has == Some(*t)) {
                missing = Some((id, self.res.def(*t).name.clone()));
            }
        }
        if let Some((id, t)) = missing {
            let var = self.res.def(id).name.clone();
            self.report(
                format!("`{name}` needs `{t}` of `{var}`, and does not say so"),
                span,
            );
        }
    }

    /// `let name: t`, a function of the runtime.
    pub(super) fn let_decl(&mut self, name: &Name, annotation: &TypeExpr, bounds: &[Bound]) {
        let id = self.res.bindings.get(&name.span);
        let Some(scheme) = id.and_then(|id| self.scheme(*id)) else {
            return;
        };
        self.wheres(bounds);
        self.generic(&scheme.vars, Vec::new(), Vec::new(), |r| {
            r.written(&format!("`{}`", name.text), annotation, &scheme.ty);
        });
        self.all_written(&name.text, scheme, name.span);
    }

    /// The operations of a trait, whose `self` is a type of its own.
    pub(super) fn trait_(&mut self, name: &Name, members: &[Item]) {
        let Some(id) = self.res.bindings.get(&name.span) else {
            return;
        };
        let checked = self.checked;
        let (Some(sig), Some(info)) = (checked.traits.get(id), self.res.traits.get(id)) else {
            return;
        };
        self.names.insert(info.self_type, Type::Var(sig.self_var));
        for (param, var) in info.params.iter().zip(&sig.params) {
            self.names.insert(*param, Type::Var(*var));
        }
        for member in members {
            let ItemKind::LetDecl {
                name, annotation, ..
            } = &member.kind
            else {
                continue;
            };
            let id = self.res.bindings.get(&name.span);
            let ty = (sig.members.iter()).find(|(member, _)| Some(member) == id);
            if let Some((_, ty)) = ty {
                let mut vars = Vec::new();
                collect_vars(ty, &mut vars);
                self.generic(&vars, Vec::new(), Vec::new(), |r| {
                    r.written(&format!("`{}`", name.text), annotation, ty);
                });
            }
        }
    }

    /// The head of an `impl`: what `self` and the variables of the type are
    /// in its operations.
    pub(super) fn impl_(&mut self, trait_ref: &TraitRef, for_type: &TypeExpr, bounds: &[Bound]) {
        let record = (self.checked.impls.iter()).find(|record| record.span == trait_ref.span);
        let (Some(record), Some(info)) = (record, self.res.impls.get(&trait_ref.span)) else {
            return;
        };
        let mut vars = Vec::new();
        collect_vars(&record.for_type, &mut vars);
        for arg in &record.args {
            collect_vars(arg, &mut vars);
        }
        self.generic(&vars, Vec::new(), Vec::new(), |r| {
            r.written("the type of this `impl`", for_type, &record.for_type);
            for (written, arg) in trait_ref.args.iter().zip(&record.args) {
                r.written("this type", written, arg);
            }
        });
        self.names.insert(info.self_type, record.for_type.clone());
        self.wheres(bounds);
    }

    /// A type has the fields and constructors that are written.
    pub(super) fn type_def(&mut self, def: &TypeDef) {
        let checked = self.checked;
        let Some(id) = self.res.bindings.get(&def.name.span) else {
            return;
        };
        let Some(decl) = checked.types.get(id) else {
            return;
        };
        for (param, var) in def.params.iter().zip(&decl.params) {
            if let Some(id) = self.res.bindings.get(&param.span) {
                self.names.insert(*id, Type::Var(*var));
            }
        }
        match (&def.body, &decl.body) {
            (TypeBody::Alias(written), DeclBody::Alias(ty)) => {
                self.written("this alias", written, ty);
            }
            (TypeBody::Record(entries), DeclBody::Record(fields)) => {
                self.fields_written(entries, fields, def.name.span);
            }
            (TypeBody::Variant(written), DeclBody::Variant(ctors))
                if written.len() == ctors.len() =>
            {
                for (written, ctor) in written.iter().zip(ctors) {
                    let same = match (&written.payload, &ctor.payload) {
                        (None, CtorPayload::None) => true,
                        (Some(Payload::Tuple(written)), CtorPayload::Tuple(types))
                            if written.len() == types.len() =>
                        {
                            for (written, ty) in written.iter().zip(types) {
                                self.written("what this holds", written, ty);
                            }
                            true
                        }
                        (Some(Payload::Record(entries)), CtorPayload::Record) => {
                            let inline = checked.types.get(&ctor.id);
                            if let Some(inline) = inline {
                                // It has the parameters of the variant.
                                let ours = decl.params.iter().map(|v| Type::Var(*v));
                                let map: Map = inline.params.iter().copied().zip(ours).collect();
                                if let DeclBody::Record(fields) = &inline.body {
                                    let mut fields = fields.clone();
                                    for field in &mut fields {
                                        field.ty = substitute(&field.ty, &map);
                                    }
                                    self.fields_written(entries, &fields, written.span);
                                }
                            }
                            inline.is_some()
                        }
                        _ => false,
                    };
                    if !same || written.name.text != ctor.name {
                        self.report("this constructor is another one in its type", written.span);
                    }
                }
            }
            _ => self.report("this type is not what is written", def.name.span),
        }
    }

    fn fields_written(&mut self, entries: &[RecordEntry], fields: &[FieldType], span: Span) {
        for entry in entries {
            let RecordEntry::Field(written) = entry else {
                continue;
            };
            // A later one replaces a field that a spread copies.
            let field = fields.iter().find(|f| f.name == written.name.text);
            match field {
                Some(field) if field.optional == written.optional => {
                    self.written("this field", &written.ty, &field.ty);
                }
                _ => self.report("this field is another one in its type", written.span),
            }
        }
        let spread = (entries.iter()).any(|entry| matches!(entry, RecordEntry::Spread(_)));
        if !spread && entries.len() != fields.len() {
            self.report("this type has another number of fields", span);
        }
    }
}
