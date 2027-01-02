//! `@noWildcard` (reference §6, D267 (v)): outside test files, no `_` in
//! an arm of a `switch` may stand for a value of a variant marked with it,
//! alone or inside tuples, so a constructor added later must be decided
//! wherever the type is matched. A name the case does not use counts as a
//! `_`; one it uses passes the value on, and whoever gets it decides. A `_`
//! or a name is judged by its own type: `Checkout(_)` is fine when the
//! payload's type is not marked.
//!
//! The types of the `_`s and names are known only at the end of checking,
//! and so is whether a name is used, so each `switch` with a `_` or a name
//! is kept until then. The constructors a `_` swallows
//! are found with the exhaustiveness check: those that, written in place of
//! the `_`, would still match a value that no earlier arm without a guard
//! matches.

use std::collections::HashSet;
use std::rc::Rc;

use hex_syntax::ast::{Arm, Name, Pattern, PatternKind};
use hex_syntax::{Diagnostic, Span};

use super::{and_list, Checker};
use crate::exhaustive::{self, Ctor, Pat};
use crate::loader::is_test_file;
use crate::resolve::DefId;
use crate::types::{substitute, CtorPayload, DeclBody, TyCon, Type};

/// A `switch` with a `_` in an arm, kept until the end of checking.
pub(super) struct WildcardSwitch {
    file: u32,
    /// Each arm lowered for the exhaustiveness check, and whether it has a
    /// guard; `None` when one could not be lowered.
    arms: Option<Vec<(Pat, bool)>>,
    wildcards: Vec<Wildcard>,
}

/// A `_`, or a name, in an arm of a kept `switch`.
struct Wildcard {
    arm: usize,
    /// Where it is in the arm's lowered pattern: an argument of a
    /// constructor, or an alternative of an or-pattern, at each step.
    /// `None` when it has no place there of its own, as the `_` of
    /// `Some(_)` written for a constructor with two payloads.
    path: Option<Vec<usize>>,
    span: Span,
    /// For a name, it and the names `as` gives the same value (`x as y`),
    /// with their text: it counts as `_` when none of them is used. Empty
    /// for a `_`.
    names: Vec<(Span, String)>,
}

/// What [`Checker::wildcards_in`] finds: a place, a span, and names.
type Found = (Option<Vec<usize>>, Span, Vec<(Span, String)>);

/// A marked variant inside the value a `_` stands for: the tuple
/// positions down to it (none when the `_` is the variant itself), and
/// the constructors that `_` swallows there.
struct Marked {
    at: Vec<usize>,
    id: DefId,
    swallowed: Option<Vec<String>>,
}

impl Checker<'_> {
    /// Keeps `arms` for [`Checker::check_wildcards`] when one of them has a
    /// `_` and this is not a test file.
    pub(super) fn keep_wildcards(&mut self, arms: &[Arm]) {
        let mut wildcards = Vec::new();
        for (arm, each) in arms.iter().enumerate() {
            let mut found = Vec::new();
            self.wildcards_in(&each.pattern, &mut Vec::new(), true, &mut found);
            wildcards.extend(found.into_iter().map(|(path, span, names)| Wildcard {
                arm,
                path,
                span,
                names,
            }));
        }
        if wildcards.is_empty() {
            return;
        }
        let name = self.res.file_names.get(self.file as usize);
        if name.is_some_and(|name| is_test_file(name)) {
            return;
        }
        let arms = arms
            .iter()
            .map(|arm| Some((self.lower(&arm.pattern)?, arm.guard.is_some())))
            .collect();
        self.wildcard_switches.push(WildcardSwitch {
            file: self.file,
            arms,
            wildcards,
        });
    }

    /// The `_`s and names of `pattern`, each with its place in the pattern
    /// as [`Checker::lower`] lowers it. A name of `as` counts only over `_`
    /// or another name: over `_`, the `_` is reported already.
    fn wildcards_in(
        &self,
        pattern: &Pattern,
        path: &mut Vec<usize>,
        placed: bool,
        out: &mut Vec<Found>,
    ) {
        let mut each = |i: Option<usize>, p: &Pattern, out: &mut Vec<_>| match i {
            Some(i) if placed => {
                path.push(i);
                self.wildcards_in(p, path, true, out);
                path.pop();
            }
            _ => self.wildcards_in(p, &mut Vec::new(), false, out),
        };
        match &pattern.kind {
            PatternKind::Wildcard => out.push((placed.then(|| path.clone()), pattern.span, vec![])),
            PatternKind::Var(name) => out.push((
                placed.then(|| path.clone()),
                name.span,
                vec![(name.span, name.text.clone())],
            )),
            PatternKind::As {
                pattern: inner,
                name,
            } => {
                // `x as y`, `x as y as z`: one value with several names.
                let mut names = vec![(name.span, name.text.clone())];
                let mut under = &**inner;
                while let PatternKind::As { pattern, name } = &under.kind {
                    names.push((name.span, name.text.clone()));
                    under = pattern;
                }
                if let PatternKind::Var(first) = &under.kind {
                    names.insert(0, (first.span, first.text.clone()));
                    out.push((placed.then(|| path.clone()), first.span, names));
                } else if placed {
                    self.wildcards_in(inner, path, true, out);
                } else {
                    self.wildcards_in(inner, &mut Vec::new(), false, out);
                }
            }
            PatternKind::Tuple(elements) | PatternKind::Or(elements) => {
                for (i, element) in elements.iter().enumerate() {
                    each(Some(i), element, out);
                }
            }
            PatternKind::Array { elements, rest } => {
                for (i, element) in elements.iter().enumerate() {
                    each(Some(i), element, out);
                }
                if let Some(rest) = rest {
                    each(None, rest, out);
                }
            }
            PatternKind::Record(fields) => {
                let declared = self.record_patterns.get(&pattern.span).and_then(|id| {
                    match &self.out.types.get(id)?.body {
                        DeclBody::Record(declared) => Some(declared),
                        _ => None,
                    }
                });
                for field in fields {
                    let index = declared.and_then(|declared| {
                        declared.iter().position(|f| f.name == field.name.text)
                    });
                    match &field.pattern {
                        Some(p) => each(index, p, out),
                        // `{status}` binds the field to the name `status`.
                        None => {
                            let name = Name {
                                text: field.name.text.clone(),
                                span: field.name.span,
                            };
                            let punned = Pattern {
                                kind: PatternKind::Var(name),
                                span: field.name.span,
                            };
                            each(index, &punned, out);
                        }
                    }
                }
            }
            PatternKind::Constructor { path: name, args } => {
                let Some(args) = args else {
                    return;
                };
                let arity = self
                    .res
                    .uses
                    .get(&name.last().span)
                    .and_then(|id| self.variant_family(*id))
                    .map(|(index, all)| all[index].1);
                let fits = arity == Some(args.len());
                for (i, arg) in args.iter().enumerate() {
                    each(fits.then_some(i), arg, out);
                }
            }
            PatternKind::Unit | PatternKind::Literal(_) | PatternKind::Range { .. } => {}
        }
    }

    /// Reports each kept `_`, and each name no reference uses, that
    /// stands for a marked variant (D267 (v)).
    pub(super) fn check_wildcards(&mut self) {
        let switches = std::mem::take(&mut self.wildcard_switches);
        if switches.is_empty() || !self.out.types.values().any(|decl| decl.no_wildcard) {
            return;
        }
        // Every binding some reference resolves to: a name of an arm is
        // used when one of its references is in the guard or the body, its
        // only scope, closures included.
        let used: HashSet<DefId> = self.res.uses.values().copied().collect();
        let def_of = |span: &Span| self.res.bindings.get(span).copied();
        let file = self.file;
        let mut reported = HashSet::new();
        let mut reported_names = HashSet::new();
        for switch in &switches {
            self.file = switch.file;
            for wildcard in &switch.wildcards {
                if !reported.insert(wildcard.span) {
                    continue;
                }
                let ty = if wildcard.names.is_empty() {
                    self.wildcard_types.get(&wildcard.span)
                } else {
                    self.name_types.get(&wildcard.span)
                };
                let Some(ty) = ty.cloned() else {
                    continue;
                };
                // A name is the same binding in every alternative of an
                // or-pattern: one error, with what each alternative takes.
                let mut alike: Vec<&Wildcard> = vec![wildcard];
                if !wildcard.names.is_empty() {
                    let ids: Vec<Option<DefId>> = wildcard
                        .names
                        .iter()
                        .map(|(span, _)| def_of(span))
                        .collect();
                    if ids.iter().any(|id| id.is_some_and(|id| used.contains(&id))) {
                        continue;
                    }
                    let Some(first) = ids[0] else {
                        continue;
                    };
                    if !reported_names.insert(first) {
                        continue;
                    }
                    alike.extend(switch.wildcards.iter().filter(|other| {
                        other.span != wildcard.span
                            && other.names.first().and_then(|(span, _)| def_of(span)) == Some(first)
                    }));
                }
                let ty = self.subst.resolve(&ty);
                let mut marked = Vec::new();
                self.marked_in(&ty, &mut Vec::new(), &mut marked);
                if marked.is_empty() {
                    continue;
                }
                for each in &mut marked {
                    let mut all: Option<Vec<String>> = Some(Vec::new());
                    for one in &alike {
                        all = match (all, self.swallowed(switch, one, &ty, each)) {
                            (Some(mut all), Some(list)) => {
                                for c in list {
                                    if !all.contains(&c) {
                                        all.push(c);
                                    }
                                }
                                Some(all)
                            }
                            _ => None,
                        };
                    }
                    each.swallowed = all.map(|list| self.in_order(each.id, list));
                }
                let name = wildcard.names.first().map(|(_, text)| text.as_str());
                let diagnostic = self.wildcard_error(&ty, wildcard.span, name, &marked);
                self.report(diagnostic);
            }
        }
        self.file = file;
    }

    /// `list`, constructors of the variant `id`, in declaration order.
    fn in_order(&self, id: DefId, list: Vec<String>) -> Vec<String> {
        let all = self.marked_ctors(id);
        let mut out = Vec::new();
        for (index, (_, arity)) in all.iter().enumerate() {
            let ctor = Ctor::Variant {
                index,
                all: all.clone(),
            };
            let shown = self.show_ctor(id, &Pat::Ctor(ctor, vec![Pat::Wild; *arity]));
            if list.contains(&shown) {
                out.push(shown);
            }
        }
        out
    }

    /// `ty` with transparent aliases expanded.
    pub(super) fn unfold_alias(&self, ty: &Type) -> Type {
        let mut ty = ty.clone();
        for _ in 0..64 {
            let Type::Con(TyCon::Named(id), args) = &ty else {
                break;
            };
            let Some(decl) = self.out.types.get(id) else {
                break;
            };
            match &decl.body {
                DeclBody::Alias(target)
                    if !decl.opaque || self.sees_inside(self.res.def(*id).file) =>
                {
                    ty = substitute(target, &decl.args_map(args));
                }
                _ => break,
            }
        }
        ty
    }

    /// The marked variants in `ty`: itself, or the parts of a tuple, at any
    /// depth of tuples. An `opaque` variant counts only where its
    /// constructors can be named.
    fn marked_in(&self, ty: &Type, at: &mut Vec<usize>, out: &mut Vec<Marked>) {
        match self.unfold_alias(ty) {
            Type::Con(TyCon::Named(id), _) => {
                let Some(decl) = self.out.types.get(&id) else {
                    return;
                };
                if decl.no_wildcard && (!decl.opaque || self.sees_inside(self.res.def(id).file)) {
                    out.push(Marked {
                        at: at.clone(),
                        id,
                        swallowed: None,
                    });
                }
            }
            Type::Tuple(parts) => {
                for (i, part) in parts.iter().enumerate() {
                    at.push(i);
                    self.marked_in(part, at, out);
                    at.pop();
                }
            }
            _ => {}
        }
    }

    /// Every constructor of the variant `id`, as the exhaustiveness check
    /// knows them.
    fn marked_ctors(&self, id: DefId) -> Rc<Vec<(String, usize)>> {
        let ctors = match self.out.types.get(&id).map(|decl| &decl.body) {
            Some(DeclBody::Variant(ctors)) => ctors.as_slice(),
            _ => &[],
        };
        let all = ctors.iter().map(|c| {
            let arity = match &c.payload {
                CtorPayload::None => 0,
                CtorPayload::Tuple(types) => types.len(),
                CtorPayload::Record => 1,
            };
            (c.name.clone(), arity)
        });
        Rc::new(all.collect())
    }

    /// The constructors of `marked` that reach `wildcard`: written in its
    /// place, they match a value no earlier arm without a guard matches.
    /// `None` when the arms could not be lowered.
    fn swallowed(
        &self,
        switch: &WildcardSwitch,
        wildcard: &Wildcard,
        ty: &Type,
        marked: &Marked,
    ) -> Option<Vec<String>> {
        let arms = switch.arms.as_ref()?;
        let path = wildcard.path.as_ref()?;
        let rows: Vec<Vec<Pat>> = arms[..wildcard.arm]
            .iter()
            .filter(|(_, guarded)| !guarded)
            .map(|(pat, _)| vec![pat.clone()])
            .collect();
        let all = self.marked_ctors(marked.id);
        let mut out = Vec::new();
        for (index, (_, arity)) in all.iter().enumerate() {
            let ctor = Ctor::Variant {
                index,
                all: all.clone(),
            };
            let ctor = Pat::Ctor(ctor, vec![Pat::Wild; *arity]);
            let probe = self.probe(ty, &marked.at, ctor.clone())?;
            let candidate = replace(&arms[wildcard.arm].0, path, probe)?;
            if exhaustive::useful(&rows, &[candidate]).is_some() {
                out.push(self.show_ctor(marked.id, &ctor));
            }
        }
        Some(out)
    }

    /// A constructor of the variant `id` as source, with the module it is
    /// written with in the current file: `Paid`, `Order.Cancel(_)`.
    fn show_ctor(&self, id: DefId, ctor: &Pat) -> String {
        let path = self.res.type_path(id, self.file);
        let module = path.rsplit_once('.').map_or("", |(module, _)| module);
        let dot = if module.is_empty() { "" } else { "." };
        format!("`{module}{dot}{}`", exhaustive::show(ctor))
    }

    /// A pattern for a value of `ty` that is `inner` at the tuple positions
    /// `at` and `_` elsewhere.
    fn probe(&self, ty: &Type, at: &[usize], inner: Pat) -> Option<Pat> {
        let Some((first, rest)) = at.split_first() else {
            return Some(inner);
        };
        let Type::Tuple(parts) = self.unfold_alias(ty) else {
            return None;
        };
        let mut args = vec![Pat::Wild; parts.len()];
        *args.get_mut(*first)? = self.probe(&parts[*first], rest, inner)?;
        Some(Pat::Ctor(Ctor::Tuple(parts.len()), args))
    }

    /// The error for a `_`, or for the unused name `binding`, at `span`.
    fn wildcard_error(
        &mut self,
        ty: &Type,
        span: Span,
        binding: Option<&str>,
        marked: &[Marked],
    ) -> Diagnostic {
        let file = self.file;
        let name = |id: DefId| format!("`{}`", self.res.type_path(id, file));
        let mut names: Vec<String> = Vec::new();
        for each in marked {
            let shown = name(each.id);
            if !names.contains(&shown) {
                names.push(shown);
            }
        }
        let direct = marked.len() == 1 && marked[0].at.is_empty();
        let (subject, like) = match binding {
            Some(text) => (format!("`{text}` is not used, so it"), " like a `_`"),
            None => ("this `_`".to_string(), ""),
        };
        let message = if direct {
            let which = match binding {
                Some(_) => format!("and {} is", names[0]),
                None => "which is".to_string(),
            };
            format!(
                "{subject} covers {}{like}, {which} marked `@noWildcard`",
                names[0]
            )
        } else {
            let [shown] = self.show(&[ty]).try_into().expect("one");
            let verb = if names.len() == 1 { "is" } else { "are" };
            format!(
                "{subject} covers `{shown}`{like}, and {} in it {verb} marked `@noWildcard`",
                and_list(&names)
            )
        };
        let written = match binding {
            Some(text) => format!("`{text}`"),
            None => "`_`".to_string(),
        };
        // What the `_` swallows, by type; all constructors when that is
        // not known.
        let lists: Vec<(DefId, Vec<String>)> = marked
            .iter()
            .map(|each| {
                let list = each.swallowed.clone().unwrap_or_else(|| {
                    let all = self.marked_ctors(each.id);
                    let all = all.iter().enumerate().map(|(index, (_, arity))| {
                        let ctor = Ctor::Variant {
                            index,
                            all: all.clone(),
                        };
                        self.show_ctor(each.id, &Pat::Ctor(ctor, vec![Pat::Wild; *arity]))
                    });
                    all.collect()
                });
                (each.id, list)
            })
            .collect();
        let nonempty: Vec<&(DefId, Vec<String>)> =
            lists.iter().filter(|(_, list)| !list.is_empty()).collect();
        let label = if nonempty.is_empty() {
            format!("nothing reaches this {written} now, but a constructor added later would")
        } else if direct {
            format!("this swallows {}", and_list(&nonempty[0].1))
        } else {
            let parts: Vec<String> = nonempty
                .iter()
                .map(|(id, list)| format!("{} of {}", and_list(list), name(*id)))
                .collect();
            format!("this swallows {}", join_parts(&parts))
        };
        let how = match (direct, nonempty.first()) {
            (_, None) => "remove the case: the cases above it handle every constructor".to_string(),
            (true, Some((_, list))) if list.len() == 1 => {
                format!("write {} instead of {written}", list[0])
            }
            (true, Some((_, list))) => {
                let example: Vec<&str> = list.iter().map(|s| s.trim_matches('`')).collect();
                format!(
                    "name each constructor instead, in its own case or joined with `|` as `{}`",
                    example.join(" | ")
                )
            }
            _ => "write the tuple out and name each constructor in it, in its own case or \
                  joined with `|`"
                .to_string(),
        };
        let mut places: Vec<(String, Vec<String>)> = Vec::new();
        for each in marked {
            let def = self.res.def(each.id);
            let at = match self.res.file_names.get(def.file as usize) {
                Some(name) if def.file != file => format!("`{name}`"),
                _ => "this file".to_string(),
            };
            let shown = name(each.id);
            match places.iter_mut().find(|(place, _)| *place == at) {
                Some((_, names)) if names.contains(&shown) => {}
                Some((_, names)) => names.push(shown),
                None => places.push((at, vec![shown])),
            }
        }
        let places: Vec<String> = places
            .iter()
            .map(|(at, names)| format!("{} in {at}", and_list(names)))
            .collect();
        let use_it = match binding {
            Some(text) if !nonempty.is_empty() => {
                format!(", or use `{text}` (pass it on to what decides)")
            }
            _ => String::new(),
        };
        let help = format!("{how}{use_it}; `@noWildcard` is on {}", and_list(&places));
        Diagnostic::error(message, span)
            .with_label(label)
            .with_help(help)
    }
}

/// `pat` with the part at `path` replaced by `new`; an or-pattern on the
/// way is narrowed to the alternative the path goes through.
fn replace(pat: &Pat, path: &[usize], new: Pat) -> Option<Pat> {
    let Some((first, rest)) = path.split_first() else {
        return Some(new);
    };
    match pat {
        Pat::Or(alternatives) => replace(alternatives.get(*first)?, rest, new),
        Pat::Ctor(ctor, args) => {
            let mut args = args.clone();
            let arg = args.get_mut(*first)?;
            *arg = replace(arg, rest, new)?;
            Some(Pat::Ctor(ctor.clone(), args))
        }
        Pat::ArrayRest(prefix) => {
            let mut prefix = prefix.clone();
            let arg = prefix.get_mut(*first)?;
            *arg = replace(arg, rest, new)?;
            Some(Pat::ArrayRest(prefix))
        }
        Pat::Wild => None,
    }
}

/// Parts of a list that may themselves contain "and": `a, b; and c`
/// reads badly, so two parts are joined with ", and".
fn join_parts(parts: &[String]) -> String {
    match parts {
        [one] => one.clone(),
        [init @ .., last] => format!("{}, and {last}", init.join(", ")),
        [] => String::new(),
    }
}
