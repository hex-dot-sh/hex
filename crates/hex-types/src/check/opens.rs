//! Errors around `open` (T449, D322 item 7, WEB7, WEB12). No rule changes
//! here: a use that `open` decides gets a message that says so.
//!
//! - A value an `open` brought, used above the file's own value of that
//!   name: the file's is not visible yet, so the use is the `open`'s. The
//!   first error about the use names both, with their lines.
//! - A bare constructor that is the file's own, where an `open` brings
//!   one of the same name: the file's wins (D331 (2) (ii)). A mismatch
//!   that expected the type of the `open`'s names that `open`.

use hex_syntax::ast::{Expr, ExprKind};
use hex_syntax::{Diagnostic, Span};

use super::Checker;

/// The name `expr` is, when it is a value written without a module.
pub(super) fn callee_name(expr: &Expr) -> Option<Span> {
    match &expr.kind {
        ExprKind::Var(path) if path.segments.len() == 1 => Some(path.last().span),
        _ => None,
    }
}

fn within(inner: Span, outer: Span) -> bool {
    outer.start <= inner.start && inner.end <= outer.end
}

impl Checker<'_> {
    /// Notes `name`, if it is a use of a value an `open` brought above
    /// the file's own, with `region`, the code an error about it may be in.
    pub(super) fn note_open_use(&mut self, name: Option<Span>, region: Span) {
        if let Some(name) = name {
            if self.res.open_before_own.contains_key(&name) {
                self.open_uses.push((name, region));
            }
        }
    }

    /// Adds what `open` decided to the errors it explains.
    pub(super) fn explain_opens(&mut self) {
        self.explain_open_values();
        self.explain_open_ctors();
    }

    fn explain_open_values(&mut self) {
        // A name that is a callee is noted twice: alone, and with its call.
        let mut uses: Vec<(Span, Span)> = Vec::new();
        for (name, region) in std::mem::take(&mut self.open_uses) {
            match uses.iter_mut().find(|(n, _)| *n == name) {
                Some((_, wider)) if within(*wider, region) => *wider = region,
                Some(_) => {}
                None => uses.push((name, region)),
            }
        }
        for (name, region) in uses {
            let Some((open, own)) = self.res.open_before_own.get(&name) else {
                continue;
            };
            let text = self.res_name(name);
            let first = self.out.diagnostics.iter_mut().find(|d| {
                let at = d.primary.span;
                within(at, region) || within(name, at)
            });
            let Some(diagnostic) = first else {
                continue;
            };
            let inside = own.start < name.start;
            let help = if inside {
                format!(
                    "`{text}` here is the one `open {}` brings: a `let` sees its own name \
                     only with `let rec`; write `let rec {text} = ...` to call this file's",
                    open.text
                )
            } else {
                format!(
                    "`{text}` here is the one `open {}` brings: this file's `{text}` is \
                     visible only below its definition; move it above this use, or give it \
                     another name",
                    open.text
                )
            };
            let own_label = if inside {
                format!("this file's `{text}`, which does not see itself without `rec`")
            } else {
                format!("this file's `{text}`, defined below the use")
            };
            *diagnostic = std::mem::replace(diagnostic, Diagnostic::error("", name))
                .with_secondary(open.span, format!("`{text}` comes from this `open`"))
                .with_secondary(*own, own_label)
                .with_help(help);
        }
    }

    fn explain_open_ctors(&mut self) {
        let mut shadowed: Vec<_> = (self.res.ctor_shadowed.iter())
            .map(|(span, (ids, open))| (*span, ids.clone(), open.clone()))
            .collect();
        shadowed.sort_by_key(|(span, ..)| span.start);
        for (name, ids, open) in shadowed {
            let chosen = (self.out.ctor_uses.get(&name))
                .or_else(|| self.res.uses.get(&name))
                .copied();
            let Some(chosen) = chosen else {
                continue;
            };
            if ids.contains(&chosen) {
                continue;
            }
            let Some(own_type) = self.ctor_type_name(chosen) else {
                continue;
            };
            let types: Vec<String> = ids
                .iter()
                .filter_map(|id| self.ctor_type_name(*id))
                .collect();
            let text = self.res_name(name);
            let found = self.out.diagnostics.iter_mut().find_map(|d| {
                if d.message != "mismatched types" || !within(name, d.primary.span) {
                    return None;
                }
                let ty = types
                    .iter()
                    .find(|t| d.primary.message.contains(&format!("expected `{t}`")))?;
                Some((d, ty.clone()))
            });
            let Some((diagnostic, ty)) = found else {
                continue;
            };
            let written = match ty.rsplit_once('.') {
                Some((module, _)) => format!("write `{module}.{text}`"),
                None => format!("annotate the value as `{ty}`"),
            };
            *diagnostic = std::mem::replace(diagnostic, Diagnostic::error("", name))
                .with_secondary(open.span, format!("also brings a `{text}` of `{ty}`"))
                .with_help(format!(
                    "`{text}` here is this file's, of `{own_type}`: a file's own constructors \
                     come before those of `open {}`; for the one of `{ty}`, {written}",
                    open.text
                ));
        }
    }

    /// The text of the name at `span`, as the resolver recorded its use.
    fn res_name(&self, span: Span) -> String {
        let id = (self.out.ctor_uses.get(&span))
            .or_else(|| self.res.uses.get(&span))
            .copied();
        id.map(|id| self.res.def(id).name.clone())
            .unwrap_or_default()
    }
}
