# Code in Rust

Hex has no way to call C, and no raw pointers. When a program needs code that Hex does not have, a library from crates.io or a piece of an operating system, that code is written in Rust. `hex build` compiles it and writes the Hex side for you.

It needs `cargo` on the machine that builds.

## A package with a crate

The crate lives in a folder of the package, and `hex.toml` names it under `[native]`.

```toml check=words file=hex.toml
[package]
name = "words"
version = "0.1.0"
hex = "0.1"

[native]
crate = "native"
```

```toml check=words file=native/Cargo.toml
[package]
name = "words_native"
version = "0.1.0"
edition = "2021"

[workspace]

[dependencies]
hex-ffi = "0.1.0-pre.1"
```

`hex-ffi` is the crate that joins the two languages. `hex build` gives cargo the copy that goes with the compiler. The empty `[workspace]` keeps the crate out of any workspace around it.

A function marked `#[export]` can be called from Hex.

```rust check=words file=native/src/lib.rs
use hex_ffi::export;

#[export]
pub fn shout(text: String) -> String {
    text.to_uppercase()
}

#[export]
pub fn word_count(text: &str) -> i64 {
    text.split_whitespace().count() as i64
}

#[export]
pub fn half(n: i64) -> Result<i64, String> {
    if n % 2 == 0 {
        Ok(n / 2)
    } else {
        Err(format!("{n} is odd"))
    }
}
```

The functions are in the module `Native`.

```hex check=words file=src/main.hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(Native.shout("hello"))
  Console.log(Native.wordCount("one two three"))
  Console.log(Native.half(10i64))
  Console.log(Native.half(7i64))
  Ok()
}
```

```text
HELLO
3
Ok(5)
Error("7 is odd")
```

## What the build writes

`hex build` reads the crate and writes `src/native.hex`, the types of the exported functions:

```text
// hex-native: words_native
pub let half: i64 => result<i64, string>
pub let shout: string => string
pub let wordCount: string => i64
```

The names are in the style of Hex: `word_count` is `wordCount`. A call that does not fit these types is an error when you build, like any other call.

## The types that cross

| Rust | Hex |
| --- | --- |
| `String`, `&str` | `string` |
| `Vec<T>` | `array<T>` |
| `Option<T>` | `option<T>` |
| `Result<T, E>` | `result<T, E>` |
| `i64`, `i32`, `u8` and the other sized numbers | `i64`, `i32`, `u8` and the same |
| `f64` | `float` |
| `#[record] struct` | a record |
| `#[variant] enum` | a variant |
| `#[opaque] struct` | an opaque type, which Rust keeps and Hex holds |

A number keeps its size. Rust's `i64` is Hex's `i64`, not `int`, so the program above writes `10i64`. `I64.fromInt` and `I64.toInt` convert between them.

Strings and arrays are copied when they cross. `Bytes` crosses without a copy.

## Slow calls and panics

A function that may take long is marked `#[export(blocking)]`. The task that calls it waits, and the other tasks go on.

A panic in Rust becomes a panic in Hex: it stops the task, as the lesson on panics says.

Async Rust is not called directly. Wrap it in a `blocking` export.

The exact rules are in the reference: [Native code from Rust](/reference/13-programs-and-packages#native-code-from-rust).

Next: tools.
