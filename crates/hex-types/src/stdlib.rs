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

/// Whether `path` is one of the sources embedded above, on disk as
/// `lib/std/<file>.hex`. The editor checks that buffer with the same rules
/// as the embedded copy: a declaration without a body, and `@inout`, are
/// allowed there. A program's own `bytes.hex` is not under `lib/std`, so it
/// stays an ordinary file.
pub fn is_source(path: &str) -> bool {
    let path = std::path::Path::new(path);
    let Some(file) = path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    if !known_file(file) {
        return false;
    }
    let Some(parent) = path.parent() else {
        return false;
    };
    let Some(std_dir) = parent.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    let Some(lib_dir) = parent
        .parent()
        .and_then(|dir| dir.file_name())
        .and_then(|name| name.to_str())
    else {
        return false;
    };
    std_dir == "std" && lib_dir == "lib"
}

/// Whether `path` is `lib/std/prelude.hex`, which is the prelude itself
/// rather than a module a program names.
pub fn is_prelude_source(path: &str) -> bool {
    is_source(path)
        && std::path::Path::new(path)
            .file_name()
            .and_then(|name| name.to_str())
            == Some("prelude.hex")
}

fn known_file(file: &str) -> bool {
    file == "prelude.hex"
        || MODULES.iter().any(|(_, name, _)| {
            std::path::Path::new(name)
                .file_name()
                .and_then(|name| name.to_str())
                == Some(file)
        })
}
