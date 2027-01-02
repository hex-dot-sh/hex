//! `Env` (D49, T72): environment variables.
//!
//! **`Env.withVars`** (stdlib §7, T162, D165) gives the code it runs, and
//! the tasks that code starts, a fixed set of variables in place of the
//! process's: only those are set there. Other tasks keep the real ones.

use std::collections::HashMap;
use std::sync::Arc;

use hex_ffi::{export, opaque, record};

use crate::scope::Overrides;
use crate::value::{abi, text, Any, Borrowed, Call, Func, Opaque, Own, Text};

/// The `Env.withVars` calls running.
static VARS: Overrides = Overrides::new();

/// The variables of an `Env.withVars`.
pub struct Vars(HashMap<String, String>);

/// The variables as Hex holds them.
#[opaque]
pub struct EnvVars {
    vars: Arc<Vars>,
}

/// The variables `names` with `values`, for `Env.withVars`; the last
/// value for a name wins.
#[export]
pub fn env_vars_new(names: Vec<String>, values: Vec<String>) -> EnvVars {
    EnvVars {
        vars: Arc::new(Vars(names.into_iter().zip(values).collect())),
    }
}

/// Runs `closure`, through `call`, with `vars` as the only variables of
/// the code it runs and the tasks it starts.
#[abi]
pub fn hex_env_vars_run(
    vars: Opaque<'_, EnvVars>,
    closure: Borrowed<'_, Func>,
    call: Call,
) -> Own<Any> {
    VARS.run(vars.vars.clone(), closure, call)
}

/// The value of the variable `name`, from `Env.withVars` inside one.
fn value(name: &str) -> Option<String> {
    // A name with `=` or NUL cannot be set; `var_os` would panic on it.
    if name.is_empty() || name.contains(['=', '\0']) {
        return None;
    }
    if let Some(vars) = VARS.find::<Vars>() {
        return vars.0.get(name).cloned();
    }
    // A value that is not UTF-8 is read with U+FFFD in its place.
    std::env::var_os(name).map(|value| value.to_string_lossy().into_owned())
}

/// Whether the variable `name` is set.
#[abi]
pub fn hex_env_has(name: &str) -> bool {
    value(name).is_some()
}

/// The value of the variable `name`, or "" when it is not set.
#[abi]
pub fn hex_env_get(name: &str) -> Own<Text> {
    let value = value(name).unwrap_or_default();
    text(&value)
}

/// The working directory, or "/" when it cannot be read (it was removed).
#[abi]
pub fn hex_env_cwd() -> Own<Text> {
    let dir = std::env::current_dir()
        .map(|dir| dir.to_string_lossy().into_owned())
        .unwrap_or_else(|_| "/".to_string());
    text(&dir)
}

/// A variable, for `Env.all`.
#[record]
#[derive(Debug, PartialEq, Clone)]
pub struct Variable {
    pub name: String,
    pub value: String,
}

/// Every variable, sorted by name (D156, T418): those of the
/// `Env.withVars` the caller is in, or the process's. A name or value that
/// is not UTF-8 is read with U+FFFD in its place.
#[export]
pub fn env_all() -> Vec<Variable> {
    let mut all: Vec<Variable> = match VARS.find::<Vars>() {
        Some(vars) => (vars.0.iter())
            .map(|(name, value)| Variable {
                name: name.clone(),
                value: value.clone(),
            })
            .collect(),
        None => std::env::vars_os()
            .map(|(name, value)| Variable {
                name: name.to_string_lossy().into_owned(),
                value: value.to_string_lossy().into_owned(),
            })
            .collect(),
    };
    all.sort_by(|a, b| a.name.cmp(&b.name));
    all
}
