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
/// of [`BUILT_IN`]. Module, the file's name in messages, and its text. The
/// file is named as the module is (D145), letter for letter: a file system
/// that tells `Array.hex` from `array.hex` finds no other.
const CORE: &[(&str, &str, &str)] = &[
    (
        "Math",
        "core/Math.hex",
        include_str!("../../../lib/core/Math.hex"),
    ),
    (
        "Char",
        "core/Char.hex",
        include_str!("../../../lib/core/Char.hex"),
    ),
    (
        "String",
        "core/String.hex",
        include_str!("../../../lib/core/String.hex"),
    ),
    (
        "Bytes",
        "core/Bytes.hex",
        include_str!("../../../lib/core/Bytes.hex"),
    ),
    (
        "Array",
        "core/Array.hex",
        include_str!("../../../lib/core/Array.hex"),
    ),
    (
        "Option",
        "core/Option.hex",
        include_str!("../../../lib/core/Option.hex"),
    ),
    (
        "Result",
        "core/Result.hex",
        include_str!("../../../lib/core/Result.hex"),
    ),
    (
        "Console",
        "core/Console.hex",
        include_str!("../../../lib/core/Console.hex"),
    ),
    (
        "Error",
        "core/Error.hex",
        include_str!("../../../lib/core/Error.hex"),
    ),
    (
        "Map",
        "core/Map.hex",
        include_str!("../../../lib/core/Map.hex"),
    ),
    (
        "Set",
        "core/Set.hex",
        include_str!("../../../lib/core/Set.hex"),
    ),
    (
        "Json",
        "core/Json.hex",
        include_str!("../../../lib/core/Json.hex"),
    ),
    (
        "Task",
        "core/Task.hex",
        include_str!("../../../lib/core/Task.hex"),
    ),
    (
        "Shared",
        "core/Shared.hex",
        include_str!("../../../lib/core/Shared.hex"),
    ),
    (
        "SharedMap",
        "core/SharedMap.hex",
        include_str!("../../../lib/core/SharedMap.hex"),
    ),
    (
        "Channel",
        "core/Channel.hex",
        include_str!("../../../lib/core/Channel.hex"),
    ),
    (
        "Iter",
        "core/Iter.hex",
        include_str!("../../../lib/core/Iter.hex"),
    ),
    (
        "Type",
        "core/Type.hex",
        include_str!("../../../lib/core/Type.hex"),
    ),
    (
        "Fields",
        "core/Fields.hex",
        include_str!("../../../lib/core/Fields.hex"),
    ),
    (
        "Constructors",
        "core/Constructors.hex",
        include_str!("../../../lib/core/Constructors.hex"),
    ),
    (
        "Values",
        "core/Values.hex",
        include_str!("../../../lib/core/Values.hex"),
    ),
    (
        "Symmetry",
        "core/Symmetry.hex",
        include_str!("../../../lib/core/Symmetry.hex"),
    ),
    (
        "Doc",
        "core/Doc.hex",
        include_str!("../../../lib/core/Doc.hex"),
    ),
];

/// The built-in modules, each with a path of its own: `Http` is
/// `hex/http` (D136, D138). A program uses them by name, like the core.
const BUILT_IN: &[(&str, &str, &str)] = &[
    ("Fs", "hex/Fs.hex", include_str!("../../../lib/hex/Fs.hex")),
    (
        "File",
        "hex/File.hex",
        include_str!("../../../lib/hex/File.hex"),
    ),
    (
        "Process",
        "hex/Process.hex",
        include_str!("../../../lib/hex/Process.hex"),
    ),
    (
        "Flag",
        "hex/Flag.hex",
        include_str!("../../../lib/hex/Flag.hex"),
    ),
    (
        "Arena",
        "hex/Arena.hex",
        include_str!("../../../lib/hex/Arena.hex"),
    ),
    (
        "Duration",
        "hex/Duration.hex",
        include_str!("../../../lib/hex/Duration.hex"),
    ),
    (
        "Time",
        "hex/Time.hex",
        include_str!("../../../lib/hex/Time.hex"),
    ),
    (
        "Date",
        "hex/Date.hex",
        include_str!("../../../lib/hex/Date.hex"),
    ),
    (
        "Env",
        "hex/Env.hex",
        include_str!("../../../lib/hex/Env.hex"),
    ),
    (
        "Log",
        "hex/Log.hex",
        include_str!("../../../lib/hex/Log.hex"),
    ),
    (
        "Http",
        "hex/Http.hex",
        include_str!("../../../lib/hex/Http.hex"),
    ),
    (
        "Test",
        "hex/Test.hex",
        include_str!("../../../lib/hex/Test.hex"),
    ),
    (
        "Bench",
        "hex/Bench.hex",
        include_str!("../../../lib/hex/Bench.hex"),
    ),
    (
        "Fuzz",
        "hex/Fuzz.hex",
        include_str!("../../../lib/hex/Fuzz.hex"),
    ),
    (
        "Formal",
        "hex/Formal.hex",
        include_str!("../../../lib/hex/Formal.hex"),
    ),
    // Tests of whole pages (stdlib §7, T421, D333).
    (
        "PageTest",
        "hex/PageTest.hex",
        include_str!("../../../lib/hex/PageTest.hex"),
    ),
    // The player of `hex verify --play` (stdlib §7, FV23): only the
    // program that command builds loads it.
    (
        "FormalPlay",
        "hex/FormalPlay.hex",
        include_str!("../../../lib/hex/FormalPlay.hex"),
    ),
    // The static pages of `hex verify --html` (stdlib §7, FV28): only
    // the program that command builds loads it.
    (
        "FormalHtml",
        "hex/FormalHtml.hex",
        include_str!("../../../lib/hex/FormalHtml.hex"),
    ),
    (
        "Net",
        "hex/Net.hex",
        include_str!("../../../lib/hex/Net.hex"),
    ),
    (
        "Dns",
        "hex/Dns.hex",
        include_str!("../../../lib/hex/Dns.hex"),
    ),
    (
        "Dgram",
        "hex/Dgram.hex",
        include_str!("../../../lib/hex/Dgram.hex"),
    ),
    (
        "Crypto",
        "hex/Crypto.hex",
        include_str!("../../../lib/hex/Crypto.hex"),
    ),
    (
        "Tls",
        "hex/Tls.hex",
        include_str!("../../../lib/hex/Tls.hex"),
    ),
    (
        "Url",
        "hex/Url.hex",
        include_str!("../../../lib/hex/Url.hex"),
    ),
    (
        "Path",
        "hex/Path.hex",
        include_str!("../../../lib/hex/Path.hex"),
    ),
    (
        "Mime",
        "hex/Mime.hex",
        include_str!("../../../lib/hex/Mime.hex"),
    ),
    (
        "Regex",
        "hex/Regex.hex",
        include_str!("../../../lib/hex/Regex.hex"),
    ),
    (
        "Validate",
        "hex/Validate.hex",
        include_str!("../../../lib/hex/Validate.hex"),
    ),
    (
        "Toml",
        "hex/Toml.hex",
        include_str!("../../../lib/hex/Toml.hex"),
    ),
    (
        "Markdown",
        "hex/Markdown.hex",
        include_str!("../../../lib/hex/Markdown.hex"),
    ),
    (
        "Compress",
        "hex/Compress.hex",
        include_str!("../../../lib/hex/Compress.hex"),
    ),
    (
        "Attr",
        "hex/Attr.hex",
        include_str!("../../../lib/hex/Attr.hex"),
    ),
    (
        "Html",
        "hex/Html.hex",
        include_str!("../../../lib/hex/Html.hex"),
    ),
    (
        "Htmx",
        "hex/Htmx.hex",
        include_str!("../../../lib/hex/Htmx.hex"),
    ),
    (
        "Form",
        "hex/Form.hex",
        include_str!("../../../lib/hex/Form.hex"),
    ),
    (
        "Sql",
        "hex/Sql.hex",
        include_str!("../../../lib/hex/Sql.hex"),
    ),
    (
        "Postgres",
        "hex/Postgres.hex",
        include_str!("../../../lib/hex/Postgres.hex"),
    ),
    (
        "Sqlite",
        "hex/Sqlite.hex",
        include_str!("../../../lib/hex/Sqlite.hex"),
    ),
    (
        "Turso",
        "hex/Turso.hex",
        include_str!("../../../lib/hex/Turso.hex"),
    ),
    (
        "Query",
        "hex/Query.hex",
        include_str!("../../../lib/hex/Query.hex"),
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
            ("{last}", (ty.bits - 1).to_string()),
            // "an int", "an i8", but "a u8".
            ("{an}", if ty.signed { "an" } else { "a" }.to_string()),
            ("{2}", format!("2{}", ty.suffix)),
            ("{3}", format!("3{}", ty.suffix)),
            ("{7}", format!("7{}", ty.suffix)),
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
        &[
            ("{M}", module.to_string()),
            ("{t}", ty.to_string()),
            ("{z}", zero.to_string()),
            (
                "{s}",
                if module == "Float" { "" } else { "f32" }.to_string(),
            ),
        ],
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
/// Whether the word after a `#` is a marker: lowercase letters, digits and
/// `-`, as `#to-total` and `#f32`. `## Examples` is a heading in a doc comment.
fn is_marker(word: &str) -> bool {
    !word.is_empty()
        && word
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Whether a line of a template (or of its output) starts with a marker.
#[cfg(test)]
fn is_marker_line(line: &str) -> bool {
    let word = line
        .strip_prefix('#')
        .map(|rest| rest.split(' ').next().unwrap_or(""));
    word.is_some_and(is_marker)
}

fn fill(template: &str, keep: impl Fn(&str) -> bool, placeholders: &[(&str, String)]) -> String {
    let mut out = String::new();
    for line in template.lines() {
        let mut rest = line;
        let mut kept = true;
        while let Some(marked) = rest.strip_prefix('#') {
            let (marker, after) = marked.split_once(' ').unwrap_or((marked, ""));
            // `## Examples` in a doc comment is a heading, not a marker.
            if !is_marker(marker) {
                break;
            }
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

/// Each built-in module with the path `hex.toml` names it by: `hex/` and
/// the module's name in small letters, `hex/http` for `Http`. The path is
/// not the file's name, which is the module's own (`hex/Http.hex`, D145).
fn built_in_paths() -> &'static [(&'static str, String)] {
    static PATHS: std::sync::OnceLock<Vec<(&'static str, String)>> = std::sync::OnceLock::new();
    PATHS.get_or_init(|| {
        BUILT_IN
            .iter()
            .map(|(module, ..)| (*module, format!("hex/{}", module.to_lowercase())))
            .collect()
    })
}

/// The built-in modules that have a path: every one but `Test`, `Bench`
/// and `Fuzz`, which exist in test files alone and cannot be renamed.
fn with_paths() -> impl Iterator<Item = (&'static str, &'static str)> {
    built_in_paths()
        .iter()
        .filter(|(module, _)| !crate::resolve::TEST_MODULES.contains(module))
        .map(|(module, path)| (*module, path.as_str()))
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
    built_in_paths()
        .iter()
        .filter(|(module, _)| crate::resolve::TEST_MODULES.contains(module))
        .find(|(_, built_in)| built_in == path)
        .map(|(module, _)| *module)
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

/// Where the embedded source `file`, such as `hex/Http.hex`, is on disk:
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
/// program's or a dependency's own `lib/core/Array.hex`, its module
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

/// Whether `file`, such as `core/Array.hex`, is the name of an embedded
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
            for placeholder in [
                "{M}", "{t}", "{an}", "{z}", "{o}", "{min}", "{max}", "{bits}", "{last}", "{2}",
                "{3}", "{7}",
            ] {
                assert!(
                    !text.contains(placeholder),
                    "{} keeps {placeholder}",
                    ty.module
                );
            }
            assert!(
                !text.lines().any(is_marker_line),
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
            assert!(!text.lines().any(is_marker_line), "{module}");
            assert!(!text.contains("{s}") && !text.contains("{M}"), "{module}");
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
                    if !is_marker(marker) {
                        break;
                    }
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
        assert!(template_instance(&own("Math.hex"), "").is_none());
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
        assert!(is_source(&lib.join("hex/Http.hex").display().to_string()));
        assert!(!is_source(&lib.join("core/Http.hex").display().to_string()));
        assert!(!is_source(&lib.join("hex/Array.hex").display().to_string()));
        assert!(is_source(&own.join("Array.hex").display().to_string()));
        // The name is the module's, letter for letter: where the file
        // system does not tell the two apart, the old name is still no
        // source of the stdlib.
        assert!(!is_source(&own.join("array.hex").display().to_string()));
        assert!(!is_source(&lib.join("hex/http.hex").display().to_string()));
        assert_eq!(
            source_path("hex/Http.hex"),
            lib.join("hex/Http.hex").canonicalize().ok()
        );
        assert_eq!(source_path("hex/http.hex"), None);
        assert!(source_path("core/prelude.hex").is_some());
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
        for file in ["Array.hex", "float.hex", "prelude.hex"] {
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
        assert!(!is_source("lib/core/no-such-directory/Array.hex"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_files_on_disk_are_named_as_the_tables_name_them() {
        // The folder's own listing gives each name as it is stored, also
        // where `array.hex` would open `Array.hex`: the tables and the
        // disk agree letter for letter, with no file left over.
        let lib = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../lib");
        for folder in ["core", "hex"] {
            let mut on_disk: Vec<String> = std::fs::read_dir(lib.join(folder))
                .unwrap()
                .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
                .filter(|name| name.ends_with(".hex"))
                .map(|name| format!("{folder}/{name}"))
                .collect();
            on_disk.sort_unstable();
            let mut embedded: Vec<String> = [PRELUDE.0, INTEGER.0, FLOAT.0]
                .into_iter()
                .chain(modules().map(|(_, file, _)| *file))
                .filter(|file| file.starts_with(&format!("{folder}/")))
                .map(str::to_string)
                .collect();
            embedded.sort_unstable();
            assert_eq!(on_disk, embedded, "lib/{folder}");
        }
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
        // Each has one file, in the folder of its table, named as the
        // module is (D145); the path in `hex.toml` is in small letters.
        for (name, file, _) in CORE {
            assert_eq!(*file, format!("core/{name}.hex"), "{name}");
        }
        for (name, file, _) in BUILT_IN {
            assert_eq!(*file, format!("hex/{name}.hex"), "{name}");
            let lower = format!("hex/{}", name.to_lowercase());
            // `Test`, `Bench` and `Fuzz` are in test files alone, and
            // `[modules]` cannot name them: they have no path.
            if crate::resolve::TEST_MODULES.contains(name) {
                assert_eq!(path(name), None, "{name}");
                assert_eq!(built_in(&lower), None, "{name}");
                assert_eq!(test_only(&lower), Some(*name));
                continue;
            }
            assert_eq!(path(name), Some(lower.as_str()), "{name}");
            assert_eq!(built_in(&lower), Some(*name), "{name}");
            // The file's own spelling is no path.
            assert_eq!(built_in(&file[..file.len() - 4]), None, "{name}");
        }
        assert_eq!(path("Dgram"), Some("hex/dgram"));
        assert_eq!(module("Dgram").map(|(file, _)| file), Some("hex/Dgram.hex"));
        assert_eq!(
            module("Array").map(|(file, _)| file),
            Some("core/Array.hex")
        );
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
