//! Leaves out what a program cannot reach because it builds no value that
//! would lead there, for the browser, where every byte is downloaded
//! (D414).
//!
//! A package offers more than a program uses, and offers it as
//! constructors: an element, a style, a request. `switch` names them all,
//! so one that draws elements has the code of each, and calls what that
//! needs. A constructor that no code of the program builds matches nothing,
//! and neither its case nor what only that case calls is needed. That
//! code may have been the only one to build another constructor, so
//! the program is lowered again until as many are built as before.
//!
//! Values come from elsewhere too: from the runtime, and from the Rust
//! crate of a package. Those are of types that the stdlib or the bindings
//! of the crate declare, whose constructors so all count as built. What
//! derives code from a type, such as a reader of JSON, asks for
//! [`Lowerer::constructors`], which count as built from then on.

use hex_types::DefId;

use super::Lowerer;

impl Lowerer<'_> {
    /// Notes that the code builds values with `ctor`.
    pub(super) fn builds(&self, ctor: DefId) {
        self.built.borrow_mut().insert(ctor);
    }

    /// Whether a value may have been built with `ctor`.
    pub(super) fn is_possible(&self, ctor: DefId) -> bool {
        let Some(built) = &self.possible else {
            return true;
        };
        let def = self.res.def(ctor);
        built.contains(&ctor)
            || def.span.is_none()
            || self.res.stdlib_files.contains(&def.file)
            || (self.res.file_names.get(def.file as usize))
                .is_none_or(|file| hex_types::native::is_bindings(file))
    }
}
