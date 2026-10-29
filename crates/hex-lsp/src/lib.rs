//! Language server for Hex editors.
//!
//! `hex lsp` speaks the language server protocol on standard input and
//! output. Each open file is checked the way `hex build` checks it: the
//! file is the program, and the modules it names are read from beside it.

mod pos;
mod server;

pub use server::stdio;
