# Hex: Language Spec v0.1

## Overview

Hex (hex.sh) is a strict, functional, memory-safe language for the work people use Go and Rust for: backend services, server-rendered web apps, CLIs and infrastructure. It pairs OCaml's type system and ReScript's syntax with speed aimed between Go and Rust, without a tracing GC or lifetime annotations.

Full syntax and semantics: [Language reference](reference.md)

Modules and APIs: [Standard library](stdlib.md)

### Goals

- Runtime faster than Go and within 1.5x of Rust on service workloads (see Performance plan).
- Memory safety and data-race freedom by default, with no tracing GC.
- Types inferred and ownership handled automatically; no lifetime or ownership annotations.
- Incremental debug builds no slower than Go's.
- Single static binaries with one-command cross-compilation.

### Non-goals for v1

- Kernels, bare-metal and embedded targets (these need a runtime-free mode; revisit later).
- JavaScript output; ReScript already covers that.
- Lazy evaluation, or manual memory management.

|  | Go | Rust | Hex |
| --- | --- | --- | --- |
| Memory safety | Tracing GC | Borrow checker | Compile-time reference counting |
| Data races | Possible | Compile error | Compile error |
| Null values | nil allowed | None; uses Option | None; uses option |
| ADTs and exhaustive match | No | Yes | Yes |
| Async model | Goroutines, uncolored | async/await, colored | Green threads, uncolored |
| Lifetime annotations | None | Sometimes required | None |
| Build speed | Fast | Slow | Fast debug, slower release |

## Syntax and type system

Syntax follows ReScript, and the type system is OCaml's core. Everything is an expression, and types are inferred inside modules.

### Syntax

- `let` bindings, `switch` with guards, braces for blocks, no semicolons.
- Pipe-first `->`, labeled arguments `~port=8080`, generics written as `option<'a>`.
- Decorators such as `@deriving(Json)` and `@Json.key("id")` for compile-time metadata.

Source files use the `.hex` extension, and each file is a module.

```rescript
type shape =
  | Circle({radius: float})
  | Rect({w: float, h: float})

let area = s =>
  switch s {
  | Circle({radius}) => Math.pi * radius * radius
  | Rect({w, h}) => w * h
  }

let total = shapes => shapes->Array.map(area)->Float.sum
```

### Types

- Hindley-Milner inference, with visibility declared inline: `pub` exports a binding, type or module, and everything else is private to its file unless marked `pub(package)`, which shares it with the rest of the package. `pub opaque type` exports a type but hides its representation.
- Records, variants and exhaustive pattern matching; a variant marked `@noWildcard` must also have each constructor named, with no `_` or unused name, outside tests. Polymorphic variants are left out of v0.1.
- Nested modules for namespacing; functors are left out of v0.1.
- Small Rust-style traits for operators, equality, hashing and printing, so one `+` works on both `int` and `float`.
- No null, no subtyping, no implicit conversions.

```rescript
// user.hex: each file is a module
pub type user = {id: int, name: string}
pub opaque type token = string   // exported, representation hidden
type cache = Map.t<int, user>    // private to this file

pub let find = (id: int): option<user> => Db.lookup(id)
let normalize = name => name->String.trim   // private
```

## Memory model

Memory is reclaimed by compile-time reference counting with in-place reuse, following Perceus (used by Koka and Lean 4). There is no tracing GC, no pauses and no lifetime syntax.

1. **Acyclic by default.** Values are immutable and evaluation is strict, so ordinary data cannot form cycles and reference counting reclaims everything.
2. **Precise counting.** The compiler inserts increments and decrements only where ownership changes, and borrow inference removes them for parameters a function only reads.
3. **Reuse in place.** When a value that nothing else holds is matched and rebuilt, the new value reuses its memory, so pure updates compile to mutation.
4. **Mutable value semantics.** `let mut` variables can be reassigned and changed in place. If the data is also held elsewhere, the first write copies it, so a change is never visible through another name; later writes are free.
5. **Stack or heap is automatic.** Escape analysis puts values that never leave their function on the stack, and `hex prof` reports unexpected heap allocations; there are no ownership annotations.

Mutable state shared between tasks lives in `Shared` values. Cycles can form only through these and through a `Channel` that is sent one of its own ends; they leak but stay memory-safe, as with Rust's `Rc`, and debug builds report them (not built yet). Hex code has no raw pointers at all: native code lives in Rust, behind the bridge.

## Errors

Hex has no exceptions and no effect annotations: failure is a value of type `result`, and io needs no marking, because the runtime suspends a task whenever it waits.

- There is no null and no exception: absence is `option<'a>` and failure is `result<'a, 'e>`.
- `try x` gives the `Ok` value of a `result` or returns early with its error, converting it through the `From` trait; `@deriving(From)` writes those conversions for wrapper error types. `try x catch { ... }` handles the error in place.
- `panic` is for bugs only: it stops the current task and is not tracked in types. In a server, that one request fails with a 500 and the rest keep running; in `main`, the program exits with status 101.

```rescript
@deriving(From)
type loadError = ReadFailed(Fs.fsError) | ParseFailed(configError)

let loadConfig = (path: string): result<config, loadError> => {
  let text = try Fs.readText(path)     // Fs.fsError becomes loadError via From
  Ok(try Config.parse(text))
}

// Tests swap real files for an in-memory override
let testLoad = () => Fs.withMemory(files, () => loadConfig("app.toml"))
```

## Concurrency

Code is written in direct style, like Go, and runs on green threads. Data races cannot happen: shared data is immutable, `let mut` variables never leave their task, and data that many tasks change lives in `Shared`.

- **No colored functions.** The runtime suspends a task whenever it waits on io, so there is no `async`/`await` split.
- **Runtime.** An M:N work-stealing scheduler parks tasks on io, using epoll or kqueue depending on the OS. A waiting task usually holds one page of RAM for its stack (4 KB on Linux, 16 KB on Apple silicon), which grows only as the task goes deeper, and an overflow panics that task alone.
- **Structured tasks.** `Task.scope` guarantees every task finishes before the scope returns; failure and cancellation propagate to siblings.
- **Three tools.** `Task` runs work at the same time, `Shared` holds a value many tasks read and change, and `Channel` passes values between tasks. Immutable values cross threads freely, and there are no user-visible locks.
- **Cheap counts.** Reference counts stay non-atomic until a value is first shared across threads, then switch to atomic, as in Lean 4.
- **Channels.** `Channel.t<'a>` is typed and bounded; a sent value is shared, never copied.

```rescript
let fetchAll = (urls: array<string>) =>
  urls->Task.map(url => Http.fetch(url))   // all at once, results in order

let hits = Shared.make(0)
hits->Shared.update(n => n + 1)            // reads never wait
```

## Compiler, performance and tooling

One command-line tool, `hex`, builds debug binaries quickly with Cranelift and optimized release binaries with LLVM.

The compiler, runtime and tooling are written in Rust, which gives native access to Cranelift and LLVM. A self-hosted compiler in Hex comes only after the language stabilizes.

1. Parse with a grammar derived from ReScript's.
2. Infer types and decide where each value lives.
3. Lower to a functional IR and insert reference counts, borrows and reuse.
4. Compile generics by monomorphization and unboxing in every build, caching instantiations so debug rebuilds stay fast.
5. Generate code with Cranelift (debug) or LLVM (release).
6. Link statically with the runtime: the scheduler plus an allocator such as mimalloc.

| Command | Does |
| --- | --- |
| `hex new`, `hex init` | A new package: `hex new <name>` in a new folder, `hex init` in the folder it runs in; `hex.toml` (`name`, `version`, `hex`), `src/main.hex` with `pub let main`, a test file and `.gitignore`, which `hex build` and `hex test` pass; `--lib` for a library without `main` (D327) |
| `hex dev` | Run in development: on every save, rebuild with Cranelift and restart the program, so in-memory state starts fresh; browser pages served by the program reload automatically. |
| `hex build` | Build a binary; `--release` for optimized builds, `--target` for cross builds |
| `hex check` | The errors and warnings of a build, without building: every module of a program or a library, or one file; the next check looks again only into the files that changed (D522) |
| `hex run` | Runs a command that `hex.toml` names in `[scripts]`, and lists them without a name (D463); never `src/main.hex`, which is `hex dev`, and never by itself: there are no hooks |
| `hex test` | Go-style tests, benchmarks, fuzzing, model checks and checked examples, also those in doc comments, run in parallel; `-release` builds them with LLVM |
| `hex verify` | The spec page of each `Formal` model a package's tests check: rules and whether they hold, tables, diagrams and bounds; `--json` for programs to read; `--play` serves a page on localhost to click through each model with the real `step`; fails when a rule is broken (D267) |
| `hex prof` | Profiler in pprof format; also reports unexpected heap allocations and large copy-on-write copies |
| `hex fmt` | One canonical formatter, no options |
| `hex add` | Package manager with a lockfile: packages from a versioned registry, a folder or a git repository; `hex fetch` downloads them ahead, `hex update` moves branches |
| `hex publish` | Writes the package to a registry, with prebuilt native code for each target on request (`--native-targets`) |
| `hex db` | Database migrations from the schemas written in code: `generate`, `migrate`, `push` |
| `hex api` | From a package's route contracts: `openapi` writes the OpenAPI 3.1 document, `ts` a TypeScript client (D330) |
| `hex doc` | Documentation generated from pub items and doc comments |
| `hex doc --json` | The same modules and items as one file, `target/doc/doc.json`, for programs to read (D211); its shape is in `hex help doc`, with `version: 1`, and may change before v0.1 |
| `hex lsp` | Language server for editors |

The standard library ships HTTP/1.1 and HTTP/2, TLS, WebSockets, Elm-style HTML rendering, JSON via `@deriving(Json)`, CLI parsing, logging, time, and a common SQL interface with typed queries and the PostgreSQL and SQLite drivers. All of it comes with the compiler, and a module is used by its name: Hex has no `import`. Native code is written in Rust and exposed with `#[export]` from the crate `hex_ffi`, which generates safe Hex bindings; there is no direct C interface. v1 targets Linux and macOS on x86-64 and arm64. `hex build --target` builds for any of them from either OS (D127): `x86_64-linux`, `aarch64-linux`, `x86_64-macos` or `aarch64-macos`; and `x86_64-windows` builds an `.exe` for Windows on x86-64 (D398), while `hex` itself does not run there. A Linux binary built that way is linked statically with musl by `zig cc`, so it runs on any distribution; building for macOS on Linux needs Apple's SDK in `SDKROOT`. A program for Windows is linked by `zig cc` too, with its `[native]` crate if it has one, and needs nothing installed there; a release of `hex` comes with what that needs but `zig` itself (D407).

## Performance plan

Hex's main runtime costs are reference counting and allocation, so the plan attacks those first and measures everything from the first prototype. Priority 1 items are built with the first compiler.

| Technique | Saves | Priority | Prior art |
| --- | --- | --- | --- |
| Request arenas | Counting and freeing of request-scoped data | 1 | Region inference in MLKit; Go's arena experiment |
| Borrowed parameters by default | Count updates on arguments a function only reads | 1 | Lean 4, Koka |
| Errors compiled as return values | Stack unwinding; errors cost nothing on the success path | 1 | Rust `Result`, Swift typed throws |
| Benchmark suite run before every commit | Silent regressions; tests the speed goal with data | 1 | TechEmpower, Go's benchmarks |
| Immortal values | Counting of constants, literals and startup config | 2 | CPython 3.12 immortal objects |
| Biased reference counting | Atomic updates on values shared across threads | 2 | CPython free-threaded build (PEP 703) |
| Closure inlining | Closure allocation and indirect calls in `map`, `filter`, `reduce` | 2 | Rust iterators, MLton |
| Data layout | Allocations and pointer chasing | 2 | Rust, Clojure persistent maps |
| io\_uring batching, per-core tasks | System calls and cross-core cache traffic | 2 | Tokio, Seastar |
| Built-in profiler (`hex prof`) | Time spent finding hot spots and unexpected large copies | 2 | Go's pprof |
| Check elimination | Overflow and bounds checks in loops proven safe | 3 | Swift, LLVM range analysis |
| Thread-per-core mode | Cross-core synchronization at very high throughput | 3 | Seastar, Glommio |

### Request arenas

Each HTTP handler runs with its own arena: everything the request allocates goes there and is freed in one step when the response is sent. What the handler lets go of before that makes room for what it allocates next, so a long request takes about as much memory as it uses at once (D489; values of another size get room of their own, so at most that much for each size, D490). Escape analysis, which the compiler already runs to choose stack or heap, finds values that outlive the request (sent on a channel, stored in a `Shared` value, put in a cache) and allocates those on the normal heap instead. Handlers need no annotations, and `Arena.scope(f)` gives the same behaviour to other request-shaped work such as queue consumers.

### Data layout

- Strings up to 7 bytes are stored in the value itself, with no allocation (D131).
- An array stores a record of one to four fields that are all numbers, `bool` or `char` in the array itself, with no allocation per record (D364, D523). Other records are stored as pointers; reading a field of an element does not copy the record either way. The program sees no difference.
- `Map` and `Set` change in place when nothing else holds them; `option` of a pointer takes no extra space: `None` is a value no pointer has (D132).
- `array` is the only built-in sequence. Pattern matching with `[x, ...rest]` takes a slice of the same memory instead of copying, so recursive code stays fast.

### Benchmarks and targets

CI checks the allocation and reference counts of the suite on every change, exactly. The whole suite is run before a release and at the end of a phase, against an older commit on the same machine; a benchmark that is more than 10% slower in both of two runs blocks the change, so the numbers measured so far are a floor. The targets below come from those measurements; HTTP is measured with the load generator on a separate machine.

| Benchmark | Measures | Target |
| --- | --- | --- |
| HTTP plaintext and JSON, TechEmpower-style | Runtime, scheduler, io | At least Go's throughput |
| Single and multiple database queries | Drivers, pooling | At least Go's throughput |
| Binary trees | Allocation and reference counting | No slower than Rust with `Box` |
| JSON parse and print | Data layout, strings | Within 3x of Rust after the data layout work; 1.5x is the direction |
| Debug build of a 100,000-line project | Compiler speed | Within 1.5x of Go |
| Rebuild after one module changed | Compiler cache | No slower than Go |

## Open questions

Two design questions remain.

- Traits: add associated types and trait objects (dyn) after v0.1?
- Test fakes: should user modules get the same task-local override mechanism that stdlib io uses?
