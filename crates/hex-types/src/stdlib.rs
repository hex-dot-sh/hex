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
    "core/prelude.hex",
    include_str!("../../../lib/core/prelude.hex"),
);

/// The core modules (D136): every file sees them, and they name no module
/// of [`BUILT_IN`]. Module, the file's name in messages, and its text.
const CORE: &[(&str, &str, &str)] = &[
    (
        "Math",
        "core/math.hex",
        include_str!("../../../lib/core/math.hex"),
    ),
    (
        "Char",
        "core/char.hex",
        include_str!("../../../lib/core/char.hex"),
    ),
    (
        "String",
        "core/string.hex",
        include_str!("../../../lib/core/string.hex"),
    ),
    (
        "Bytes",
        "core/bytes.hex",
        include_str!("../../../lib/core/bytes.hex"),
    ),
    (
        "Array",
        "core/array.hex",
        include_str!("../../../lib/core/array.hex"),
    ),
    (
        "Option",
        "core/option.hex",
        include_str!("../../../lib/core/option.hex"),
    ),
    (
        "Result",
        "core/result.hex",
        include_str!("../../../lib/core/result.hex"),
    ),
    (
        "Console",
        "core/console.hex",
        include_str!("../../../lib/core/console.hex"),
    ),
    (
        "Error",
        "core/error.hex",
        include_str!("../../../lib/core/error.hex"),
    ),
    (
        "Map",
        "core/map.hex",
        include_str!("../../../lib/core/map.hex"),
    ),
    (
        "Set",
        "core/set.hex",
        include_str!("../../../lib/core/set.hex"),
    ),
    (
        "Json",
        "core/json.hex",
        include_str!("../../../lib/core/json.hex"),
    ),
    (
        "Task",
        "core/task.hex",
        include_str!("../../../lib/core/task.hex"),
    ),
    (
        "Shared",
        "core/shared.hex",
        include_str!("../../../lib/core/shared.hex"),
    ),
    (
        "Channel",
        "core/channel.hex",
        include_str!("../../../lib/core/channel.hex"),
    ),
];

/// The built-in modules, each with a path of its own: `Http` is
/// `hex/http` (D136, D138). A program uses them by name, like the core.
const BUILT_IN: &[(&str, &str, &str)] = &[
    ("Fs", "hex/fs.hex", include_str!("../../../lib/hex/fs.hex")),
    (
        "Flag",
        "hex/flag.hex",
        include_str!("../../../lib/hex/flag.hex"),
    ),
    (
        "Arena",
        "hex/arena.hex",
        include_str!("../../../lib/hex/arena.hex"),
    ),
    (
        "Duration",
        "hex/duration.hex",
        include_str!("../../../lib/hex/duration.hex"),
    ),
    (
        "Time",
        "hex/time.hex",
        include_str!("../../../lib/hex/time.hex"),
    ),
    (
        "Date",
        "hex/date.hex",
        include_str!("../../../lib/hex/date.hex"),
    ),
    (
        "Env",
        "hex/env.hex",
        include_str!("../../../lib/hex/env.hex"),
    ),
    (
        "Log",
        "hex/log.hex",
        include_str!("../../../lib/hex/log.hex"),
    ),
    (
        "Http",
        "hex/http.hex",
        include_str!("../../../lib/hex/http.hex"),
    ),
    (
        "Test",
        "hex/test.hex",
        include_str!("../../../lib/hex/test.hex"),
    ),
    (
        "Bench",
        "hex/bench.hex",
        include_str!("../../../lib/hex/bench.hex"),
    ),
    (
        "Fuzz",
        "hex/fuzz.hex",
        include_str!("../../../lib/hex/fuzz.hex"),
    ),
    (
        "Net",
        "hex/net.hex",
        include_str!("../../../lib/hex/net.hex"),
    ),
    (
        "Dns",
        "hex/dns.hex",
        include_str!("../../../lib/hex/dns.hex"),
    ),
    (
        "Dgram",
        "hex/dgram.hex",
        include_str!("../../../lib/hex/dgram.hex"),
    ),
    (
        "Crypto",
        "hex/crypto.hex",
        include_str!("../../../lib/hex/crypto.hex"),
    ),
    (
        "Tls",
        "hex/tls.hex",
        include_str!("../../../lib/hex/tls.hex"),
    ),
    (
        "Url",
        "hex/url.hex",
        include_str!("../../../lib/hex/url.hex"),
    ),
    (
        "Attr",
        "hex/attr.hex",
        include_str!("../../../lib/hex/attr.hex"),
    ),
    (
        "Html",
        "hex/html.hex",
        include_str!("../../../lib/hex/html.hex"),
    ),
    (
        "Htmx",
        "hex/htmx.hex",
        include_str!("../../../lib/hex/htmx.hex"),
    ),
    (
        "Alpine",
        "hex/alpine.hex",
        include_str!("../../../lib/hex/alpine.hex"),
    ),
    (
        "Form",
        "hex/form.hex",
        include_str!("../../../lib/hex/form.hex"),
    ),
    (
        "Sql",
        "hex/sql.hex",
        include_str!("../../../lib/hex/sql.hex"),
    ),
    (
        "Postgres",
        "hex/postgres.hex",
        include_str!("../../../lib/hex/postgres.hex"),
    ),
    (
        "Sqlite",
        "hex/sqlite.hex",
        include_str!("../../../lib/hex/sqlite.hex"),
    ),
];

/// Every module that ships with the compiler, the core first.
fn modules() -> impl Iterator<Item = &'static (&'static str, &'static str, &'static str)> {
    CORE.iter().chain(BUILT_IN)
}

/// The template of the integer modules (T149, D92).
const INTEGER: (&str, &str) = (
    "core/integer.hex",
    include_str!("../../../lib/core/integer.hex"),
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
/// keep their numbers in `lib/core/integer.hex`.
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
const FLOAT: (&str, &str) = (
    "core/float.hex",
    include_str!("../../../lib/core/float.hex"),
);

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

/// What an editor checks for a template it opened (`lib/core/integer.hex`
/// or `lib/core/float.hex`): the buffer written as the module of the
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
    modules()
        .find(|(module, ..)| *module == name)
        .map(|(_, file, text)| (*file, *text))
}

/// The built-in modules that have a path: every one but `Test`, `Bench`
/// and `Fuzz`, which exist in test files alone and cannot be renamed.
fn with_paths() -> impl Iterator<Item = (&'static str, &'static str)> {
    BUILT_IN
        .iter()
        .filter(|(module, ..)| !crate::resolve::TEST_MODULES.contains(module))
        .filter_map(|(module, file, _)| Some((*module, file.strip_suffix(".hex")?)))
}

/// The path of the built-in module `name`, such as `hex/http` for `Http`
/// (D136). `None` for a core module, which has none, for `Test`, `Bench`
/// and `Fuzz`, which only a test file sees, and for a name that is no
/// module of the compiler's.
pub fn path(name: &str) -> Option<&'static str> {
    with_paths()
        .find(|(module, _)| *module == name)
        .map(|(_, path)| path)
}

/// The built-in module at `path`: `Http` for `hex/http`. `None` for any
/// other text, a core module's file included.
pub fn built_in(path: &str) -> Option<&'static str> {
    with_paths()
        .find(|(_, built_in)| *built_in == path)
        .map(|(module, _)| module)
}

/// The path of every built-in module that has one, in the order of
/// [`BUILT_IN`].
pub fn paths() -> impl Iterator<Item = &'static str> {
    with_paths().map(|(_, path)| path)
}

/// The module of test files that `path` would be the path of, had it one:
/// `Test` for `hex/test`.
pub fn test_only(path: &str) -> Option<&'static str> {
    BUILT_IN
        .iter()
        .filter(|(module, ..)| crate::resolve::TEST_MODULES.contains(module))
        .find(|(_, file, _)| file.strip_suffix(".hex") == Some(path))
        .map(|(module, ..)| *module)
}

/// The name of every module that ships with the compiler: the core
/// modules, then the built-in ones.
pub fn names() -> impl Iterator<Item = &'static str> {
    (generated_modules().iter().map(|(module, ..)| *module))
        .chain(modules().map(|(module, ..)| *module))
}

/// Whether `name` is a core module: one every file sees, with no path.
pub fn is_core(name: &str) -> bool {
    CORE.iter().any(|(module, ..)| *module == name)
        || generated_modules()
            .iter()
            .any(|(module, ..)| *module == name)
}

/// Where the sources embedded above are on disk: `lib/core` and `lib/hex`
/// of the compiler's own source tree, when `hex` runs from one.
fn roots() -> &'static [(&'static str, std::path::PathBuf)] {
    static ROOTS: std::sync::OnceLock<Vec<(&'static str, std::path::PathBuf)>> =
        std::sync::OnceLock::new();
    ROOTS.get_or_init(|| {
        ["core", "hex"]
            .into_iter()
            .filter_map(|folder| {
                let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../lib")
                    .join(folder);
                Some((folder, dir.canonicalize().ok()?))
            })
            .collect()
    })
}

/// Where the embedded source `file`, such as `hex/http.hex`, is on disk:
/// in `lib/` of the compiler's own source tree, when `hex` runs from one.
pub fn source_path(file: &str) -> Option<std::path::PathBuf> {
    let (folder, name) = file.split_once('/')?;
    let (_, root) = roots().iter().find(|(known, _)| *known == folder)?;
    let path = root.join(name);
    (known_file(file) && path.is_file()).then_some(path)
}

/// Whether `path` is one of the sources embedded above, on disk in the
/// compiler's `lib/core` or `lib/hex`. The editor checks that buffer with
/// the same rules as the embedded copy: a declaration without a body, and
/// `@inout`, are allowed there.
///
/// It is known by that directory, not by how the path ends (R16): a
/// program's or a dependency's own `lib/core/array.hex`, its module
/// `Array`, is an ordinary file.
pub fn is_source(path: &str) -> bool {
    let path = std::path::Path::new(path);
    let Some(file) = path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    let dir = match path.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir,
        _ => std::path::Path::new("."),
    };
    let Ok(dir) = dir.canonicalize() else {
        return false;
    };
    roots()
        .iter()
        .any(|(folder, root)| *root == dir && known_file(&format!("{folder}/{file}")))
}

/// Whether `path` is `lib/core/prelude.hex`, which is the prelude itself
/// rather than a module a program names.
pub fn is_prelude_source(path: &str) -> bool {
    is_source(path)
        && std::path::Path::new(path)
            .file_name()
            .and_then(|name| name.to_str())
            == Some("prelude.hex")
}

/// Whether `file`, such as `core/array.hex`, is the name of an embedded
/// source.
fn known_file(file: &str) -> bool {
    file == PRELUDE.0
        || file == INTEGER.0
        || file == FLOAT.0
        || modules().any(|(_, name, _)| *name == file)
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
                Some("core/integer.hex")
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
            assert_eq!(module_file(module), Some("core/float.hex"));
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
        // Only in the compiler's own `lib/core` (R16).
        let own =
            |file: &str| concat!(env!("CARGO_MANIFEST_DIR"), "/../../lib/core/").to_string() + file;
        let int = template_instance(&own("integer.hex"), INTEGER.1);
        assert_eq!(
            int.as_deref(),
            Some(integer_module(&INTEGER_TYPES[0]).as_str())
        );
        assert!(template_instance(&own("float.hex"), FLOAT.1).is_some());
        assert!(template_instance("/x/lib/core/float.hex", FLOAT.1).is_none());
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
    fn only_the_compilers_lib_is_the_stdlib() {
        // R16: the stdlib's sources are known by the compiler's own
        // `lib/core` and `lib/hex`, not by a path that ends like them.
        let lib = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../lib");
        let own = lib.join("core");
        // A built-in module's file is one in its folder, and not in the
        // core's.
        assert!(is_source(&lib.join("hex/http.hex").display().to_string()));
        assert!(!is_source(&lib.join("core/http.hex").display().to_string()));
        assert!(!is_source(&lib.join("hex/array.hex").display().to_string()));
        assert!(is_source(&own.join("array.hex").display().to_string()));
        assert!(is_source(&own.join("float.hex").display().to_string()));
        assert!(is_prelude_source(
            &own.join("prelude.hex").display().to_string()
        ));
        // A file the stdlib does not have, in that directory.
        assert!(!is_source(&own.join("mine.hex").display().to_string()));
        // The same names somewhere else: a program's `Lib.Core.Array`.
        let dir = std::env::temp_dir().join(format!("hex-not-std-{}", std::process::id()));
        let theirs = dir.join("src/lib/core");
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
        assert!(!is_source("lib/core/no-such-directory/array.hex"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_built_in_module_has_a_path_and_a_core_module_has_none() {
        // D136: `Http` is `hex/http`; the core is used by name alone.
        assert_eq!(path("Http"), Some("hex/http"));
        assert_eq!(path("Sql"), Some("hex/sql"));
        assert_eq!(path("Array"), None);
        assert_eq!(path("Int"), None);
        assert_eq!(path("NoSuchModule"), None);
        for name in [
            "Array", "Json", "Task", "Shared", "Channel", "Console", "Error",
        ] {
            assert!(is_core(name), "{name}");
        }
        for name in ["Int", "U8", "Float", "F32"] {
            assert!(is_core(name), "{name}");
        }
        assert!(!is_core("Http"));
        // Each has one file, in the folder of its table.
        for (name, file, _) in CORE {
            assert_eq!(*file, format!("core/{}.hex", name.to_lowercase()), "{name}");
        }
        for (name, file, _) in BUILT_IN {
            assert_eq!(*file, format!("hex/{}.hex", name.to_lowercase()), "{name}");
            // `Test`, `Bench` and `Fuzz` are in test files alone, and
            // `[modules]` cannot name them: they have no path.
            if crate::resolve::TEST_MODULES.contains(name) {
                assert_eq!(path(name), None, "{name}");
                assert_eq!(built_in(&file[..file.len() - 4]), None, "{name}");
                assert_eq!(test_only(&file[..file.len() - 4]), Some(*name));
                continue;
            }
            assert_eq!(path(name), Some(&file[..file.len() - 4]), "{name}");
        }
        assert!(paths().all(|path| built_in(path).is_some() && test_only(path).is_none()));
        // Every module that ships is named once.
        let mut all: Vec<&str> = names().collect();
        assert!(all.contains(&"Int") && all.contains(&"Array") && all.contains(&"Test"));
        let count = all.len();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), count);
    }

    #[test]
    fn the_core_names_no_built_in_module() {
        // D136 (n): what every file sees does not lean on a module outside
        // it. The error types of `Fs`, `Flag` and `Http` are in their
        // modules (D136 k), so the prelude names none either.
        let core = CORE
            .iter()
            .map(|(_, file, text)| (*file, *text))
            .chain([PRELUDE, INTEGER, FLOAT]);
        let mut found = Vec::new();
        for (file, text) in core {
            let source = hex_syntax::SourceFile::new(file, text);
            let lexed = hex_syntax::lex(&source);
            for pair in lexed.tokens.windows(2) {
                if pair[0].kind != hex_syntax::TokenKind::UpperIdent
                    || pair[1].kind != hex_syntax::TokenKind::Dot
                {
                    continue;
                }
                let name = source.slice(pair[0].span);
                if path(name).is_some() {
                    found.push(format!("{file} names {name}"));
                }
            }
        }
        assert!(found.is_empty(), "{}", found.join("\n"));
    }

    #[test]
    fn the_moved_error_types_are_where_the_hint_says() {
        // The hint for the old bare names (`fsError`, `NotFound`) knows
        // each type's module and constructors: they are the ones the
        // module declares, and the prelude has the type no more.
        use hex_syntax::ast::{ItemKind, TypeBody, Visibility};
        for (name, ty, constructors) in crate::resolve::MOVED_ERRORS {
            let (file, text) = module(name).expect("a built-in module");
            let source = hex_syntax::SourceFile::new(file, text);
            let parsed = hex_syntax::parse(&source);
            let declared = parsed
                .module
                .items
                .iter()
                .find_map(|item| match &item.kind {
                    ItemKind::Type(types) if item.visibility == Visibility::Public => {
                        types.defs.iter().find(|def| def.name.text == *ty)
                    }
                    _ => None,
                });
            let declared: Option<Vec<&str>> = declared.and_then(|def| match &def.body {
                TypeBody::Variant(cases) => {
                    Some(cases.iter().map(|c| c.name.text.as_str()).collect())
                }
                _ => None,
            });
            assert_eq!(declared.as_deref(), Some(*constructors), "{name}.{ty}");
            assert!(!PRELUDE.1.contains(ty), "the prelude has {ty}");
        }
    }
}
