//! Tests for the Cranelift backend (T36): object files for the host.

use hex_codegen::backend::{object, Opt};
use hex_codegen::lower;
use hex_syntax::{parse, SourceFile};
use hex_types::{check, resolve_program, NoFiles};

fn compile(text: &str, opt: Opt) -> Vec<u8> {
    let file = SourceFile::new("main.hex", text);
    let parsed = parse(&file);
    let res = resolve_program(&file, &parsed.module, &mut NoFiles);
    let checked = check(&parsed.module, &res);
    let program = lower(&file, &parsed.module, &res, &checked).expect("lowers");
    object(&program, "main", opt).expect("compiles")
}

fn contains(bytes: &[u8], needle: &str) -> bool {
    bytes.windows(needle.len()).any(|w| w == needle.as_bytes())
}

#[test]
fn hello_is_an_object_file_for_the_host() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/m1/hello.hex");
    let text = std::fs::read_to_string(path).unwrap();
    for opt in [Opt::None, Opt::Speed] {
        let bytes = compile(&text, opt);
        let magic = &bytes[..4];
        if cfg!(target_os = "macos") {
            assert_eq!(magic, [0xcf, 0xfa, 0xed, 0xfe], "64-bit Mach-O");
        } else {
            assert_eq!(magic, b"\x7fELF");
        }
        // The entry point and the runtime functions it needs, by name.
        for symbol in ["hex_main", "hex_console_log_string", "hex_alloc", "hex_dec"] {
            assert!(contains(&bytes, symbol), "{symbol} is missing");
        }
        assert!(contains(&bytes, "Hello, Hex!"));
    }
}

#[test]
fn instances_and_drop_functions_compile() {
    compile(
        "let id = x => x\n\
         let twice = (s: string) => {\n  Console.log(s)\n  Console.log(s)\n}\n\
         pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         twice(id(\"hi\"))\n  let n = id(42i128)\n  let o = Some(\"x\")\n  let w = Some(n)\n  Ok()\n}\n",
        Opt::None,
    );
}

#[test]
fn numbers_and_comparisons_compile() {
    let program = "let ints = (a: int, b: u8, c: i128, d: u16) => {\n  \
         let x = -a + 2 * a / 3 % 4\n  let y = b +% 1u8 -% 2u8 *% 3u8 / b % b\n  \
         let z = c * c / c % c - -c\n  let w = d * d - d\n  x < a\n}\n\
         let floats = (x: int, g: f32) => {\n  let f = Int.toFloat(x) / -1.5 % 2.0\n  \
         let h = g % 2.0f32 - -g\n  let _ = h < g\n  let _ = f <= f\n  let _ = f > f\n  let _ = f >= f\n  \
         let _ = f != f\n  f == -f\n}\n\
         let others = (x: int, a: int) => {\n  let _ = !(x != a)\n  let _ = () < ()\n  'a' < 'b'\n}\n\
         pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         let _ = ints(1, 2u8, 3i128, 4u16)\n  let _ = floats(3, 1.0f32)\n  \
         let _ = others(4, 5)\n  Ok()\n}\n";
    compile(program, Opt::None);
    compile(program, Opt::Speed);
}
