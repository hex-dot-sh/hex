//! What a program for the browser cannot use (WA7, D390): a page has no
//! tasks, files or sockets, and the runtime there leaves those functions
//! out ([`MISSING`]). While such a program is lowered, this keeps who uses
//! what; at the end it walks from those functions, through the stdlib, back
//! to the lines of the program that reach them, so the error is there and
//! not in the linker.

use std::collections::{HashMap, HashSet};

use hex_syntax::ast::{Expr, ExprKind};
use hex_syntax::{Diagnostic, Span};
use hex_types::DefId;

use super::Lowerer;
use crate::ir::FuncId;

/// The runtime functions that a program for the browser does not have, by
/// how their names start. Every function of the runtime is either there or
/// here, which `tests/browser.rs` checks.
const MISSING: &[&str] = &[
    "hex_bench_",
    "hex_channel_",
    "hex_crypto_digest",
    "hex_crypto_ed25519_",
    "hex_crypto_hmac",
    "hex_crypto_open",
    "hex_crypto_p256_",
    "hex_crypto_pbkdf2",
    "hex_crypto_rsa_",
    "hex_crypto_seal",
    "hex_crypto_seeded",
    "hex_crypto_sign",
    "hex_crypto_status",
    "hex_crypto_verify",
    "hex_dgram_",
    "hex_dns_",
    "hex_env_",
    // `Compress`, `Fs`, `Markdown`, `Process`, `Regex`, `Sqlite`, `Toml`.
    "hex_export_hex_runtime_",
    "hex_flag_",
    "hex_fs_",
    "hex_http_",
    "hex_log_collect_run",
    "hex_net_",
    "hex_preempt",
    "hex_process_",
    "hex_shared_",
    "hex_stack_overflow",
    "hex_task_",
    "hex_test_",
    "hex_time_advance",
    "hex_time_fixed_run",
    "hex_tls_",
    "hex_tzdata_",
    "hex_unwind",
    "hex_ws_",
];

/// Of the functions of the runtime written with `hex-ffi`, those that the
/// browser has too: `Date.zone` and `Log`.
const EXPORTS: &[&str] = &[
    "hex_export_hex_runtime_logKeep",
    "hex_export_hex_runtime_zoneLoad",
    "hex_export_hex_runtime_zoneName",
    "hex_export_hex_runtime_zoneOffset",
];

/// Whether the runtime for the browser has the function `symbol`.
pub fn has(symbol: &str) -> bool {
    EXPORTS.contains(&symbol) || !MISSING.iter().any(|start| symbol.starts_with(start))
}

/// The code that uses something.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Owner {
    Function(FuncId),
    /// The top-level values of a file, computed whenever it is loaded.
    Values(u32),
}

/// What it uses.
#[derive(Clone, Copy)]
enum Target {
    Function(FuncId),
    Missing,
}

struct Use {
    owner: Owner,
    /// Whether the owner is part of the stdlib.
    inside: bool,
    target: Target,
    /// What the program wrote, when that is a name.
    def: Option<DefId>,
    at: Span,
}

/// Where the lowering is: the definition being used there, if the
/// expression is a name or a call of one, and its place.
#[derive(Clone, Copy)]
pub(super) struct Here {
    def: Option<DefId>,
    at: Span,
}

/// What has been used so far.
pub(super) struct Uses {
    owner: Option<(Owner, bool)>,
    here: Option<Here>,
    all: Vec<Use>,
}

impl Uses {
    pub(super) fn new() -> Uses {
        Uses {
            owner: None,
            here: None,
            all: Vec::new(),
        }
    }
}

impl Lowerer<'_> {
    /// From here on, the code of `owner`, in the file `file`, is lowered.
    pub(super) fn owned_by(&mut self, owner: Owner, file: u32) {
        let inside = self.res.stdlib_files.contains(&file);
        if let Some(uses) = &mut self.uses {
            uses.owner = Some((owner, inside));
            uses.here = None;
        }
    }

    /// From here on, code that the program does not contain is lowered.
    pub(super) fn owned_by_none(&mut self) {
        if let Some(uses) = &mut self.uses {
            uses.owner = None;
        }
    }

    /// From here on `expr` is lowered; gives what was, for [`Self::leave`].
    pub(super) fn enter(&mut self, expr: &Expr) -> Option<Here> {
        let uses = self.uses.as_ref()?;
        let before = uses.here;
        // A default or a constant of the stdlib, in a function of the
        // program: the program's own code around it is what to show.
        let inside = uses.owner.is_some_and(|(_, inside)| inside);
        if !inside && self.in_stdlib(expr.span) {
            return before;
        }
        let name = match &expr.kind {
            ExprKind::Call { callee, .. } => callee,
            ExprKind::Pipe { func, .. } => func,
            _ => expr,
        };
        let def = match &name.kind {
            ExprKind::Var(path) => self.res.uses.get(&path.last().span).copied(),
            _ => None,
        };
        let at = if def.is_some() { name.span } else { expr.span };
        if let Some(uses) = &mut self.uses {
            uses.here = Some(Here { def, at });
        }
        before
    }

    pub(super) fn leave(&mut self, before: Option<Here>) {
        if let Some(uses) = &mut self.uses {
            uses.here = before;
        }
    }

    fn in_stdlib(&self, span: Span) -> bool {
        // The files are the program's, then those of `res.files`.
        let file = (self.res.files.iter()).find(|f| f.file.contains(span.start));
        file.is_some_and(|f| self.res.stdlib_files.contains(&f.id))
    }

    /// The code being lowered uses the instance `func` of `def` at `at`.
    pub(super) fn uses_function(&mut self, func: FuncId, def: DefId, at: Span) {
        if self.uses.is_none() {
            return;
        }
        let shown = at != Span::empty(0) && !self.in_stdlib(at);
        self.record_use(Target::Function(func), shown.then_some((def, at)));
    }

    /// The code being lowered calls the runtime function `symbol`.
    pub(super) fn uses_runtime(&mut self, symbol: &str) {
        if self.uses.is_some() && !has(symbol) {
            self.record_use(Target::Missing, None);
        }
    }

    fn record_use(&mut self, target: Target, shown: Option<(DefId, Span)>) {
        let Some(uses) = &mut self.uses else { return };
        let Some((owner, inside)) = uses.owner else {
            return;
        };
        let (def, at) = match (shown, uses.here) {
            (Some((def, at)), _) => (Some(def), at),
            (None, Some(here)) => (here.def, here.at),
            (None, None) => (None, Span::empty(0)),
        };
        uses.all.push(Use {
            owner,
            inside,
            target,
            def,
            at,
        });
    }

    /// An error for each place of the program that uses what the browser
    /// does not have.
    pub(super) fn report_missing(&mut self) {
        let Some(uses) = self.uses.take() else { return };
        let files: HashMap<FuncId, u32> = (self.instances.iter())
            .map(|((def, _), func)| (*func, self.res.def(*def).file))
            .collect();
        // The code of the stdlib that needs a missing function.
        let mut without: HashSet<Owner> = HashSet::new();
        let reaches = |target: Target, without: &HashSet<Owner>| match target {
            Target::Missing => true,
            Target::Function(func) => {
                without.contains(&Owner::Function(func))
                    || (files.get(&func)).is_some_and(|f| without.contains(&Owner::Values(*f)))
            }
        };
        loop {
            let before = without.len();
            for one in uses.all.iter().filter(|u| u.inside) {
                if reaches(one.target, &without) {
                    without.insert(one.owner);
                }
            }
            if without.len() == before {
                break;
            }
        }
        let mut sites: Vec<(Span, Option<DefId>)> = (uses.all.iter())
            .filter(|u| !u.inside && reaches(u.target, &without))
            .map(|u| (u.at, u.def))
            .collect();
        // The top-level values of a module are computed even when the
        // program only names a type of it.
        for owner in &without {
            let Owner::Values(file) = owner else { continue };
            let named = (self.res.uses.iter()).filter(|(_, def)| self.res.def(**def).file == *file);
            sites.extend(
                named
                    .filter(|(at, _)| !self.in_stdlib(**at))
                    .map(|(at, def)| (*at, Some(*def))),
            );
        }
        sites.sort_by_key(|(at, _)| (at.start, at.end));
        sites.dedup_by_key(|(at, _)| *at);
        for (at, def) in sites {
            let name = def.map(|def| self.written_name(def));
            let shown = match &name {
                Some(name) => format!("`{name}`"),
                None => "this".to_string(),
            };
            let module = name.as_deref().and_then(|n| n.split('.').next());
            self.diagnostics.push(
                Diagnostic::error(format!("{shown} is not available in the browser"), at)
                    .with_help(help(module.unwrap_or_default())),
            );
        }
    }

    /// `Task.spawn`, as the program writes it.
    fn written_name(&self, def: DefId) -> String {
        if let Some((_, name)) = self.bodies.get(&def) {
            return name.clone();
        }
        let def = self.res.def(def);
        match self.res.file_modules.get(def.file as usize) {
            Some(module) if !module.is_empty() => format!("{module}.{}", def.name),
            _ => def.name.clone(),
        }
    }
}

/// What to do instead of using the stdlib's `module`.
fn help(module: &str) -> &'static str {
    match module {
        "Task" | "Channel" => "do the work in the page, and take its result as an event",
        "Shared" | "SharedMap" => {
            "a page does one thing at a time, so nothing has to be shared: pass the value on, \
             or keep it in a `let mut` variable"
        }
        "Env" | "File" | "Flag" | "Fs" | "Process" => {
            "a page has no files, processes, arguments or environment variables; a server \
             can read them and send what the page needs"
        }
        "Dgram" | "Dns" | "Http" | "Net" | "Postgres" | "Query" | "Sql" | "Sqlite" | "Tls" => {
            "a page has no sockets; do this on a server"
        }
        "Bench" | "Fuzz" | "PageTest" | "Test" => "tests run with `hex test`, not in a page",
        _ => {
            "this part of the standard library is not made for the browser yet; do this on \
             a server, and send the page the result"
        }
    }
}
