//! The signatures of the standard library (T33, D12, T58), embedded in the
//! compiler. Each module is a file of `let name: type` declarations, read
//! like a user's module file the first time a program names it; their
//! bodies come with the runtime (T46–T50).
//!
//! Only these files may declare values without a body, and they mark some
//! parameters with internal attributes: `@inout(i)` for a parameter that
//! changes the caller's variable (D9), and `@stores(i)` or `@onTask(i)` for
//! a closure parameter that is kept or run on another task (§5, D10), and
//! `@givesBack(i)` for the closure of `Shared.modify`, which gives back the
//! last value of its `mut` parameter (D56).

/// Read before every file: its items need no module name.
pub const PRELUDE: (&str, &str) = (
    "std/prelude.hex",
    include_str!("../../../lib/std/prelude.hex"),
);

const MODULES: &[(&str, &str, &str)] = &[
    (
        "Int",
        "std/int.hex",
        include_str!("../../../lib/std/int.hex"),
    ),
    (
        "Float",
        "std/float.hex",
        include_str!("../../../lib/std/float.hex"),
    ),
    (
        "String",
        "std/string.hex",
        include_str!("../../../lib/std/string.hex"),
    ),
    (
        "Bytes",
        "std/bytes.hex",
        include_str!("../../../lib/std/bytes.hex"),
    ),
    (
        "Array",
        "std/array.hex",
        include_str!("../../../lib/std/array.hex"),
    ),
    (
        "Option",
        "std/option.hex",
        include_str!("../../../lib/std/option.hex"),
    ),
    (
        "Result",
        "std/result.hex",
        include_str!("../../../lib/std/result.hex"),
    ),
    (
        "Console",
        "std/console.hex",
        include_str!("../../../lib/std/console.hex"),
    ),
    (
        "Error",
        "std/error.hex",
        include_str!("../../../lib/std/error.hex"),
    ),
    ("Fs", "std/fs.hex", include_str!("../../../lib/std/fs.hex")),
    (
        "HashMap",
        "std/hashmap.hex",
        include_str!("../../../lib/std/hashmap.hex"),
    ),
    (
        "HashSet",
        "std/hashset.hex",
        include_str!("../../../lib/std/hashset.hex"),
    ),
    (
        "Map",
        "std/map.hex",
        include_str!("../../../lib/std/map.hex"),
    ),
    (
        "Flag",
        "std/flag.hex",
        include_str!("../../../lib/std/flag.hex"),
    ),
    (
        "Json",
        "std/json.hex",
        include_str!("../../../lib/std/json.hex"),
    ),
    (
        "Task",
        "std/task.hex",
        include_str!("../../../lib/std/task.hex"),
    ),
    (
        "Shared",
        "std/shared.hex",
        include_str!("../../../lib/std/shared.hex"),
    ),
    (
        "Arena",
        "std/arena.hex",
        include_str!("../../../lib/std/arena.hex"),
    ),
    (
        "Channel",
        "std/channel.hex",
        include_str!("../../../lib/std/channel.hex"),
    ),
    (
        "Duration",
        "std/duration.hex",
        include_str!("../../../lib/std/duration.hex"),
    ),
    (
        "Time",
        "std/time.hex",
        include_str!("../../../lib/std/time.hex"),
    ),
    (
        "Env",
        "std/env.hex",
        include_str!("../../../lib/std/env.hex"),
    ),
    (
        "Log",
        "std/log.hex",
        include_str!("../../../lib/std/log.hex"),
    ),
    (
        "Http",
        "std/http.hex",
        include_str!("../../../lib/std/http.hex"),
    ),
    (
        "Test",
        "std/test.hex",
        include_str!("../../../lib/std/test.hex"),
    ),
];

/// The file name and text of the stdlib module `name`, if it ships.
pub fn module(name: &str) -> Option<(&'static str, &'static str)> {
    MODULES
        .iter()
        .find(|(module, ..)| *module == name)
        .map(|(_, file, text)| (*file, *text))
}
