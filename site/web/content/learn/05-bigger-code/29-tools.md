# Tools

One program, `hex`, builds, formats, tests, documents and measures. `hex help` lists every command, and `hex help build` explains one.

## One layout

`hex fmt` rewrites the files of a package in the one layout of Hex. It has no options for style, so nobody argues about it. Take this file, which is hard to read:

```hex ignore
/** The sum of the squares of `xs`. */
pub let sumSquares = (xs: array<int>): int => xs->Array.map(x => x*x)->Array.reduce(0, (a,b) => a+b)

pub let main = (_args: array<string>): result<unit, Error.t> => {
    let xs = [1,2,
      3]
  Console.log(sumSquares(xs))
  Ok()
}
```

After `hex fmt` it is:

```hex
/** The sum of the squares of `xs`. */
pub let sumSquares = (xs: array<int>): int =>
  xs->Array.map(x => x * x)->Array.reduce(0, (a, b) => a + b)

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let xs = [1, 2, 3]
  Console.log(sumSquares(xs))
  Ok()
}
```

```text
14
```

`hex fmt` with no arguments formats every `.hex` file below the folder you are in. A file that does not parse is left as it is, and its errors are shown.

## A fast binary

`hex build` is made to be quick to run again: it keeps what it compiled in `target/`, and the next build compiles only the functions that changed. `hex build --release` takes longer and makes a faster program. Use it for what you ship.

`--target` builds for another machine:

| Target | Machine |
| --- | --- |
| `x86_64-linux`, `aarch64-linux` | Linux; one static binary that runs on any distribution |
| `x86_64-macos`, `aarch64-macos` | macOS, Intel or Apple silicon |
| `x86_64-windows` | Windows on x86-64; an `.exe` that needs nothing installed |
| `aarch64-ios`, `aarch64-ios-simulator` | iOS 15 or newer, and its simulator; only on a Mac with Xcode |
| `aarch64-android`, `x86_64-android` | Android 10 or newer: a phone, and the emulator on an Intel computer |

```text
$ hex build --release --target aarch64-linux
```

It links with [`zig`](https://ziglang.org/download/), which you install yourself; for iOS it links with Xcode, and for Android with the NDK, which Android Studio installs. A game for Windows opens no console window behind its own with this in `hex.toml`:

```toml
[build]
windows-console = false
```

A phone opens only apps. With this in `hex.toml`, a build for iOS or Android makes one, here `Hills.app` or `Hills.apk`:

```toml
[app]
id = "com.example.hills"
name = "Hills"
icon = "images/icon.png"
orientation = "landscape"
files = ["images", "sounds"]
```

The icon is a PNG of 1024 by 1024 pixels, and `files` are the files and folders that the program reads. On Android a package with Rust and Java in it opens the app, as one for games does; the build needs Android's SDK for that, which comes with Android Studio.

## Scripts

A command you type often gets a name in `hex.toml`:

```toml
[scripts]
release = "hex test && hex build --release"
```

```text
$ hex run release
$ hex test && hex build --release
```

- It runs with `/bin/sh`, in the folder of that `hex.toml`.
- `hex run release -- --target aarch64-linux` adds what comes after `--` to the end of the command.
- `hex run` lists the scripts. In a workspace, `-p web` takes those of one member.
- Nothing else runs a script. There are no hooks, and the scripts of your dependencies never run.

## Where the time goes

`hex prof` builds the program, runs it, and looks 1000 times a second at what it is doing. This program does two slow things:

```hex
let rec fib = (n: int): int => if n < 2 { n } else { fib(n - 1) + fib(n - 2) }

let grow = (n: int): array<int> => {
  let mut out = []
  for i in 1 to n {
    out->Array.push(i * i)
  }
  out
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(fib(32))
  Console.log(grow(2_000_000)->Array.length)
  Ok()
}
```

```text
2178309
2000000
```

Saved as `slow.hex`, `hex prof slow.hex` prints what the program prints, and then a summary. The numbers move from run to run.

```text
hex prof: 25 samples in 0.04s, 1000 a second; wrote hex.pprof
open it with `go tool pprof -http=: hex.pprof`

Time, by Hex function:
     self    total  function
    68.0%    68.0%  Slow.fib
    32.0%    32.0%  Slow.grow
     0.0%   100.0%  Slow.main
     0.0%   100.0%  hex_main

Heap allocations, estimated from a sample every 512 KiB:
       bytes  allocations  where
    32.6 MiB           11  hex_main > Slow.main > Slow.grow

Copy-on-write copies of arrays and bytes:
  none
```

- `self` is the time in the function itself. `total` adds what it called.
- The second table says where memory is asked for.
- The third says where changing an array had to copy it first, because another name still held it. A large number there is often the first thing to fix.

`hex prof --release` measures the fast build.

## Pages for your code

`hex doc` writes HTML pages to `target/doc/`: one for each module of the package, and one for each module of the standard library. The text is the `/**` comments, and the types are read from the code.

```text
$ hex doc
wrote target/doc/index.html
```

## More of hex test

| Command | Does |
| --- | --- |
| `hex test -v` | print every test, passed or not |
| `hex test -run split` | run only the tests whose name contains `split` |
| `hex test ./net/...` | run only the tests under `src/net/` |
| `hex test -cover` | say which share of the statements the tests ran |
| `hex test -bench .` | run the functions named `bench...`, and time them |
| `hex test -fuzz parse` | call the function `fuzz...` whose name contains `parse` with made-up inputs until one fails |
| `hex test -release` | build the tests as `--release` does |
| `hex test -update` | write the files that `Test.golden` compares with |

`Test.golden(name, output)` compares `output` with the file `testdata/<name>.golden` beside the test. It is for output that is long, such as a page of HTML. A folder named `testdata` is never read for modules.

## In the editor

`hex lsp` is the language server. An editor starts it. It shows the type under the cursor, jumps to a definition, lists the uses of a name and formats the file.

The Hex extension for VS Code, Cursor, VSCodium and Windsurf starts it for you and colours the code. Zed, Neovim and Helix use the tree-sitter grammar for Hex.

## All commands

| Command | Does |
| --- | --- |
| `hex new`, `hex init` | make a package |
| `hex build` | build a binary |
| `hex dev` | run, and again on every save |
| `hex run` | run a script of `hex.toml` |
| `hex test` | run the tests |
| `hex fmt` | format the files |
| `hex doc` | write the pages of the docs |
| `hex prof` | measure time, memory and copies |
| `hex add`, `hex update`, `hex fetch` | change and download dependencies |
| `hex publish` | write the package to a registry |
| `hex db` | write and run the migrations of a database |
| `hex lsp` | the language server for editors |

Next: tasks.
