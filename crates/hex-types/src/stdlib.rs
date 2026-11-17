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
        "Math",
        "std/math.hex",
        include_str!("../../../lib/std/math.hex"),
    ),
    (
        "Char",
        "std/char.hex",
        include_str!("../../../lib/std/char.hex"),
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
        "Date",
        "std/date.hex",
        include_str!("../../../lib/std/date.hex"),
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
    (
        "Bench",
        "std/bench.hex",
        include_str!("../../../lib/std/bench.hex"),
    ),
    (
        "Fuzz",
        "std/fuzz.hex",
        include_str!("../../../lib/std/fuzz.hex"),
    ),
    (
        "Net",
        "std/net.hex",
        include_str!("../../../lib/std/net.hex"),
    ),
    (
        "Dns",
        "std/dns.hex",
        include_str!("../../../lib/std/dns.hex"),
    ),
    (
        "Dgram",
        "std/dgram.hex",
        include_str!("../../../lib/std/dgram.hex"),
    ),
    (
        "Crypto",
        "std/crypto.hex",
        include_str!("../../../lib/std/crypto.hex"),
    ),
    (
        "Tls",
        "std/tls.hex",
        include_str!("../../../lib/std/tls.hex"),
    ),
    (
        "Url",
        "std/url.hex",
        include_str!("../../../lib/std/url.hex"),
    ),
    (
        "Attr",
        "std/attr.hex",
        include_str!("../../../lib/std/attr.hex"),
    ),
    (
        "Html",
        "std/html.hex",
        include_str!("../../../lib/std/html.hex"),
    ),
    (
        "Htmx",
        "std/htmx.hex",
        include_str!("../../../lib/std/htmx.hex"),
    ),
    (
        "Alpine",
        "std/alpine.hex",
        include_str!("../../../lib/std/alpine.hex"),
    ),
    (
        "Form",
        "std/form.hex",
        include_str!("../../../lib/std/form.hex"),
    ),
    (
        "Sql",
        "std/sql.hex",
        include_str!("../../../lib/std/sql.hex"),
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
    integer_module_from(INTEGER.1, ty)
}

fn integer_module_from(template: &str, ty: &IntegerType) -> String {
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
    let keep = |marker: &str| match marker {
        "signed" => ty.signed,
        "unsigned" => !ty.signed,
        "int" => !fixed,
        "fixed" => fixed,
        "to-total" => fixed && to_total,
        "to-option" => fixed && !to_total,
        "from-total" => fixed && from_total,
        "from-option" => fixed && !from_total,
        _ => false,
    };
    fill(
        template,
        keep,
        &[
            ("{M}", ty.module.to_string()),
            ("{t}", ty.name.to_string()),
            ("{z}", format!("0{}", ty.suffix)),
            ("{o}", format!("1{}", ty.suffix)),
            ("{min}", format!("{min}{}", ty.suffix)),
            ("{max}", format!("{max}{}", ty.suffix)),
            ("{bits}", ty.bits.to_string()),
        ],
    )
}

/// The template of the float modules (T150, D92).
const FLOAT: (&str, &str) = ("std/float.hex", include_str!("../../../lib/std/float.hex"));

/// `Float` and `F32`, each a module written from [`FLOAT`]: module and
/// type.
pub const FLOAT_TYPES: &[(&str, &str)] = &[("Float", "float"), ("F32", "f32")];

/// The text of the float module `module` of type `ty`, as
/// [`integer_module`] writes the integer ones.
pub fn float_module(module: &str, ty: &str) -> String {
    float_module_from(FLOAT.1, module, ty)
}

fn float_module_from(template: &str, module: &str, ty: &str) -> String {
    let keep = |marker: &str| match marker {
        "float" => module == "Float",
        "f32" => module == "F32",
        _ => false,
    };
    let zero = if module == "Float" { "0.0" } else { "0.0f32" };
    fill(
        template,
        keep,
        &[("{t}", ty.to_string()), ("{z}", zero.to_string())],
    )
}

/// The markers a template line may start with.
#[cfg(test)]
const MARKERS: &[&str] = &[
    "signed",
    "unsigned",
    "int",
    "fixed",
    "to-total",
    "to-option",
    "from-total",
    "from-option",
    "float",
    "f32",
];

/// What an editor checks for a template it opened (`lib/std/integer.hex`
/// or `lib/std/float.hex`): the buffer written as the module of the
/// template's first type, `Int` or `Float`, so lines keep their numbers.
pub fn template_instance(path: &str, text: &str) -> Option<String> {
    if !is_source(path) {
        return None;
    }
    let file = std::path::Path::new(path).file_name()?.to_str()?;
    if file == file_name(INTEGER.0) {
        Some(integer_module_from(text, &INTEGER_TYPES[0]))
    } else if file == file_name(FLOAT.0) {
        Some(float_module_from(text, "Float", "float"))
    } else {
        None
    }
}

fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// A template with the placeholders filled, and each line whose `#marker`s
/// do not all hold left empty, so lines keep their numbers. An unknown
/// marker never holds (a test checks the embedded templates have none).
fn fill(template: &str, keep: impl Fn(&str) -> bool, placeholders: &[(&str, String)]) -> String {
    let mut out = String::new();
    for line in template.lines() {
        let mut rest = line;
        let mut kept = true;
        while let Some(marked) = rest.strip_prefix('#') {
            let (marker, after) = marked.split_once(' ').unwrap_or((marked, ""));
            kept &= keep(marker);
            rest = after;
        }
        if kept {
            let mut filled = rest.to_string();
            for (placeholder, value) in placeholders {
                filled = filled.replace(placeholder, value);
            }
            out.push_str(&filled);
        }
        out.push('\n');
    }
    out
}

/// The modules written from templates, once: module, file and text.
fn generated_modules() -> &'static [(&'static str, &'static str, String)] {
    static MODULES: std::sync::OnceLock<Vec<(&'static str, &'static str, String)>> =
        std::sync::OnceLock::new();
    MODULES.get_or_init(|| {
        let integers = INTEGER_TYPES
            .iter()
            .map(|ty| (ty.module, INTEGER.0, integer_module(ty)));
        let floats = FLOAT_TYPES
            .iter()
            .map(|(module, ty)| (*module, FLOAT.0, float_module(module, ty)));
        integers.chain(floats).collect()
    })
}

/// The file name and text of the stdlib module `name`, if it ships.
pub fn module(name: &str) -> Option<(&'static str, &'static str)> {
    if let Some((_, file, text)) = generated_modules()
        .iter()
        .find(|(module, ..)| *module == name)
    {
        return Some((file, text.as_str()));
    }
    MODULES
        .iter()
        .find(|(module, ..)| *module == name)
        .map(|(_, file, text)| (*file, *text))
}

/// Where the sources embedded above are on disk: `lib/std` of the
/// compiler's own source tree, when `hex` runs from one.
fn root() -> Option<&'static std::path::Path> {
    static ROOT: std::sync::OnceLock<Option<std::path::PathBuf>> = std::sync::OnceLock::new();
    ROOT.get_or_init(|| {
        std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../lib/std"))
            .canonicalize()
            .ok()
    })
    .as_deref()
}

/// Whether `path` is one of the sources embedded above, on disk in the
/// compiler's `lib/std`. The editor checks that buffer with the same
/// rules as the embedded copy: a declaration without a body, and
/// `@inout`, are allowed there.
///
/// It is known by that directory, not by how the path ends (R16): a
/// program's or a dependency's own `lib/std/array.hex`, the module
/// `Lib.Std.Array`, is an ordinary file.
pub fn is_source(path: &str) -> bool {
    let path = std::path::Path::new(path);
    let Some(file) = path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    if !known_file(file) {
        return false;
    }
    let Some(root) = root() else {
        return false;
    };
    let dir = match path.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir,
        _ => std::path::Path::new("."),
    };
    dir.canonicalize().is_ok_and(|dir| dir == root)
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
        || file == file_name(INTEGER.0)
        || file == file_name(FLOAT.0)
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

    #[test]
    fn both_float_modules_are_filled_in_and_keep_the_lines() {
        let lines = FLOAT.1.lines().count();
        for (module, ty) in FLOAT_TYPES {
            let text = float_module(module, ty);
            assert_eq!(text.lines().count(), lines, "{module}");
            assert!(!text.contains("{t}") && !text.contains("{z}"), "{module}");
            assert!(!text.lines().any(|line| line.starts_with('#')), "{module}");
            assert_eq!(module_file(module), Some("std/float.hex"));
        }
        let f32 = float_module("F32", "f32");
        assert!(f32.contains("pub let fromFloat: float => f32"), "{f32}");
        assert!(!f32.contains("let fixed"), "{f32}");
        let float = float_module("Float", "float");
        assert!(!float.contains("fromFloat"), "{float}");
    }

    #[test]
    fn templates_use_known_markers_and_open_in_an_editor() {
        for template in [INTEGER.1, FLOAT.1] {
            for line in template.lines() {
                let mut rest = line;
                while let Some(marked) = rest.strip_prefix('#') {
                    let (marker, after) = marked.split_once(' ').unwrap_or((marked, ""));
                    assert!(MARKERS.contains(&marker), "unknown marker in {line}");
                    rest = after;
                }
            }
        }
        // Only in the compiler's own `lib/std` (R16).
        let own =
            |file: &str| concat!(env!("CARGO_MANIFEST_DIR"), "/../../lib/std/").to_string() + file;
        let int = template_instance(&own("integer.hex"), INTEGER.1);
        assert_eq!(
            int.as_deref(),
            Some(integer_module(&INTEGER_TYPES[0]).as_str())
        );
        assert!(template_instance(&own("float.hex"), FLOAT.1).is_some());
        assert!(template_instance("/x/lib/std/float.hex", FLOAT.1).is_none());
        assert!(template_instance("/x/src/float.hex", FLOAT.1).is_none());
        assert!(template_instance(&own("math.hex"), "").is_none());
    }

    fn module_file(name: &str) -> Option<&'static str> {
        module(name).map(|(file, _)| file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_compilers_lib_std_is_the_stdlib() {
        // R16: the stdlib's sources are known by the compiler's own
        // `lib/std`, not by a path that ends like it.
        let own = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../lib/std");
        assert!(is_source(&own.join("array.hex").display().to_string()));
        assert!(is_source(&own.join("float.hex").display().to_string()));
        assert!(is_prelude_source(
            &own.join("prelude.hex").display().to_string()
        ));
        // A file the stdlib does not have, in that directory.
        assert!(!is_source(&own.join("mine.hex").display().to_string()));
        // The same names somewhere else: a program's `Lib.Std.Array`.
        let dir = std::env::temp_dir().join(format!("hex-not-std-{}", std::process::id()));
        let theirs = dir.join("src/lib/std");
        std::fs::create_dir_all(&theirs).unwrap();
        for file in ["array.hex", "float.hex", "prelude.hex"] {
            std::fs::write(theirs.join(file), "").unwrap();
            assert!(
                !is_source(&theirs.join(file).display().to_string()),
                "{file}"
            );
        }
        assert!(!is_prelude_source(
            &theirs.join("prelude.hex").display().to_string()
        ));
        assert_eq!(
            template_instance(&theirs.join("float.hex").display().to_string(), "x"),
            None
        );
        assert!(!is_source("lib/std/no-such-directory/array.hex"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
