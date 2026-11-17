# Hex Standard Library v0.1

Oct 26, 2026 · @Damaera

Hex ships one standard library large enough to build and test a production backend service with no dependencies. Names and behaviour follow JavaScript, so code reads familiar to anyone coming from JS, and every io function returns a typed `result`.

## 1. Principles

Six rules shape every module, and a new API that breaks one needs a written reason.

1. **Errors in every signature.** io functions return a `result` with a typed error per module (`fsError`, `httpError`), so callers see what can go wrong.
2. **Fakes ship with the real thing.** Every io module provides test overrides that replace it in tests (section 7).
3. **Resources close themselves.** Files, sockets and connections close when their last reference drops; there is no `defer` or `close()` to forget.
4. **One calling style.** There are no callback, promise or sync variants: calls suspend the task, and concurrency is `Task` (Language reference, section 12).
5. **Data first, JavaScript names.** The main value is always the first argument, so `->` reads left to right, and names and behaviour follow JavaScript: `xs.at(-1)` becomes `xs->Array.at(-1)`, `Math.floor(x)` stays `Math.floor(x)`. Where JavaScript returns `undefined`, `null` or `-1`, Hex returns `option`; where it throws, `result` (D92).
6. **Stable within a major version.** As with Go's compatibility promise, std never breaks existing code; new APIs start marked `@experimental`.

## 2. Layers

The library has two layers that ship with the compiler, plus official packages released on their own schedule.

| Layer | Needs runtime | Contents | Released with |
| --- | --- | --- | --- |
| `core` | No | Primitives and data structures; all pure | The compiler |
| `std` | Yes | System, network, concurrency, formats, security, tooling | The compiler |
| Official packages (`hex/...`) | Yes | Database drivers and protocols that change often | Their own versions |

Modules in `core` and `std` are used by name (`Fs.readText`) with no import. Keeping `core` free of the runtime leaves room for the embedded mode deferred from v1.

## 3. core modules

`core` holds everything that needs no operating system.

| Module | Contents |
| --- | --- |
| `Int`, `Float`, `I32`, `U8`, ... | Like JS `Number`: `parse`, `toString`, `toFixed`, `isNaN`, `isFinite`; plus checked arithmetic, bit operations and conversions |
| `Math` | Like JS `Math`: `floor`, `ceil`, `round`, `trunc`, `abs`, `sqrt`, `pow`, `log`, trigonometry, `min`, `max`, `pi`; plus `clamp` |
| `Char` | Code points, Unicode categories, case mapping |
| `String` | Like JS `String`: `split`, `trim`, `includes`, `indexOf`, `replaceAll`, `padStart`, `toUpperCase`, `slice`; plus `chars`. Joining is `Array.join`; UTF-8 validation is `Bytes.toString` |
| `Bytes` | Like Node `Buffer`: immutable byte buffers with `slice` (shared, no copy), `at`, `concat`, `indexOf`, `readUInt32BE` and the other binary reads; `alloc`, `push`, `append` and `writeUInt32BE` change a `let mut` buffer in place; base64, base64url and hex with the JS names `toBase64`, `fromBase64`, `toHex`, `fromHex`; UTF-8, UTF-16 and Latin-1 through `fromString` and `toString` (D94) |
| `Option`, `Result` | `map`, `flatMap`, `getOr`, `okOr`, `mapError`, `all`, `isSome`, `isOk` |
| `Array` | Like JS `Array`: `map`, `filter`, `reduce`, `find`, `findLast`, `includes`, `at`, `slice`, `toSorted`, `join`; `push`, `pop`, `sort` change a `let mut` array in place; plus `zip`, `chunk` |
| `Map`, `Set` | Like JS `Map` and `Set`: hash tables in insertion order, changed in place through `let mut`; keys use the built-in `Hash` and `Eq` |
| `Iter` | Lazy iterators over collections, ranges and channels, fused into plain loops at compile time |
| Standard traits | `Eq`, `Ord`, `Hash`, `Show`, `Num`, `Iterable`, `From` (Language reference, section 8) |
| `Error` | Application errors: a message with a chain of causes, built with context and fail (see Errors below) |

### JavaScript names

Primitive modules use the JavaScript name and behaviour for everything JavaScript has, and differ only where the type system asks for it. The full list is in D92.

| JavaScript | Hex | Why |
| --- | --- | --- |
| `xs.find(f)` gives `undefined` | `xs->Array.find(f)` gives `option` | No null |
| `s.indexOf(t)` gives `-1` | `s->String.indexOf(t)` gives `option<int>` | No sentinel values |
| `new Date("x")` gives `Invalid Date` | `Date.fromString("x")` gives `None` | No invalid values |
| `Number` | `Int`, `Float`, `I32`, `U8`, ... | Fixed-size number types (Language reference, section 2) |
| `xs.map((x, i) => ...)` | `xs->Array.mapWithIndex((x, i) => ...)` | Functions are called with every argument |
| `xs.sort()` sorts as text | `xs->Array.sort(compare)`; the comparator is required | Sorting numbers as text is never wanted |
| `s.length` counts UTF-16 units | `String.length` counts bytes (D13) | Strings are UTF-8 |
| `Math.random()` | Secure random in `Crypto` (section 6) | `core` has no runtime; tests seed it with `Crypto.withSeed` |
| Object as a dictionary | `Map` | Records have fixed fields |

- **In place or new.** As in JavaScript, `push`, `pop`, `shift`, `unshift`, `sort`, `reverse` and `fill` change the array, and `Date` setters change the date, while `toSorted`, `toReversed` and `with` return a new array. The changing forms need a `let mut` variable; on a plain `let` the compiler suggests `let mut` or the `to...` form.
- **Indexes** work as in JavaScript: `at` and `slice` count negative indexes from the end, and `slice` clamps a range that runs past either end. `String.slice` still panics on a byte offset inside a character.
- **Names are lowercase,** because values must be (Language reference, section 1): `Math.pi`, `Int.maxValue`.
- **Tuples** stand where JavaScript uses two-element arrays: `Map.entries`, `Array.entries` and `Array.zip` give `(a, b)` pairs, destructured with `let (k, v) = pair` or `for (k, v) in ...`.

### Errors

Libraries report failures with their own variants, like `fsError`, so callers can `switch` on each case. Applications usually only need to report what went wrong, and use `Error.t`: a message plus a chain of causes. Any error converts into `Error.t` through `?`, because every type implements `Show`.

```rescript
let loadConfig = (path: string): result<config, Error.t> => {
  let text = Fs.readText(path)->Error.context(`reading ${path}`)?
  let config = Config.parse(text)->Error.context("parsing config")?
  if config.port <= 0 { Error.fail(`port ${config.port} must be positive`)? }
  Ok(config)
}

// Printed when main returns the error:
// error: starting server
//   caused by: parsing config
//   caused by: InvalidPort(3)
```

| Function | Does |
| --- | --- |
| `Error.make(msg)` | Builds an `Error.t` from text |
| `Error.fail(msg)` | Shorthand for `Error(Error.make(msg))`, usually followed by `?` |
| `Error.context(r, msg)` | If `r` failed, wraps its error with a description of what was being done |
| `Error.contextWith(r, f)` | Same, but builds the text only on failure |
| `Error.message(e)` | The outermost description |
| `Error.causes(e)` | The chain of causes, outermost first |

- **Handle specific cases first.** Once an error is an `Error.t`, only its text remains, so `switch` on the typed error before converting it.
- **In HTTP handlers,** an `Error.t` is logged with its full chain by default, and the client gets a plain 500, so internal details never leak.
- **Prior art:** `Error.t` plays the role of Rust's `anyhow` and Go's `%w` wrapping; typed variants with `@deriving(from)` cover what Rust's `thiserror` does.

## 4. System modules

The system modules cover what Go's `os`, `path`, `os/exec` and `time` packages and Node's `fs`, `path` and `child_process` do.

| Module | Contents | Error type |
| --- | --- | --- |
| `Fs` | Read and write files, directories, metadata, temp files, watching; open File handles | `fsError` |
| `Path` | Join, split, normalize, extension; pure | Nothing |
| `Env` | Environment variables, working directory | Nothing; lookups return `option` |
| `Process` | Run subprocesses, pipes, exit codes, signals | `processError` |
| `Time`, `Duration` | Wall clock and monotonic clock for measuring, `Duration`, formatting | Nothing |
| `Date` | Calendar dates like JS `Date`: `Date.make()`, `getFullYear`, `getMonth`, `setDate`, `toISOString`; local time and UTC | Nothing; `Date.fromString` returns `option` |
| `Console` | stdout, stderr, reading stdin lines | Nothing |
| `Log` | Structured logging: levels, fields, text or JSON output | Nothing |

```rescript
let config = Fs.readText("config.toml")?
Fs.writeText("report.txt", report)?

for entry in Fs.readDir("logs")? {
  if entry.name->String.endsWith(".gz") { Fs.remove(entry.path)? }
}

let log = Fs.open("app.log", ~mode=Fs.Append)?
log->File.write("started\n")?        // closed when log is dropped

let commit = Process.run("git", ["rev-parse", "HEAD"])?.stdout
let home = Env.get("HOME")->Option.getOr("/tmp")
let started = Time.now()
Log.info(`ready at ${commit} in ${Time.since(started)}`)

let mut due = Date.make()
due->Date.setDate(Date.getDate(due) + 30)   // rolls into the next month, as in JS
Log.info(`invoice due ${due->Date.toISOString}`)
```

## 5. Network modules

`Http` is meant to run production services directly, the way Go's `net/http` does, with no framework required.

| Module | Contents | Error type |
| --- | --- | --- |
| `Net` | Like Node `net`: TCP servers (`Net.listen`, `Net.serve`) and sockets (`Net.connect`, `read`, `write`, `end`) | `netError` |
| `Dns` | Like Node `dns`: `Dns.lookup` through the system resolver | `netError` |
| `Dgram` | Like Node `dgram`: UDP sockets with `bind`, `send` and `receive` | `netError` |
| `Http` | Client shaped like WHATWG `fetch` (`Http.fetch`, `Http.Response`, `Http.Headers`) with pooling and redirects; server with router, middleware, streaming bodies and form parsing (`Form`); HTTP/1.1 and HTTP/2 | `httpError` |
| `Tls` | Like Node `tls`: TLS 1.2 and 1.3 for clients (`Tls.connect`) and servers (`Tls.createSecureContext`, `Tls.serve`), certificate loading | `tlsError` |
| `Url` | Like WHATWG `URL` and `URLSearchParams`: `Url.parse`, getters and in-place setters, `Url.SearchParams`, `encodeURIComponent`; pure | `urlError` |
| `Html` | Elements as plain functions, text (escaped) and raw; renders straight into a response | Nothing |
| `Attr`, `Htmx` | HTML attributes, and typed helpers for htmx | Nothing |

```rescript
let app =
  Http.router(~onError=AppError.toResponse)
  ->Http.use(Http.Middleware.logger)
  ->Http.get("/health", _ => Ok(Http.text("ok")))
  ->Http.get("/users/:id", req => {
      let id = req->Http.param("id")->Int.parse->Option.okOr(BadRequest)?
      Ok(Http.json(Db.findUser(id)?->User.toJson))
    })

pub let main = _ => {
  let tls = Tls.fromFiles("cert.pem", "key.pem")?
  Http.serve(app, ~port=8443, ~tls)
}

// Client
let res = Http.fetch("https://hex.sh/api/version", ~timeout=Duration.seconds(5))?
let version = res->Http.Response.json?->Version.fromJson?
```

- **Handler errors:** a handler returns `result<response, 'e>`; `Error` values go to the router's `~onError` function, which turns them into responses, and unmapped errors are logged and become a 500.
- **Server:** each request runs in its own task, with header and body timeouts and graceful shutdown on SIGTERM.
- **Connection limit:** `Http.serve`, `Net.serve` and `Tls.serve` together keep at most the soft `RLIMIT_NOFILE` less a reserve (a tenth, 64 at least) of connections open (D120). At the limit a server stops accepting, so new connections wait in the kernel's backlog, and `Http.serve` first closes its longest idle connection. The TLS handshake and the head of a connection's first request must arrive within the header timeout (10 s); later requests may wait the idle timeout (60 s). An HTTP/2 connection is limited to 256 streams with handlers running, and the handler of a stream the client resets is cancelled.
- **Client:** connections are pooled per host, and HTTP/2 streams are reused. Without `~timeout` an answer's head must come within 300 s and its body may pause no longer than 300 s, as undici's `headersTimeout` and `bodyTimeout`, else `Error(TimedOut)`; a body larger than 64 MB is `Error(InvalidResponse(...))`, as are more than 32 informational answers before the real one (D121). `~timeout` can only make the time shorter.
- HTTP/3 and WebSockets start as official packages (section 8).

### HTML pages

Server-rendered pages are built from plain functions, in the style of Elm: every element is `name(attributes, children)`, and a component is just a function that returns `Html.t`. There is no template language and no JSX.

```rescript
open Html

let list = Htmx.Id("list")
let addTodo = Http.Route.post("/todos")

let layout = (~title: string, children: array<Html.t>) =>
  html([], [
    head([], [Html.title([], [text(title)]), script([src("/htmx.min.js")], [])]),
    body([], children),
  ])

let todoItem = (todo: Todo.t) =>
  li([class(if todo.done { "done" } else { "" })], [text(todo.title)])

let todoPage = (todos: array<Todo.t>) =>
  layout(~title="Todos", [
    h1([], [text(`${todos->Array.length} todos`)]),
    ul([id("list")], todos->Array.map(todoItem)),
    form([Htmx.request(addTodo), Htmx.target(list), Htmx.swap(Htmx.BeforeEnd)], [
      input([name("title")]),
      button([], [text("Add")]),
    ]),
  ])

// In the router
->Http.get("/", _ => Ok(Http.html(todoPage(store->Store.all))))
->Http.on(addTodo, req => {
    let title = req->Http.Request.formData?->Form.get("title")->Option.okOr(BadRequest)?
    Ok(Http.html(todoItem(store->Store.add(title))))   // a fragment for htmx to insert
  })
```

- **Safe by default:** `text` always escapes; `Html.raw` inserts trusted HTML unchanged.
- **Typed attributes:** `Attr` covers standard attributes (`type_`, because `type` is a keyword), `Attr.custom(name, value)` covers the rest. `open Html` brings the attributes too, except those named like an element (`Attr.title`, `Attr.style`); D104.
- **Typed htmx and Alpine (D101):** `Htmx` takes routes and targets as values (`Htmx.request(route)`, `Htmx.target(Htmx.Id("list"))`, `Htmx.swap(Htmx.BeforeEnd)`), so a route is written once for the router and the page. `Alpine` gives typed state without JavaScript in strings: `Alpine.state("open", false)` is an `Alpine.var<bool>` for `Alpine.toggle`, `show`, `set`, `model` and `class`; `Alpine.unchecked` writes any other directive, visibly.
- **Fast rendering:** `Http.html` writes straight into the response and streams, so the browser starts drawing before the page is finished; there is no virtual DOM on the server. A response's body is `Full(bytes)` or `Html(Html.t)` (D104).
- **Testable:** `Html.t` implements `Eq`, so tests compare rendered values directly with `Test.equal`.
- **Tooling:** `hex html-to-hex` turns a pasted HTML snippet into Hex code, and `hex dev` reloads the browser after each change.

| Level | How it works | Ships |
| --- | --- | --- |
| HTML over the wire | The server returns HTML fragments, and htmx or Alpine swaps them in, both typed through `Htmx` and `Alpine` | v0.1 |
| Islands | Highly interactive widgets are written in Hex as `@client` modules with `init`, `update` and `view` as in Elm, compiled to WebAssembly, with typed props checked on both sides (D101) | M6 |

There are no server-held live views: each click would cost a round trip and each visitor a WebSocket (D101).

## 6. Data, security and tooling

The remaining `std` modules handle formats, cryptography and the pieces every service and CLI needs.

| Module | Contents |
| --- | --- |
| `Json` | Parse and print, a `Json.t` value type, typed conversion via `@deriving(json)` |
| `Toml` | Parse and print; also reads `hex.toml` |
| `Regex` | Linear-time regular expressions with RE2 semantics, no backtracking |
| `Compress` | gzip and deflate streams |
| `Crypto` | Short names: `sha256`, `sha512`, `hmacSha256`, `pbkdf2Sha256`, `randomBytes`, `uuid`, AES-GCM through `seal` and `unseal`, Ed25519 `sign` and `verify`, constant-time `equal` (D95, D97) |
| `Flag` | Command-line parsing into a record via `@deriving(flags)` |
| `Test`, `Bench` | Assertions with diffs, subtests, benchmarks, fuzzing and checked examples (section 7) |
| `Sql` | One interface for all drivers, shaped like Turso's client: `execute` gives a result set, `batch`, `transaction`, connection pools, row decoding via `@deriving(sql)` (D95) |
| `Task`, `Shared`, `Channel` | Concurrency (Language reference, section 12) |
| `Arena` | Request-shaped memory regions: Arena.scope(f) frees everything allocated inside f in one step (Overview, Performance plan) |

```rescript
@deriving(flags)
type options = {port: int, verbose: bool, config: option<string>}

@deriving(sql)
type user = {id: int, name: string}

pub let main = args => {
  let opts = Flag.parse(args)?            // --port 8080 --verbose
  let db = Sql.connect(Env.get("DATABASE_URL")->Option.okOr(MissingDb)?)?
  let users: array<user> = db->Sql.execute("select id, name from users", [])?->Sql.rows?
  Console.log(`${users->Array.length} users, port ${opts.port}`)
  Ok()
}
```

### Command-line flags

`Flag.parse(args, ~defaults=...)` reads a record with `@deriving(flags)` (D126). Each field is a flag named in kebab case (`maxConn` is `--max-conn`), given as `--name value` or `--name=value`; arguments after `--` are never flags.

- **Types:** `int`, `float`, `bool`, `string` or a choice (a variant whose constructors carry nothing, written in kebab case: `--level very-loud`), an `option` of one, or an `array` of one but `bool`, which each use adds to. A `bool` is set by `--verbose` and cleared by `--no-verbose`.
- **Defaults:** a field missing from the command line takes its value from `~defaults`; without one, an `option` is `None`, an `array` is `[]`, a `bool` is `false`, and any other is an error.
- **Attributes:** `@flag.short("p")` adds `-p`, `@flag.name("listen")` renames the flag, `@flag.help("...")` describes it, and `@flag.rest` collects the arguments that are not flags into an `array<string>`; without it they are an error.
- **Errors:** `flagError` shows as a sentence, such as `unknown flag --prot; did you mean --port?`.
- **Help:** `-h` and `--help` give `Error(Help(text))`, with a usage line and one line per flag with its type, help and default. A `main` that returns it, directly or as a cause, prints the text to standard output and exits with 0.

## 7. Testing

Testing follows Go: test files sit beside the code, functions are found by name, and `hex test` runs everything. Tests run in parallel by default, because data races cannot compile.

| Name prefix | Signature | Runs as |
| --- | --- | --- |
| `test` | `() => unit` or `() => result<unit, 'e>` | A test; fails on a failed check, a returned `Error` or a panic |
| `bench` | `() => unit`, calling `Bench.loop` | A benchmark, with `-bench` |
| `fuzz` | Any typed parameters | A fuzz target, with `-fuzz`; inputs are generated from the parameter types |
| `example` | `() => unit`, ending in `// Output:` | A checked example, also shown by `hex doc` |

- **Files:** `strings_test.hex` sits beside `strings.hex`, sees its private items, and is left out of builds.
- **Subtests:** `Test.run(name, f)` gives each table case its own name and result.
- **Checks:** `Test.equal` prints a diff on mismatch; `Test.error` records a failure and continues, while `Test.fatal` stops the test.
- **Fixtures:** a `testdata/` folder beside the tests holds inputs and golden files; `Test.golden(name, output)` compares, and `hex test -update` rewrites them.
- **Serial tests:** a test that touches shared real resources calls `Test.serial()`.
- **Fuzz corpus:** failing inputs are saved under `testdata/fuzz/` and rerun as ordinary tests. A failing input is first shrunk to the simplest one that still fails; each file holds `hex fuzz v1`, then one JSON value per parameter, as `@deriving(json)` writes it.
- **Benchmarks:** as in Go, each prints its iterations, nanoseconds, bytes and allocations per iteration; `Bench.loop` runs once per benchmark, in rounds that grow until one lasts `-benchtime` (1 s).

```rescript
// strings_test.hex
let testSplit = () => {
  let cases = [
    ("a,b,c", ",", ["a", "b", "c"]),
    ("", ",", [""]),
    ("abc", "", ["a", "b", "c"]),
  ]
  for (input, sep, want) in cases {
    Test.run(`split "${input}"`, () => Test.equal(input->String.split(sep), want))
  }
}

let benchSplit = () => Bench.loop(() => "a,b,c,d"->String.split(","))

let fuzzSplitJoin = (s: string, sep: string) =>
  Test.equal(s->String.split(sep)->Array.join(sep), s)

let exampleSplit = () => {
  Console.log("a,b"->String.split(","))
  // Output: ["a", "b"]
}
```

```
hex test                      # every package
hex test ./net/...            # one subtree
hex test -run Split           # tests whose name matches
hex test -bench Split         # benchmarks
hex test -bench . -benchtime 100x  # each benchmark 100 times (or 2s)
hex test -fuzz fuzzSplitJoin  # fuzz until stopped
hex test -fuzz fuzzSplitJoin -fuzztime 30s  # or for 30 s (or 10000x)
hex test -cover               # coverage report
```

Every io module also ships test overrides that replace the real implementation for the duration of one function call, in the current task only, so tests need no mocking library and parallel tests never see each other's fakes.

| Override | Replaces | Gives you |
| --- | --- | --- |
| `Fs.withMemory(files, f)` | The file system | In-memory files; returns the result and the final files |
| `Http.withMock(routes, f)` | Outgoing HTTP | Canned responses per URL, plus a log of requests made |
| `Http.test(app, req)` | A running server | Calls a router directly with no socket |
| `Time.withFixed(t, f)` | Clock and sleeps | Frozen time that tests advance by hand |
| `Env.withVars(vars, f)` | Environment | A fixed set of variables |
| `Log.collect(f)` | Log output | The result plus every log line |
| `Crypto.withSeed(n, f)` | Secure random | Repeatable random values |

```rescript
// cleanup_test.hex
let testRemovesCompressedLogs = () => {
  let files = Map.fromEntries([("logs/a.gz", ""), ("logs/b.txt", "")])
  let (_, after) = Fs.withMemory(files, () => Cleanup.run("logs"))
  Test.equal(after->Map.keys, ["logs/b.txt"])
}
```

### Profiling

`hex prof` builds a program, runs it with the arguments after `--`, and samples it while it runs (D125):

- **Time:** 1000 samples a second (`HEX_PROF_HZ`) of every thread that is running a task, so time spent waiting is not counted. The summary lists the Hex functions with the most samples: `self` in the function itself, `total` in it or in what it called; runtime frames count toward the Hex function that called them.
- **Heap allocations:** one sample on average every 512 KiB allocated, as in Go, listed by place with estimated bytes and counts.
- **Copies:** every copy-on-write copy of an `array` or `bytes`, listed by place with the bytes copied.

The profile is written to `hex.pprof` (or `-o <file>`) in pprof's `profile.proto` format, readable by `go tool pprof` and speedscope. `--release` profiles an LLVM build, where functions inlined into their callers count toward the caller.

```
hex prof app.hex -- --port 8080   # profile until the program ends
hex prof --release -o cpu.pprof   # a package's optimized build
```

## 8. Official packages

Drivers and fast-moving protocols live outside `std`. The Hex team maintains them, versions them independently, and they install with `hex add`.

| Package | Purpose |
| --- | --- |
| `hex/postgres` | PostgreSQL driver for `Sql` |
| `hex/sqlite` | SQLite driver for `Sql`, with SQLite bundled |
| `hex/mysql` | MySQL and MariaDB driver for `Sql` |
| `hex/redis` | Redis client |
| `hex/grpc` | gRPC client and server with Protobuf code generation |
| `hex/websocket` | WebSocket client and server built on `Http` |
| `hex/http3` | HTTP/3 over QUIC |
| `hex/yaml` | YAML parse and print |

## 9. Open questions

- Should `Json` move into `core`, since parsing and printing are pure?
- Are WebSockets common enough in backend work to belong in `std`?
- Which log format is the default: text in development and JSON in production, or one format everywhere?
- When does `Date` get named time zones beyond local time and UTC, and where does the zone database come from?
