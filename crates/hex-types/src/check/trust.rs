//! Checking a program again after a change, for `hex check`.
//!
//! What a function with its whole type written (each parameter and the
//! result) gives the rest of a program is that type: nothing outside reads
//! its body. So a file whose text is the same as when it had no error, in
//! a program where everything but such bodies is the same, still has none,
//! and the bodies in it are passed over ([`check_trusting`]). Everything
//! else is checked as ever: the types, the traits, the functions whose
//! type is inferred, and what a closure given to a function may do
//! ([`crate::escape`]), which does depend on bodies.
//!
//! [`interface`] is the text of a file without those bodies. A change of
//! it in any file is a change for all of them: which type a record
//! literal has, or whether a trait is implemented twice, is a question
//! about the whole program.

use std::collections::HashSet;

use hex_syntax::ast::*;
use hex_syntax::{SourceFile, Span};

use super::{check_passing, Checked};
use crate::resolve::Resolution;

/// [`super::check`], without the bodies of functions with a whole type in
/// the files `trusted`, by id. What it says of them, such as the type of
/// an expression, is missing, so a program checked like this cannot be
/// compiled.
pub fn check_trusting(
    module: &SourceModule,
    res: &mut Resolution,
    trusted: HashSet<u32>,
) -> Checked {
    check_passing(module, res, trusted)
}

/// The resolver's errors for constructors in the files `trusted` that only
/// an expected type finds, by index: the bodies with the types are not
/// looked into.
pub(super) fn answered(res: &Resolution, trusted: &HashSet<u32>) -> Vec<usize> {
    (res.ctor_unresolved.iter())
        .filter(|(span, _)| {
            let file = res.files.iter().find(|f| f.file.contains(span.start));
            trusted.contains(&file.map_or(0, |f| f.id))
        })
        .map(|(_, index)| *index)
        .collect()
}

/// Whether the whole type of `function` is written.
pub(super) fn is_typed(function: &Function) -> bool {
    function.return_type.is_some()
        && function.params.iter().all(|param| match &param.kind {
            ParamKind::Positional { annotation, .. } | ParamKind::Labeled { annotation, .. } => {
                annotation.is_some()
            }
        })
}

/// The text of `file`, whose items are `items`, without the bodies that
/// [`check_trusting`] passes over.
pub fn interface(file: &SourceFile, items: &[Item]) -> String {
    let mut bodies = Vec::new();
    collect(items, &mut bodies);
    bodies.sort_by_key(|span| span.start);
    let base = file.full_span().start;
    let text = file.text();
    let mut out = String::new();
    let mut at = 0;
    for body in bodies {
        let (start, end) = ((body.start - base) as usize, (body.end - base) as usize);
        out.push_str(&text[at..start]);
        // No Hex text holds this byte, so a body cannot be mistaken.
        out.push('\0');
        at = end;
    }
    out.push_str(&text[at..]);
    out
}

fn collect(items: &[Item], bodies: &mut Vec<Span>) {
    let body = |value: &Expr| match &value.kind {
        ExprKind::Function(function) if is_typed(function) => Some(function.body.span),
        _ => None,
    };
    for item in items {
        match &item.kind {
            ItemKind::Let(binding) => bodies.extend(body(&binding.value)),
            ItemKind::LetRec(bindings) => {
                bodies.extend(bindings.iter().filter_map(|b| body(&b.value)));
            }
            ItemKind::Module { items, .. } => collect(items, bodies),
            _ => {}
        }
    }
}
