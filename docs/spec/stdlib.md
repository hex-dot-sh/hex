# Hex Standard Library v0.1

Oct 26, 2026 · @Damaera

Hex ships one standard library large enough to build and test a production backend service with no dependencies. Module names follow ReScript Core, and every io function returns a typed `result`.

## 1. Principles

Six rules shape every module, and a new API that breaks one needs a written reason.

1. **Errors in every signature.** io functions return a `result` with a typed error per module (`fsError`, `httpError`), so callers see what can go wrong.
2. **Fakes ship with the real thing.** Every io module provides test overrides that replace it in tests (section 7).
3. **Resources close themselves.** Files, sockets and connections close when their last reference drops; there is no `defer` or `close()` to forget.
4. **One calling style.** There are no callback, promise or sync variants: calls suspend the task, and concurrency is `Task` (Language reference, section 12).
5. **Data first, familiar names.** The main value is always the first argument, so `->` reads left to right, and names follow ReScript Core: `Array.map`, `String.split`, `Option.getOr`.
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
| `Int`, `Float`, `I32`, `U8`, ... | Parsing, formatting, checked and wrapping arithmetic, conversions |
| `Char` | Unicode categories, case mapping |
| `String` | Split, trim, search, replace, `chars`, `slice`, UTF-8 validation; joining is `Array.join` |
| `Bytes` | Immutable byte buffers; `Bytes.Builder` builds them through `let mut` |
| `Math` | `sqrt`, `pow`, trigonometry, `min`, `max`, `clamp` |
| `Option`, `Result` | `map`, `flatMap`, `getOr`, `okOr`, `mapError`, `all` |
| `Array` | `map`, `filter`, `reduce`, `sort`, `find`, `zip`, `chunk`, `join` and more |
| `List` | Persistent linked list for the rare code that shares tails; a plain module with no special syntax |
| `Map`, `Set` | Persistent sorted collections; keys use the built-in `Ord` |
| `HashMap`, `HashSet` | Hash tables, changed in place through `let mut` |
| `Iter` | Lazy iterators over collections, ranges and channels, fused into plain loops at compile time |
| Standard traits | `Eq`, `Ord`, `Hash`, `Show`, `Num`, `Iterable`, `From` (Language reference, section 8) |
| `Error` | Application errors: a message with a chain of causes, built with context and fail (see Errors below) |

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
| `Time`, `Duration` | Wall clock, monotonic `Instant`, `Duration`, time zones, formatting | `timeError` for zone loading |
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
```

## 5. Network modules

`Http` is meant to run production services directly, the way Go's `net/http` does, with no framework required.

| Module | Contents | Error type |
| --- | --- | --- |
| `Net` | TCP listeners and streams, UDP sockets, DNS lookup | `netError` |
| `Http` | Client with pooling and redirects; server with router, middleware, streaming bodies and form parsing (`Form`); HTTP/1.1 and HTTP/2 | `httpError` |
| `Tls` | TLS 1.2 and 1.3 for clients and servers, certificate loading | `tlsError` |
| `Url` | Parse and build URLs, query strings, percent-encoding; pure | `urlError` |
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
- **Client:** connections are pooled per host, and HTTP/2 streams are reused.
- HTTP/3 and WebSockets start as official packages (section 8).

### HTML pages

Server-rendered pages are built from plain functions, in the style of Elm: every element is `name(attributes, children)`, and a component is just a function that returns `Html.t`. There is no template language and no JSX.

```rescript
open Html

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
    form([Htmx.post("/todos"), Htmx.target("#list"), Htmx.swap(BeforeEnd)], [
      input([name("title")]),
      button([], [text("Add")]),
    ]),
  ])

// In the router
->Http.get("/", _ => Ok(Http.html(todoPage(store->Store.all))))
->Http.post("/todos", req => {
    let title = req->Http.Request.form?->Form.get("title")->Option.okOr(BadRequest)?
    Ok(Http.html(todoItem(store->Store.add(title))))   // a fragment for htmx to insert
  })
```

- **Safe by default:** `text` always escapes; `Html.raw` inserts trusted HTML unchanged.
- **Typed attributes:** `Attr` covers standard attributes (`type_`, because `type` is a keyword), `Attr.custom(name, value)` covers the rest, and `Htmx` gives typed helpers such as `swap(BeforeEnd)`.
- **Fast rendering:** `Http.html` writes straight into the response and can stream, so the browser starts drawing before the page is finished; there is no virtual DOM on the server.
- **Testable:** `Html.t` implements `Eq`, so tests compare rendered values directly with `Test.equal`.
- **Tooling:** `hex html-to-hex` turns a pasted HTML snippet into Hex code, and `hex dev` reloads the browser after each change.

| Level | How it works | Ships |
| --- | --- | --- |
| HTML over the wire | The server returns HTML fragments, and htmx or Alpine swaps them in | v0.1 |
| Live views | `Http.live` keeps each visitor's state on the server and pushes HTML changes over a WebSocket, with `init`, `update` and `view` as in Elm | After v0.1 |
| Islands | Highly interactive widgets are written in ReScript or TypeScript, and receive props as JSON through `@deriving(json)` | Any time |

```rescript
// Live view sketch (after v0.1)
type model = {count: int}
type msg = Increment | Decrement

let init = () => {count: 0}

let update = (model: model, msg: msg) =>
  switch msg {
  | Increment => {count: model.count + 1}
  | Decrement => {count: model.count - 1}
  }

let view = (model: model) =>
  div([], [
    button([Live.onClick(Decrement)], [text("-")]),
    text(`${model.count}`),
    button([Live.onClick(Increment)], [text("+")]),
  ])

->Http.live("/counter", {init, update, view})
```

## 6. Data, security and tooling

The remaining `std` modules handle formats, cryptography and the pieces every service and CLI needs.

| Module | Contents |
| --- | --- |
| `Json` | Parse and print, a `Json.t` value type, typed conversion via `@deriving(json)` |
| `Toml` | Parse and print; also reads `hex.toml` |
| `Encoding` | Base64, base64url, hex, UTF-16 |
| `Regex` | Linear-time regular expressions with RE2 semantics, no backtracking |
| `Compress` | gzip and deflate streams |
| `Crypto` | SHA-256 and SHA-512, HMAC, secure random, AES-GCM, Ed25519, constant-time compare |
| `Flag` | Command-line parsing into a record via `@deriving(flags)` |
| `Test`, `Bench` | Assertions with diffs, subtests, benchmarks, fuzzing and checked examples (section 7) |
| `Sql` | One interface for all drivers: connection pools, prepared statements, transactions, row decoding via `@deriving(sql)` |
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
  let users: array<user> = db->Sql.query("select id, name from users", [])?
  Console.log(`${users->Array.length} users, port ${opts.port}`)
  Ok()
}
```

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
- **Fuzz corpus:** failing inputs are saved under `testdata/fuzz/` and rerun as ordinary tests.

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
hex test -fuzz fuzzSplitJoin  # fuzz until stopped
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
  let files = Map.fromArray([("logs/a.gz", ""), ("logs/b.txt", "")])
  let (_, after) = Fs.withMemory(files, () => Cleanup.run("logs"))
  Test.equal(after->Map.keys, ["logs/b.txt"])
}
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
- Should `Http.live` ship in v0.1, or wait until HTML over the wire is proven?
- Are WebSockets common enough in backend work to belong in `std`?
- Which log format is the default: text in development and JSON in production, or one format everywhere?
