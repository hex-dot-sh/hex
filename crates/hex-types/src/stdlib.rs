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
        "Map",
        "std/map.hex",
        include_str!("../../../lib/std/map.hex"),
    ),
    (
        "Set",
        "std/set.hex",
        include_str!("../../../lib/std/set.hex"),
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

/// The template of the integer modules (T149, D92).
const INTEGER: (&str, &str) = (
    "std/integer.hex",
    include_str!("../../../lib/std/integer.hex"),
);

/// An integer type with a module of its own: module, type, literal
/// suffix, width and sign.
pub struct IntegerType {
    pub module: &'static str,
    pub name: &'static str,
    pub suffix: &'static str,
    pub bits: u32,
    pub signed: bool,
}

/// `Int` and the fixed widths, each a module written from [`INTEGER`].
pub const INTEGER_TYPES: &[IntegerType] = &[
    integer("Int", "int", "", 64, true),
    integer("I8", "i8", "i8", 8, true),
    integer("I16", "i16", "i16", 16, true),
    integer("I32", "i32", "i32", 32, true),
    integer("I64", "i64", "i64", 64, true),
    integer("I128", "i128", "i128", 128, true),
    integer("U8", "u8", "u8", 8, false),
    integer("U16", "u16", "u16", 16, false),
    integer("U32", "u32", "u32", 32, false),
    integer("U64", "u64", "u64", 64, false),
    integer("U128", "u128", "u128", 128, false),
];

const fn integer(
    module: &'static str,
    name: &'static str,
    suffix: &'static str,
    bits: u32,
    signed: bool,
) -> IntegerType {
    IntegerType {
        module,
        name,
        suffix,
        bits,
        signed,
    }
}

/// The text of the module of `ty` from the template: placeholders filled,
/// and each line whose markers do not hold for `ty` left empty, so lines
/// keep their numbers in `lib/std/integer.hex`.
pub fn integer_module(ty: &IntegerType) -> String {
    let fixed = ty.module != "Int";
    // Every value fits in an `int`; every `int` fits in the type.
    let to_total = if ty.signed {
        ty.bits <= 64
    } else {
        ty.bits <= 32
    };
    let from_total = ty.signed && ty.bits >= 64;
    let (min, max) = if ty.signed {
        let half = 1u128 << (ty.bits - 1);
        (format!("-{half}"), format!("{}", half - 1))
    } else {
        let max = if ty.bits == 128 {
            u128::MAX
        } else {
            (1u128 << ty.bits) - 1
        };
        ("0".to_string(), format!("{max}"))
    };
    let mut out = String::new();
    for line in INTEGER.1.lines() {
        let mut rest = line;
        let mut keep = true;
        while let Some(marked) = rest.strip_prefix('#') {
            let (marker, after) = marked.split_once(' ').unwrap_or((marked, ""));
            keep &= match marker {
                "signed" => ty.signed,
                "unsigned" => !ty.signed,
                "int" => !fixed,
                "fixed" => fixed,
                "to-total" => fixed && to_total,
                "to-option" => fixed && !to_total,
                "from-total" => fixed && from_total,
                "from-option" => fixed && !from_total,
                _ => panic!("unknown marker `#{marker}` in std/integer.hex"),
            };
            rest = after;
        }
        if keep {
            let filled = rest
                .replace("{M}", ty.module)
                .replace("{t}", ty.name)
                .replace("{z}", &format!("0{}", ty.suffix))
                .replace("{o}", &format!("1{}", ty.suffix))
                .replace("{min}", &format!("{min}{}", ty.suffix))
                .replace("{max}", &format!("{max}{}", ty.suffix))
                .replace("{bits}", &ty.bits.to_string());
            out.push_str(&filled);
        }
        out.push('\n');
    }
    out
}

/// The integer modules, written once.
fn integer_modules() -> &'static [(&'static str, String)] {
    static MODULES: std::sync::OnceLock<Vec<(&'static str, String)>> = std::sync::OnceLock::new();
    MODULES.get_or_init(|| {
        INTEGER_TYPES
            .iter()
            .map(|ty| (ty.module, integer_module(ty)))
            .collect()
    })
}

/// The file name and text of the stdlib module `name`, if it ships.
pub fn module(name: &str) -> Option<(&'static str, &'static str)> {
    if let Some((_, text)) = integer_modules().iter().find(|(module, _)| *module == name) {
        return Some((INTEGER.0, text.as_str()));
    }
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

#[cfg(test)]
mod integer_tests {
    use super::*;

    #[test]
    fn every_integer_module_is_filled_in_and_keeps_the_lines() {
        let lines = INTEGER.1.lines().count();
        for ty in INTEGER_TYPES {
            let text = integer_module(ty);
            assert_eq!(text.lines().count(), lines, "{}", ty.module);
            for placeholder in ["{M}", "{t}", "{z}", "{o}", "{min}", "{max}", "{bits}"] {
                assert!(
                    !text.contains(placeholder),
                    "{} keeps {placeholder}",
                    ty.module
                );
            }
            assert!(
                !text.lines().any(|line| line.starts_with('#')),
                "{} keeps a marker",
                ty.module
            );
            assert_eq!(
                module(ty.module).map(|(file, _)| file),
                Some("std/integer.hex")
            );
        }
        let u8 = integer_module(&INTEGER_TYPES[6]);
        assert!(u8.contains("pub let maxValue: u8 = 255u8"), "{u8}");
        assert!(
            u8.contains("pub let fromInt = (n: int): option<u8>"),
            "{u8}"
        );
        assert!(u8.contains("pub let toInt = (n: u8): int =>"), "{u8}");
        let int = integer_module(&INTEGER_TYPES[0]);
        assert!(
            int.contains("pub let minValue: int = -9223372036854775808\n"),
            "{int}"
        );
        assert!(!int.contains("fromInt"), "{int}");
    }
}
