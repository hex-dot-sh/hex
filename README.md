# Hex

A small, strict language for whole apps: backend services, server-rendered
web pages and command-line tools. It has ReScript's syntax and OCaml's type
system, and compiles to one native binary with no garbage collector.

[Website](https://hex.sh) ·
[Install](https://hex.sh/install) ·
[Language reference](https://hex.sh/reference) ·
[Standard library](https://hex.sh/std)

> **This is a preview.** Hex is not stable, and can change without notice.

## A server in Hex

`src/app.hex`: JSON over HTTP, and a count that every request shares.

```hex
@deriving(Json)
type greeting = {message: string, visits: int}

pub let routes = (visits: Shared.t<int>) =>
  Http.router()->Http.get("/hello/:name", req => {
    let name = req->Http.param("name")
    visits->Shared.update(n => n + 1)
    Ok(Http.json({message: `Hello, ${name}!`, visits: Shared.get(visits)}))
  })
```

`src/main.hex`:

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log("listening on http://localhost:8080")
  Http.serve(App.routes(Shared.make(0)), ~port=8080)?
  Ok()
}
```

`src/app.test.hex`, which needs no port:

```hex
let testHello = () => {
  let app = App.routes(Shared.make(0))
  let res = Http.test(app, Http.Request.get("/hello/Ada"))
  Test.equal(res->Http.Response.text, `{"message":"Hello, Ada!","visits":1}`)
}
```

There is no `import` (a module is used by its name) and no `async`: the
runtime suspends a task while it waits, so other requests go on.

## What it gives you

- **No null and no exceptions.** Absence is `option`, failure is `result`,
  and `?` returns an error early. A `switch` has to handle every case.
- **Memory safety without a garbage collector.** Memory is reclaimed by
  reference counting that the compiler places. There are no lifetimes and
  nothing to annotate.
- **No data races.** Data is immutable by default, and what many tasks change
  lives in a `Shared` value.
- **Green threads.** `Task`, `Shared` and `Channel`, in direct style.
- **A standard library for whole apps.** HTTP/1.1 and HTTP/2, TLS,
  WebSockets, typed HTML, typed SQL for PostgreSQL and SQLite, JSON,
  cryptography, and command-line flags.
- **One tool.** `hex` builds, tests, formats, profiles and documents, adds
  packages, and is the language server for editors.
- **Rust when you need it.** A package can hold a Rust crate, and the
  functions it exports get typed Hex bindings.

## Install

```bash
curl -fsSL https://hex.sh/install.sh | sh
```

It checks the download's SHA-256 and copies `hex` to `~/.hex/bin`. The
[install page](https://hex.sh/install) lists the machines there is a build
for, and what else you need. Then:

```bash
hex new hello
cd hello
hex build && ./hello
hex test
```

`hex dev` builds and runs the program again at every save, and `hex help`
lists every command.

## Build from source

You need [Rust](https://rustup.rs), a C compiler, and LLVM 19 for release
builds (`brew install llvm@19` on macOS). Hex runs on macOS and Linux,
and builds programs for Windows too (`hex build --target x86_64-windows`).

```bash
git clone https://github.com/hex-dot-sh/hex
cd hex
cargo build
./target/debug/hex build examples/m1/hello.hex && ./hello
```

Without LLVM, `cargo build -p hex-runtime` and
`cargo build -p hex-cli --no-default-features` build a `hex` that makes debug
builds only. `scripts/install.sh` installs a release build of the checkout in
`~/.hex/bin`.

## Where things are

| Folder | What it holds |
| --- | --- |
| `docs/spec/` | The [overview](docs/spec/overview.md), the [language reference](docs/spec/reference.md) and the [standard library](docs/spec/stdlib.md): what Hex should do |
| `crates/` | The compiler, runtime, language server and Rust bridge, in Rust |
| `lib/` | The standard library, in Hex |
| `examples/` | Programs the tests build and run |
| `site/` | [hex.sh](https://hex.sh), written in Hex |
| `editors/` | The VS Code extension and the Tree-sitter grammar |
| `bench/` | The benchmarks, with Go and Rust beside Hex |

The working notes in `docs/` (plans, decisions, benchmark results) are in
Indonesian. [docs/status.md](docs/status.md) says what is built so far.

## License

[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your choice.
