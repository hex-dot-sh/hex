//! Tests for the Cranelift backend (T36): object files for the host.

use hex_codegen::backend::{object, object_cached, Opt};
use hex_codegen::cache::Cache;
use hex_codegen::lower;
use hex_syntax::{parse, SourceFile};
use hex_types::{check, resolve_program, NoFiles};

fn compile(text: &str, opt: Opt) -> Vec<u8> {
    let file = SourceFile::new("main.hex", text);
    let parsed = parse(&file);
    let mut res = resolve_program(&file, &parsed.module, &mut NoFiles);
    let checked = check(&parsed.module, &mut res);
    let errors: Vec<_> = res.diagnostics.iter().chain(&checked.diagnostics).collect();
    assert!(errors.is_empty(), "{errors:?}");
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

/// The M1 examples in one program: generics, closures, `try`, mutation and
/// panics, so landing pads too.
fn m1_examples() -> Vec<String> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/m1");
    ["errors", "fib", "hello", "mutation", "shapes"]
        .iter()
        .map(|name| std::fs::read_to_string(dir.join(format!("{name}.hex"))).unwrap())
        .collect()
}

fn lowered(text: &str) -> hex_codegen::ir::Program {
    let file = SourceFile::new("main.hex", text);
    let parsed = parse(&file);
    let mut res = resolve_program(&file, &parsed.module, &mut NoFiles);
    let checked = check(&parsed.module, &mut res);
    let errors: Vec<_> = res.diagnostics.iter().chain(&checked.diagnostics).collect();
    assert!(errors.is_empty(), "{errors:?}");
    lower(&file, &parsed.module, &res, &checked).expect("lowers")
}

#[test]
fn an_object_from_the_cache_is_the_object_without_it() {
    let path = std::env::temp_dir().join(format!("hex-backend-cache-{}", std::process::id()));
    for text in m1_examples() {
        let program = lowered(&text);
        let plain = object(&program, "main", Opt::None).unwrap();

        let _ = std::fs::remove_file(&path);
        let mut cold = Cache::load(&path);
        assert_eq!(object_cached(&program, "main", &mut cold).unwrap(), plain);
        assert_eq!(cold.hits(), 0);
        assert!(cold.misses() > 0);
        cold.save(&path).unwrap();

        let mut warm = Cache::load(&path);
        assert_eq!(object_cached(&program, "main", &mut warm).unwrap(), plain);
        assert_eq!(warm.misses(), 0, "every function comes from the cache");
        assert_eq!(warm.hits(), cold.misses());
    }
    let _ = std::fs::remove_file(&path);
}

#[test]
fn a_change_compiles_only_what_changed() {
    let path = std::env::temp_dir().join(format!("hex-backend-change-{}", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let source = |n: i32| {
        format!(
            "let pair = (a, b) => (b, a)\n\
             let count = (n: int) => {{\n  let mut total = 0\n  for i in 0 to n {{\n    total = total + i\n  }}\n  total\n}}\n\
             let answer = () => {n}\n\
             pub let main = (_args: array<string>): result<unit, Error.t> => {{\n  \
             let (x, _) = pair(\"a\", count(answer()))\n  Console.log(`${{x}}`)\n  \
             let (y, _) = pair(1.5, Some(2))\n  Console.log(`${{y}}`)\n  Ok()\n}}\n"
        )
    };
    let mut first = Cache::load(&path);
    object_cached(&lowered(&source(41)), "main", &mut first).unwrap();
    first.save(&path).unwrap();

    let program = lowered(&source(42));
    let mut second = Cache::load(&path);
    let rebuilt = object_cached(&program, "main", &mut second).unwrap();
    assert_eq!(rebuilt, object(&program, "main", Opt::None).unwrap());
    assert_eq!(second.misses(), 1, "only `answer` is compiled again");
    assert_eq!(second.hits() + 1, first.misses());
    let _ = std::fs::remove_file(&path);
}

/// T451: the object does not depend on how many threads compile it.
#[test]
fn the_object_is_the_same_on_any_number_of_threads() {
    use hex_codegen::backend::object_on;
    for text in m1_examples() {
        let program = lowered(&text);
        let one = object_on(&program, "main", Opt::None, 1).unwrap();
        for threads in [2, 3, 8, 64] {
            let many = object_on(&program, "main", Opt::None, threads).unwrap();
            assert!(many == one, "{threads} threads give another object");
        }
    }
}

/// T451: a build on several threads takes from the cache and adds to it
/// what a build on one thread does, so it saves the same file.
#[test]
fn the_cache_is_the_same_on_any_number_of_threads() {
    use hex_codegen::backend::object_cached_on;
    use hex_codegen::target::Target;
    let dir = std::env::temp_dir().join(format!("hex-backend-threads-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let source = |n: i32| {
        format!(
            "let pair = (a, b) => (b, a)\n\
             let answer = () => {n}\n\
             pub let main = (_args: array<string>): result<unit, Error.t> => {{\n  \
             let (x, _) = pair(\"a\", answer())\n  Console.log(`${{x}}`)\n  \
             let (y, _) = pair(1.5, Some(2))\n  Console.log(`${{y}}`)\n  Ok()\n}}\n"
        )
    };
    let mut files = Vec::new();
    for threads in [1, 8] {
        let path = dir.join(format!("cache-{threads}"));
        let mut first = Cache::load(&path);
        let cold = object_cached_on(
            &lowered(&source(41)),
            "main",
            &mut first,
            Target::host(),
            threads,
        );
        first.save(&path).unwrap();
        let program = lowered(&source(42));
        let mut second = Cache::load(&path);
        let warm = object_cached_on(&program, "main", &mut second, Target::host(), threads);
        second.save(&path).unwrap();
        assert_eq!(
            warm.as_ref().unwrap(),
            &object(&program, "main", Opt::None).unwrap()
        );
        assert_eq!(second.misses(), 1, "only `answer` is compiled again");
        files.push((
            cold.unwrap(),
            warm.unwrap(),
            (first.hits(), first.misses(), second.hits(), second.misses()),
            std::fs::read(&path).unwrap(),
        ));
    }
    assert!(
        files[0] == files[1],
        "8 threads leave another object or cache"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// D406: a function's key holds none of the program's numbers, so what is
/// put before it changes nothing, and what its code refers to is found
/// under the new numbers: functions, long strings, top-level values,
/// tables of constants, runtime functions and the places of panics.
#[test]
fn a_function_moved_in_the_program_comes_from_the_cache() {
    let path = std::env::temp_dir().join(format!("hex-backend-moved-{}", std::process::id()));
    let _ = std::fs::remove_file(&path);
    // On one line each, before the rest and used by `main` alone.
    let more = "let added = (x: int) => { \
                Console.log(\"another string that is long enough\"); x + 1 }; \
                let numbers = [9, 8, 7, 6, 5, 4, 3, 2, 1, 0, 9, 8, 7, 6, 5, 4, 3, 2, 1, 0]\n";
    let source = |first: &str, call: &str| {
        format!(
            "{first}let greeting = `a top-level string, ${{1 + 1}} long`\n\
             let primes = () => [2, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37, 41, 43, 47, 53]\n\
             let rec sum = (a: array<int>, n: int): int => \
             if n == 0 {{ 0 }} else {{ a->Array.unsafeGet(n - 1) + sum(a, n - 1) }}\n\
             let say = (s: string) => {{\n  Console.log(greeting)\n  Console.log(s)\n  \
             Console.log(\"a string too long to be a word\")\n}}\n\
             pub let main = (_args: array<string>): result<unit, Error.t> => {{\n  \
             {call}\n  say(`${{sum(primes(), 16)}}`)\n  Ok()\n}}\n"
        )
    };
    let before = lowered(&source("\n", "say(\"x\")"));
    let mut first = Cache::load(&path);
    object_cached(&before, "main", &mut first).unwrap();
    first.save(&path).unwrap();

    let after = lowered(&source(
        more,
        "say(`${added(numbers->Array.unsafeGet(3))}`)",
    ));
    let moved = |name: &str| {
        let at = |p: &hex_codegen::ir::Program| p.functions.iter().position(|f| f.name == name);
        (
            at(&before).expect("compiled"),
            at(&after).expect("compiled"),
        )
    };
    let mut second = Cache::load(&path);
    let rebuilt = object_cached(&after, "main", &mut second).unwrap();
    assert_eq!(rebuilt, object(&after, "main", Opt::None).unwrap());
    assert!(
        second.hits() > second.misses(),
        "{} taken, {} compiled",
        second.hits(),
        second.misses()
    );
    let (old, new) = moved("Main.sum");
    assert_ne!(old, new, "the test moves `sum`");
    let _ = std::fs::remove_file(&path);
}

/// D406: programs that take turns in one cache, as those of a workspace do,
/// each get their own object, for every target.
#[test]
fn programs_and_targets_share_a_cache() {
    use hex_codegen::backend::object_cached_for;
    use hex_codegen::target::Target;
    let path = std::env::temp_dir().join(format!("hex-backend-shared-{}", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let programs: Vec<_> = m1_examples().iter().map(|text| lowered(text)).collect();
    let mut plain = Vec::new();
    for round in 0..2 {
        let mut at = 0;
        for name in Target::ALL {
            let target = Target::parse(name).unwrap();
            for program in &programs {
                let mut cache = Cache::load(&path);
                let object = object_cached_for(program, "main", &mut cache, target).unwrap();
                cache.save_keeping(&path, 1 << 30).unwrap();
                if round == 0 {
                    plain.push(object);
                } else {
                    assert_eq!(cache.misses(), 0, "{name}");
                    assert!(object == plain[at], "{name}: another object");
                }
                at += 1;
            }
        }
    }
    let _ = std::fs::remove_file(&path);
}

/// D406: whatever is in the cache, a blob that is not whole is compiled
/// again and replaced.
#[test]
fn a_damaged_function_is_compiled_again() {
    let path = std::env::temp_dir().join(format!("hex-backend-damaged-{}", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let program = lowered(&m1_examples()[0]);
    let mut first = Cache::load(&path);
    let plain = object_cached(&program, "main", &mut first).unwrap();
    first.save(&path).unwrap();
    // The last function's blob ends in its last relocation: ask for one of
    // a kind that does not exist.
    let mut bytes = std::fs::read(&path).unwrap();
    let whole = bytes.clone();
    // Which one is last depends on where this test is, and it may be short:
    // the file is a mark, the header, the count, and for each function its
    // key and its blob.
    let number = |at: usize| u32::from_le_bytes(whole[at..at + 4].try_into().unwrap()) as usize;
    let mut at = 12 + number(8);
    let count = number(at);
    at += 4;
    for _ in 1..count {
        at += 36 + number(at + 32);
    }
    let blob = at + 36;
    let end = bytes.len();
    assert_eq!(blob + number(at + 32), end);
    bytes[blob.max(end - 64)..].fill(0xff);
    std::fs::write(&path, &bytes).unwrap();
    let mut second = Cache::load(&path);
    assert_eq!(object_cached(&program, "main", &mut second).unwrap(), plain);
    assert_eq!(second.misses(), 1);
    second.save(&path).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), whole);
    let _ = std::fs::remove_file(&path);
}

/// T451: when functions cannot be compiled, the first of them in the
/// program is the one reported, however many threads compile them. The
/// verifier, which a debug `hex` runs, finds calls to `f` with one
/// argument fewer than its signature now has: in `a`, `b` and `f`, of
/// which `a` comes first.
#[test]
fn the_first_function_that_fails_is_reported_on_any_number_of_threads() {
    use hex_codegen::backend::object_on;
    use hex_codegen::ir::Ty;
    let mut program = lowered(
        "let rec f = (n: int): int => if n < 1 { 0 } else { f(n - 1) + 1 }\n\
         let a = () => f(10)\n\
         let b = () => f(20)\n\
         pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         Console.log(`${a()} ${b()}`)\n  Ok()\n}\n",
    );
    let f = (program.functions.iter())
        .position(|f| f.name == "Main.f")
        .expect("`f` is compiled");
    let function = &mut program.functions[f];
    function.vars.push(Ty::Int {
        bits: 64,
        signed: true,
    });
    let extra = hex_codegen::ir::VarId(function.vars.len() as u32 - 1);
    function.params.push(extra);
    let one = object_on(&program, "main", Opt::None, 1).unwrap_err();
    assert!(one.starts_with("cannot compile `Main.a`"), "{one}");
    for threads in [2, 8] {
        assert_eq!(
            object_on(&program, "main", Opt::None, threads).unwrap_err(),
            one
        );
    }
}
