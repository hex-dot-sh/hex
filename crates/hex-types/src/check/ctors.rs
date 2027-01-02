//! Constructors found from the expected type (reference §7, D331 (2),
//! T430). Constructor names are unique per type, not per module, and a
//! constructor written without its module is chosen in three steps:
//!
//! 1. where the expected type is known and a variant (or `option` or
//!    `result`), that type's constructor of the name, also when it is not
//!    visible (D331 (2) (i) (a));
//! 2. else the one visible constructor of the name, which the resolver
//!    put in `uses` (own definitions before those of `open`, a later
//!    `open` before an earlier one);
//! 3. else, when more than one is visible, an error that names them and
//!    suggests an annotation.
//!
//! The resolver leaves the choice to the checker where it cannot make it
//! (`ctor_candidates`) and where the name is not visible
//! (`ctor_unresolved`); the checker's picks are written back into
//! `Resolution::uses` by [`crate::check::check`], so later passes see one
//! definition per use as before.

use std::collections::HashMap;

use hex_syntax::ast::{Expr, ExprKind, Name, Path};
use hex_syntax::Diagnostic;

use super::Checker;
use crate::resolve::DefId;
use crate::types::{DeclBody, TyCon, TyVar, Type};

impl Checker<'_> {
    /// The definition the constructor `path` stands for, chosen from
    /// `expected` when it is written without a module.
    pub(super) fn choose_ctor(&mut self, path: &Path, expected: Option<&Type>) -> Option<DefId> {
        let id = self.expected_ctor(path, expected)?;
        // The arguments of an attribute are checked again for each type a
        // spread copies it into (D28), and are compiled once per type from
        // one `uses`, which has room for one answer.
        if self.attr_names.is_some() {
            let name = path.last();
            let before = self.attr_ctors.insert(name.span, id);
            if let Some(before) = before.filter(|before| *before != id) {
                self.two_ctors(name, before, id);
            }
        }
        Some(id)
    }

    /// The bare name `name`, in an attribute that a spread copies, is one
    /// constructor for one type and another for the other.
    fn two_ctors(&mut self, name: &Name, a: DefId, b: DefId) {
        let text = &name.text;
        let of = |id| self.ctor_type_name(id).unwrap_or_default();
        let (a, b) = (of(a), of(b));
        self.report(
            Diagnostic::error(
                format!("`{text}` is a constructor of `{a}` here, and of `{b}` where it is copied"),
                name.span,
            )
            .with_label("a type spread copies this attribute")
            .with_help(
                "the attribute takes another type in the derive of the type it is copied into: \
                 write the field in that type, with an attribute of its own, instead of the spread",
            ),
        );
    }

    /// [`Checker::choose_ctor`], without the check for copied attributes.
    fn expected_ctor(&mut self, path: &Path, expected: Option<&Type>) -> Option<DefId> {
        let name = path.last();
        let resolved = self.res.uses.get(&name.span).copied();
        if path.segments.len() != 1 {
            return resolved;
        }
        if let Some(id) = expected.and_then(|t| self.ctor_of_type(t, &name.text)) {
            if resolved != Some(id) {
                self.out.ctor_uses.insert(name.span, id);
            }
            return Some(id);
        }
        if resolved.is_some() {
            return resolved;
        }
        if let Some(candidates) = self.res.ctor_candidates.get(&name.span) {
            let candidates = candidates.clone();
            self.ambiguous_ctor(name, &candidates);
        }
        None
    }

    /// The constructor `name` of the type `ty`, when `ty` is a variant (or
    /// a function that returns one, for a constructor passed as a value)
    /// whose constructors the current file may name.
    pub(super) fn ctor_of_type(&mut self, ty: &Type, name: &str) -> Option<DefId> {
        match self.subst.represent(ty) {
            Type::Con(TyCon::Named(id), _) => {
                let decl = self.out.types.get(&id)?;
                let DeclBody::Variant(ctors) = &decl.body else {
                    return None;
                };
                let found = ctors.iter().find(|c| c.name == name)?.id;
                // The constructors of an opaque type stay in its file (§9).
                if decl.opaque && !self.sees_inside(self.res.def(id).file) {
                    return None;
                }
                Some(found)
            }
            Type::Con(TyCon::Option, _) if matches!(name, "Some" | "None") => {
                Some(self.prelude_def(name))
            }
            Type::Con(TyCon::Result, _) if matches!(name, "Ok" | "Error") => {
                Some(self.prelude_def(name))
            }
            Type::Fun(_, ret) => match self.subst.represent(&ret) {
                Type::Fun(..) => None,
                ret => self.ctor_of_type(&ret, name),
            },
            _ => None,
        }
    }

    /// Rule 3: a bare name that more than one visible type has as a
    /// constructor, where no type is expected.
    fn ambiguous_ctor(&mut self, name: &Name, candidates: &[DefId]) {
        let types: Vec<String> = candidates
            .iter()
            .filter_map(|id| self.ctor_type_name(*id))
            .map(|t| format!("`{t}`"))
            .collect();
        let text = &name.text;
        let of = match types.as_slice() {
            [] => String::new(),
            [one] => format!(" of {one}"),
            [init @ .., last] => format!(" of {} and of {last}", init.join(", of ")),
        };
        let ty = types.first().map_or("t", |t| t.trim_matches('`'));
        let mut help =
            format!("say which type is meant with an annotation, as in `let x: {ty} = {text}`");
        // A type of another module can be named through it: `Display.None`.
        if let Some((module, _)) = ty.rsplit_once('.') {
            help.push_str(&format!(", or write `{module}.{text}`"));
        }
        self.report(
            Diagnostic::error(format!("`{text}` is a constructor{of}"), name.span)
                .with_label("no type is expected here to choose one")
                .with_help(help),
        );
    }

    /// The type a constructor belongs to, as the current file names it.
    pub(super) fn ctor_type_name(&self, id: DefId) -> Option<String> {
        let (type_id, _) = self.ctor_of.get(&id)?;
        Some(self.res.type_path(*type_id, self.file))
    }

    /// Whether `expr` is a constructor written without its module, alone
    /// or called, or a record: what an expected type changes (D331, D447),
    /// and so where a comparison, an array and a constructor's argument
    /// pass one.
    pub(super) fn wants_hint(expr: &Expr) -> bool {
        match &expr.kind {
            ExprKind::Constructor(path) => path.segments.len() == 1,
            ExprKind::Call { callee, .. } => {
                matches!(&callee.kind, ExprKind::Constructor(p) if p.segments.len() == 1)
            }
            ExprKind::Record { .. } => true,
            ExprKind::Block(stmts) => stmts.is_empty(),
            // `(1, Center)` and `[Center]` pass it on to their elements.
            ExprKind::Tuple(items) | ExprKind::Array(items) => items.iter().any(Self::wants_hint),
            _ => false,
        }
    }

    /// The type of the first positional parameter of a function type, the
    /// one a piped value goes to.
    pub(super) fn first_positional(&mut self, ty: &Type) -> Option<Type> {
        match self.subst.shallow(ty) {
            Type::Fun(params, _) => params
                .iter()
                .find(|p| p.label.is_none())
                .map(|p| p.ty.clone()),
            _ => None,
        }
    }

    /// Whether the type of `expr` is better read from the other side of a
    /// comparison first: it is a bare constructor the resolver could not
    /// choose alone, ambiguous or not visible, or a record that may be of
    /// several types, or holds one.
    pub(super) fn needs_type(&self, expr: &Expr) -> bool {
        let chosen = |path: &Path| {
            let span = path.last().span;
            path.segments.len() > 1
                || !(self.res.ctor_candidates.contains_key(&span)
                    || self.res.ctor_unresolved.contains_key(&span))
        };
        match &expr.kind {
            ExprKind::Constructor(path) => !chosen(path),
            ExprKind::Call { callee, args } => match &callee.kind {
                ExprKind::Constructor(path) => {
                    !chosen(path)
                        || args.iter().any(
                            |a| matches!(&a.kind, hex_syntax::ast::ArgKind::Positional(e) if self.needs_type(e)),
                        )
                }
                _ => false,
            },
            ExprKind::Record {
                spread: None,
                fields,
            } => {
                let Some(first) = fields.first() else {
                    return false;
                };
                let given: Vec<&Name> = fields.iter().map(|f| &f.name).collect();
                let owners = self.owners(&first.name.text, first.name.span);
                self.records_with(&owners, &given, false).len() > 1
            }
            // `{}`, a record whose fields are all optional.
            ExprKind::Block(stmts) => stmts.is_empty(),
            ExprKind::Tuple(items) | ExprKind::Array(items) => {
                items.iter().any(|item| self.needs_type(item))
            }
            _ => false,
        }
    }

    /// The hint for an argument of a generic constructor, from what the
    /// call is expected to give: in `Some(Center)` where an
    /// `option<align>` is expected, `align` (D331 (2)). Read by matching
    /// the result type against the expected one, without unifying, so a
    /// mismatch is still reported where it was.
    pub(super) fn arg_hint(&mut self, param: &Type, ret: &Type, expected: &Type) -> Type {
        let mut map = HashMap::new();
        self.match_vars(ret, expected, &mut map);
        crate::types::substitute(&self.subst.resolve(param), &map)
    }

    fn match_vars(&mut self, pattern: &Type, ty: &Type, map: &mut HashMap<TyVar, Type>) {
        match (self.subst.shallow(pattern), self.subst.shallow(ty)) {
            (Type::Var(_), Type::Var(_)) => {}
            (Type::Var(v), ty) => {
                map.entry(v).or_insert(ty);
            }
            (Type::Con(a, xs), Type::Con(b, ys)) if a == b && xs.len() == ys.len() => {
                for (x, y) in xs.iter().zip(&ys) {
                    self.match_vars(x, y, map);
                }
            }
            (Type::Tuple(xs), Type::Tuple(ys)) if xs.len() == ys.len() => {
                for (x, y) in xs.iter().zip(&ys) {
                    self.match_vars(x, y, map);
                }
            }
            (Type::Fun(ps, r), Type::Fun(qs, s)) if ps.len() == qs.len() => {
                for (p, q) in ps.iter().zip(&qs) {
                    self.match_vars(&p.ty, &q.ty, map);
                }
                self.match_vars(&r, &s, map);
            }
            _ => {}
        }
    }

    /// In the missing cases of a `switch` over a variant, the type beside
    /// each constructor whose name another visible type has too: "`Center`
    /// of `align`" (D331 (2)).
    pub(super) fn name_shared_types(&mut self, value: &Type, missing: &mut [String]) {
        let Some(shared) = self.res.shared_ctor_names.get(&self.file) else {
            return;
        };
        let Type::Con(TyCon::Named(id), _) = self.subst.shallow(value) else {
            return;
        };
        let type_name = self.res.type_path(id, self.file);
        for case in missing.iter_mut() {
            let name: String = (case.trim_start_matches('`').chars())
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            if shared.contains(&name) {
                case.push_str(&format!(" of `{type_name}`"));
            }
        }
    }

    /// Notes `expected` as the type at the completion probe when `path` is
    /// the name there.
    pub(super) fn note_expected_at(&mut self, path: &Path, expected: Option<&Type>) {
        let (Some(at), Some(expected)) = (self.res.probe, expected) else {
            return;
        };
        if self.file == 0 && path.span.start <= at && at <= path.span.end {
            self.out.expected_at = Some(expected.clone());
        }
    }
}
