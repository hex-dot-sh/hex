# Hex Standard Library v0.1

Hex ships one standard library large enough to build and test a production backend service with no dependencies. Names and behaviour follow JavaScript, so code reads familiar to anyone coming from JS, and every io function returns a typed `result`.

## 1. Principles

Six rules shape every module, and a new API that breaks one needs a written reason.

1. **Errors in every signature.** io functions return a `result` with a typed error per module (`Fs.fsError`, `Http.httpError`), so callers see what can go wrong.
2. **Fakes ship with the real thing.** Every io module provides test overrides that replace it in tests (section 7).
3. **Resources close themselves.** Files, sockets and connections close when their last reference drops; there is no `defer` or `close()` to forget.
4. **One calling style.** There are no callback, promise or sync variants: calls suspend the task, and concurrency is `Task` (Language reference, section 12).
5. **Data first, JavaScript names.** The main value is always the first argument, so `->` reads left to right, and names and behaviour follow JavaScript: `xs.at(-1)` becomes `xs->Array.at(-1)`, `Math.floor(x)` stays `Math.floor(x)`. Where JavaScript returns `undefined`, `null` or `-1`, Hex returns `option`; where it throws, `result` (D92).
6. **Stable within a major version.** As with Go's compatibility promise, the standard library never breaks existing code; new APIs start marked `@experimental`.

## 2. Layers

Everything in this document ships with the compiler. There are no official packages on a schedule of their own (D136).

| Layer | Path | Contents | In code |
| --- | --- | --- | --- |
| Core | none | Primitives, data structures, and the modules the language itself uses: `Error`, `Console`, `Json`, `Task`, `Shared`, `SharedMap`, `Channel` | Always in scope |
| Built-in modules | `hex/<name>` | System, network, formats, security, databases, tooling | Used by name, with nothing to write |
| Third-party packages | named in `hex.toml` | Whatever a registry, a git repository or a folder holds | Used by the name `hex.toml` gives them |

- **No imports.** Hex has no `import` (D138). A module is found by its name: in the package itself first, then among the dependencies in `hex.toml`, then among the built-in modules, and last among the core modules (Language reference, section 9). `Http.serve` and `Fs.readText` work in a file with nothing written above them.
- **Paths** name a built-in module in documentation and in `hex.toml`: `Http` is `hex/http`. When a package of your own takes a built-in module's name, `[modules]` in `hex.toml` gives the built-in one another name (Language reference, section 13).
- **The `hex/` scope is closed.** A registry holds no package under `hex/`, and listing one under `[dependencies]` is an error that says the module is built in.
- **Only what a program uses is linked.** A program that never names `Sqlite` carries no SQLite.

Core modules other than `Console`, `Task`, `Shared`, `SharedMap` and `Channel` need no operating system, which leaves room for the embedded mode deferred from v1.

## 3. Core modules

Core holds the modules every file sees. `Json`, `Console`, `Task`, `Shared`, `SharedMap` and `Channel` are core too, and are described in sections 4 and 6.

| Module | Contents |
| --- | --- |
| `Int`, `Float`, `I32`, `U8`, ... | Like JS `Number`: `parse`, `toString`, `toFixed`, `isNaN`, `isFinite`; plus checked arithmetic (`checkedAdd`, `checkedPow`, `checkedAbs`, `checkedShiftLeft`, `checkedShiftRight`), bit operations and conversions |
| `Math` | Like JS `Math`: `floor`, `ceil`, `round`, `trunc`, `abs`, `sqrt`, `pow`, `log`, trigonometry, `min`, `max`, `pi`; plus `clamp` |
| `Char` | Code points, Unicode categories, case mapping |
| `String` | Like JS `String`: `split`, `trim` (JS's white space: with U+FEFF, without U+0085; `Char.isWhitespace` is Unicode's White_Space), `includes`, `indexOf`, `replaceAll`, `padStart`, `toUpperCase`, `slice` (`option`, `None` inside a character; `unsafeSlice` panics); plus `chars`. Joining is `Array.join`; UTF-8 validation is `Bytes.toString` |
| `Bytes` | Like Node `Buffer`: immutable byte buffers with `slice` (shared, no copy), `at`, `concat`, `indexOf`, `readUInt32BE` and the other binary reads; `alloc`, `push`, `append` and `writeUInt32BE` change a `let mut` buffer in place; base64, base64url and hex with the JS names `toBase64`, `fromBase64`, `toHex`, `fromHex`; UTF-8, UTF-16 and Latin-1 through `fromString` and `toString` (D94) |
| `Option`, `Result` | `map`, `flatMap`, `getOr`, `okOr`, `mapError`, `all`, `isSome`, `isOk` |
| `Array` | Like JS `Array`: `map`, `filter`, `reduce`, `find`, `findLast`, `includes`, `at`, `slice`, `toSorted`, `join`, `with` (`option` outside the array; `unsafeWith` panics); `push`, `pop`, `sort` change a `let mut` array in place; plus `zip`, `chunk` |
| `Map`, `Set` | Like JS `Map` and `Set`: hash tables in insertion order, changed in place through `let mut`; keys use the built-in `Hash` and `Eq`. Two maps or two sets with the same contents are `==` and hash the same, whatever order they were filled in and whatever was deleted on the way; only Show keeps the insertion order. Plus `Map.update(m, key, default, f)`, which JS lacks: one lookup, and `f` gets the value with no other holder, so `(mut xs) => { xs->Array.push(x); xs }` groups in linear time (D319) |
| `Iter` | Lazy iterators, fused into plain loops in a release build. Sources: `fromArray`, `fromMap`, `fromSet`, `range`, `fromChannel`; stages: `map`, `filter`, `take`, `skip`, `takeWhile`, `flatMap`, `zip` (with an array), `enumerate`; ends, which run the iterator: `forEach`, `reduce`, `find`, `some`, `every`, `toArray`, and `for x in` (D157) |
| Standard traits | `Eq`, `Ord`, `Hash`, `Show`, `Num`, `Iterable`, `From` (Language reference, section 8) |
| `Fields`, `Constructors` | The intrinsics of a derive written in Hex: reading and building a value field by field and constructor by constructor (Language reference, section 8) |
| `Type` | `Type.t<'a>`, a witness of a type that holds nothing when the program runs, given to a derive as `f.type`, and `Type.make()`, its type from an annotation (Language reference, section 8; D335) |
| `Values` | Every small value of a type: `let xs: array<action> = Values.all(~ints=[1, 2], ~strings=["s1"])`, constructors in the order they are declared and, within one, the first field changing slowest; an optional field is left out first. `@deriving(Values)` on the type and on every type inside it, which is a compile error otherwise; `bool`, `int`, `string` and `option` have it. Every `int` takes each of `~ints` and every `string` each of `~strings`, wherever it is in the type; one met with its list empty panics, so no constructor is dropped silently. The trait `Values.Values` has `count` and `nth` over a `Type.t` and a `Values.domain` (D267 (ah), (ai)). `Formal.values` is the same for the world of a model (section 7) |
| `Symmetry` | Interchangeable ids: `Symmetry.canonical(state, groups)` renames the ids of each group so that every renaming of them gives one form, the key of `Formal.verify`'s `~symmetry` (section 7). A group is `Symmetry.ids(values)`, the ids by value, of a type of their own: `Symmetry.ids([Mb1, Mb2, Mb3])`, `Symmetry.ids([Order(1), Order(2)])`; an empty list, a value given twice and a value of a built-in type (`1`, `Some(Mb1)`) panic with what to change, and a group of values of two types is a type error. `Symmetry.key(groups)` returns `state => Symmetry.canonical(state, groups)` after checking the groups once against the state's type: a value in two groups, a group whose type the state cannot hold, and a state that holds two types of the group's name (types are told apart by name, as `self.name` gives it: `t`, not `Order.t`) panic with what to change; two types of one name with the same constructors and fields cannot be told apart, which is a limit. `@deriving(Symmetry)` on the state's type and on every type inside it, which is a compile error otherwise; `int`, `float`, `bool`, `string`, `unit`, `option`, `result`, `array`, pairs, tuples of three, `Set.t` and `Map.t` have it, and nothing else (no tuples of four, `char`, fixed-width numbers, `Date`, functions, `Shared`). The ids are found by value, so the production types carry only the derive, and which ids are interchangeable is said where the model is checked. The ids of each group are put in order by where they sit in the state, and ids that sit alike are tried in every order, the smallest form kept; the state itself, sharing its memory, when that renames nothing. The trait `Symmetry.Rename` has `toTree`, `fromTree` and `types`, over the opaque `Symmetry.tree` and `Symmetry.walk` (D267 (am)) |
| `Doc` | The doc comments of constructors, while the program runs: `Doc.of(value)` gives `Some` of the doc comment written above the constructor `value` was built with, without its markers, as a hover shows it, or `None` when it has none or it is empty. Only the outermost constructor counts: `Doc.of(Wrap(Cart))` is the doc of `Wrap`. `@deriving(Doc)` on the variant, which is a compile error otherwise, as is `Doc.of` on a record; the types inside it need nothing, and no built-in type has it. The trait `Doc.Documented` has `doc`, written with `c.doc` (Language reference, section 8; D267 (j), (aq)) |
| `Error` | Application errors: a message with a chain of causes, built with context and fail (see Errors below) |

### JavaScript names

Primitive modules use the JavaScript name and behaviour for everything JavaScript has, and differ only where the type system asks for it.

| JavaScript | Hex | Why |
| --- | --- | --- |
| `xs.find(f)` gives `undefined` | `xs->Array.find(f)` gives `option` | No null |
| `s.indexOf(t)` gives `-1` | `s->String.indexOf(t)` gives `option<int>` | No sentinel values |
| `new Date("x")` gives `Invalid Date` | `Date.fromString("x")` gives `None` | No invalid values |
| `Number` | `Int`, `Float`, `I32`, `U8`, ... | Fixed-size number types (Language reference, section 2) |
| `xs.map((x, i) => ...)` | `xs->Array.mapWithIndex((x, i) => ...)` | Functions are called with every argument |
| `xs.sort()` sorts as text | `xs->Array.sort(compare)`; the comparator is required | Sorting numbers as text is never wanted |
| `s.length` counts UTF-16 units | `String.length` counts bytes (D13) | Strings are UTF-8 |
| `Math.random()` | Secure random in `Crypto` (section 6) | Core has no source of randomness; tests seed `Crypto` with `Crypto.withSeed` |
| Object as a dictionary | `Map` | Records have fixed fields |

- **In place or new.** As in JavaScript, `push`, `pop`, `shift`, `unshift`, `sort`, `reverse` and `fill` change the array, and `Date` setters change the date, while `toSorted`, `toReversed` and `with` return a new array (`with` is `None` when the index is outside; `unsafeWith` panics). The changing forms need a `let mut` variable; on a plain `let` the compiler suggests `let mut` or the `to...` form.
- **Indexes** work as in JavaScript: `at` and `slice` count negative indexes from the end, and `slice` clamps a range that runs past either end. `a[i]` and `Array.get` return `option` (`None` outside the array, and a negative index is outside it); `Array.unsafeGet` panics there, and so does `a[i] = v`. `Bytes.get` is the same for one byte, and `Bytes.unsafeGet` panics outside. `String.slice` returns `option`, `None` when a bound falls inside a character; `String.unsafeSlice` panics there.
- **Names are lowercase,** because values must be (Language reference, section 1): `Math.pi`, `Int.maxValue`.
- **Tuples** stand where JavaScript uses two-element arrays: `Map.entries`, `Array.entries` and `Array.zip` give `(a, b)` pairs, destructured with `let (k, v) = pair` or `for (k, v) in ...`.

### Errors

Libraries report failures with their own variants, like `Fs.fsError`, so callers can `switch` on each case. Applications usually only need to report what went wrong, and use `Error.t`: a message plus a chain of causes. Any error converts into `Error.t` through `try`, because every type implements `Show`.

```rescript
let loadConfig = (path: string): result<config, Error.t> => {
  let text = try Fs.readText(path)->Error.context(`reading ${path}`)
  let config = try Config.parse(text)->Error.context("parsing config")
  if config.port <= 0 { try Error.fail(`port ${config.port} must be positive`) }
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
| `Error.fail(msg)` | Shorthand for `Error(Error.make(msg))`, usually after `try` |
| `Error.context(r, msg)` | If `r` failed, wraps its error with a description of what was being done |
| `Error.contextWith(r, f)` | Same, but builds the text only on failure |
| `Error.message(e)` | The outermost description |
| `Error.causes(e)` | The chain of causes, outermost first |

- **Handle specific cases first.** Once an error is an `Error.t`, only its text remains, so `switch` on the typed error before converting it.
- **In HTTP handlers,** an `Error.t` is logged with its full chain by default, and the client gets a plain 500, so internal details never leak.
- **Prior art:** `Error.t` plays the role of Rust's `anyhow` and Go's `%w` wrapping; typed variants with `@deriving(From)` cover what Rust's `thiserror` does.

## 4. System modules

The system modules cover what Go's `os`, `path`, `os/exec` and `time` packages and Node's `fs`, `path` and `child_process` do.

| Module | Path | Contents | Error type |
| --- | --- | --- | --- |
| `Fs` | `hex/fs` | Read and write files as text or `Bytes`, directories (`mkdir`, `readDir`, `copy`, `remove`), metadata, temp files, watching; `Fs.openFile` gives a `File` handle (`hex/file`). `remove(~recursive=true)` and `copy` keep only a few folders open, however deep the tree is; `remove` fails when a folder is moved away while it is being emptied, and never leaves the tree | `Fs.fsError` |
| `Path` | `hex/path` | Like Node `path`, with POSIX rules: `join`, `resolve`, `dirname`, `basename`, `extname`, `normalize`, `relative`, `isAbsolute`, `parse`, `sep`; pure, except that `resolve` and `relative` start from `Env.cwd` (D155) | Nothing |
| `Env` | `hex/env` | Environment variables, working directory; `Env.all`, and `Env.load` for a typed configuration (below) | Nothing; lookups return `option`; `Env.load` returns a `result` |
| `Process` | `hex/process` | `Process.run(cmd, args)`, and `Process.spawn` with pipes; exit codes and signals; options as Node's `child_process.spawn` (`~cwd`, `~env`, `~stdin`); never through a shell | `Process.processError` |
| `Time`, `Duration` | `hex/time`, `hex/duration` | Wall clock and monotonic clock for measuring, `Duration`, formatting | Nothing |
| `Date` | `hex/date` | Calendar dates like JS `Date`: `Date.make()`, `getFullYear`, `getMonth`, `setDate`, `toISOString`; local time, UTC and named time zones | Nothing; `Date.fromString` returns `option` |
| `Console` | core | stdout, stderr, reading stdin lines | Nothing |
| `Log` | `hex/log` | Structured logging: levels, fields, text output, and JSON output (not built yet) | Nothing |

- **When `Console.log` is written:** to a terminal, at the end of every line. To a pipe or a file, in larger pieces, but no later than 100 ms after it was printed (D380), so the log of a server shows as it runs. It is always written before the program ends by itself, also with an error or a panic, and before anything goes to standard error. A signal that ends the program at once, as `SIGKILL` always does and `SIGTERM` does when no server runs, may lose the last 100 ms, and so does `exit` called by a native crate while another task prints and nobody has read the output for two seconds. `Console.error` is written at once. While nobody reads the output, a task that prints waits with its thread, as Node's program does: when as many wait as the program has workers, the others stand still too (D481). Once whoever read the output has gone, as in `prog | head`, the next line that is written ends the program, by `SIGPIPE` as it ends others, also one that uses sockets or native crates. A program with a server (`Http.serve`, `Net.serve`, `Net.listen`, `Dgram.bind`) goes on without its log, also once the server has stopped, and so does every program whose parent ignores that signal, as systemd does (D488).
- **How a program is started (D477):** an argument of `main` that is not UTF-8, as the name of an old file may be, is read with U+FFFD. Without a standard input, output or error (`app >&-`), the program has `/dev/null` in its place.

```rescript
let config = try Fs.readText("config.toml")
try Fs.writeText("report.txt", report)

for entry in try Fs.readDir("logs") {
  if entry.name->String.endsWith(".gz") { try Fs.remove(entry.path) }
}

let log = try Fs.openFile("app.log", ~mode=Fs.Append)
try log->File.write("started\n")        // closed when log is dropped

let commit = (try Process.run("git", ["rev-parse", "HEAD"])).stdout
let home = Env.get("HOME")->Option.getOr("/tmp")
let started = Time.now()
Log.info(`ready at ${commit} in ${Time.since(started)}`)

let mut due = Date.make()
due->Date.setDate(Date.getDate(due) + 30)   // rolls into the next month, as in JS
Log.info(`invoice due ${due->Date.toISOString}`)
```

- **`Fs.openFile`**, not `open`: `open` is a keyword (D25). The mode is `Read` (the default), `Write`, `Append` or `ReadWrite`, as Node's `'r'`, `'w'`, `'a'` and `'r+'`. A `File` has `read` (up to `n` bytes), `write` and `writeBytes`, `seek` (from `Start`, `Current` or `End`, as Go's `Seek`) and `sync`, and closes when its last reference drops; tasks may share one, and their writes never mix (D161). Inside `Fs.withMemory` it opens a memory file, which follows the rules of the disk: a path inside a file and a folder opened as a file are errors, and a read past the end gives nothing and leaves the position where it was. Only the folder of a new file need not be there. A file in memory holds 1 GiB at most; a write past that is an `Error` (`File too large`).
- **`Process.run`** writes `~stdin` to the program, reads its stdout and stderr together, and returns its `output` (`stdout`, `stderr`, and `status` or `signal`, as Node's `spawnSync`); an exit code other than 0, or a signal, is `Failed(output)`, so `try` stops there. A signal is named as on every system (`"SIGKILL"`). `Process.spawn` gives a running process with `write` and `end` for its stdin, `read` and `readStderr`, `kill` and `wait`; it is always waited for, also when it is dropped (D163), and is not killed then. When its task is cancelled, `Process.run` kills the program with `SIGKILL`, and `Process.wait` lets it run on, for another `wait` that gives all of its output (D438).
- **Named time zones** (D107, D170): `Date.toLocaleString(~timeZone="Asia/Jakarta")` and the getters that take a zone (`Date.getHours(d, ~timeZone=z)`, with `z` from `Date.zone("Asia/Jakarta")`) read the system's zone database, `TZDIR` or `/usr/share/zoneinfo`. Names are read as `Intl` reads them: IANA names in any case, `UTC`, and offsets such as `+07:00`. `[build] tzdata = true` in `hex.toml` puts a copy of the database in the binary, used where the system has none, such as a `scratch` container. Without that line the binary does not grow, and a named zone on a machine with no database is an `Error` (`Date.NoDatabase`) that suggests it.
- **`Path` and `Process`** follow POSIX and Unix for now. In a program for Windows (D398) `Path` keeps the rules of POSIX, and `Process` starts no programs: it gives an `Error`.

**Configuration from the environment (D156, D339).** `Env.all()` is a `Map.t<string, string>` of every variable, sorted by name, a name or value that is not UTF-8 read with U+FFFD as `Env.get` reads it. `Env.load()` reads them into a record with `@deriving(Json, Validate)`, whose type comes from an annotation, and checks it (section 6, Validation):

```rescript
@deriving(Json, Validate)
type config = {
  @min(1) @max(65535) port: int,
  @url databaseUrl: string,
  debug?: bool,
}

pub let main = _ => {
  let config: config = try Env.load()   // PORT, DATABASE_URL and DEBUG
  Server.run(config)
}
```

- **Names:** a field is read from the variable of its name in upper snake case: `databaseUrl`, `databaseURL` and `database_url` from `DATABASE_URL`, `http2Port` from `HTTP2_PORT`, `type_` from `TYPE`. With `@Json.key`, or `@Json.case` on the type, it is the key that names the variable: `@Json.key("appPort") port` is read from `APP_PORT`. Only names in upper snake case are read, so a variable called `database_url` is not. A variable that is empty (`PORT=`) is taken as not set.
- **Text, strictly:** an integer is plain decimal (`"8080"`, `"-1"`; not `"08080"`, `"1e3"` or `"8080 "`), and one outside its type's range is refused, not cut or turned into a float (`"300"` for a `u8`); a float is a JSON number, and NaN, infinity and a number too large for a float are refused, while `"-0"` is valid; a `bool` is `"true"` or `"false"`; a `string` is taken as it is. A number with `@Json.string` is read as one without. A missing optional field is `None`, a missing required one an error. An array, a nested record or a variant cannot be read from a variable, and is an error that says so. The `Json.Codec` of the built-in types reads these texts (Language reference, section 8), so the type's own `@deriving(Json)` reads the variables as it reads JSON.
- **Errors:** `Env.load()` gives `result<'a, Env.loadError>`. Reading stops at the first variable that is missing or malformed, `Unreadable({variable, message})`; once all are read, every rule of `Validate` that fails is reported, `Invalid(errors)`, each `Validate.error` with its variable's name as its `path`. Its Show is one line, as `environment: PORT: must be at least 1; DATABASE_URL: must be an http or https URL`, so with `try` in `main` the program prints it and stops with a status other than 0 before it serves anything; a `panic` stays for bugs.
- **Tests:** `Env.load` reads `Env.all`, so `Env.withVars` (section 7) sets what it sees.

## 5. Network modules

`Http` is meant to run production services directly, the way Go's `net/http` does, with no framework required.

| Module | Path | Contents | Error type |
| --- | --- | --- | --- |
| `Net` | `hex/net` | Like Node `net`: TCP servers (`Net.listen`, `Net.serve`) and sockets (`Net.connect`, `read`, `write`, `end`) | `Net.netError` |
| `Dns` | `hex/dns` | Like Node `dns`: `Dns.lookup` through the system resolver; `Dns.resolve4`, `resolve6`, `resolveMx`, `resolveTxt` and `reverse` ask the name servers of `Dns.getServers()`, or those of `~servers`, over UDP and TCP, with Node's error codes (D470) | `Net.netError` |
| `Dgram` | `hex/dgram` | Like Node `dgram`: UDP sockets with `bind`, `send` and `receive` | `Net.netError` |
| `Http` | `hex/http` | Client shaped like WHATWG `fetch` (`Http.fetch`, `Http.Response`, `Http.Headers`) with pooling (at most 256 idle connections per host, as Node's agent; a request with `connection: close` sends it and gets a connection of its own, as in Node) and redirects; server with router, typed routes, route contracts with a typed client, middleware, cookies (`Http.Cookie`), streaming bodies and server-sent events, WebSockets (`Http.WebSocket`), static files and form parsing (`Form`, `hex/form`); HTTP/1.1 and HTTP/2 | `Http.httpError` |
| `Tls` | `hex/tls` | Like Node `tls`: TLS 1.2 and 1.3 for clients (`Tls.connect`) and servers (`Tls.createSecureContext`, `Tls.serve`), certificate loading; TLS 1.3 prefers the post-quantum key exchange X25519MLKEM768, and uses a classical curve with a peer that lacks it (D465); `Tls.accept(~socket, ~context)` turns a connection a server already talks on into TLS, for STARTTLS, and `Tls.Socket.getProtocol` and `getCipher` say what was agreed (D470) | `Tls.tlsError` |
| `Url` | `hex/url` | Like WHATWG `URL` and `URLSearchParams`: `Url.parse`, getters and in-place setters, `Url.SearchParams`, `encodeURIComponent`; pure. Bytes in a query that are not UTF-8 are read as U+FFFD. `setHost` and `setHostname` leave the URL as it is when it cannot have that host | `Url.urlError` |
| `Mime` | `hex/mime` | Content types by file name: `Mime.fromPath(path)` gives `option<string>` by the last extension (`text/html`, no parameters; `None` when the small built-in table, about 40 web, image, font, archive, audio and video types, lacks it), `Mime.extension(mime)` the first extension without its dot; pure (D224) | Nothing |
| `Html` | `hex/html` | Elements as plain functions, text (escaped) and raw; renders straight into a response | Nothing |
| `Attr` | `hex/attr` | HTML attributes | Nothing |

```rescript
let app =
  Http.router(~onError=AppError.toResponse)
  ->Http.use(Http.Middleware.logger)
  ->Http.get("/health", _ => Ok(Http.text("ok")))
  ->Http.get("/users/:id", req => {
      let id = try req->Http.param("id")->Int.parse->Option.okOr(BadRequest)
      Ok(Http.json(try Db.findUser(id)))
    })

pub let main = _ => {
  let tls = try Tls.fromFiles("cert.pem", "key.pem")
  Http.serve(app, ~port=8443, ~tls)
}

// Client
let res = try Http.fetch("https://hex.sh/api/version", ~timeout=Duration.seconds(5))
let version: Version.t = try (try res->Http.Response.json)->Json.fromJson
```

- **Handler errors:** a handler returns `result<response, 'e>`; `Error` values go to the router's `~onError` function, which turns them into responses, and unmapped errors are logged and become a 500.
- **Server:** each HTTP/1.1 connection runs on one task, which takes its requests in turn, and each HTTP/2 request on a task of its own, with header and body timeouts and graceful shutdown on SIGTERM: a request that has reached the server by then is answered, also on a connection that waited for its next one or was not accepted yet, and `Http.serve` returns after that, or 10 s after the signal: what still runs then, as a stream without an end, is cut. It returns an `Error` instead, once the requests that run are answered, when the system takes its listening socket away, as macOS does when it is short of network memory (D486); so do `Net.serve` and `Net.Server.accept`. An HTTP/2 connection is told to end (`GOAWAY`) once nothing was asked for 60 s after its last answer, and closes when what is still on its way has arrived: a slow client reads the rest, and a request that crossed the goodbye is answered (D455). A client that takes nothing of an answer for a minute is given up. At its limit of connections the server closes one that waits for its next request, to give its place to a client that has none; requests that a client had sent already are answered first, for 5 s at most (D466). A server runs inside the scope of its task, as `Net.serve` and `Tls.serve` do: when that is cancelled, by a `Task.timeout` or a panic beside it, the server stops, and the handlers that run are cancelled with it (D431). A client that sends without a pause holds up neither other connections nor the end of the server: reading gives way to other tasks as Hex code does, and its deadlines hold all the same (D436).
- **Connection limit:** `Http.serve`, `Net.serve` and `Tls.serve` together keep at most the soft `RLIMIT_NOFILE` less a reserve (a tenth, 64 at least) of connections open (D120). At the limit a server stops accepting, so new connections wait in the kernel's backlog, and `Http.serve` makes room for them one at a time: it closes the connection that has waited longest for a request, HTTP/1.1 or HTTP/2, once that is half a second or more. If one answers before that, it closes instead, which the client is told: with `connection: close`, or with GOAWAY in HTTP/2, whose open streams end first. A request that arrives as its connection is to close is still answered. The TLS handshake and the head of a connection's first request must arrive within the header timeout (10 s); later requests may wait the idle timeout (60 s). An HTTP/2 connection is limited to 256 streams with handlers running, and the handler of a stream the client resets is cancelled. That handler counts as one of the 256 until it has ended. When the client of an HTTP/2 connection goes, its handlers run to their end, as in HTTP/1.1, and the connection keeps its place among the open ones until then (D436).
- **Client:** connections are pooled per host, and HTTP/2 streams are reused; one that no request asked for in 4 s is closed. Without `~timeout` a connection must be open within 300 s, an answer's head must come within 300 s after the request has gone out and neither body may pause longer than 300 s, as undici's `headersTimeout` and `bodyTimeout`, else `Error(Http.TimedOut)`; an answer that comes before the server has read the whole request is the answer, and the rest of the request is not sent (D480); a body larger than 64 MB, as sent or once opened, is `Error(Http.InvalidResponse(...))`, as are more than 5 encodings one in the other and more than 32 informational answers before the real one (D121, D432). `~timeout` can only make the time shorter.
- **Cookies (D197):** `Http.Cookie` reads a request's cookies and sets them on a response, as the `cookie` package of Node does.
  - `Http.Cookie.all(req)` is a map of the cookies (values decoded as `decodeURIComponent` does, the first of a name wins; only spaces and tabs around a name and a value are taken off) and `Http.Cookie.get(req, name)` an `option`.
  - `Http.Cookie.set(res, name, value, ~maxAge, ~path="/", ~domain, ~sameSite=Lax, ~secure=false, ~httpOnly=true)` returns the response with one more `set-cookie` header, `HttpOnly` and `SameSite=Lax` unless told otherwise; the value is written with `Url.encodeURIComponent`, `~maxAge` is a `Duration`, and `~sameSite` is `Lax`, `Strict` or `CrossSite` (`SameSite=None`, which needs `~secure=true`). `Http.Cookie.delete(res, name, ~path, ~domain, ~secure)` makes the browser drop it. Setting a name again with the same path and domain replaces the earlier header; another name adds one.
  - What a browser would drop is a panic: a name that is not a token, `CrossSite` or a `__Secure-` or `__Host-` name without `~secure=true` (and `__Host-` with a `~domain` or a path other than `/`), a negative `~maxAge`, a `;` or control character in `~path` or `~domain`.
  - A signed cookie (`Http.Cookie.setSigned(res, key, name, value, ...)` and `Http.Cookie.getSigned(req, key, name)`, an `option`) is written `exp.value.mac`: `exp` is the second the cookie ends (from `~maxAge`, empty without one), and `mac` is the HMAC-SHA-256 under the key of its name and the rest, in base64url, compared in constant time. `getSigned` gives `None` for a cookie that is missing, changed, signed by another key, moved to another name, or past `exp`, and says no more than that.
  - A key is `Http.Cookie.key(secret, ~previous=[...])`, a secret of 32 bytes at least (else `Error(WeakKey)`), or `Http.Cookie.keyFromEnv(~name="HEX_COOKIE_KEY")`, which reads the variable's text; `Error(MissingKey(name))` when it is not set, so a server stops at its start with `try` in `main`. A key is changed by writing the new secret first, then the old ones, separated by commas: the first signs, all of them check. `Http.Cookie.sign(key, ~context, text)` and `unsign` make and check `text.mac` for any other use (`context` is part of the HMAC, so a text signed for one use is refused in another).
- **Streaming and server-sent events (D199):** `Http.stream(ch, ~status, ~headers, ~feed)` answers with what the `Channel.receiver<bytes>` `ch` gives, each part sent as it comes, until the channel ends; the body is `Body.Stream`, never compressed, and to `HEAD` only the head goes out.
  - **Who sends:** `~feed` is a function the server runs on a task of its own while the answer is written, and that sends to the channel: a handler cannot start a task that outlives it. Once the answer has ended, because the channel ended, the client went away or the server shut down, the feed is cancelled at its next wait (`Channel.send`, `Channel.receive`, `Task.sleep`). Without `~feed` the sender is elsewhere, such as a publisher started in `main` around `Http.serve`, which forgets a subscriber once `Channel.trySend` gives `Error(Closed)`. A client that went away is noticed at the next part the server writes. To a client of HTTP/1.0, which has no chunks, the end of the connection is the end of the body, and a stream that was cut short breaks the connection (D490); when the whole program ends at once, by a second SIGTERM or a crash, such a client cannot tell.
  - **Events:** `Http.sse(ch, ~feed, ~keepAlive)` answers with the `Http.Sse.event`s of `ch` (`text/event-stream`, with `cache-control: no-cache` and `x-accel-buffering: no`). An event is `{event, data, id, retry}`, made with `Http.Sse.message(data, ~event, ~id, ~retry)` or `Http.Sse.html(page, ~event, ~id)`; data of several lines is sent as several `data:` lines, and a name or an id with a line break, an id with NUL and a negative `retry` panic. When no event came for `~keepAlive` (15 s unless given), a comment is sent, which keeps proxies from closing the connection and finds a client that went away. `Http.Sse.lastEventId(req)` is the `Last-Event-ID` a reconnecting client sends, so it goes on where it was.
  - **Parts:** `Http.multipart(ch, ~feed)` answers with `multipart/mixed`, one part for each answer `ch` gives: its headers and body, with a `content-length`, its status unsent. `Htmx.Response.retarget`, `reswap` and `trigger` work on a part as on an answer, `Http.Multipart.part(res, ~id)` sets `HX-Part-ID`, and `Http.Multipart.lastPartId(req)` reads the `HX-Last-Part-ID` htmx sends when it reconnects. The mark that ends the parts goes out only when `~feed` has not panicked (D494).
  - **Tests:** `Http.Response.parts(res, ~count)` reads the first parts of a stream as they were sent, keepalive comments too, `Http.Sse.events(res, ~count)` its events and `Http.Multipart.parts(res, ~count)` its parts as answers; each runs `~feed`, then goes away as a client does, so the feed is cancelled. A feed that panicked panics there with its message. `Http.Response.text` and `bytes` read a stream to its end.
- **WebSockets (D200):** `Http.WebSocket.upgrade(req, handler, ~origins, ~maxMessage)` in a route answers a handshake with `101 Switching Protocols` (HTTP/1.1; over HTTP/2 or HTTP/1.0 the answer is a 400), and the server then runs `handler` on the connection, on its task, for as long as it takes. A message is `Text(string)` or `Bytes(bytes)`.
  - **The connection:** `Http.WebSocket.receive(conn)` gives the next message, whole (fragments joined), or `None` once the connection has ended: the client closed it or went away, `close` was called, a message was too large, or the server is shutting down. `send(conn, message)` sends one, from any task, each whole; once the connection has ended it is dropped, as `Channel.send` drops one nobody receives. `close(conn, ~code=1000, ~reason)` closes, after a message that another task is still sending (D455), and waits a few seconds for the client's close; a code other than 1000 to 1003, 1007 to 1014 and 3000 to 4999, or a reason over 123 bytes, panics. A handler that returns closes with 1000; one that panics is logged and closes with 1011.
  - **Done for it:** the server reads frames while `handler` runs, whether it reads or not: pings are answered, the client's close is answered and the TCP connection closed, and messages wait in a queue of 16, after which reading stops and TCP holds the client back. After 30 s with no frame the server sends a ping; after 60 s the connection is taken as gone. A shutdown closes each WebSocket with 1001, after which htmx reconnects to the next process.
  - **Refused:** a request that is no handshake (not a `GET`, without `upgrade: websocket`, `connection: upgrade` or a key of 16 bytes) gets a 400, another version than 13 a 426 with `sec-websocket-version: 13`. A browser sends its page's `Origin`: one that is not the server's own (the host and port of `Host`) and not in `~origins` (exact, as `https://app.example.com`) gets a 403, so a page elsewhere cannot use a visitor's cookies here; a client with no `Origin` is no browser, and is let in. A message or frame over `~maxMessage` bytes (1 MB unless given) closes with 1009, text that is not UTF-8 with 1007, a frame the protocol forbids with 1002. `sec-websocket-accept` is SHA-1 and base64 of the key, computed by the runtime; `Crypto` has no SHA-1.
  - **Between connections:** each connection is a task, and a `Channel` carries what one says to the others: a handler puts its channel's sender where the others find it (a `Shared` list), passes on what comes from its channel with `send` on a task beside its `receive`, and takes its sender out when `receive` gives `None`, so that task's channel ends.
  - **Tests:** `Http.WebSocket.request(path, ~origin, ~headers)` is a handshake for `Http.test`, and `Http.WebSocket.talk(res, peer)` runs the WebSocket of its `101` answer with `peer` as the client, in memory, with the same `send`, `receive` and `close`; once `peer` returns, its connection closes, and `talk` gives what `peer` gave once the handler is done. A handler that panicked panics there with its message.
  - No `permessage-deflate`, no subprotocol (`Sec-WebSocket-Protocol` is ignored), and no WebSocket over HTTP/2 (RFC 8441) yet.
- **Forms and JSON (D205–D207):** `Http.Request.formData(req, ~maxBytes=10 MB, ~maxFiles=10)` gives the text fields of an urlencoded or `multipart/form-data` body and, from the latter, the files, and `Http.Request.jsonAs(req, ~maxBytes=1 MB)` reads a JSON body into a type with `@deriving(Json)`.
  - **Files:** a `Form.file` is `{name, filename, contentType, size, contents}`: the field's name, the file name without the folders some clients send (empty for a field left empty), the type the client gave (`application/octet-stream` when none) and the size. `Form.getFile`, `getAllFiles` and `files` find them, `Form.bytes`, `text` and `saveTo` read and keep them; `get`, `getAll`, `entries`, `keys` and `values` see only text fields, `has` both. `Form.makeFile` and `appendFile` build a form with files, and `Http.Request.post(target, ~form)` (also `patch` and `query`) sends it to `Http.test` as a browser does.
  - **Read as it arrives:** the server does not read a multipart body before the handler, so it may be larger than the server's 1 MB; `formData` reads it from the connection as it asks, once, and answers `Expect: 100-continue` then. A file of 64 KB or less is kept in memory, a larger one is written as it comes to a temporary file in `TMPDIR` (else `/tmp`), readable by its owner only, which the server removes once the answer is written: a handler keeps an upload with `Form.saveTo`. The files of a request that no server read, as one for `Http.test`, stay in memory. What the handler leaves unread is read and dropped, up to 1 MB, so the connection serves its next request; more, or a client still waiting for `100 Continue`, closes it. `Http.Request.bytes`, `text` and `json` read such a body whole up to 1 MB, and panic for a larger one, once `formData` has read it, or when it does not come whole: the client went away, it took too long, or the request has its answer already (D477). `formData` gives an error then.
  - **Errors:** a body of another content type is `UnsupportedMediaType` (a form is urlencoded or multipart; JSON is `application/json` or `application/...+json`), a larger body than `~maxBytes` (or text fields over 1 MB together) `BodyTooLarge`, more files `TooManyFiles`, a malformed form `InvalidForm` (also over 1000 parts, or a part's head over 16 KB), and JSON that does not read `JsonBody(Json.decodeError)`, whose path names the field that is wrong (`expected int at $.items[1].id, found string`). A router without `~onError` answers a body refused for its type with 415 and one too large with 413, logged at `WARN`; `Http.errorStatus(e)` gives the status of each error for an `~onError` that answers them itself.
  - **A form as a record (D154, D341):** `Http.Request.formAs(req, ~maxBytes=10 MB)` reads the text fields of a form into a type with `Json.Codec`, as `jsonAs` reads JSON, its type from an annotation, and gives `result<'a, httpError>`. The form is read as `formData` reads it, with its errors; a file field is not read this way. Each text is read by the rules of `Env.load` (section 4): a field sent empty is one not sent, and a checkbox for a `bool` is written `value="true"`. A name sent more than once gives its first text, as `Form.get`, and names the type lacks (`_csrf`) are left alone. A text that does not read, or a missing field, is `JsonBody` with the field's path (400). `formAs` does not check `Validate`: an app answers its errors with `Http.json(errors, ~status=422)`.
  - **Writing:** `Http.json(value)` takes a `Json.t` or a value of a type with `@deriving(Json)`: any `Json.Codec`, an array of them included (D323).
  - **JSON from htmx:** htmx 4 has no `json-enc` extension; a page that sends a form as JSON sets the body in `htmx:before:request`, after htmx has gathered the form, as the examples do.
- **Static files (D222–D224):** `Http.static(dir, ~prefix="/", ~cacheControl="no-cache")` serves the files of a folder for `GET` and `HEAD` under `~prefix`. It is tried before the routes, and a path with no file in it goes on to them as if it were not there, so `~prefix="/"` and a route `/:name` work together; several folders are tried in the order they were added, and a second one with the same prefix panics. Nothing is served that a router does not name: a `public/` folder is served because a line says so.
  - **Answers:** `Content-Type` from `Mime.fromPath` (`charset=utf-8` added for text, JSON and XML; `application/octet-stream` for an extension it lacks), `Content-Length`, `Accept-Ranges: bytes`, a strong `ETag` made of the size and time of change (`"b-1a226a43470"`), `Last-Modified` and `Cache-Control` (`""` sends none). `If-None-Match` (weak comparison, a list, `*`) or, without it, `If-Modified-Since` gives `304`. One `Range` (`a-b`, `a-`, `-n`) gives `206` with `Content-Range`, unless `If-Range` (a strong tag, or the date) names another file; a range that starts past the end gives `416` with `Content-Range: bytes */size`, and several ranges, another unit, or a malformed header the whole file with `200`. A file of up to 1 MB is read at once; a larger one, and every `HEAD`, goes out from the disk 64 KB at a time with its `Content-Length` known (a stream's `content-length` is sent as it is, in HTTP/1.1 and HTTP/2).
  - **Folders:** a path that ends in `/`, or names a folder, is the `index.html` in it, with no redirect; a folder without one, and no listing of files, is not found.
  - **Compressed beforehand:** `app.js.br` or `app.js.gz` beside `app.js`, as new as it, is sent as it is, with `Content-Encoding`, when `Accept-Encoding` takes it (brotli first on a tie, `q=0` refuses); its size, range and tag (`-br`, `-gz` added) are its own, and `Vary: Accept-Encoding` is on every answer for a file that has one. Other files are not compressed here; `Http.serve(app, ~compress=true)` does it for text of 1 KB or more, and never for a range (`206`) or a stream.
  - **Refused:** a segment that starts with a dot (`.git`, `..`, `.`, also as `%2e%2e`), is empty, or holds a `/`, `\`, NUL or bytes that are not UTF-8 (`%2f`, `%5c`, `%00`, `%ff`), and a file that, with its symlinks resolved, is outside `dir` (a link to a file or folder elsewhere, or one that loops). There is no 403 and no message: the request goes on to the routes, and a router answers 404, so nothing says what is there. A symlink that stays inside is served. A `dir` that is not there serves nothing. Under `Fs.withMemory` the files are those in memory, with a time of change of 0.
  - No copy of `htmx.js` is served (D191): put the file you use in the folder.
- **Middleware (D235–D238):** a middleware is a function `(request, request => response) => response`, added with `Http.use`; the first added runs outermost, around the files of `Http.static`, the routes and `Http.notFound` alike. `Http.Middleware` has `logger`, `recover`, `requestId`, `cors`, `csrf` and `rateLimit`, best added in the order `logger`, `requestId`, `recover`, `cors`, `rateLimit`, `csrf`, so that what each one answers (a 500, a preflight, a 429, a 403) passes through those added before it.
  - **`logger`** logs each request once answered (`msg=request method=GET path=/todos status=200 duration=1.24ms`), and **`recover`** turns a panic in what runs inside it into a plain 500 and the line `msg="request panicked"` with the panic. The server does that for any panic; with `recover` the middleware added before it still sees the 500 and adds its headers. **`requestId`** keeps the `x-request-id` a request came with (1 to 200 visible ASCII characters), or makes a UUID, and sends it back in `x-request-id`; `Http.Request.id(req)` reads it, and `logger` and `recover` log it as `id` when they run inside it; `logger` also logs it when `requestId` runs inside `logger`, as in the order above, reading it from the answer's `x-request-id`.
  - **`cors(~origins, ~methods, ~headers, ~exposeHeaders, ~credentials=false, ~maxAge)`** lets the pages of `~origins` (exact, as `https://app.example.com`, or `["*"]`) read this server's answers. It answers a preflight (`OPTIONS` with `Origin` and `Access-Control-Request-Method`) with 204 itself: the `~methods` (`GET`, `HEAD`, `POST`, `PUT`, `PATCH` and `DELETE` unless given), the `~headers` (those the browser asks for unless given), `~maxAge` and `~credentials`. Another answer to a page of `~origins` gets `access-control-allow-origin` (and `vary: Origin`). A page of another origin gets none of these headers, so its browser keeps the answer from it; `cors` refuses nothing. An empty `~origins`, and `["*"]` with `~credentials=true`, panic.
  - **`csrf(key, ~origins, ~cookie="csrf", ~field="_csrf", ~header="x-csrf-token", ~secure=false)`** guards `POST`, `PUT`, `PATCH` and `DELETE` with a signed double-submit cookie. A request without the cookie gets a random token in it (`Http.Cookie.setSigned`, `HttpOnly`, `SameSite=Lax`), and `Http.Request.csrfToken(req)` gives the handler the token for its form (`<input type="hidden" name="_csrf">`) or for htmx's `hx-headers`, masked anew at each call so that a compressed page does not give it away. A request of those methods whose `Origin` is neither this server's own (the host and port of `Host`) nor in `~origins`, or that sends no token matching the cookie in `~header` or in the field `~field` of an urlencoded body, gets a 403 and the log line `msg="csrf refused"` with the reason; its handler does not run. A multipart body is read once, by the handler (D206), so a form with files sends the token in the header. `GET`, `HEAD`, `OPTIONS` and `QUERY` only read, and are not checked. `csrfToken` panics in a router without `csrf`.
  - **`rateLimit(~limit, ~window, ~key)`** lets each key that `~key` gives for a request (`x-forwarded-for` behind a proxy, an API key) make `~limit` requests in each `~window`, counted in memory in windows that follow each other from when it was made. Answers carry `ratelimit-limit`, `ratelimit-remaining` and `ratelimit-reset` (seconds); past the limit the answer is 429 with `retry-after`, its handler does not run, and `msg="rate limited"` is logged once per key and window. At most 100,000 keys are counted in a window; a new key past that is refused as if over its limit. The server gives no client address yet, so `~key` has no default.
  - No middleware sets `Content-Security-Policy`.
- **Not found (D239):** `Http.notFound(r, handler)` answers a request that no file of `Http.static`, no route and no typed route takes (a path that another method takes is still a 405 with `allow`). It runs through the middleware as a route does, its `Error` goes to `~onError`, and its status is the one it gives, so a page is `Http.html(page, ~status=404)` and an old address may redirect. Without it the answer is a plain `not found`. A second `notFound` panics.
- **Compression:** `Http.serve(app, ~compress=true)` answers with brotli or gzip when the client takes it: text, JSON, JavaScript, XML, SVG and wasm, of 1 KB at least or a page, which is flushed part by part, with `vary: Accept-Encoding` (D160).
- **Static sites:** `Http.prerender(app, ~paths, ~outDir)` writes what the same router answers into a folder (D123). Each path is asked as `Http.test` asks: `/` is written to `index.html`, `/about` to `about/index.html`, and a path whose last name has an extension (`/feed.xml`) as it is. A page with a name that varies (`/posts/:slug`) is listed once for each value. An answer other than 200, a path that cannot be a file name, or two paths for one file is an `Error` that names the path (D164); `public/` is put in the folder with `Fs.copy`. `~notFound="404.html"` writes the answer of `Http.notFound` to that file, where a static host looks for the page of an address it does not have: it is asked as `GET /404.html` through the middleware with the routes and folders left out, so that `notFound` answers it, and an answer other than 404 is `NotFoundStatus` (D239).
- A WebSocket client and HTTP/3 come later (section 8).

### Typed routes

`Http.get("/users/:id", handler)` is enough for a few routes. When a route is also linked to or called by htmx, it is written once, as a constructor of a variant with `@deriving(Http.Route)` (Language reference, section 8; D109, D143):

```rescript
// routes.hex
@deriving(Http.Route)
type t =
  | @Http.Route.get("/") Home
  | @Http.Route.get("/users/:id") User({id: int})
  | @Http.Route.get("/search") Search({q?: string})
  | @Http.Route.post("/todos") AddTodo
  | @Http.Route.query("/people/search") FindPeople({name: string})
```

```rescript
// The server: one switch answers every route
let handle = (req: Http.request, route: Routes.t) =>
  switch route {
  | Home => Ok(Http.html(todoPage(store->Store.all)))
  | User({id}) => Ok(Http.html(userPage(try store->Store.find(id)->Option.okOr(NotFound))))
  | Search({q}) => Ok(Http.html(results(store->Store.search(q))))
  | AddTodo => {
      let title = try (try req->Http.Request.formData)->Form.get("title")->Option.okOr(BadRequest)
      Ok(Http.html(todoItem(store->Store.add(title))))   // a fragment for htmx to insert
    }
  }

let app = Http.router()->Http.routes(handle)

// A link, and a form that htmx sends
let link = Html.a([Attr.href(Http.href(Routes.User({id: 3})))], [Html.text("Ana")])
let add = Html.form([Htmx.request(Routes.AddTodo)], [])  // of the package htmx
```

- **Written once.** The router, the links and the htmx attributes use the constructor, so a path is never a string in two places, and a link cannot name a route that does not exist.
- **A route that has no branch does not compile,** because the dispatch is a `switch`.
- **Parameters are typed.** A field named in the path (`:id`) is read from the path and the others from the query string; a request whose `:id` is not a number, or that leaves out a query field that is not optional, matches no route. `Http.href(Routes.Search({q: "a b"}))` is `/search?q=a+b`. A field in the path that is empty, `.` or `..` has no address of its own, as browsers and `fetch` read `/users/..` as `/`, also percent-encoded: the client of a contract gives an `InvalidUrl` for it, and `Http.href`, which cannot fail, writes it as it is (D476).
- **`QUERY` is a method like the others** (D191): `@Http.Route.query` for a typed route, `Http.query(r, pattern, handler)` for one written as a string, and `Http.Request.query(target, ~body, ~headers)` to send one to `Http.test`. A `QUERY` request reads like a `GET` (it changes nothing, and the same request can be repeated) but carries its question in the body, which the handler reads with `Http.Request.text` or `Http.Request.formData`; `Htmx.request` writes `hx-query` for such a route, and htmx 4 sends the form in the body, as it does for `POST`. A path that has only a `GET` route answers a `QUERY` with 405 and `allow: GET`, and the other way round. `Http.Request.query` is the request's method, as `Http.Request.get` is; it does not read the query string.
- **Beside routes written as strings:** a request goes to a typed route when no route written as a string takes it. It is a 404 when nothing takes it, and a 405 with `allow` when a route takes it with another method. A `HEAD` request is answered by the `GET` route.
- **A handler answers as any handler does,** with `Http.html`, `Http.json` or another response, and reads a body with `Http.Request.formData` or `Http.Request.jsonAs`.
- **How it works:** the derive makes the type an `Http.Route`, a trait: `Http.routes` reads a request into a route, `Http.href(route)` gives its path, and `Http.Route.method(route)` its method, from which the package htmx makes its attributes.
- **What a route answers with is not part of it.** A contract, written beside the routes, gives some of them a body and an answer, checked handlers and a typed client (below).

### Route contracts

A contract is a record type with `@deriving(Http.Contract)` that names the routes of a variant with `@routes` and gives each of them its answer: a table of types, beside the routes and apart from them (D143, D330). Below, it is a member `contract` of a workspace, which the server `api` and the client `web` both depend on.

```rescript
// contract/src/Api.hex
@deriving(Http.Contract)
@routes(Routes.t)
pub type t = {
  user: Note.user,                                        // GET /users/:id answers a Note.user
  apiNotes: array<Note.summary>,
  addTodo: Todo.create => result<Todo.t, Todo.rejected>,  // a body, then the answer
}
```

```rescript
// api: a handler that is missing, or of another type, is a type error
let handlers: Api.handlers<appError> = {
  user: (_req, {id}) => Users.find(db, id),
  apiNotes: (_req, {q}) => Feed.notes(db, q),
  addTodo: (_req, todo) => Todos.add(db, todo),   // Ok(Error(TitleEmpty)) is a 422
}
let app = Http.router(~onError=AppError.toResponse)->Http.contract(handlers)->Http.routes(pages)

// web
let api: Api.client = Http.client("http://api:8080")
let user = try api.user({id: 3})             // from result<Note.user, Http.callError>
let added = try api.addTodo({title: "Milk"}) // result<Todo.t, Todo.rejected>
```

- **The table.** A field is named after a constructor of the routes, with its first letter in lower case, and its type is what the route answers; a function type means the route takes a body, and gives the body's type, then the answer's. A constructor without a field is a route without a contract, answered as any typed route is. The derive checks that every field has its constructor (``no route `Usr` in `Routes.t` ``, with the nearest name), that a `GET` takes no body, that every type of the table has `Json.Codec` and `Http.Schema`, and that every parameter of its routes has `Http.Schema`; a type without `Http.Schema` is an error at its field, which suggests adding it, as a derive turns on no other. The variant of the routes is not touched.
- **Beside the type** the derive adds `handlers<'e>` and `client`. `handlers<'e>` is a record with one function per field, which takes the request, the route's parameters when it carries them, and the body when it has one, and returns `result<answer, 'e>`.
- **Serving.** `Http.contract(r, handlers)` answers the routes of the contract, before `Http.routes`, so their requests never reach its `switch`. That `switch` must still be complete over its type: routes with a contract go in a variant of their own, which the contract names, or the `switch` passes them on, `| Routes.User(_) | Routes.AddTodo as route => Http.Contract.handle(handlers, req, route)`. A body is read as `Http.Request.jsonAs` reads it, so one that does not read is a 400 or a 415 (D207). The answer is JSON with 200. An answer of type `result<'a, 'r>` is sent as JSON either way, `Ok` with 200 and `Error` with 422, so a handler returns `Ok(Error(TitleEmpty))`; an `opaque` type that stands for a `result` is a type of its own here, sent with 200 by its own `Json.Codec`; the handler's own `Error`, its `'e`, goes to the router's `~onError`, as for any handler. No status is chosen per error type.
- **The client.** `Http.client(baseUrl)` gives a `client`, whose type must be known where it is called (`let api: Api.client = ...`): one function per field, over `Http.fetch`, which takes the route's parameters (`api.user({id: 3})`), its body (`api.addTodo({title: "Milk"})`), or both, parameters first (`api.rename({id: 3}, {title: "Eggs"})`), and returns `result<answer, Http.callError>`; an answer that is a `result` comes back whole inside `Ok`. `Http.callError` is `Transport(Http.httpError) | Status({status: int, body: string}) | Decode(Json.decodeError)`, the same for every route: a status outside 2xx is `Status`, as is a 422 whose body does not read as the route's error type.
- **Schemas.** `Http.Schema` is a trait with one function and no value, `let schema: Type.t<self> => Http.schema` (D347: a trait and a module of one module cannot share a name, so the type is `Http.schema`, as `Http.request`). `@deriving(Http.Schema)` writes it for a type from its shape, with the keys `@deriving(Json)` writes and the rules of `@deriving(Validate)` that a schema can say (`min`, `max`, `minLength`, `maxLength`, `nonEmpty`, `pattern`, `email`, `url`, `oneOf`), which it reads as each rule's bound (`Validate.rule`, D347), and the built-in types have it as they have `Json.Codec`, as has `Validate.error`. A record or a variant is a named schema, made once even when it holds itself. A type of a contract asks for both: `@deriving(Json, Http.Schema)`.

```
hex api openapi                     # the contract's OpenAPI 3.1 document, on standard output
hex api openapi -p api -o api.json  # of one member of a workspace, into a file
hex api ts -o client.ts             # a TypeScript client
hex api openapi --contract Api      # in a package with more than one contract
```

- **`hex api openapi [-p <member>] [-o <file>]`** builds the package with a `main` of its own that prints the document, and runs it: OpenAPI 3.1 as JSON, on standard output unless `-o` names a file. Paths and parameters come from the routes, the `requestBody` and the answer with 200 from the contract, and an answer that is a `result` adds its 422 with its error's schema; the schemas are in `components`, named after their types: a type `t` after its module (`Note`), and two types of one name with their modules (`Note.tag`, `Todo.tag`; `self.moduleName`, D347); a type with parameters has one for each use, as `page_int` and `page_Note.tag` (D435). A route without a contract is not in the document. The title and version are the package's; the document is what `Http.Contract.openapi(witness, ~title, ~version)` writes, indented.
- **`hex api ts [-p <member>] [-o <file>]`** writes one TypeScript file from the same document, on standard output unless `-o` names a file: a type for each schema of `components`, named after it in Pascal case (`Note.tag` is `NoteTag`), and `createClient(baseUrl, fetch?)` with one function per field of the contract. A function takes the route's parameters as one object, then its body, as `Http.client` does, and gives a promise of `Result<answer, CallError>`, where `Result<T, E>` is `{ok: true, value: T} | {ok: false, error: E}` and `CallError` is `Http.callError` (`kind` `"transport"`, `"status"` or `"decode"`); an answer that is a `result` comes back whole inside `ok: true`, its error being the body of a 422.
- **`--contract <Module>`** chooses the contract in a package that has more than one.

### HTML pages

Server-rendered pages are built from plain functions, in the style of Elm: every element is `name(attributes, children)`, and a component is just a function that returns `Html.t`. There is no template language and no JSX. `Htmx` in this example is the package htmx (below).

```rescript
open Html

let list = Htmx.Id("list")

let layout = (~title: string, children: array<Html.t>) =>
  html([], [
    head([], [
      Html.title([], [text(title)]),
      link([rel("stylesheet"), href("/app.css")]),
      Htmx.script(),
    ]),
    body([], children),
  ])

let todoItem = (todo: Todo.t) =>
  li([class(if todo.done { "done" } else { "" })], [text(todo.title)])

let todoPage = (todos: array<Todo.t>) =>
  layout(~title="Todos", [
    h1([], [text(`${todos->Array.length} todos`)]),
    ul([id("list")], todos->Array.map(todoItem)),
    form([Htmx.request(Routes.AddTodo), Htmx.target(list), Htmx.swap(Htmx.BeforeEnd)], [
      input([name("title")]),
      button([], [text("Add")]),
    ]),
  ])

let app =
  Http.router()
  ->Http.static("public", ~prefix="/")
  ->Http.routes(handle)             // the routes and handle of Typed routes above
```

- **Safe by default:** `text` always escapes; `Html.raw` inserts trusted HTML unchanged. A browser does not unescape the text of a `script` or a `style`, so there `text` writes what would end the element or make it go on (`</`, and in a `script` `<!--` and `<script`) with an escape of JavaScript, JSON and CSS after the `<`: `<\/script`, `<\u0021--`, `<\u0073cript`. In a string it means the same.
- **Typed attributes:** `Attr` covers standard attributes (`type_`, because `type` is a keyword), `Attr.custom(name, value)` covers the rest. `open Html` brings the attributes too, except those named like an element (`Attr.title`, `Attr.style`); D104. An attribute that holds a URL (`href`, `src`, `action`, `formaction`, `poster`, `cite`) writes `about:invalid` for a URL that would run a script (`javascript:`, `vbscript:`); `Attr.custom` writes its value unchanged.
- **Layouts are functions.** A layout is a function that returns `Html.t`, as `layout` above; there is no layout file. A page's own JavaScript and CSS are files in a folder that `Http.static` serves, named in the layout. CSS can also be written typed, with `Html.Css` (below).
- **Typed CSS (D274–D277):** `Html.Css.t` is one record whose fields are optional, one per property, named as in JavaScript: `{display: Flex, padding: Px(8), color: Hex("333")}`, each constructor found from its field's type with no `open`, and `{}` for none (D331), or `Html.Css.empty`. `Display.Flex` is the same value written in full. `Html.css(t)` is the attribute `style` (`display: flex; padding: 8px; color: #333`); `Html.Css.rule(selector, t)` is a rule, and `Html.Css.sheet(rules)` the text of a style sheet, for a `style` element or a `.css` file a route serves. The declarations are written in the order of the fields. Values are typed: a property whose values are a closed set has a module of them (`Display`, `Position`, `FlexDirection`, `Align`, `Content`, `Overflow`, `TextAlign`, `FontWeight`, `LineStyle`, `Cursor` and the rest; `Display.None`, so no constructor hides `option`'s), a length is `Px(int)`, `Rem`, `Em`, `Percent`, `Vw`, `Vh`, `Ch` (`float`), `Zero`, `Auto`, `Clamp(min, preferred, max)` (`clamp(...)`) or `Raw(text)` for what has no constructor (`Raw("0.5px")`, `Raw("calc(100% - 2rem)")`, `Raw("var(--gap)")`), a color `Hex(digits)` (3, 4, 6 or 8 hex digits, without `#`), `Rgb`, `Rgba`, `Var(name)` (`var(--name)`), `CurrentColor` or `Transparent` (D289 (c), (d)). These types are what `Style` of `Ui` will use too (D274 (g)). About 100 properties have a field: layout, flex, grid, size, spacing, color, text, border and outline, cursor, `content`, `fill` and `stroke` and a few more (D289 (e)); the rest go through `Html.Css.unsafe(t, name, value)`, which adds a declaration, and so do CSS variables (`unsafe(t, "--bg", "#fbfaf6")`). `content` is written as a CSS string, quoted and escaped (`content: ""`). A property of free text (`fontFamily`, `gridTemplateColumns`, `transition`, `transform`, `boxShadow`, `backgroundImage`, `background`, `border` and its four sides, `backdropFilter`, `animation`, `transformOrigin`, `fontVariationSettings`) is a `string`; it, `Raw` and the value of `unsafe` lose `;`, `{`, `}`, `<`, `\`, line breaks and a `*` right after a `/`; a `(`, a `[` or a quote left open is closed at the end of the text (`calc(1px` is `calc(1px)`), and a `)` or `]` that closes nothing is left out; and the name of `unsafe` keeps only letters, digits, `-` and `_`. So no text can leave its declaration or its rule. A value CSS cannot read (`Hex("blue")`, a channel past 255, an alpha past 1.0, a number that is not finite, a weight past 1000) panics when it is written. A selector can hold pseudo-classes and pseudo-elements (D289 (a)): `A->with(Hover)` is `a:hover`, `Button->with(Not(Disabled))->with(FocusVisible)` is `button:not(:disabled):focus-visible`, and `P->with(Before)` is `p::before`. A pseudo-element is the last part of its selector; anywhere else (before another part, inside `Not` or `Has`, before a combinator) it panics when the rule is written. Besides rules of a selector, a sheet holds at-rules (D289 (b)): `Html.Css.media(query, rules)` is `@media`, whose query is a `Html.Css.Media.t`: `Dark` and `Light` (`prefers-color-scheme`), `ReducedMotion`, `MinWidth(length)`, `MaxWidth(length)`, `CanHover` (`hover: hover`), `Print`, `Both([...])` (all of them, `and`) and `Either([...])` (one of them, a comma; only as the whole query); a `media` can hold another. `Html.Css.keyframes(name, stops)` is `@keyframes name`, with each stop a percent from 0.0 to 100.0 and its declarations (`[(0.0, {opacity: 0.0}), (100.0, {opacity: 1.0})]`); a name of letters, digits, `-` and `_` that does not start with a digit, or a panic. There is no `@import`, `@font-face`, `@supports`, `@layer` or `@container`: a font is a `link` in the page's `head`. The selectors of a rule are `Html.Css.Selector`, which `Htmx.Css` is too (D275): one type, with two names. A style sheet that uses both opens `Htmx.Css` first: `Html.Css` has a length `Em`, and where no type is expected the one opened last is the one the name finds; where one is, as in a field of `Html.Css.t`, its constructor is taken (Language reference, section 7).
- **Typed selectors (D194, D195, D275, D277, D387):** no function takes a CSS selector as a string. A selector is a value of `Html.Css.Selector.t`: an element is its constructor (`Form`, `Li`, one for each element `Html` has a function for) or `Custom("my-card")`; then `Class(name)`, `Id(name)`, `Attribute(name)` and `AttributeIs(name, value)`, `And([...])` for all of them at once (`form.search`), `Descendant(a, b)` (`nav a`), `Child(a, b)` (`ul > li`) and `Any([...])` (`.a, #b`). A name is checked text, written with CSS's hex escapes (`Class("md:flex")` is `.md\3a flex`), so no comma, colon or quote comes from a name. A class or an id with a space, an empty name, a custom element's name without a `-`, and an empty `And` or `Any` panic when the page is rendered. Pseudo-classes are constructors too (D289 (a)): `Root` (`:root`), `Universal` (`*`), `Hover`, `Focus`, `FocusVisible`, `FocusWithin`, `Active`, `Visited`, `Checked`, `Disabled`, `FirstChild`, `LastChild`, `NthChild(a, b)` (`:nth-child(an+b)`), `Not(s)` and `Has(s)`, joined to a selector with `with` (`Input->with(Checked)` is `input:checked`). The pseudo-elements `Before`, `After`, `Placeholder`, `Selection`, `Marker` and `Backdrop` are for style sheets (`Html.Css`); in `toString` they panic, as no element in the page matches one. A string where a selector is expected is a type error whose help writes the typed form. Short functions join selectors with `->` in the order CSS reads them: `s->dot(name)` adds a class, `s->hash(name)` an id, `s->attr(name)` and `s->attrIs(name, value)` an attribute, `s->with(other)` another selector of the same element (`And`), each to the last part of a selector joined by `descendant` or `child`; `a->descendant(b)` is `a b`, `a->child(b)` is `a > b`, and `a->or(b)` is `a, b`. `Class("show-active")->descendant(Li)->dot("done")` is `.show-active li.done`. `toString(s)` gives the text of a selector, for JavaScript and for packages.
- **htmx is a package (D387).** `hex add github.com/hex-dot-sh/htmx` gives `Htmx`: htmx 4's attributes with routes, targets and selectors as values (`Htmx.request(Routes.AddTodo)`), its headers, its extensions and components. It is written with what any package has: `Http.Route` for a route, `Attr.custom` and `Attr.toPair` (an attribute's name and value, `None` for `Attr.none`), `Html.Css.Selector.toString`, and `Duration.toMilliseconds`. A program that names `Htmx` without it gets an error with that command. `PageTest` (section 7) follows htmx's attributes whoever wrote them.
- **Fast rendering:** `Http.html` writes straight into the response and streams, so the browser starts drawing before the page is finished; there is no virtual DOM on the server. A response's body is `Full(bytes)`, `Html(Html.t)` or `Stream(stream)`, the parts of a channel and the function that feeds it (D104, D135, D199).
- **Testable:** `Html.t` implements `Eq`, so tests compare rendered values directly with `Test.equal`.
- **Read as data (D324, D333):** `Html.t` stays opaque, made only by the functions of `Html`, and `Html.nodes(page)` gives its public shape, an `array<Html.Node.t>`. A node is `Element({tag, attributes, children})`, with its attributes as pairs of name and value and its children as nodes; `Text(string)`; or `Raw(string)`, raw contents, which are not parsed. A fragment is no node: its children take its place, which is why the result is an array. An element that cannot have children (`br`, `input`) has none, an attribute that is only there or not (`required`) has the value `""`, as `getAttribute` gives it, and one that was left out is not listed. The attributes of htmx and of components read as names and values too; `Attr.t` has no function of its own to read it. Page tests (section 7) read pages this way.
- **Tooling:** `hex dev` reloads the browser after each change: it gives the program the address of a small event stream of its own (`HEX_DEV_RELOAD`), and `Http.serve` then adds a script to each full page `Http.html` sends (an `html` element with a `body`; fragments are left alone) that reloads the page once the restarted program answers again. A program started any other way (`hex build`, `--release`, `hex test`) adds nothing and has no such endpoint.

Pages are HTML over the wire: the server returns HTML fragments and htmx swaps them in. There are no client-side islands compiled from Hex, and no server-held live views, where each click would cost a round trip and each visitor a WebSocket (D133); a component (above) keeps its state in the page instead.

## 6. Data, security and tooling

The remaining modules handle formats, cryptography, databases and the pieces every service and CLI needs.

| Module | Path | Contents |
| --- | --- | --- |
| `Json` | core | Parse and print, a `Json.t` value type, and the trait `Json.Codec` (`toJson` and `fromJson`), which `@deriving(Json)`, written in Hex in this module, implements for a type, and `Json` for the built-in types (D323); `Json.toJson(value)` and `Json.fromJson(json)`, typed by an annotation, convert any such value (D207, D329) |
| `Validate` | `hex/validate` | Checks of a value's contents through `@deriving(Validate)`, with the rules as attributes of its fields: `Validate.check` gives the value or every rule it breaks (see Validation below) |
| `Toml` | `hex/toml` | TOML 1.1: `Toml.parse` and `Toml.stringify` over an opaque `Toml.t` value, as `Json`, built with `string`, `int`, `float`, `bool`, `datetime`, `array` and `table` and read with `get` and `asString`, `asInt`, `asFloat`, `asBool`, `asDatetime`, `asArray` and `asTable`; a date or time keeps its text; keys keep their order, and `stringify` writes those with a table after the others of theirs, as TOML needs (D159). `parse` reads values nested up to 80 deep, and writing one nested more than 500 deep panics (D429) |
| `Regex` | `hex/regex` | Like JS `RegExp`, with RE2 semantics: linear time, and a pattern with a backreference or lookaround is an `Error` that says why. `Regex.make(pattern, ~ignoreCase=?, ~multiline=?, ~dotAll=?)`, then `test` and `exec` (with named groups) on the regex, and `match`, `matchAll`, `replace`, `replaceAll` and `split` on the text. One match or all is chosen by the function, not a `g` flag, and matching is always by character, as JS's `u` (D158). With `~ignoreCase`, `\P{...}` leaves out both cases of the property's characters: `\P{Lu}` matches neither `A` nor `a`, where JS matches both. Groups nest at most 250 deep; more is an `Error` (D429) |
| `Markdown` | `hex/markdown` | CommonMark with GitHub's tables, strikethrough, task lists and footnotes, read by pulldown-cmark: `Markdown.parse` gives a `Markdown.t`, an array of blocks to `switch` on, and `Markdown.toHtml` an `Html.t`, with raw HTML escaped unless `~allowHtml=true` and GitHub's ids on headings, also given by `Markdown.slug` (D192; see Markdown below) |
| `Compress` | `hex/compress` | Like Node `zlib`: `gzip`, `gunzip`, `deflate`, `inflate`, `deflateRaw`, `inflateRaw`, `brotliCompress` and `brotliDecompress` on `bytes`, with `~level`, `~quality` and `~maxOutputLength`; `createGzip` and the others give a stream for a body sent as it is made (`Compressor.write`, `flush` and `end`; `Decompressor.write` and `end`). Errors are `InvalidData`, `UnexpectedEnd` and `TooLarge` (D160). A copy from before the start of the data is `InvalidData`, also in raw deflate, which has no checksum |
| `Crypto` | `hex/crypto` | Short names: `sha256`, `sha512`, `hmacSha256`, `pbkdf2Sha256`, `randomBytes`, `uuid`, AES-GCM through `seal` and `unseal`, Ed25519 `sign` and `verify`, constant-time `equal` (D95, D97). `Crypto.P256` is ECDSA P-256 with SHA-256, and `Crypto.Rsa` checks RSA signatures, each with key types of its own (D370; see Signed tokens below) |
| `Jwt` | `hex/jwt` | Signed JSON Web Tokens: `Jwt.sign` with ES256 or EdDSA, `Jwt.verify` with those and RS256, and key sets as JWKS (`Jwt.keySet`, `Jwt.parseKeySet`, `Jwt.keySetToJson`) (D370; see Signed tokens below) |
| `Flag` | `hex/flag` | Command-line parsing into a record via `@deriving(Flag)` |
| `Test`, `Bench`, `Fuzz` | test files only | Assertions with diffs, subtests, benchmarks, fuzzing and checked examples (section 7) |
| `Formal` | test files only | Models checked in every state they can reach in a small world: `Formal.verify` tries every action in every reachable state and reports each rule broken with a shortest trace, and `Formal.sample` checks a model too big for that with random runs (section 7, Formal models) |
| `Sql` | `hex/sql` | One interface for all drivers, shaped like Turso's client: `execute` gives a result set, `batch`, `transaction`, connection pools, row decoding via `@deriving(Sql)` (D95). A database is a `Sql.t<'d>`, where `'d` says which driver opened it |
| `Postgres`, `Sqlite` | `hex/postgres`, `hex/sqlite` | The drivers: `Postgres.connect(url)` and `Sqlite.connect(url)` open a database; SQLite itself is bundled, and each connection turns on its foreign keys (D181) |
| `Query` | `hex/query` | Typed queries over records with `@deriving(Query.Table)`, turned into SQL when the program is built; schemas and migrations (see Databases below) |
| `Task`, `Shared`, `SharedMap`, `Channel` | core | Concurrency (Language reference, section 12) |
| `Arena` | `hex/arena` | Request-shaped memory regions: Arena.scope(f) frees everything allocated inside f in one step (Overview, Performance plan) |

```rescript
@deriving(Flag)
type options = {port: int, verbose: bool, config: option<string>}

@deriving(Sql)
type user = {id: int, name: string}

pub let main = args => {
  let opts = try Flag.parse(args)            // --port 8080 --verbose
  let db = try Postgres.connect(try Env.get("DATABASE_URL")->Option.okOr(MissingDb))
  let users: array<user> = try (try db->Sql.execute("select id, name from users", []))->Sql.rows
  Console.log(`${users->Array.length} users, port ${opts.port}`)
  Ok()
}
```

### Command-line flags

`Flag.parse(args, ~defaults=...)` reads a record with `@deriving(Flag)` (D126). Each field is a flag named in kebab case (`maxConn` is `--max-conn`), given as `--name value` or `--name=value`; arguments after `--` are never flags. `@deriving(Json)` on the same record says nothing about its flags.

- **Types:** `int`, `float`, `bool`, `string` or a choice (a variant whose constructors carry nothing, written in kebab case: `--level very-loud`), an `option` of one, or an `array` of one but `bool`, which each use adds to. A `bool` is set by `--verbose` and cleared by `--no-verbose`, so no other field may be the flag `--no-verbose`.
- **Defaults:** a field missing from the command line takes its value from `~defaults`; without one, an `option` is `None`, an `array` is `[]`, a `bool` is `false`, and any other is an error.
- **Attributes:** `@Flag.short("p")` adds `-p`, `@Flag.name("listen")` renames the flag, `@Flag.help("...")` describes it, and `@Flag.rest` collects the arguments that are not flags into an `array<string>`; without it they are an error.
- **Errors:** `Flag.flagError` shows as a sentence, such as `unknown flag --prot; did you mean --port?`.
- **Help:** `-h` and `--help` give `Error(Flag.Help(text))`, with a usage line and one line per flag with its type, help and default. A `main` that returns it, directly or as a cause, prints the text to standard output and exits with 0.

### Validation

`Validate` checks what a value holds, as class-validator does in TypeScript: the type is the schema, each rule is an attribute of a field, and `@deriving(Validate)` writes the checks, as the trait `Validate.Rules` (D154, D338). It is a derive written in Hex (Language reference, section 8).

```rescript
@deriving(Json, Validate)
@with((c: create) => if c.priority < 4 || Option.isSome(c.contact) { Ok() } else { Error("an urgent todo needs a contact") })
pub type create = {
  @minLength(1) @maxLength(200) title: string,
  @min(0) @max(5) priority: int,
  @email contact?: string,
  @with(Slug.check) slug: string,   // Slug.check: string => result<unit, string>
  @nested tags: array<tag>,         // each tag checked by its own rules
}

let add = (req: Http.request) => {
  let input: create = try (try req->Http.Request.jsonAs)->Validate.check
  Ok(Http.json(Todos.add(input)))
}
```

- **`Validate.check(value)`** gives `result<'a, Validate.errors>` where `'a: Validate.Rules`: the value unchanged, or every rule it breaks, not only the first, so that a form can mark each field. `Validate.errors` is an `array<Validate.error>`, each a `{path, rule, message}`: `path` as in `Json.decodeError` (`$.tags[2].name`), with the fields' names in Hex, and `rule` the rule's name (`"minLength"`, `"with"`). They come in the order of the fields, and for one field in the order of the rules in `Validate`, not the order they are written in: `nonEmpty`, `minLength`, `maxLength`, `min`, `max`, `pattern`, `email`, `url`, `oneOf`, `with`, then what `@nested` finds; a `@with` on the type comes last, at `$`. The trait is `Validate.Rules = { let rules: (self, string) => array<Validate.error> }`, the second argument the value's path, and `array<'a>` has it where `'a` does.
- **Rules:** `min`, `max` (by the field's `Ord`), `minLength`, `maxLength`, `nonEmpty` (a `string` in characters, code points as Postgres counts `varchar`, and an `array` in items, through the trait `Validate.Length`), `pattern` (a regular expression written as text, matched through `Regex` somewhere in the value, so `^` and `$` match all of it; one that is not a regular expression panics when a value is checked), `email` (as HTML's `input type=email`, `Validate.isEmail`), `url` (an `http` or `https` URL that `Url.parse` reads, `Validate.isUrl`) and `oneOf` (by `Eq`), the last four on a `string` or another type with `Validate.Text`. Each has a message of its own, as `must have at least 2 characters` or `must be one of "a", "b"`, that `~message=` replaces: `@min(13, ~message="too young")`. A rule is checked as a call where it is written: `@min` requires `Ord` of its field and `@maxLength` a length, so `@maxLength(1)` on an `int` is a compile error at the attribute. On an optional field a rule checks the value when there is one. Rules are written short, as above, or in full, as `@Validate.min(0)`.
- **Rules of your own:** `@with(f)` on a field, with `f: 'field => result<unit, string>`, and on the type, with `f` taking the whole record, for a rule across fields (`password` equal to `confirm`). A function that takes the record is declared after it, so on the type `f` is a lambda, as above, or a function of another module (D338).
- **Nested values** are checked where `@nested` says so: the field's type, or what its `array` or `option` holds, must have `Validate.Rules`. A field without `@nested` is not entered.
- **Checking only.** `Validate` changes nothing, and trims or converts nothing; a value that must be parsed is a type of its own, as an `opaque` `Email.t` made only by `Email.parse`. Its attributes are its own: `@Validate.maxLength` and `@Query.Table.maxLength` are written each for its derive. A rule attribute gives a `Validate.rule<'field>`, its check and what it bounds (`Validate.bound`: the value of `@min`, the count of `@maxLength`, the source of `@pattern`), which another derive reads, as `Http.Schema` does (D347).
- **Answering 422:** `Validate.errors` has `Json.Codec` and `Http.Schema`, so a router's `~onError` answers it with `Http.json(errors, ~status=422)`, or a route contract takes it as the error type of a route's answer, sent with 422 (section 5). A form read with `Http.Request.formAs` is checked the same way.

### Markdown

`Markdown.parse(text)` reads a text into a `Markdown.t`, and `Markdown.toHtml(doc, ~allowHtml=false)` renders one as `Html.t` (D192). Every text is Markdown, so `parse` cannot fail. Lists and quotes are read up to 100 deep, and so are the emphasis and the links of a text: what is deeper belongs to the hundredth, so that any document can be gone through (D479). A document is not opaque, as `Json.t` and `Toml.t` are: it is an array of blocks, which a program reads with `switch`, cuts into parts, changes, or builds by hand, and any part of a document is a document too.

```rescript
// hex/markdown
type align = Left | Center | Right

type rec block =
  | Paragraph(array<inline>)
  | Heading({level: int, id: string, children: array<inline>})
  | BlockQuote(array<block>)
  | List({start: option<int>, tight: bool, items: array<item>})
  | CodeBlock({lang: option<string>, info: string, text: string})
  | Table({align: array<option<align>>, head: array<cell>, rows: array<array<cell>>})
  | FootnoteDefinition({label: string, children: array<block>})
  | HtmlBlock(string)
  | Rule

and inline =
  | Text(string)
  | Code(string)
  | Emphasis(array<inline>)
  | Strong(array<inline>)
  | Strikethrough(array<inline>)
  | Link({url: string, title: option<string>, children: array<inline>})
  | Image({url: string, title: option<string>, alt: string})
  | FootnoteReference(string)
  | InlineHtml(string)
  | SoftBreak
  | HardBreak

and item = {checked: option<bool>, children: array<block>}

and cell = array<inline>

type t = array<block>
```

```rescript
open Markdown

let doc = Markdown.parse(try Fs.readText("docs/spec/stdlib.md"))

// The table of contents: each `##` heading, with the id toHtml gives it
let toc = doc->Array.filterMap(b =>
  switch b {
  | Heading({level: 2, id, children}) => Some((id, children))
  | _ => None
  })

// Hex code drawn by the program, every other block as usual
let page = doc->Array.map(b =>
  switch b {
  | CodeBlock({lang: Some("hex"), text}) => highlight(text)
  | other => Markdown.toHtml([other])
  })->Html.fragment
```

- **Dialect (D192):** CommonMark as pulldown-cmark reads it, with GitHub's tables, strikethrough (`~a~` and `~~a~~`), task lists and footnotes. Autolinks are CommonMark's, written `<https://hex.sh>` or `<ana@hex.sh>`; a bare `www.hex.sh` or `https://hex.sh` stays text, because pulldown-cmark has no GitHub autolinks. Math, heading attributes (`{#id}`), front matter, definition lists, sub- and superscript, wiki links, alerts (`> [!NOTE]` is a plain quote) and smart punctuation are not read.
- **Blocks:**
  - `Heading` is ATX (`##`) or setext (underlined), `level` 1 to 6; `id` is its GitHub id (below), given when the document is parsed.
  - `List`: `start` is the first number of an ordered list (`Some(3)` for `3.`), `None` for a bullet list. `tight` is CommonMark's tight list, whose items toHtml writes without `<p>`; an item's text is a `Paragraph` either way. A list whose items hold no text of their own (only quotes, code blocks, other lists, or nothing) is `tight` even when blank lines part them, where CommonMark calls it loose; its HTML is the same either way. The marker (`-`, `*`, `+`, `.` or `)`) is not kept. An item's `checked` is `Some(false)` for `[ ]`, `Some(true)` for `[x]`, and `None` when it is not a task.
  - `CodeBlock`: `info` is the whole info string after a fence (`"hex ignore"`), empty for an indented block; `lang` is its first word (`Some("hex")`); `text` is the code as written, each line ending in `\n`.
  - `Table`: `align` has one entry per column, `None` where the delimiter row has no colon; `head` is the header row, and every row of `rows` has as many cells as `head` (a missing cell is empty, an extra one dropped, as GitHub does).
  - `FootnoteDefinition` stands where it was written, `label` as in `[^label]:`; `HtmlBlock` holds the HTML lines with their line breaks; `Rule` is a thematic break (`---`).
  - A link reference definition (`[hex]: https://hex.sh`) is no block: each link that uses it carries its `url` and `title`.
- **Inlines:** `Text` has backslash escapes and entities decoded (`&amp;` is `&`), and adjacent text is one `Text`. `Code` is a code span, trimmed as CommonMark says. `Link` and `Image` have the destination as written, decoded but not percent-encoded, with `mailto:` before an email autolink, and `title` `None` when there is none; `alt` is the plain text of an image's description. `FootnoteReference` is the label of `[^label]`, `InlineHtml` one tag or comment as written, `SoftBreak` a line break inside a paragraph, and `HardBreak` one after two spaces or a backslash.
- **`Markdown.toHtml`** writes what CommonMark's and GFM's reference renderers write, plus:
  - each heading's `id` (none when it is empty), `class="language-<lang>"` on the `code` of a block with a `lang`, `align` on table cells and no `<tbody>` for a table without rows, as the GFM spec and cmark-gfm write it, and a disabled `<input type="checkbox">` at the start of a task item, with no `task-list-item` or `contains-task-list` class, which GitHub.com adds afterwards and cmark-gfm does not;
  - footnotes as GitHub writes them: each reference is a numbered `<sup>` link, and the definitions follow the document in a `<section class="footnotes">`, in the order of their first reference, each with a link back; a definition that nothing refers to is left out. The ids are cmark-gfm's, `fn-<label>` and `fnref-<label>` (GitHub.com puts `user-content-` before them), so a heading whose id starts with `fn-` may take the same one. A reference with no definition, which `parse` never gives, is written as the text `[^label]`, as cmark-gfm does. Rendering a document block by block, as above, loses that numbering;
  - raw HTML (`HtmlBlock`, `InlineHtml`) is escaped and shows as text, an `HtmlBlock` as a `<p>` with its line breaks kept, as markdown-it writes it with `html: false`; and a link or image whose destination is `javascript:`, `vbscript:`, `file:` or a `data:` other than a PNG, GIF, JPEG or WebP image gets `about:invalid` as its `href` or `src`, the value `Attr.href` writes for a URL that would run a script. The list is longer here than in `Attr`, because the text is often someone else's. With `~allowHtml=true`, for trusted text, both pass unchanged. Sanitizing HTML is a separate proposal (D135 (d)).
- **Depth:** `parse` reads any nesting, but `toHtml` goes one call deeper on the task's stack for each block inside another: about 1,800 levels of quotes or lists render, and 2,000 overflow the stack, which panics the task that renders. Text from users is best rendered inside `Task.isolate`, which turns that panic into an `Error`.
- **Heading ids (D192 (c)):** `Markdown.slug(text)` gives the id GitHub would, as its `github-slugger` does: lower case, every character that is not a letter, a digit, a space, `-` or `_` dropped, and each space a `-`, so `Markdown.slug("6. Data, security and tooling")` is `"6-data-security-and-tooling"`. A heading's id is the slug of its text without the markup (the text of its `Text` and `Code`, and the `alt` of an image). Ids are unique within the text given to `parse`: a later heading with the same slug gets `-1`, the next `-2`, skipping an id already taken, so a part cut from a document keeps the ids it has in the whole.
- **Not here:** writing a `Markdown.t` back as Markdown text, and the place in the source of each block. Places can come later as an optional field, which code that builds a block need not write.

### Signed tokens

`Jwt` makes and checks signed JSON Web Tokens (RFC 7519), over `Json` and `Crypto` (D370).

```rescript
@deriving(Json)
type session = {sub: string, role: string}

let keys = Jwt.keySet([("2026-12", Jwt.VerifyEs256(pair.publicKey))])
let token = Jwt.sign(
  {sub: "user_1", role: "admin"},
  ~key=Jwt.SignEs256(pair.privateKey),
  ~kid="2026-12",
  ~issuer="https://example.com",
  ~audience="api",
  ~expiresAt=Date.fromTime(Date.now() + 900000),
)
let read: result<session, Jwt.jwtError> =
  Jwt.verify(token, ~keys, ~issuer="https://example.com", ~audience="api")
```

- **The key decides the algorithm.** A signing key is `SignEs256` or `SignEdDsa`, and a verifying key `VerifyEs256`, `VerifyEdDsa` or `VerifyRs256`. The `alg` of a token must be the one of its key, so `none` and a swap of algorithms are `WrongAlgorithm`. There is no HS256, and no signing with RSA.
- **The key is found by `kid`.** `sign` always writes one. A token with a `kid` that is not in the set is `UnknownKey`; one without a `kid` is taken only by a set of exactly one key. `jwk`, `jku` and `x5u` in a header are never read, and a header with `crit` is refused.
- **What is checked:** the signature first; then `iss` is `~issuer`, `aud` is or holds `~audience`, `exp` is there and has not passed, and `nbf`, when there, has. There is no leeway. The issuer and the audience are required arguments, so neither can be forgotten.
- **The claims** are the type the result is used as: a `Json.t`, a `Map.t<string, Json.t>` or a type with `@deriving(Json)`. `sign` writes `iss`, `aud`, `iat` and `exp` over claims of the same name.
- **One form:** the parts of a token are base64url with no padding or whitespace, and nothing else is read.
- **Key sets:** `Jwt.parseKeySet(text)` reads a JWKS, leaving out the keys it cannot use, as RFC 7517 asks, and `Jwt.keySetToJson(keys)` writes one. `Jwt` fetches nothing: a program gets the text with `Http.fetch` and decides how long to keep it.
- **Errors** are `Malformed`, `UnknownKey`, `WrongAlgorithm`, `BadSignature`, `Expired`, `NotYetValid`, `WrongIssuer`, `WrongAudience` and `InvalidClaims`.

Below it, `Crypto.P256` has `keyPair`, `sign` (r and s, 64 bytes), `verify`, `verifyDer` (the DER form, as passkeys send it), and `publicKey` and `privateKey` with their `Bytes` (an uncompressed point of 65 bytes, and PKCS#8). `Crypto.Rsa` has `publicKey(~n, ~e)`, for 2048 to 8192 bits, `legacyPublicKey`, the same from 1024 bits for protocols that still have such keys, as DKIM (D470), `publicKeyParts` and `verify`, PKCS#1 v1.5 with SHA-256; it makes no keys and no signatures.

### Databases

A database is opened by its driver, and its type says which driver that was (D140). Nothing about it is written in `hex.toml`.

```rescript
let db = try Postgres.connect(url)                  // Postgres.t
let cache = try Sqlite.connect("sqlite:cache.db")   // Sqlite.t, in the same program

let allUsers = (db: Sql.t<'d>): result<array<user>, Sql.sqlError> =>   // any database
  (try db->Sql.execute("select id, name from users", []))->Sql.rows
```

- **`Sql.t<'d>`** is one type for every database, with the driver's dialect as `'d`: `Postgres.t` is `Sql.t<Postgres.dialect>`, and `Sqlite.t` is `Sql.t<Sqlite.dialect>`. `Sql` and `Query` take any of them; a function that belongs to one driver takes only its own.
- **Settings of a SQLite connection.** `Sqlite.connect(url, ~setup="PRAGMA synchronous = NORMAL")` runs `setup` on every connection as it opens (D525). A database in a file has several, and a `PRAGMA` run with `Sql.execute` reaches only one of them. An error in `setup` is an error of `connect`.
- **There is no `Sql.connect`.** A program that picks its database while it runs calls one generic function from two branches, or holds a variant such as `Pg(Postgres.t) | Lite(Sqlite.t)`.
- **A driver is linked when the program names it.** A program that only names `Postgres` carries no SQLite.
- **Arguments.** `~named` gives the values of `:name`, `@name` and `$name`, and `args` those of the `?` between them, in order, or of `?1`, `?2` and so on. In SQLite too, which counts the names along: a value too many, one that is missing, and `?2` after a name are an `Error` (D480).
- **Prepared statements** of Postgres are kept for each connection, for a minute at most: after a table is changed, a statement that no longer fits is prepared again, and run again outside a transaction (D480). Their names are the connection's own, so a pooler that lends one connection of the server to several clients never runs another client's statement; one that does not carry prepared statements along makes some of them an `Error` (D481).
- **Stopped statements.** When the task of a statement is cancelled, or its `Task.timeout` runs out, `Postgres` asks the server to end that statement and closes its connection, so the server does not go on with it, and never has more connections of a pool than `max` (D483). A write that the server had just finished stays; one that must not is written in `Sql.transaction`, which then rolls back.
- **Transactions are `Sql.transaction`'s.** A statement that leaves one open (`begin`, or a text with it that fails before its `commit`) is an `Error`, and the transaction is rolled back: the connection is lent to other tasks next. Inside `Sql.transaction`, a statement that ends the transaction is an `Error`, and so is every one after it (D430), also when it begins another, as `rollback; begin` or Postgres's `commit and chain` does (D479). Use the `tx` that the function is given, not `db`: a statement through `db` takes another connection of the pool, and when every connection is lent to a transaction whose function waits for one more, they all wait for good (D481).
- **One writer in SQLite.** SQLite lets one transaction write at a time. Inside a program the others wait their turn, as tasks that hold no thread and can be cancelled; one that has waited 30 seconds without the turn moving on gets an `Error` that says so. A database in memory has one connection, so a statement through `db` inside a transaction of the same `db` waits for the transaction itself: use the `tx` that the function is given (D429).
- **Conflicts.** `Sql.isConflict(e)` is `true` for a conflict between transactions that run at once: `SQLITE_BUSY_SNAPSHOT` in the package `turso`, a serialization failure (`40001`) or a deadlock (`40P01`) in Postgres. A transaction that ends in one gives it from `Sql.transaction` as its outer `Error`, whatever its function gave, and `Sql.transaction(db, f, ~retries=n)` then runs `f` again in a new transaction, up to `n` times, after a short sleep that grows each time; `f` may so run more than once, and what it does outside the database is not undone. Without `~retries` (0) nothing runs again. An `insert`, `update`, `delete` or `merge` alone, outside a transaction, leaves nothing when Postgres ends it for a conflict, so the driver runs it again itself, up to ten times, each after a short pause, before it gives the `Error` (D482, D484).
- **Other drivers** are packages, opened as `Mysql.connect(url)`: a package's main module, the one named like it, is the package itself (Language reference, section 13, D382). A driver for a database that speaks SQLite's SQL gives a `Sqlite.t`, so `Sql`, `Query` and `Sqlite.schema` take it as they are: so does `turso`, for Turso (SQLite written again in Rust), with transactions that write at once and replication (D371). A driver ends a transaction with `false` also when its task was cancelled, and a wait stops a cancelled task: so it then closes the connection, or gives it back to its `Sql.Pool` with `~broken=true`, rather than ask the server to roll back (D479). What its `begin` and the commit ask the server they ask inside `Sql.Pool.guard(p, c, f)`, which gives the connection back when the task is cancelled there (D480). `hex db migrate` and `push` open the built-in databases only; `Query.migrate` runs on any.

**Tables and queries (D102).** A record with `@deriving(Query.Table)` is a table, and a query is written with the functions of `Query` over it. The lambdas are type checked like any other, then translated to SQL, never run.

```rescript
type status = Active | Deleted

@deriving(Query.Table)
@name("users")
type user = {
  @primary @uuid id: string,
  @maxLength(12) name?: string,
  status?: status,
}

@deriving(Query.Table)
@name("orders")
type order = {
  @primary @uuid id: string,
  @references(user) userId: string,
  total: int,
  createdAt: Date.t,
}

type orderRow = {id: string, total: int, user: option<user>}

let recentOrders = (~userId: string) =>
  orders
  ->Query.filter(o => o.userId == userId)
  ->Query.sortBy(o => o.createdAt, Query.Desc)
  ->Query.take(20)
  ->Query.map(o => {
    id: o.id,
    total: o.total,
    user: users->Query.find(u => u.id == o.userId),
  })

let list = (db: Postgres.t, userId: string): result<array<orderRow>, Sql.sqlError> =>
  db->Query.all(recentOrders(~userId))
```

For Postgres that query is:

```sql
select o.id, o.total, u.id, u.name, u.status
from orders o inner join users u on u.id = o.user_id
where o.user_id = $1 order by o.created_at desc limit 20
```

- **Tables.** The derive makes a value of type `Query.table<user>`, named by `@name` (`users`), or like the type without it (a `type t` must write `@name`, D179), and implements the trait `Query.Table` (reference §8). The record is the type of a row, and each field a column, named in snake case (`user_id`) or by `@column(name)`. Attributes, short or as `@Query.Table.primary`: `@name`, `@primary` (one per table), `@uuid`, `@autoIncrement` (an `int` primary key), `@default(v)`, `@defaultNow` (a `Date.t`), `@unique`, `@maxLength(n)`, `@column(name)`, `@references(t)`, which takes the primary key of a table declared above, or below in the same file, so two tables of a file may reference each other when one field of the cycle is optional (D186); a table that references itself does so through an optional field (D189); a key that is a reference has the type of the key it refers to, and so has a reference to it (D485, also where the two refer to each other (D486), and `@onDelete(Cascade)`, `SetNull` (an optional field) or `Restrict` beside it. `@index` on a field creates an index named `<table>_<column>_idx`, or `@index("name")` one the program names; on the type, `@index(["userId", "createdAt"])` and `@unique(["tenantId", "email"])` span two fields or more, by their Hex names, all non-optional for `@unique`, and take a name as a second argument, `@index([...], "name")`. Without it the name is `<table>_<column>_<column>_idx`, or `_key` for `@unique`; a name is at most 63 bytes, which Postgres keeps, and so are the constraint names the derive implies (`<table>_pkey`, `<table>_<column>_key`, `_fkey` and, for a variant, `_check`): a longer one is an error, to be shortened with `@name` or `@column`. A name is used once in a schema, so two constraints of a Postgres schema that would share one, as `@unique` on `a.b_c` and on `a_b.c`, are an error, and so is a name the database or `hex db` keeps for itself, as the table `hex_migrations` or a Postgres column `xmin`. An index is a `create index` after `create table`, and a `@unique([...])` a `create unique index` there too, in both dialects, so a migration can add or drop either without rebuilding the table. In Postgres an optional column is in an index with `nulls first`, so that the index serves `Query.sortBy`, which has `None` first (D485). Only the primary key and unique columns are indexed by the database itself, so a `@references` column has an index only if it writes `@index` (D185, D187). An optional field (`name?`), or one of type `option`, is a nullable column.
- **Columns (D179).** `int` is `bigint`, `float` `double precision`, `string` `text` (`varchar(n)` with `@maxLength`), `bool` `boolean`, `bytes` `bytea`, `Date.t` `timestamptz(3)`, with the milliseconds a `Date.t` has, so a row is found by the date read from it, also when `now()` filled it in (D446), and a string with `@uuid` `uuid`, filled in with `gen_random_uuid()`; `@autoIncrement` is `generated always as identity` and `@defaultNow` `default now()`. SQLite has its own: `integer`, `real`, `text`, `blob`, a `Date.t` as ISO 8601 text in UTC, which sorts as dates do in the years 0 to 9999, so a date outside them is an `Error` in a query (D434), and a text without a zone, as SQLite's own `current_timestamp` writes one, is read as UTC (D485), a check for `@maxLength` (whose `length` counts up to a NUL, a character Postgres stores in no text), a UUID made from `randomblob`, an `integer primary key` that SQLite numbers itself (without `autoincrement`, so the largest id can be used again after its row is deleted, which Postgres never does; D181), and the time now written as `Date.toISOString` does (D181). A variant without payloads is stored as its constructor's name, with a check. Strings compare and sort by bytes, as in Hex. A variant with a payload, a nested record or an array is a compile error.
- **Inserting.** A field with `@uuid`, `@default`, `@defaultNow` or `?` may be left out, so the derive makes a second type for it, with those fields optional: `userInsert` for `user`. A field with `@autoIncrement` is not in it at all: the database always numbers it (D181). It is used where the type is known, as in `Query.insert(users, {name: "Ana"})`, which returns the whole row; a record literal elsewhere is never taken for one.
- **Queries.** `Query.filter`, `sortBy`, `take`, `skip`, `map`, `find`, `first`, `count`, `exists`, `insert`, `update` and `delete` build a `query<'a>` and run nothing; `Query.all`, `Query.first` and `Query.run` run one on a database, also inside `Sql.transaction`.
- **Writing (D182).** `Query.insert(users, row)` inserts one row of the insert type, and a field left out, or `None`, that the database fills in takes its default. `update` and `delete` come last, after only `Query.filter`, `sortBy`, `take` and `skip` on a table: `users->Query.filter(u => u.id == id)->Query.update(u => {...u, name})`, whose lambda translates as a filter's does; a column with `@autoIncrement` cannot change. After `take` or `skip` they write the rows whose key is in the select before them, in Hex's order, so `users->Query.sortBy(u => u.joined, Query.Asc)->Query.take(100)->Query.delete` is `where id in (select id ... order by joined limit 100)`. Two such writes that run at once do not take the same rows: in Postgres the select locks them as the write itself does, in the order of the sort and then of the key, and in SQLite one runs after the other (D480 to D482). So an index for a sort in which many rows are equal ends with the key, as `@index(["priority", "id"])`: without it Postgres reads all the equal ones (D485). Without a sort, or in a `take` before the sort, the rows are taken and locked as the database finds them, which is the quickest for a queue of jobs (D485, D486). Two writes may then find them in two orders, and so may two that sort by a column that others change meanwhile, and an `update` or a `delete` by filters alone, which is the plain statement: Postgres ends one of the two after a second, and the driver runs it again. That is rare when a job that is taken no longer fits the filter; workers that take the same few rows again and again sort them, if only by the key. So large writes that meet all the time wait for each other for long, as in any program that uses Postgres; they go faster one after the other. A row that gets another key while such a write after `take` or `skip` waits for it is passed over, and is not among those it gives back (D484). So in Postgres `delete` after `take` needs the right to update as well, and a view that no row can be locked through, such as one with `distinct`, is an error there. The key is the primary key, or without one the first non-optional `@unique` column, or the first `@unique([...])` of the type, written `where (a, b) in (select a, b ...)`; a table with none of them is an error there (D184, D185, D187). A sort alone chooses no rows. Each gives back the rows it wrote, in no particular order, so `Query.all` and `Query.first` return them; `Query.run` returns how many rows a query wrote (0 for one that only reads) and gives none back. Rows that a `delete` removes in another way too, as `@onDelete(Cascade)` does when a table references itself, are among them in Postgres, while SQLite leaves out those that its cascade reached first (D485). `count` and `exists` give one row, run with `Query.first`: `db->Query.first(q->Query.count)` is `Some(n)`.
- **Joins (D183).** `Query.find(table, f)` is written in the lambda of `Query.map`, and looks up, for each row, the row of `table` that `f` names by `==` on its primary key or a `@unique` column that is not optional, in the same statement: it gives `option<'a>`, joined with `inner join` when a required column that references the key is compared, so the row is always there, and with `left join` otherwise. Any other condition, or `find` outside `map`, is a compile error; the row found is used whole, and its fields are read after the query has run.
- **Queries built while the program runs (D183).** A chain may go on from a query value, as `q->Query.filter(...)` where `q` is a variable that an `if` changed: the SQL of each step is written when the program is built, and put together when it runs, still with parameters and in the order the inner query was sorted. Each query runs as one statement, whatever its joins and steps. The steps are one query to the database, so an index serves them as it serves the same chain written at once, until a `take` or a `skip` comes between (D486).
- **What translates.** Field access, comparisons, `&&`, `||`, `!`, arithmetic, literals, and the functions SQL has a form for (`String.startsWith`, `endsWith`, `includes`, `toLowerCase`, `Option.isNone`, `isSome`). A variable from outside the lambda becomes a parameter, never text in the SQL. So does a call or an expression that reads no column: it is computed when the query is made, once, in the order it is written, and only if the SQL uses it, which it does not for a field that a later `Query.map` or `Query.count` drops (D474). Anything else is a compile error that points at the expression and says to call it after `Query.all`. It is never run, so `return` and `try` in it are compile errors (D433). Nor does the database run an `impl Eq` or `impl Ord`: comparing a type that has one of its own, or sorting by it, is a compile error, but for `== None` (D455). The differences from running the same lambda on an array: `toLowerCase` becomes SQL's `lower`, which changes only ASCII letters in SQLite and in Postgres with `collate "C"`; `Query.sortBy` keeps Hex's order, with `None` first, as `Array.toSorted(compare)` does (D180); an `int` that overflows is an `Error` in Postgres and goes on as a `float` in SQLite, where Hex panics (D434); a division by zero, also of a `float`, is an `Error` in Postgres and NULL in SQLite, which makes no comparison hold; arithmetic on `float`s whose result is too large, or too small to be anything but 0, is an `Error` in Postgres, where Hex and SQLite go on with `Infinity` and `0`; and a NaN is an `Error` in SQLite, which cannot store it (D437). A field with `@uuid` compares as the text it is in Hex, so one that is no UUID, or is one in capitals, equals none (D448).
- **The dialect comes from the database's type.** The SQL is written for the dialect of the database each query is run on, when the program is built. A query run on both a `Postgres.t` and a `Sqlite.t` is written for both; one that a dialect cannot express is a compile error that names the dialect; and `Query` on a database from a driver the compiler knows no dialect for is a compile error where it is called.
- **Outside `Query`:** `Sql.execute` with `@deriving(Sql)` stays, for what `Query` does not cover. In SQLite `"name"` is only ever a name, as in Postgres: one that no column has is an error and not the text `name`, so a table that lacks a column, before its migration has run, is an `Error` and gives no rows (D437).

**Schemas and migrations (D140).** A schema is the list of the tables of one database, written in code:

```rescript
// tenant.hex
pub let schema = Postgres.schema("tenant", [projects, tasks])

// A database made while the program runs: one per client
let onboard = (url: string): result<unit, Sql.sqlError> => {
  let db = try Postgres.connect(url)
  try db->Query.migrate(schema)
  seed(db)
}
```

- **A schema** is a `let` at the top of a module, with its name and its tables written out, because `hex db` and `hex build` read it without running the program. So `Postgres.schema` and `Sqlite.schema` are only called there, and are no value: `let make = Sqlite.schema` is an error (D472). A program may have several, also several for one driver, and a name (lowercase letters, digits, `-` and `_`) is used once in a package; so are the names of the tables of a schema and of their indexes. `hex db generate` warns of a table in no schema.
- **Migrations** of a schema are numbered SQL files in `migrations/<name>/` (`0001_init.sql`, `0002_add_users_bio.sql`), in the package that writes the schema, beside `snapshot.json`, the tables they add up to (D189). `hex db generate` compares each schema with its snapshot and writes the next file. A table or column gone beside a new one may be a rename: it is asked in a terminal, or given as `--rename old=new` (`users=accounts`, `users.email=users.mail`), whose new name is free or given up in the same run; a change that loses data (a dropped table or column, a column of a narrower type) needs a yes, or `--allow-loss users.age`, one flag per table or column. `--name add_bio` chooses the label of the file, in lowercase letters, digits, `-` and `_`, and it is made from the first change otherwise; when several schemas get a file in one run, each takes the label, in its own folder. Without a terminal neither is assumed, so the command fails and names both flags. A file may be edited by hand, for instance to fill a table. `hex db generate --check` fails when a schema changed and no migration says so. It also warns of a `@references` column without an index (D185).
- **What a migration writes.** What goes is dropped first, then come the renames, then what is new, so one migration can give a name to another table or column. Tables are created after those they reference; in Postgres, a reference of a cycle of tables (D186) is added with `alter table ... add constraint` once both exist, and so is one to a key that changes its type or moves, after everything else, while the old references go before it. Postgres changes a column in place, renames the constraints named after a renamed table or column, and lets an `@autoIncrement` added to a table with rows count on from the largest number there; SQLite adds and drops a plain column in place and otherwise builds the table again and copies its rows, with foreign keys checked before the migration commits. A trigger, an index or a column that only a migration file gave that table is not kept, which a comment in the new file says: write it there again; and a view of the table has to be dropped before and made again after, or the migration fails, with nothing of it kept. A table keeps its rows also when all its columns are replaced: the new ones hold their default or NULL.
- **Running them:** `hex db migrate <name> --url <url>` (or `DATABASE_URL`) runs the files a database has not run yet, in order, each in a transaction with the row that records it in the table `hex_migrations`, as `<package>/<name>`; running it again does nothing, and a database that ran a file the folder does not have is an error that names it. `hex db push` makes a development database match without files, keeping what it pushed in `hex_push`. A URL is never written in `hex.toml`, and one of another dialect than the schema's is an error. `<name>` may be left out when the package has one schema.
- **`Query.migrate(db, schema)`** does the same from the program, on the same `hex_migrations`, so either may run first: `hex build` puts the files of `migrations/<name>/` in the binary, as part of the schema, also for a schema of a dependency package, and a build after a file is added or changed has it. A schema for Postgres only fits a `Postgres.t`, and is a type error with a `Sqlite.t`. Running it again does nothing; programs, tasks and `hex db migrate` running at once run each migration once, as each reads the history inside the migration's transaction under a lock (`pg_advisory_xact_lock` in Postgres, `begin immediate` in SQLite and Turso; D190). In Turso, where one program opens a file at a time (D202), the tasks of the program run each migration once; in its MVCC mode that lock waits for other migrations but not for transactions that run at once: one that commits while a migration runs may conflict, and `~retries` runs it again. The record is by the name of the package: two packages of one name with a schema of one name, in one database, are taken for one, and `hex build` warns when both have a migration of one name. A database that ran a migration the binary does not have, one migrated by `hex db push`, and a schema without migrations are an `Error` that says so, a `Sql.Database` error with the code `HEX_MIGRATION`; a migration that fails keeps nothing and its error names it, but one with a `commit` or `rollback` of its own may have kept a part, and the error says so, as when the connection was lost while it ran or committed (D480, D481). In SQLite a program that waits more than 5 seconds for another's migration gets the database's busy error, and may run `Query.migrate` again. A driver takes the lock through the optional field `beginMigration` of its `Sql.t`; one without it migrates without a lock (D190).
- **Seeds** are ordinary functions. What every database of a schema needs goes in a migration; sample data is a function that calls `Query.insert`.

## 7. Testing

Testing follows Go: test files sit beside the code, functions are found by name, and `hex test` runs everything. `Test`, `Bench`, `Fuzz`, `Formal` and `PageTest` exist only in test files; naming one elsewhere is an error. `hex test` checks that in the program too, from `src/main.hex`, as `hex build` does, so a module or a dependency the tests never reach is still an error. Tests run in parallel by default, because data races cannot compile.

| Name prefix | Signature | Runs as |
| --- | --- | --- |
| `test` | `() => unit` or `() => result<unit, 'e>` | A test; fails on a failed check, a returned `Error` or a panic |
| `bench` | `() => unit`, calling `Bench.loop` | A benchmark, with `-bench` |
| `fuzz` | Any typed parameters | A fuzz target, with `-fuzz`; inputs are generated from the parameter types |
| `example` | `() => unit`, ending in `// Output:` | A checked example, also shown by `hex doc` |
| `verify` | `() => Formal.report<'s, 'a, 'e>`, what `Formal.verify` and `Formal.sample` return | A model check: a test that also fails when the report has a problem (Formal models, D267 (c)) |

- **Files:** `Strings.test.hex` holds the tests of the module `Strings`, by its name: it sits beside `Strings.hex` by convention, sees its private items, including the fields and constructors of its `opaque` types (D268), and is left out of builds (D136). It writes the module's items with or without the module's name (`split` or `Strings.split`). A `pub` item of a test file is visible to the other test files of the package, by its module's name, so the world of a model written once in `App.test.hex` serves a gate in `Routes.test.hex` as `App.actions` (D267 (ad)); its private items stay its own. Nothing else sees it: a build fails on an ordinary file that names one (`` `App` has no value `actions` ``), and `hex test`, which compiles the test files with the package, fails on it too (`` value `actions` is an item of the test file `src/app.test.hex` ``), the module's own file included.
- **Examples in doc comments** (D114): each `hex` fence under `## Examples` in the doc comment of a `pub` item, or of a constructor of a `pub` type that is not opaque, is run by `hex test`, named as it is written in another file (`Strings.split`, `Orders.Cart`). Every line that is a `bool` expression must be `true`, and a failure points at the line in the comment. An example sees only `pub` items, as code outside the module does: it is code in another file, and names them with the module's name (`Strings.split`). A fence marked `hex ignore` is not run, for an example that needs a network or a file. This holds for your packages as for the standard library. The examples of a module of the standard library that only test files see, such as `PageTest`, are read as a test file is, so they may use those modules (T424).
- **Subtests:** `Test.run(name, f)` gives each table case its own name and result.
- **Checks:** `Test.equal` prints a diff on mismatch; `Test.error` records a failure and continues, while `Test.fatal` stops the test.
- **Fixtures:** a `testdata/` folder beside the tests holds inputs and golden files. `Test.golden(name, output)` compares `output` with `testdata/<name>.golden` in the folder of the test file, byte for byte; a file that differs or is missing fails the test, which goes on, naming the file and the first line that differs. `hex test -update` writes the files that differ or are missing instead, folders too, and says which (D166).
- **Serial tests:** a test that touches shared real resources calls `Test.serial()`. It waits until no other serial test is running and holds the others back until its test, subtests included, ends; tests that do not call it go on at the same time (D166).
- **Fuzz corpus:** failing inputs are saved under `testdata/fuzz/` and rerun as ordinary tests. A failing input is first shrunk to the simplest one that still fails, unless it ends the whole program, as a fault in a native crate does; each file holds `hex fuzz v1`, then one JSON value per parameter, in the form of `@deriving(Json)` with each field by its own name, whatever `Json` attributes or `Json.Codec` its type has. A target takes numbers of any type, `bool`, `char`, `string`, `bytes`, `unit`, and arrays, options, results, tuples, records and variants of them; an `opaque` type of another module is an error, since only its module makes values of it.
- **Benchmarks:** as in Go, each prints its iterations, nanoseconds, bytes and allocations per iteration; `Bench.loop` runs once per benchmark, in rounds that grow until one lasts `-benchtime` (1 s).
- **Coverage:** `-cover` measures, as `go test -cover` does, which statements of the package the tests run: the bodies of its functions and closures, cut into blocks at each branch, not test files, generated code, the standard library or dependencies (`hex test -std -cover` measures the standard library by the examples in its doc comments instead, D168). It prints a line for each function and file and the total, and the share on the package line; `-covermode` is `set` (the default), or `count` or `atomic` for how many times; `-coverprofile <file>` writes the blocks in Go's profile format (D167).
- **Output:** only failures are printed, then one line for the package; `-v` prints every test, passed or not. What a test writes with `Console.log` is held and printed above its result only when it fails or with `-v`, as `go test` does, a subtest's with its own result (FV33, D340 (b)); the line with its bounds that `Formal.verify` prints, and the first line of `Formal.follow`, are shown either way (D267 (p)).

```rescript
// Strings.test.hex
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
hex test ./net/...            # one subtree (./net: only that folder)
hex test -run Split           # tests whose name matches
hex test -v                   # every test, passed or not
hex test -bench Split         # benchmarks
hex test -bench . -benchtime 100x  # each benchmark 100 times (or 2s)
hex test -fuzz fuzzSplitJoin  # fuzz until stopped
hex test -fuzz fuzzSplitJoin -fuzztime 30s  # or for 30 s (or 10000x)
hex test -update              # write the golden files of Test.golden
hex test -cover               # coverage report
hex test -coverprofile c.out  # and Go's profile, for go tool cover
hex test -release             # build the tests with LLVM, as hex build --release
```

Every io module also ships test overrides that replace the real implementation for the duration of one function call, in the current task only, so tests need no mocking library and parallel tests never see each other's fakes.

| Override | Replaces | Gives you |
| --- | --- | --- |
| `Fs.withMemory(files, f)` | The file system | In-memory files, with the errors of the disk; returns the result and the final files. A map that puts a file inside another file panics |
| `Http.withMock(routes, f)` | Outgoing HTTP | Canned responses per URL, plus a log of requests made; none has a body for `HEAD`, or with 204 or 304 |
| `Http.test(app, req)` | A running server | Calls a router directly with no socket; requests from `Http.Request.get`, `post`, `put`, `patch`, `delete`, `query`, `options` and `head`. As from the server, an answer to `HEAD`, a 204 and a 304 have no body, and an answer that cannot be sent (a status not from 200 to 599, a line break in a header) is a 500 |
| `Process.withMock(programs, f)` | Subprocesses | Canned output and exit codes per program, plus a log of the processes started |
| `Time.withFixed(t, f)` | Clock and sleeps | Frozen time that tests advance by hand with `Time.advance`; a sleep lets its time pass at once, and `Task.timeout` keeps to that clock (D165). `Dns` and `Postgres` wait for an answer from the network by the real clock |
| `Env.withVars(vars, f)` | Environment | A fixed set of variables, in place of the real ones |
| `Log.collect(f)` | Log output | The result plus every log entry, as `Log.entry` (level, message, fields) |
| `Crypto.withSeed(n, f)` | Secure random | Repeatable random values, but for the keys and signatures of `Crypto.P256`, which always come from the system (D370) |

```rescript
// Cleanup.test.hex
let testRemovesCompressedLogs = () => {
  let files = Map.fromEntries([("logs/a.gz", ""), ("logs/b.txt", "")])
  let (_, after) = Fs.withMemory(files, () => run("logs"))
  Test.equal(after->Map.keys, ["logs/b.txt"])
}
```

### Page tests

`PageTest` tests whole pages as Phoenix's tests do, in the program, with no browser (D188, D333). A session is one visitor: the page as a tree, the cookies, the address and the last answer. It is a plain value, passed on with `->`: each action returns the next session, and an earlier one can still be used; only what the server keeps is shared. `PageTest` exists only in test files, as `Test` does.

```rescript
// App.test.hex
let signIn = (app: Http.router<appError>, name: string): PageTest.t =>
  PageTest.visit(app, "/")
  ->PageTest.fill(Label("Your name"), name)
  ->PageTest.click(Role(Button, "Sign in"))

let testSignInAndOut = () => {
  let room = signIn(app(), "ann")       // POST /login, a 303, then GET /
  Test.equal(room->PageTest.path, "/")
  room->PageTest.expect(Role(Heading, "Room"))
  room->PageTest.expect(Text("Signed in as ann"))
  let out = room->PageTest.click(Role(Button, "Sign out"))
  out->PageTest.expect(Role(Heading, "Sign in"))
  Test.equal(out->PageTest.cookies->Map.has("session"), false)
}

let testSearchAndAddANote = () => {
  let room = signIn(app(), "ann")
  // The form asks with hx-get on `input`; the answer goes into #results.
  let found = room->PageTest.fill(Any(Searchbox), "socket")
  let list = found->PageTest.within(Css(Id("results")))
  list->PageTest.expect(Role(Link, "WebSockets"))
  Test.equal(list->PageTest.count(Any(ListItem)), 1)
  // An hx-post whose 400 is swapped where hx-status says.
  let refused =
    room
    ->PageTest.fill(Label("Title"), " ")
    ->PageTest.click(Role(Button, "Add a note"))
  Test.equal(refused->PageTest.status, 400)
  Test.equal(refused->PageTest.text(Css(Id("note-error"))), "give a title")
}
```

- **Sessions:** `PageTest.visit(app, path)` is a new visitor, with no cookies, who opens `path` of the router `app`; every request goes through `Http.test`. `PageTest.goto(s, path)` is the same visitor at another address. Both ask as a browser that was given the address does, with no `HX-Request`.
- **Addresses** are read as a browser reads them, by `Url.parse` against the address of the page (or its `base`): of links, forms, redirects, requests of htmx and `visit`. So `path` is the address the browser shows, with `..` followed and what needs it percent-encoded, and a request is sent without the fragment. An address that names a host, or has another scheme, is outside the app. One no browser can read is a failure.
- **Finding:** an element is named by a `PageTest.locator`, and the constructors are written bare where a function of `PageTest` expects one (Language reference, section 7; D331).
  - `Role(role, name)` is the element with that role and that name, `Any(role)` one with that role whatever its name, `Label(name)` the form field with that name whatever its role, `Text(text)` the innermost element whose text holds `text`, and `Css(selector)` what a typed selector matches (`Css(Id("results"))`, `Css(AttributeIs("name", "file"))`; `Html.Css.Selector`, section 5). No selector is a string.
  - A `role` has ARIA's names: `Button`, `Link`, `Heading`, `Textbox`, `Searchbox`, `Checkbox`, `Radio`, `Combobox`, `Option`, `List`, `ListItem`, `Table`, `Row`, `Cell`, `Form`, `Navigation`, `Main`, `Region`, `Article`, `Dialog`, `Alert`, `Status`, `Img`, `Progressbar` and the others HTML's elements have, and `Other(name)`. An element's role is its `role` attribute, else what its tag and attributes give: an `a` with `href` is a `Link`, an `input` of type `search` a `Searchbox`, an `output` a `Status`.
  - An element's name is its `aria-label`, else what `aria-labelledby` points at; for a form field its `label`, then its `placeholder`, then its `title`; for an image its `alt`; else its text. A name must match whole, with its white space collapsed and its case kept.
  - `head`, `script`, `style`, `template`, an `input` of type `hidden` and an element with `hidden` are not searched.
  - An action, `text` and `within` need exactly one element: none, or two, is a failure that shows what is there.
- **Actions,** each of which returns the next session:
  - `click(s, locator)` follows a link, sends the form of a submit button, and checks a checkbox or a radio button;
  - `fill(s, locator, text)` sets an `input` or a `textarea`, `check` and `uncheck` a checkbox, `select(s, locator, option)` the `option` with that text, and `attach(s, locator, bytes, ~filename, ~contentType)` the file of a file field;
  - `submit(s, locator)` sends a form without a button.
  - A form is sent as a browser sends it: urlencoded, or multipart when its `enctype` says so or it holds a file, with its hidden fields. What a test filled in is kept in the session's page. The browser's own validation (`required`, `pattern`) is not run.
  - What goes with a form is HTML's "entry list": each line end as CR LF; nothing of a field that is disabled, by itself or by a `fieldset` around it (but not in the first `legend` of that); no disabled `option`, and for a `select` where none is `selected` the first that is not disabled; of radio buttons with one name, only the last that is `checked`; and an `input` that holds no number, date or color by its type sends what a browser makes of it. `Css(Checked)` and `Css(Disabled)` find the same.
  - An action on a disabled field, `fill` on a `readonly` one, and the choice of a disabled `option` are failures, since a visitor cannot do them.
- **Scope:** `within(s, locator)` is the session narrowed to one element: what is looked for after it is looked for inside. The page is still whole, and the session before it is still wide.
- **Checks and reading:** `expect(s, locator)` passes when at least one element is found and `expectNone(s, locator)` when none is; both return `unit`, so a check ends a chain, and a session that is checked in the middle is given a name. Anything else is `Test.equal` on what a session reads: `path` (the address, with its query), `status` and `response` (of the last answer), `text(s, locator)`, `count(s, locator)`, `find(s, locator)` (the nodes, as `Html.Node.t`), `html` (the page as it stands, an `Html.t`) and `cookies` (a map).
- **Failures:** every failure of `PageTest` stops the test, as `Test.equal` does; nothing in a chain is a `result`. It points at the line of the call in the test (the compiler gives the functions of `PageTest` the place of their call, as it gives `Test.equal`), and says what was looked for, what the page has of that role, the steps of the session so far and the last answer: `no button named "Sign up"`, then `buttons here: "Sign in"`, `steps: visit / > fill Label("Your name") > click Role(Button, "Sign up")` and `GET / answered 200`.
- **Cookies, redirects and CSRF** work as in a browser, with no function of their own.
  - A cookie an answer sets is kept and sent back by its `Path`, until its `Max-Age` or `Expires` has passed on the task's clock (`Time.withFixed`). `Domain`, `Secure` and `SameSite` are not looked at: a session is one site.
  - A 301, 302, 303, 307 or 308 is followed as a browser follows it, 20 times at most, for a request of htmx too: a 303, and a 301 or 302 of a `POST`, as a `GET` without the form, any other with its method and its form. An address outside the app ends the session there, with that address as its `path`.
  - A hidden field goes with its form and `hx-headers`, inherited ones too, with a request of htmx, so the token of `Http.Request.csrfToken` arrives by itself. No `Origin` is sent.
  - `fetch(s, request)` sends a request written by hand with the session's cookies and returns its `Http.response`; the page is not changed. It is for what a page cannot do: a form without its token, which must get a 403, or a stream read with `Http.Sse.events`. `setCookie(s, name, value)` returns the session with a cookie set.
- **htmx, what sends a request:** an action makes the events it makes in a browser (`click`, `submit`, `input` and `change`), and an element whose `hx-trigger`, or the trigger its tag has without one, waits for that event, on itself or from inside it, sends its request.
  - `load` comes when its element enters the page, with at most 20 requests in a row. `delay` and `throttle` are not waited for. `Every`, `Revealed`, `Intersect`, `Event(...)` and a trigger with `from:` never come by themselves: `trigger(s, locator, t)`, with a `PageTest.event` (`PageTest.Revealed`), makes one come (D387).
  - The request is the one htmx 4 sends: the method and path of `hx-get` to `hx-query` (or `hx-action` and `hx-method`), the values of the form around it by htmx 4's rules, `hx-include`, `hx-vals` and `hx-headers`, what `:inherited` and `:append` pass down, and the headers `HX-Request`, `HX-Request-Type`, `HX-Source`, `HX-Target` and `HX-Current-URL`. `hx-boost` is followed, and `hx-confirm` is taken as answered yes.
  - A component (`Htmx.Component` of the package htmx) sends its `model` from the `data-model` of the nearest component root, which the page's own JavaScript does in a browser.
  - A click that does nothing `PageTest` can see, as on a button that has only `hx-on:` or `hx-live`, is a failure that says JavaScript is not run. It does not pass in silence.
- **htmx, where an answer goes:**
  - Every swap of htmx but `download`. A morph (`InnerMorph`, `OuterMorph`, `OuterSync`) ends as `InnerHTML` or `OuterHTML` does, but an element with `hx-morph-skip` stays as the page has it. What follows the swap in `hx-swap` (`swap:`, `settle:`, `scroll:`, `transition:`) is not read.
  - The place is `hx-target` (`this`, an id, `closest`, `find`, `next`, `previous`, a selector), cut by `hx-select`; `hx-status:<pattern>` changes it by the answer's status, the most exact pattern first; `<hx-partial>` and `hx-swap-oob` go to their own places. A 204 and a 304 are not swapped; a 4xx and a 5xx are. A selector is read back as far as `Html.Css.Selector` writes one; one written by hand (`Attr.custom`) that does not read is a failure that shows it.
  - Of an answer's headers, `HX-Retarget`, `HX-Reswap` and `HX-Reselect` are followed, `HX-Redirect` and `HX-Location` are opened as a page, `HX-Refresh` opens the page again, and `HX-Push-Url` and `HX-Replace-Url`, like `hx-push-url` and `hx-replace-url`, change `path`.
- **Not seen:** the JavaScript of htmx and of the page (`hx-on:`, `hx-live` and its state, `HX-Trigger` and events of your own), CSS, `hx-sync`, `hx-indicator`, `hx-preload`, the browser's history, and the swap `Download`. A connection of `hx-sse:connect` or `hx-ws` is not opened and a multipart answer is not followed part by part: streams are tested with `Http.Sse.events`, `Http.WebSocket.talk` and `Http.Multipart.parts`.
- **Pages are read as trees,** not as text: a session reads the `Html.t` of an answer made with `Http.html` through `Html.nodes` (section 5), and there is no HTML parser. What `Html.raw` holds is not searched, and a failure to find says so when the page has raw parts. An answer with another body (text, JSON, a static file) is no page: its `status` and `response` read, and looking for an element in it is a failure that says so.
- **The same words for `Ui`:** the tests of a `Ui` tree (M8) use the names and meanings of `click`, `fill`, `check`, `uncheck`, `select`, `within`, `expect`, `expectNone`, `text` and `count`, the locators `Role`, `Any`, `Label` and `Text` with the same roles and rules for a name, and the same shape of failure. What only the web has (`visit`, `goto`, `Css`, cookies, `fetch`, `trigger`) is `PageTest`'s alone.

### Formal models

`Formal` checks product rules against the code that runs in production (D267). A model is a state, the actions that change it, and one function `step: ('s, 'a) => result<'s, 'e>` that either moves to a new state or rejects the action. `Formal.verify` starts from one state, tries every action of a list in every state it reaches, as TLC does for TLA+, and checks rules written as plain functions. It is an exhaustive check of a small world, not a proof for every size: every report says how far it went, and never says "verified" without its bounds. `Formal.sample` checks the same rules on a model too big for that, with random runs from a fixed seed, and its report says it is a sample.

```rescript
// Door.test.hex
let actions = [Open, Close, Lock, Unlock]

let status = (d: Door.t) => if d.shut { "Shut" } else { "Open" }

let verifyDoorRules = () => {
  let report = Formal.verify(
    ~init=Door.make(),
    ~actions,
    ~step=Door.step,
    ~always=[("a locked door is shut", d => !d.locked || d.shut)],
    ~moves=[("only an unlocked door opens", (d, a, after) =>
      switch (a, after) {
      | (Open, Ok(_)) => !d.locked
      | _ => true
      })],
    ~reach=[("the door can be locked", d => d.locked)],
    ~alwaysReach=[("the door can still open", d => !d.shut)],
    ~title="Door",
    ~status,
  )
  Test.golden("Door.spec", Formal.page(report))
  report
}
```

```rescript
// test files only. Also an opaque report<'s, 'a, 'e>: the states found, how
// each was reached, and what the run found, which verify and sample return.
type kind =
  | Always         // a rule of ~always is false in a reached state
  | Move           // a rule of ~moves is false for a step tried
  | Reach          // no reached state makes a rule of ~reach true
  | ReachMove      // no step tried makes a rule of ~reachMove true
  | AlwaysReach    // from a reached state, no state where a rule of
                   // ~alwaysReach is true can be reached
  | Panic          // step, a rule, ~within, ~canon, ~symmetry or ~column panicked
  | TooManyStates  // the run needed more than ~maxStates states
  | Symmetry       // ~symmetry gave a reached state the key of another
                   // that a rule, step, ~within, ~status or a view tells
                   // apart from it
  | NeverAccepted  // step accepted an action constructor in no state, and
                   // ~neverAccepted does not list it
  | Expected       // a pair of ~expect matched no problem found

type problem = {
  rule: string,          // the rule's name; "step", "~within", "~canon", "~symmetry", "~column" or "~maxStates";
                         // the constructor for NeverAccepted; the pair's name for Expected
  kind: kind,
  steps: int,            // how many actions the trace has
  trace: array<string>,  // each action as Show writes it, from the start
  state: string,         // where it happened; for a step, the state before it
  message: string,       // the whole problem in words, as verify prints it:
                         // its trace with what each step changed, and the
                         // trace as a call of Formal.replay
}

type bounds = {
  states: int,                  // states stored
  steps: int,                   // calls of step
  depth: int,                   // every state up to this many steps was checked
  levels: array<int>,           // states first reached at each depth
  complete: bool,               // every reachable state within ~within was checked;
                                // false for a sample
  maxDepth: option<int>,
  maxStates: int,               // 0 for a sample, which has no ~maxStates
  neverAccepted: array<string>, // action constructors step accepted in no state
  runs: option<int>,            // a sample's ~runs, None for verify
  seed: option<int>,            // a sample's ~seed, None for verify
  symmetry: bool,               // verify was given ~symmetry: states and levels
                                // count one state per key
}

// where replay stopped
type rejection<'s, 'a, 'e> = {
  at: int,     // which action of the sequence, 1 for the first
  state: 's,   // the state it was tried on
  action: 'a,
  error: 'e,   // what step returned
}

// the first difference follow found in one sequence
type difference = {
  steps: int,              // how many steps of the sequence were sent before it
  trace: array<string>,    // those steps, each as Show writes it
  state: string,           // the model's state then
  probe: bool,             // a probe: an action the model rejects there
  action: string,          // the action sent, as Show writes it
  model: string,           // what ~expect said must be observed
  system: option<string>,  // what ~send gave; None when it has no door for it
  message: string,         // the whole difference in words, as follow prints it
}
```

The functions, where an argument written `=?` may be left out:

```
Formal.verify: (
  ~init: 's,
  ~actions: array<'a>,
  ~step: ('s, 'a) => result<'s, 'e>,
  ~always: array<(string, 's => bool)>=?,
  ~moves: array<(string, ('s, 'a, result<'s, 'e>) => bool)>=?,
  ~reach: array<(string, 's => bool)>=?,
  ~reachMove: array<(string, ('s, 'a, result<'s, 'e>) => bool)>=?,
  ~alwaysReach: array<(string, 's => bool)>=?,
  ~within: 's => bool=?,
  ~maxStates: int=?,
  ~maxDepth: int=?,
  ~canon: 's => 's=?,
  ~symmetry: 's => 's=?,
  ~neverAccepted: array<string>=?,
  ~expect: array<(string, int)>=?,
  ~status: 's => string=?,
  ~views: array<(string, 's => string)>=?,
  ~column: 'a => string=?,
  ~screen: 's => string=?,
  ~title: string=?,
  ~statusDoc: 's => option<string>=?,
  ~actionDoc: 'a => option<string>=?,
  ~errorDoc: 'e => option<string>=?,
) => report<'s, 'a, 'e> where 's: Hash, 's: Eq, 's: Show, 'a: Show, 'e: Show

Formal.sample: (
  ~init: 's,
  ~actions: array<'a>,
  ~step: ('s, 'a) => result<'s, 'e>,
  ~always: array<(string, 's => bool)>=?,
  ~moves: array<(string, ('s, 'a, result<'s, 'e>) => bool)>=?,
  ~within: 's => bool=?,
  ~canon: 's => 's=?,
  ~neverAccepted: array<string>=?,
  ~status: 's => string=?,
  ~views: array<(string, 's => string)>=?,
  ~column: 'a => string=?,
  ~screen: 's => string=?,
  ~title: string=?,
  ~statusDoc: 's => option<string>=?,
  ~actionDoc: 'a => option<string>=?,
  ~errorDoc: 'e => option<string>=?,
  ~runs: int=?,    // 1000
  ~steps: int=?,   // 50
  ~seed: int=?,    // 0
) => report<'s, 'a, 'e> where 's: Hash, 's: Eq, 's: Show, 'a: Show, 'e: Show

Formal.values: (~ints: array<int>=?, ~strings: array<string>=?) => array<'a>
  where 'a: Values.Values    // Values.all, for ~actions
Formal.symmetric: array<Symmetry.group> => ('s => 's)
  where 's: Symmetry.Rename  // Symmetry.key, for ~symmetry

Formal.problems: report<'s, 'a, 'e> => array<problem>
Formal.bounds: report<'s, 'a, 'e> => bounds

Formal.replay: (
  ~init: 's,
  ~step: ('s, 'a) => result<'s, 'e>,
  ~actions: array<'a>,
) => result<'s, rejection<'s, 'a, 'e>>

Formal.table: (
  report<'s, 'a, 'e>,
  ~status: 's => string=?,
  ~only: 'a => bool=?,
) => string
Formal.diagram: (
  report<'s, 'a, 'e>,
  ~status: 's => string=?,
  ~label: 'a => string=?,
  ~only: 'a => bool=?,
) => string
Formal.paths: (report<'s, 'a, 'e>, ~status: 's => string=?) => array<array<'a>>
Formal.page: (
  report<'s, 'a, 'e>,
  ~title: string=?,
  ~status: 's => string=?,
) => string
// these four: where 's: Hash, 's: Eq, 'a: Show, 'e: Show

Formal.follow: (
  report<'s, 'a, 'e>,
  ~start: () => 'x,
  ~send: ('x, 'a) => option<'o>,
  ~expect: ('s, 'a, result<'s, 'e>) => 'o,
  ~status: 's => string=?,
) => array<difference>
// where 's: Hash, 's: Eq, 's: Show, 'a: Show, 'e: Show, 'o: Eq, 'o: Show
```

- **Search:** breadth first from `~init`, keeping each state reached once, with the state and action it was reached from, so each trace is a shortest one. States are the same when `==` says so; `Map` and `Set` compare by their contents, whatever order they were filled in (D267 (f)). A step that returns `Error` leaves the state as it was and adds nothing. A wide level of the search is checked on several of the machine's cores and merged in the order of the search, so the report is the same, to the byte, whatever their number (FV16c).
- **Rules,** each a name and a function, all optional (D267 (d), (l)): `~always` holds in every reached state; `~moves` holds for every step tried, `(before, action, what step returned)`, rejected ones too, which is where access rules live; `~reach` is true in at least one reached state; `~reachMove` is true for at least one step tried, so that a rule `if A then B` is not passed only because `A` never happened; `~alwaysReach` can still be reached from every reached state: from each, some state where it is true can be reached in zero steps or more, so that no state is a dead end (an order that can still finish, money that can still come back). One run reports every rule broken, each once, with its own shortest trace; for `~alwaysReach`, the trace to the nearest state from which no state where it is true can be reached. A name in both `~always` and `~moves` is one rule with a state part and a step part: it is reported once, with the shorter of the two traces. A rule of `~alwaysReach` counts as a rule of its own, even when its name is also in `~always` or `~moves`.
- **Within the bounds:** the world is the actions in `~actions` and the states they reach. A state outside `~within` is checked by every rule but not expanded, which keeps a clock or a counter finite. `~maxDepth=n` checks every state up to `n` steps and expands none at that depth: the run passes when no rule is broken, but when a state at that depth was left unexpanded it is not `complete`, and every text says "every state up to n steps" (D267 (k)). `~maxStates` (1,000,000 when not given) is how many states may be stored; a run that needs more stops and fails with a `TooManyStates` problem that says up to which depth every state was checked, and to shrink the world or pass `~maxDepth` (D267 (i), (n)).
- **The world by its type:** `Formal.values(~ints, ~strings)` gives every value of the action type its annotation names, for `~actions`, as `Values.all` does (section 3): `let actions: array<action> = Formal.values(~ints=[1, 2])`. Constructors come in the order they are declared and, within one, the first field changes slowest, so the order of `~actions`, of the table's columns and of the actions in the player follows the type. The type and every type inside it need `@deriving(Values)`, written where it is declared, in the production module; a type inside without it is a compile error that names it. Values are chosen by type only (D267 (ai)): every `int` takes each of `~ints` and every `string` each of `~strings`, and a type that holds an `int` or a `string` whose list is empty panics with what to pass, so a constructor is never dropped silently. A place that needs other values than the rest is composed by hand from the values of the type inside it: orders `[1, 2]` times every request is `let requests: array<orderRequest> = Formal.values()` and `[1, 2]->Array.flatMap(o => requests->Array.map(r => OnOrder(o, r)))`, beside sessions whose members are `[7, 8]`. There are no attributes on the type for it.
- **Interchangeable ids by value:** `Formal.symmetric(groups)` returns a key for `~symmetry` from the ids that are interchangeable, as `Symmetry.key` does (section 3): `~symmetry=Formal.symmetric([Symmetry.ids(members), Symmetry.ids([Order(1), Order(2)])])`. The state's type and every type inside it need `@deriving(Symmetry)`, written where each is declared, in the production module; a type inside without it is a compile error that names it. Which ids are interchangeable is said in the test file alone, by their values, so the production types carry no attribute for it. An id needs a type of its own (`type mbid = Mb0 | Mb1 | Mb2`, `type order = Order(int)`): an `int` that is an id cannot be told from a count, so `Symmetry.ids` refuses a value of a built-in type, and a model whose ids are plain `int` wraps them first. A value in two groups, a group whose type the state cannot hold and two types of the group's name inside the state panic with what to change, when `Formal.symmetric` is called. The key makes every renaming of a state one form; it does not make the model symmetric: the ids must still be ones that `step`, every rule, `~within`, `~status`, each view and `~actions` treat alike, which the checks of `~symmetry` look for.
- **`~alwaysReach` within the bounds:** a state that was not expanded (outside `~within`, at `~maxDepth`, or left when `~maxStates` stopped the run) has steps nobody tried, and so has a state with a step to a state that was not stored; each is taken as able to reach a goal. A rule of `~alwaysReach` is broken only when that is certain within what was explored. It is checked by one search back from the goals over every step accepted, which `verify` tries a second time for it: a run without `~alwaysReach` stores no steps and pays nothing.
- **`~canon`** is applied to every state before it is compared and stored, so the rules see what it returns; `~moves` and `~reachMove` see what `step` returned. It forgets what no rule reads, such as the effects of the last step in a state that is the pair (state, effects). It must not rename ids: the state stored is `canon(step(s, a))`, so the next action of a trace would name the ids by their new names, and the trace would not be a run of `step` from `~init` (its `replay:` line rejected, or accepted and ending elsewhere; `paths`, `follow` and the player wrong with it). Interchangeable ids are `~symmetry`'s.
- **`~symmetry`** (D267 (al)) gives a state its *key*, for ids that are interchangeable, such as fresh ids that no rule, action or status names. Two states with one key are explored once: the first state found with a key, in the order of the search, stands for every state of it, and is what is stored, checked, shown, given to the readers and stepped from, exactly as `step` and `~canon` made it. The key is only compared, never shown or stepped from, so every trace is a run of `step` by construction, and a key need not be one canonical form per class: one that leaves two forms of one class apart only costs states. `Formal.symmetric` makes the key from the ids by value (below); a key can also be written by hand: rename the ids in an order the state decides (by the ticket each holds, free ones last), and return the state as it is when the renaming changes nothing, so that it shares its memory. Either is sound when `step`, every rule, `~within`, `~status`, each view and `~actions` treat the ids it renames alike; then a rule holds in every reachable state exactly when it holds in every state stored. Two checks catch a key that is not, so that it cannot hide a broken rule silently: every state left out for its key that is not the state stored for it (a *merged* state) is checked with the rules of `~always` still pending, and one broken (or panicking) there that holds in the state stored is a problem; and the first 64 merged states, then every 1024th, are compared with the state stored by `~within`, by how many of `~actions` `step` accepts, by `~status` and by each view, and a difference is a problem (`step`, an action or the status that names one of the ids). Both are a `Symmetry` problem whose rule is `"~symmetry"`, reported once, with the trace to the merged state, both states, and that a key may only rename what those treat alike; a panic in `~symmetry` is a `Panic` problem, as one in `~canon` is. The keys of the merged states' successors are not compared, since a key that is not canonical would give false alarms. Steps from a merged state are never tried, so neither check sees a rule of `~moves` or `~reachMove`, a witness of `~reach`, or a difference that only shows a step or more later, nor a difference in a merged state outside the sample; a witness true only in merged states is reported as never reached. `~alwaysReach` searches back over each step as leading to the state stored for its result's key, which is sound under the same condition; `table`, `diagram` and the page draw the status after each step as `step` made it, and `paths` and `follow` stay runs of `step` (see `Formal.paths`). A run with `~symmetry` says so: its first line says `up to ~symmetry` after what it covered (`checked every reachable state up to ~symmetry, 98 states and 639 steps`, or `every state up to 3 steps, up to ~symmetry`), as do the page, every text that says what the run covered, `bounds.symmetry`, `"symmetry": true` in the bounds of `hex verify --json` (absent without), and the chip of the player. Without `~symmetry` nothing changes. `Formal.sample` has no `~symmetry`.
- **Panics:** a panic in `step`, a rule, `~within`, `~canon` or `~symmetry` is a `Panic` problem with the trace to it and the panic's message; the step is then taken as rejected and the run goes on. A panic in `~column` is one too, without a trace (see Columns). Only a run that panics pays for this: it runs a second time, each state inside `Task.isolate`.
- **Actions never accepted:** a constructor of `~actions` that `step` accepted in no state is listed in `bounds.neverAccepted`, and for `verify` it is a `NeverAccepted` problem, also in a run that is not complete, with the message "action Kick is never accepted: step rejected it in every reachable state. List it in ~neverAccepted if no state should accept it; otherwise the world may be too small, or a guard wrong" (D357 (b), changing D267 (m)). `~neverAccepted` lists the constructors no state should accept, such as an action only a planted bug accepts; a constructor listed may still be accepted, so a bug matrix needs nothing more, and a name that is no constructor of `~actions` panics, saying to check its spelling. A run whose `~expect` has a pair does not check this (D359 (C)): it is a run of a planted bug, often cut at its deepest problem, and reaching every action is the check of the fixed design. For `sample`, which does not try every state, one not listed is a warning, printed and on the page, and does not fail the test. The constructor is what `Show` writes before the first `(`, so a nested action such as `Browser(Login(..))` counts as `Browser`, whatever `~column` gives.
- **Expected problems** (D357 (a), FV35): `~expect` lists the problems a run of `verify` should find, for a bug planted in `step`, so that a bug matrix is a model check. Each pair is a name, of a rule, a witness, or `"step"` for a panic in `step`, and the steps of its problem: the length of its trace, 0 for a witness never reached. A problem a pair matches by name and steps is not in `problems`, and the report keeps it for the readers: the first line says `1 of 27 rules broken, as expected`, or `6 of 27 rules broken (5 as expected)` when only some were, and the same for witnesses not reached; the problem is printed, as output is (held when the test passes), with its first line ending `, as expected`; the page gives the rule's result as `broken after 3 steps, as expected` and the problem under `## Expected problems`; the player shows it in Problems without the mark of a problem. A pair that matches no problem is an `Expected` problem: `rule "x" was expected broken after 3 steps, but holds` (for a witness `..., but is reached`, for `"step"` `step was expected to panic after 3 steps, but did not`); when a problem of that name was found with other steps, the `Expected` problem takes its place, its message the expectation followed by the problem (`..., but rule "x" is broken after 4 steps:` and its trace). So a model check with `~expect` passes when and only when the run found what was expected. A name that is no rule or witness of the run, nor `"step"`, panics before the run, saying to check its spelling. An empty `~expect` expects no problem. `sample` has no `~expect`: its traces are shortened, not shortest.
- **A model check is a `verify...` function** (D267 (c)): it takes nothing and returns the report, and `hex test` runs it as a test, with `-run`, `-v`, `-cover` and `-release` as for any test. It fails when the report has a problem, as well as on a failed check or a panic in it, so a check cannot pass by forgetting to look at the report. Its own failure is one line that says how many problems the report has and names their rules; the problems themselves are what `verify` printed above it. Its body is the call of `Formal.verify` (or `Formal.sample`), or a `let report = ...`, the goldens drawn from it, and `report` last. A type of the report that nothing fixes, such as the error of a `step` that never rejects, is `unit`, as in a test. A function of another type with that name is an error in a test file, and an ordinary function anywhere else. `Formal.verify` called in a `test...` function works too, but fails nothing by itself: that test needs `Test.equal(Formal.problems(report), [])`, whose diff shows the problems' `message`s. A model check is written as a `verify...` function.
- **Output:** `verify` prints, with `Console.log`, one line with its bounds (states, steps, and "every reachable state" or "every state up to n steps"), how many rules hold and witnesses were reached, the warning of a sample, and each problem with its numbered trace (FV14). Each step of a trace shows, beside its action, what it changed in the state, read from what `Show` writes for the state before and after it: `path: old → new` for a value, with a field by its name, nested ones joined by `.`, a tuple position as `.0`, an array element as `[i]` and a `Map` entry by its key (`stock["apple"]`); `+ x` and `- x` for what an array or a `Set` gained and lost, and a `Map` entry added or removed; a variant whose constructor changed as one value. A value longer than 60 characters is cut with `...`; an action too long for the column, or changes too long for one line, put the changes under the action, one a line. A step that changed nothing says `no change`, and one whose change `Show` does not write (`<hidden>`) says so. A state `Show` writes in a form of its own (an `impl Show`) is shown whole after the step, as `now: ...`, cut. For a step problem, the last step shows what `step` returned: its changes, `rejected: <error>`, or `panicked`. Then the state, as `Show` writes it on one line, or, when that line would pass 80 columns and the state reads as a record or a tuple, one field a line under it, as the player shows it (FV39). Under the state, one line gives the trace as a call to paste into a test, `replay: Formal.replay(~init, ~step, ~actions=[...])`, with each action as `Show` writes it, laid out as `hex fmt` lays out a call when it is long. Only the states of the traces printed are shown, so a run that finds no problem pays nothing for this. That first line is shown whether the run passes or not (D267 (p)): it is the only place that says how far a passing check went, so it stays when the output of passing tests is hidden.
- **`Formal.sample`** (FV15, D267 (aa), (ab)) is for a model too big for `verify`. It takes the arguments of `verify` but `~reach`, `~reachMove` and `~alwaysReach`, which need every state, and `~maxStates` and `~maxDepth`; then `~runs` (1000 when not given), `~steps` (50) and `~seed` (0). Each run starts at `~init` and takes up to `~steps` steps. In each state it stands on, every action of `~actions` is tried with `step`, as `verify` tries them on a state it expands: each step tried is checked with `~moves` and each state an accepted step reaches with `~always`, and a panic is a `Panic` problem as there. Then one of the accepted steps is taken, each as likely as the others, and the run goes on from its state; a state with no accepted step, or outside `~within`, ends the run, checked but not expanded. States are compared and stored through `~canon` as in `verify`, each once, so a state the runs met again is not tried again. The random numbers come from a generator written in `Formal` and seeded by `~seed`, so a call makes the same runs, and prints the same text, on every platform and with both backends. A `~runs` or `~steps` below 1 is a mistake of the caller: `sample` panics with a message that names the argument and says to pass 1 or more. Each rule broken is reported once, with a trace made short before it is reported: steps are dropped from the trace that found it, in chunks and then one at a time as delta debugging does, while the rest still replays from `~init` without a rejection and ends in the same problem of the same rule (its last state breaks the rule of `~always`, its last step the rule of `~moves`, or the same call panics with the same message), and steps that come back to a state the trace was in are dropped too; at most 1000 sequences are tried for a problem. The shrunk trace is the one the report keeps, so it is what the problem's message, the `replay:` line, the page and `hex verify --play` show. Nothing is saved (D267 (ab)): the fixed seed finds the problem again, and the `replay:` line goes into a test. The report is the one `verify` returns, never `complete`, with `runs` and `seed` in its bounds: a `verify...` function may return it, and `hex test`, `hex verify`, `--json` and `--play` read it as they read any report. A state the runs only looked at is drawn as a state at the `~maxDepth` frontier is. The first line it prints says how many runs of how many steps from which seed, and how many states and steps they met, never "verified" or "every reachable state": `Formal.sample checked 1000 random runs of up to 50 steps (seed 0), 1966 states and 93296 steps: 3 rules hold in them`, or `1 of 3 rules broken`. A rule that holds in a sample held in every state those runs met, and says nothing of the others.
- **Purity is not checked** (D267 (h)): if `step` or a rule reads the clock, a file, a database or the network, or draws a random value, what `verify` reports says nothing about production, and no tool tells you.

`Formal.replay` runs one sequence of actions written by hand from `~init` and gives the last state, or the first action `step` rejected; it needs no report, and a panic in `step` is not caught. `table`, `diagram`, `paths` and `page` read a report and return text or data, so that they can go into `Test.golden`; `follow` reads one to check a system against it:

- **Status:** `table`, `diagram`, `paths` and `page` draw by a status, which names the status of a state; many states share one (an order's status, not its total). It is the `~status` given to `verify`, which the report keeps, or the one given to the function, which wins (D267 (w)). With neither, `table`, `diagram` and `paths` panic with a message that says to pass `~status` to `Formal.verify` or to the function, and, when the report has views, names them and says that a view's function can be passed as `~status`; `page` then has no table and no diagram but those of its views. A *move* is a status before, an action constructor (what `Show` writes before the first `(`) and a status after, for a step accepted in a state that was expanded. They try every action again on each expanded state, as `verify` did; a panic in `step` or `~canon` is caught as there, and one in `~status` is not.
- **Views** (D267 (y)): a model of several machines in one state, such as an app that keeps many orders and sessions in a `Map`, has no one status. `~views` gives `verify` several, each a name and a function, in an order: `~views=[("order 1", app => statusOf(app, 1)), ("session s1", app => sessionOf(app, "s1"))]`; `~status` stays for a model of one machine, and both may be given. The report keeps them for `page`, `hex verify`, `--json` and `--play`, which draw a table and a diagram for each view, by its function. A view is drawn by its own rule (D267 (z)), because it is one part of the state and most steps belong to another machine: drawn as `table` and `diagram` draw a `~status`, nearly every cell of a view would hold its own row's status and every status would have an arrow to itself. So a view draws only its *moves*: the steps accepted in an expanded state that change the view's status, by its function. A step that leaves the view's status as it was is not drawn, even one of that view's machine (adding to a cart): by the status alone it cannot be told from another machine's. Rejections and panics are not drawn in a view, because a rejection cannot be said to belong to one view; the player still shows them in its actions section, and a panic is still a problem of the report. A view's column is named by the action's *constructor path*: every constructor in what `Show` writes for the action, in order, joined by one space, without the values they carry, so `Browser("s1", OnOrder(1, Checkout))` is `Browser OnOrder Checkout`. A constructor is a name that starts with an upper case letter, outside a string or a character literal (`Say("Hello (World)")` is `Say`); `Map.fromEntries` and `Set.fromArray`, how `Show` writes a `Map` and a `Set`, and the floats `NaN` and `Infinity` are not constructors, and `Some` and `None` are (`Pick(Some(1))` is `Pick Some`). An action with no constructor (an `int`, a `string`, a record) is named as `table` names it, and `~column` names every action otherwise (see Columns). The columns are in the order first met in `~actions`, and a column none of whose steps moves the view is left out; a view nothing moves has a table with no action column. A cell has the statuses its column's steps moved the view to from that row, as `to A, B`, and is otherwise empty. The diagram has one arrow per pair of different statuses a move went between, labelled with the constructor paths, and no arrow from a status to itself; `[*]` into the first status and the arrows to `[*]` are drawn as `diagram` draws them. `~status`, and `table`, `diagram` and `paths`, keep their rule, also when given a view's function as `~status`. Two views of one name, or a view with an empty name, are a mistake of the caller: `verify` panics with a message that names it. `verify` draws nothing itself, so views cost `hex test` nothing; what draws them tries every action again once, for all of them together.
- **Screens** (D358 (c)): `~screen`, given to `verify` or `sample`, names the *screen* of a state, a high-level map of an app whose root reducer joins several models: `~screen=app => switch userOf(app, "b1") { | Some(_) => "Trail" | None => "Session" }`. Only the player draws it (below); what `verify` prints, the page, `hex verify` and `--json` do not change. It is drawn as a view is (see Views): only the steps accepted in an expanded state that change the screen, with no arrow from a screen to itself, but a move is named by the *last constructor* of the action's constructor path (`Browser("b1", Login(1))` is `Login`), so that the map stays short; the table's columns are named the same, whatever `~column` gives. A screen whose name is the name of a module that has a model check is a link to that check's page (the first in that module). The report keeps the function as it keeps `~status`; the player tries the steps again for it on their own, so a run pays nothing for it.
- **Columns** (D357 (c), FV37, changing D267 (z)): `~column`, given to `verify` or `sample`, names the column of each action, for a world whose actions hold an id as a constructor: by constructor path, `BounceSpike(Mb0)` to `BounceSpike(Mb3)` are four columns of a view (`BounceSpike Mb0`, ...), and by constructor, `Browser("s1", OnOrder(1, Checkout))` and `Browser("s1", Login(7))` are one (`Browser`). With `~column=a => ...`, the actions given one name are one column, in the order first met in `~actions`, in the table of `~status` and in each view, where a column that never moves the view is still left out. The readers name an action by it: the arrows of `diagram` (its `~label` wins), the `action` of `moves` in `--json`, the page's `## Actions` and `actionDocs`, where a name's meaning is that of the first of its actions that has one, and in the player the groups of the actions and of the steps' branches (`grouped by ~column`), the columns of the tables and their links, each of which takes the first action of its column, as before. What counts the actions by constructor stays so: `bounds.neverAccepted`, `~neverAccepted` and its warning, `paths` and `follow`; and the screens of `~screen` keep the last constructor. `verify` calls it once per action, before the run, and the report keeps the names; a panic in it is a `Panic` problem whose rule is `"~column"`, `~column panicked on action Kick(1): ...`, with no trace, and that action keeps the column it has without `~column`. Without `~column` nothing changes.
- **Meanings** (D267 (j), (x), (aq)): `~statusDoc`, `~actionDoc` and `~errorDoc`, given to `verify` or `sample`, say what the statuses, actions and errors the page names mean, for a reader who does not read the code. Each returns the doc of a state, an action or an error, or `None`; `Formal` asks for no trait of them and knows nothing of doc comments, and the core module `Doc` gives them from the doc comments of the constructors (section 3): ``~status=((s, _)) => `${status(s)}` ``, `~statusDoc=((s, _)) => Doc.of(status(s))`, `~actionDoc=Doc.of`, `~errorDoc=Doc.of`. The *meaning* is the first paragraph of the doc, up to its first blank line, its lines joined with one space and trimmed; `None`, or an empty paragraph, is no meaning. A status's meaning is found by the text `~status` gives (the one the page draws by), from the first stored state with that status; an action's by the name the table's columns use (its constructor, or what `~column` gives), from the first action of `~actions` with that name for which `~actionDoc` gives one; an error's by the text the table writes after `rejected:`, from the first error met with that text for which `~errorDoc` gives one. Views have no meanings of their own. The report keeps the functions, as it keeps `~status`, and the readers call them as they try the steps again to draw, so a run pays nothing for them and `explore` never calls them. They show on the page and so in `hex verify`, in `--json` and in the player (below); what `verify` prints, `table`, `diagram`, `paths` and `follow` do not change. Without them the page and the player are as they were, and `--json` has the three fields `null`.
- **`Formal.table`:** a Markdown table with a row per status, in the order first reached, and a column per action constructor, or per name `~column` gives (see Columns), in the order of `~actions`. A cell has every outcome the pair had, each once and grouped: `to` with each status a step was accepted into, in the order first met, then `rejected:` with each error as `Show` writes it, in the order of that text, then `panicked`, as in `to AwaitingPayment; rejected: LoginRequired, NotAllowed`. Two outcomes in one cell are kept: they show that the status alone does not decide the action. A cell left empty is a pair never tried, which is not the same as rejected: no state of that status was expanded. `~only` keeps the columns of the actions for which it is true: when the actor is part of the action (`Checkout(Member(1))`), one table per actor reads better than one where almost every cell has `NotAllowed`.
- **`Formal.diagram`:** a Mermaid `stateDiagram-v2`: `[*]` into the status of the first state, one arrow per pair of statuses a step went between (a step that stays in its status included) with the names of its actions joined, and an arrow to `[*]` from a status that no accepted step leaves for another status, when every state of it was expanded. An action is named by its constructor, or by what `~column` gives, or by `~label` (to add who acts, say), which wins. `~only` draws the arrows of the actions for which it is true; an arrow to `[*]` still means that no accepted step of any action leaves the status, and is drawn only for a status that an arrow goes from or to. Each status is a Mermaid state name, so it is one word. The meaning of each status comes from doc comments on the constructors later (D267 (j)).
- **`Formal.paths`:** sequences of actions from `~init` that between them take every move at least once, each of which replays without a rejection. Each is the shortest trace to the first state with a move not yet taken, then that move and further moves not yet taken while there are any. With `~canon`, a sequence is a trace through the states as stored, as every trace `verify` prints is. With `~symmetry`, a step from a state stored leads to the state stored for its result's key; a sequence ends with a step whose result is another state than that one, its move taken, so that every sequence is a run of `step`, and a later sequence starts from a real trace. `follow` sends those sequences, and takes the state after such a last step as one not stored: it is not probed.
- **`Formal.follow`** (D267 (af)) checks that a system does what the model says, through its real doors: the gate between a model and the code that wires it to HTTP and a database. `~start` makes a fresh system that holds the report's `~init` (a router over a database in memory), once per sequence; `~send` sends it one action and gives what was observed, or `None` when the system has no door for that action; `~expect` gets the state before, the action and what `step` returned, before `~canon`, and says what must be observed. The sequences are those of `paths`, by `~status` or the one given to `verify`, with one difference: a report with views and no status is followed by every view at once, their statuses joined, so that a move is a change of any of them; with neither a status nor views, `follow` panics with a message that says what to pass. After each step, what `~send` gave is compared with what `~expect` says, by `==`. The sequences hold only accepted steps, so a door that goes around `step` would pass them: before each step of a sequence and after its last, in a state no earlier sequence probed (by `==` on the state as stored, after `~canon`), every action of `~actions` that the model rejects there is sent too, a *probe*, and compared the same way, with `~expect` given the `Error`; a probe does not move the model. `None` for an action the model accepts is a difference; for one it rejects, it is not. A sequence stops at its first difference, and `follow` returns one `difference` per sequence that differs, so a test is `Test.equal(Formal.follow(report, ~start, ~send, ~expect)->Array.length, 0)`, which compares only how many, since `follow` has already printed the shortest differences and the list can be long. It follows whatever the report reached: a state the report did not expand (outside `~within`, at `~maxDepth`, past `~maxStates`) is not probed, and a sequence past the states stored follows `step` and `~canon`. It prints one line, always, as `verify` does: `Formal.follow sent 6 sequences (19 steps) and probed 9 states with 41 rejected actions: the system did what the model says`, or `: 2 of 6 sequences differ`, with, before the colon, `(the report has 1 problem)`, `(the report is not complete: it checked only every state up to 3 steps)` or `(the report is a sample of ...)` when that is so. Then the two shortest differences, each with the steps before it and what each changed in the model, as a trace of `verify` shows them, the step or the probe, where the two sides differ (`model → system: saved.locked: false → true`, read from what `Show` writes for each, as the changes of a step are), or that the system has no door for it, and both sides whole. With `~canon`, the model's states are those stored, so `~canon` must keep what the system shows (forgetting the effects of the last step, as `~expect` still sees them in what `step` returned). A panic in `~start`, `~send`, `~expect` or `step` is not caught.
- **`Formal.page`:** one Markdown page: the title (its `~title`, or the one given to `verify`, or else "Formal model"); the line `verify` printed, with its bounds; each rule and whether it holds, each witness and whether it was reached; the warning of a sample for actions never accepted; each problem as `verify` printed it, with what each step changed and the `replay` call; the problems `~expect` matched, under `## Expected problems`; the table; and the diagram in a `mermaid` fence. Then one part for each view of `~views`, in the order given: a heading `## View: ` and the view's name, then its table and its diagram under `### Table` and `### Diagram`, drawn as a view is (see Views): only the steps that move it, in columns named by constructor path, or by `~column`. A report with views and no status has only those parts. With `~statusDoc`, `~actionDoc` or `~errorDoc` (see Meanings), sections `## Statuses`, `## Actions` and `## Rejections` come right before the table they explain, one for each function given, each a table `| Name | Meaning |` with every name of that kind the table has: its rows, its columns, and the errors its cells name in the order of their text; a name with no meaning has an empty Meaning cell, which is how a missing doc comment is seen, and a section with no names (a model that rejects nothing) is left out. With views and no status, `## Actions` and `## Rejections` come once, before the first view, with every action constructor (or name `~column` gives) and every error of the steps, and there are no statuses.
- **A run that was not complete** (`~maxDepth`, `~maxStates`, or a `sample`) is never drawn as if it were: `page` says so under its first line, `table` in a line under the table, and `diagram` in a `%%` comment, each with how far the run went; for a sample, that it is a sample of so many runs, and that statuses and steps the runs did not take may be missing.
- **`hex verify`** runs the model checks of the package, the same `verify...` functions `hex test` runs and nothing else, and writes a document instead of a test log (D267 (o)): on standard output, for each model check, the page `Formal.page(report)` writes, titled with the `~title` given to `verify` or else with the module and the function's name (`Order: verifyRulesHold`), and drawn with the `~status` and the `~views` given to `verify`. The pages come one after another, by test file, then in the order of the file, each the same each time, separated by an empty line. What `verify` prints is on the page, and is not printed again; what a check prints itself is dropped, and shown on standard error under its failure when it fails. A check that fails (`Test.equal`, `Test.fatal`, `Test.error`) or panics has no page: standard error names it, with its place, and its failure. A last line on standard error says how many model checks ran, how many reports had problems and how many checks failed. The status is 1 when a report has a problem or a check failed, so that it can be a gate, and 0 otherwise. Module names pick the model checks of those modules' test files (`hex verify Order Session`); a name whose test file has none is an error (status 2) that lists the modules with model checks. With no names and no model checks it says so on standard error, with status 0 (and `--json` writes a document with no checks). `--release` builds with LLVM, as `hex test -release` does (the default is Cranelift); in a workspace it runs for every member, each under a line `==> <member>` on standard error, or for one with `-p <member>`.
- **`hex verify --json`** writes one JSON document instead of the pages, for programs to read, the same each time (no times, no absolute paths); a workspace writes one per member, one a line. Its shape, with `version: 1`, may change before v0.1: `{"version": 1, "package": name, "checks": [...]}`, where each check is `{"module", "function", "title", "at", "holds", "summary", "bounds", "rules", "witnesses", "warnings", "problems", "statuses", "moves", "table", "diagram", "views", "statusDocs", "actionDocs", "errorDocs"}`. `at` is the place of the function (`src/Order.test.hex:12:5`); `holds` is whether the report has no problem; `summary` the line `verify` printed; `bounds` every field of `Formal.bounds`, `maxDepth` `null` when not given, and `runs` and `seed` `null` for `verify`, so that a sample can be told from a check, but `symmetry`, which is there (`true`) only for a run given `~symmetry`; each rule is `{"name", "kind", "holds", "result"}`, with `kind` the list it was given in, `"always"`, `"moves"`, `"always+moves"` or `"alwaysReach"`, and `result` what the page says (`"holds"`, `"broken after 2 steps"`); each witness `{"name", "kind", "reached", "result"}`, with `kind` `"reach"` or `"reachMove"`; `warnings` the texts of the page's warnings, such as actions a sample never saw accepted; each problem every field of `problem`, its `kind` as `Show` writes it; and, only in a check with problems `~expect` matched, `expected`, those problems in the same form. With a status, `statuses` is each status in the order first reached, `moves` each move once, `{"from", "action", "to"}`, in the order first met, `action` the name of its column in the table, and `table` and `diagram` the Markdown table and the Mermaid text, as `table` and `diagram` write them; without one, those four are `null`. `views` is each view of `~views`, in the order given, as `{"name", "statuses", "moves", "table", "diagram"}`, each of those four for that view's function, drawn as a view is (see Views): `moves` has only the moves that change the view's status, with `action` the constructor path (or what `~column` gives), and `table` and `diagram` are those of the page's part for the view; `[]` when there are none. Then `statusDocs`, `actionDocs` and `errorDocs` (see Meanings): `null` when the function was not given, else the names of the page's section, in its order, each `{"name", "doc"}`, with `doc` `null` for a name with no meaning; `statusDocs` is `[]` for a report with views and no status.
- **`hex verify --play`** serves a player of each model check, a page on which one clicks through the model with the real `step` (D267 (r), (s)): `hex verify --play [--port <n>] [-p <member>] [--release] [<Module>...]`. It builds the test program as `hex verify` does, with the model checks of the modules named, or all, and runs each `verify...` function once, as a subtest, to compute its report; a check that fails or panics is listed as unavailable with its failure, here and on standard error, and the others still play. It then serves the pages on 127.0.0.1 alone, on port 4173 or `--port <n>` (`--port 0` asks the system for a free one), writes `hex verify: playing <n> models on http://127.0.0.1:<port> (stop with Ctrl-C)` on standard error once it listens, and runs until it is interrupted, then exits with status 0; a port it cannot listen on is an error with status 1. `--play` with `--json` is a usage error (status 2), and so is `--play` at the root of a workspace with several members, without `-p`. The server keeps nothing: the trace is in the URL, `/<model>?t=0.3.5&at=2`, each number of `t` a position in the model's `~actions` counted from 0, from `~init`, and `at` how many of its steps were taken (0 is `~init`; without `at`, all of them), and each page replays it from the start through `step`, so a link can be shared and the browser's back button works. A page is about the state after `at` steps: its state, rules, actions, table and diagram. `<model>` is the function's name (`/verifyRulesHold`), or the module, a dot and the name when two modules have a check of that name. There is no copy of the explored graph and no limit on size: a page calls `step` as it is shown, and one can play past `~maxDepth` and out of `~within`. Every page has the same frame (FV29): a side bar on the left and the page on the right; on a page narrower than about 800 pixels the side bar is above the page. The side bar is a `<nav>` with the player's name, `hex verify --play`, and a link `Models` to `/`, then each model check, grouped under its module in the order they were found: a link to its page with its title, and a badge with its number of problems when it has any; a check that failed or panicked is listed with its function's name and the word unavailable. The link of the page shown, or `Models` on `/`, has `aria-current="page"`. `hex verify --play` tells the player the package's name (the member's, with `-p`), which the side bar shows above `hex verify --play`, and the title of every page is the page's title, ` - ` and that name (D358 (b)).
  - **`/`**, when a model check was given `~screen` (the first found, if several), opens on its screens (D358 (c)): the package's name as the heading, with that check's problems; a line on what the map shows, with a link to play the whole app (that check's page); a section `#screen` with a box per screen, in the order its table has them, the first marked `start`, each with its moves as `[Login] → Trail`, each screen a link to the page of the model check of the module of that name when there is one; then its diagram; and the dashboard below, folded under `All models (n)`. Without `~screen`, `/` is a dashboard: the heading `Models` and a line on what the player does; a row of number cards: the problems of every report and in how many models, how many rules hold of how many, how many witnesses were reached of how many, and how many models, and how many of them are unavailable when any is; then a card per model check, in a grid that wraps as the page narrows: its module and function, its title as a link to its page, a chip with `no problems`, `1 problem` or `2 problems` (a link to its Problems tab) or `unavailable`, and its bounds as its report says them, what it covered and how many states and steps (`every reachable state, 9 states and 48 steps`, `every state up to 10 steps, ...`, `1000 random runs of up to 50 steps (seed 0), ...`). The card of an unavailable check says why. No line joins the cards: the report does not say how the modules relate.
  - **A model's page** starts with a head: its title as `hex verify` titles it as the heading, beside it a chip with its problems as on `/` and one for how far the run went (`every reachable state`, `up to 10 steps`, or `a sample of 1000 runs`; with `~symmetry`, `every reachable state up to ~symmetry` or `up to 10 steps and ~symmetry`); under them, folded under `About this check`, its module and function and the line `verify` or `sample` printed (D358). Under it are four tabs, plain links in a `<nav>`, the one shown marked with `aria-current="page"` (links that load a page, so not ARIA tabs): **Play**, **Problems** (with a badge of the number of problems when there are any), **Rules** and **Map**. The tab is in the URL beside the trace, `/<model>?t=0.3.5&at=2&tab=rules`; without `tab`, or with one that is not `problems`, `rules` or `map`, the page is Play, whose URL has no `tab`. A tab's link keeps `t` and `at`. A link that stays on its tab keeps `tab` too (a cell of the Map tab's tables); a step, an action and a problem's trace lead to the Play tab. A bad `at` is said on the Play, Rules and Map tabs, and the Rules and Map tabs say in a line at which step of the trace the page stands. The page of an unavailable check has the head and why it is unavailable, and no tabs.
  - **Play** has, in two columns on a wide page and one under the other on a narrow one, the steps (`#trace`) on the left, and on the right the state (`#state`) and under it the diagram (`#diagram`) or the views (`#views`), when the model has them. The tables and the actions with their errors are on the Map tab, not here.
  - **The steps** (`#trace`, FV43, D358 (a)): when the trace is the trace of a problem or a witness (the same positions), a line that says whose, so that a shared link explains itself; links to the start, back, forward and the end, as plain text where they do not apply, and `step 2 of 3`; under them, the trace as a tree of numbered nodes: `start` (0), then each step that replays with its action, each a link to the page after it, with what it changed (as a trace that `verify` prints says it) as its tooltip, and how many actions `step` accepts in its state (`3 choices`). Under each node are its branches: every action of `~actions` that `step` accepts in that state, grouped by constructor (or by `~column`, see Columns) in the order of `~actions`, each a link to a new branch, the steps up to that node and that action, with what it would change as its tooltip (and, with `~actionDoc`, the meaning, which is also the tooltip of the group's name); the action the trace takes next from that node is marked and leads along the trace instead. An action that panics there is listed with its message, since that is a problem; rejected actions are not, since the Map tab lists them with their errors. The node the page stands on is marked (`aria-current="step"`) and open; the others are folded (`<details>`) and open to show their branches, and the nodes after it are dimmed as ahead. A node with no accepted action says so. A bad `at` (not a number, negative, or past the steps that replay) is said on the page, which then stands at the end of the part that replays. When the URL's trace cannot be replayed (a position that is not a number or not in `~actions`, or a step that `step` rejects or that panics), the page says at which step and why, keeps the steps before it, and links to the part that replays.
  - **The state** after the trace: its screen when `verify` was given `~screen`, then its status when `verify` was given `~status`, then the status of each view of `~views`, as `name: status`, in the order given; under the status, its meaning when `~statusDoc` gives one (see Meanings), from the state shown; and the state itself, one field a line when what `Show` writes reads as a record or a tuple (a tuple's fields numbered from 0), or else as `Show` writes it; and what the last step changed, as a trace that `verify` prints says it (`path: old → new`, `+ x`, `- x`). A state for which `~within` is false gets a note that `verify` checked such a state but did not expand it. When a rule of `~always` is broken or panics in this state, or a rule of `~moves` for the last step, a note names it, with a link to the Rules tab. With `~canon`, the player shows the states as `step` returns them and goes on from them, not from the form `~canon` stores: it plays what the code does, and `~canon` only decides which states the search takes as the same.
  - **The actions** (`#actions`), on the Map tab, after the line on where the page stands (FV43): every action of `~actions`, tried with `step` on this state, grouped by constructor in the order of `~actions` (by `~column` when it was given, and the section's line then says `grouped by ~column`), each group with how many of its actions `step` accepts. The groups with an action that is accepted or panics come first, those actions shown and the group's rejected ones folded after them under one line with how many and their errors; a group whose actions are all rejected comes after them, folded under its name, its count and its errors, and opens to show them (FV38). An accepted one is a link with a new branch: the first `at` steps of the trace and that action, so the steps that were ahead are dropped. It has what it would change as its tooltip; a rejected one is dimmed with the error `step` returned; one that panics says so with the message. With `~actionDoc`, a group has the meaning of its name (that of the first of its actions that has one) as the tooltip of its name and in a dim line under its actions, and each action has it in its tooltip, after what it would change; with `~errorDoc`, a rejected one's error has the meaning of that error as its tooltip, and under the groups the errors met on this state that have a meaning are listed once each, in the order of their text, with it. Without them the actions are as they were.
  - **The screen on Play**, when `verify` was given `~screen`: in place of the diagram or the views, a section `#screen` headed with the current screen, with the map of `/` and this state's screen marked `here`; the diagram or the views, when the model has them, are folded under it (`Status and views`). **The diagram on Play**, only when `verify` was given `~status` and no `~views`: the diagram the Map tab draws, alone, with the current status marked; when the current status is not a state of the diagram, a line says the report did not reach it. **The views on Play**, only when `verify` was given `~views`: a section `#views` with one small diagram per panel, one under the other, each headed by its name and its current status, with that status marked: first `status` for `~status` when it was given (`#view-status`), then each view in the order given (`#view-0`, `#view-1`, ...).
  - **Problems** (`#problems`): a card for each problem of the report, each problem `~expect` matched (marked as a witness is, its sentence ending `, as expected`), and each witness it reached, in that order: its name, a chip with its kind (`~always`, `~moves`, `~alwaysReach`, `~reach`, `~reachMove`, `panic`, `~maxStates`, `~symmetry`, `~neverAccepted`, `~expect`), the sentence the report says of it, its trace as a strip like the one of Play (`start` and each step, a link to the Play tab after that step of that trace, with what it changed as its tooltip as far as the trace replays), and a link to the Play tab that loads its trace. For a rule of `~always` or `~moves`, or a witness, the link (`play it`) loads the whole trace, with the page at its end, where the state names the rule broken. For a problem in a step that `step` rejects or panics on (a rule of `~moves` broken by a rejected step, a panic in `step`), it loads the trace to the state before that step (`play to the step before it, where Kick(1) fails`), where the steps show that action panicking, or the actions of the Map tab show it rejected, and the strip ends with that action, not a link. A problem with no trace (a witness never reached, `~maxStates`, an action never accepted) says so and has no link. A report with neither says so. The traces are those `verify` printed, through the states as stored: with `~canon` one may not replay through `step`, and the trace section then says where, as for any trace.
  - **Rules** (`#rules`): each rule, in the order given, with what the report says of it (`holds`, `broken after 2 steps`, `broken by step 1`, `panicked after 1 step`) and its kind; then, for a rule of `~always`, whether it holds in the state the page stands on, and for a rule of `~moves`, whether it holds for the step just taken, when there is one; a rule that panics says so. `~alwaysReach` is about the whole run, and is said to be. Then the witnesses of `~reach` and `~reachMove`, each `reached` or `not reached` as the report says, also about the whole run. A model with neither says it has no rules.
  - **Map:** first the actions (above), then the screens (`#screen`, as on Play) when `verify` was given `~screen`, then the lists of the page's sections `## Statuses`, `## Actions` and `## Rejections` (see Meanings), each an HTML table of names and meanings in a section of its own (`#meaning-statuses`, `#meaning-actions`, `#meaning-rejections`), for the functions given; then the table (`#table`) and the diagram (`#diagram`) at the width of the page, when `verify` was given `~status` and no `~views`; the views (`#views`) when it was given `~views`; a line saying there is nothing to draw otherwise.
  - **The table** on Map: the table `Formal.table` draws, as an HTML table, with the row of the current status marked (also in its header, with `aria-current`). A cell holds only the statuses its moves went to, or a dot when there is none; the errors `Formal.table` lists in a cell are its tooltip here, since the actions on Play say them for the state the page stands on, and a panic is still said. In that row, a status a cell goes to is a link when an action of that column that `step` accepts on this state leads to it: the link takes the first such action in the order of `~actions`, as the actions would, and stays on the Map tab (`tab=map`). A status no action reaches from this state is plain text, since the table is about the status and the page about one state; the other rows are plain text. When the current status is not a row (one can play past the bounds), no row is marked and a line says the report did not reach it. With the meanings, the heading of a row has its status's meaning as its tooltip, the heading of a column its name's, and a cell's tooltip has a line `Error: meaning` under `rejected: ...` for each of its errors that has one; the same in the `status` panel of the views.
  - **The diagram** on Map, after the table: the Mermaid text `Formal.diagram` writes, with a `classDef` and a `class` line that mark the current status when it is a state of the diagram, drawn by `mermaid.js`, loaded from a CDN with one module script, in light or dark as the system is (D267 (t)). Without the network it stays as its text.
  - **The views** on Map, in place of the table and the diagram (D267 (y)): a section `#views` with one small panel per view, side by side, wrapping as the page narrows; first one titled `status` for `~status` when it was given (`#view-status`), then each view, headed by its name, in the order given (`#view-0`, `#view-1`, ...). The `status` panel has the table and the diagram above, with the table's line on what it draws. A view's panel has the view's table and its diagram as the page draws them (see Views): only its moves, columns named by constructor path, or by `~column`; under the section's heading, one line says that a cell has where each action moves the view from each status, and a dot that it does not move it from there. Each panel has its own current row marked, its own links, and its own current status marked in its diagram; a link takes the first action of `~actions` that the column names, that `step` accepts on this state and that leads the panel's status (or view) to that status, as the actions would take it, and stays on the Map tab. One module script draws every diagram of the page.
- **The player's page** escapes everything a state, an action or an error prints. It is plain HTML with a small style sheet of its own, in light and dark as the system is, and one small script of its own: when a link of the same model is followed from inside a section (a step of the trace, an action, a cell of a table), that section stays where it was on the screen when the new page has it, instead of the new page starting at its top; a tab, a link of the side bar and the links of the Problems tab start the new page at its top. The layout is CSS grid and flex, with no script. Its one other request is the diagrams' script, only on a page that shows a diagram (the Play and Map tabs of a model with a status or views); the tables and everything else work with no network and no script, and a model with neither makes no other request. The player is the built-in module `FormalPlay`, written in Hex with `Http` and `Html`, which only the program `--play` builds loads: `hex test` and `hex verify` do not load it. The meanings of statuses, actions and errors (see Meanings) are escaped as the rest.

- **`hex verify --html <folder>`** writes the spec pages as HTML into that folder, with no server (D267 (r), FV28): `hex verify --html <folder> [-p <member>] [--release] [<Module>...]`. It runs the same model checks as `hex verify`. `index.html` lists them. Each other file is one model check, named with its function (or `Module.function` when two modules share a name), and is the page `Formal.page` writes, as HTML, followed by the graph the run stored: every stored state, and every action tried on a state that was expanded. An accepted action is a link to the stored state it reached (`#s-N` in the same file); a rejected one shows its error; one that panicked says so; a state the run did not expand says so and has no actions. Opening the file and following those links needs no server and no program, and does not call `step`: what can be opened is the copy of the graph the run stored, not a state past `~maxDepth`, outside `~within`, or never reached. A world of more than 35,000 stored states gets the page without the graph, with a line that says how many states there are and that a static page includes the graph for at most that many; one of 35,000 states fits in the file and one of 1.9 million does not. The diagram is the Mermaid text, drawn by `mermaid.js` from a CDN as in the player, and stays as text without the network; the tables and the graph need neither. `--html` with `--json` or `--play` is a usage error (status 2), and so is `--html` at the root of a workspace with several members, without `-p`. The status is 1 when a report has a problem or a check failed, as for `hex verify`, and the pages of the checks that ran are still written; a check that failed or panicked is listed on `index.html` as unavailable and has a page that says why. The pages are the built-in module `FormalHtml`, which only the program `--html` builds loads: `hex test` and `hex verify` do not load it.

```
hex verify                    # the page of every model check
hex verify Order Session      # those of Order.test.hex and Session.test.hex
hex verify --json             # one JSON document
hex verify --release          # built with LLVM
hex verify --html pages       # one HTML file per model check, in pages/
hex verify --play             # a player of each model, on http://127.0.0.1:4173
```

A model is written in the shape of the two examples in `examples/formal/` (`order` and `jsonstore`) and of the first real model:

- **One module per concept** (`Session`, `Order`, `Billing`), each with an opaque `t`, `action`, `error`, `step` and its rules, checked in a small world of its own. **One root reducer** (`App`) per database joins them: its state holds every module's, its actions are nested variants, its `step` passes each on and handles what crosses modules, and the rules across modules are checked there in a poorer world. Modules do not read each other: what one needs from another, the root gives as a parameter.
- **The actor is computed, not sent:** an action says where it came from (`Browser(session)`, `ApiKey(token)`, `System`) and `step` computes who acts from the state.
- **`step` is pure and total:** no io, and a `switch` that names every pair of state and action instead of `| _ =>`. The status and action variants are marked `@noWildcard` (D267 (v)), so the compiler holds `step`, and every other `switch` over them outside the test files, to naming each constructor, and one added later must be decided wherever they are matched. Rejections are a variant, not a string.
- **Effects are returned, not run:** `step` gives the new state and what the outer layer must do (`Charge(100)`), and answers come back as actions (`PaymentConfirmed`). `Formal` knows no effects (D267 (e)): a model with effects gives the pair (state, effects of the last step) as its state, and a rule about effects is a rule about that pair.
- **Time and randomness are data:** the clock is part of the state or of an action, and a draw is carried by its action (`Pull(user, roll)`), so `verify` tries every outcome; what is checked is what can happen, not how likely it is.
- **No history in the state:** `~moves` sees the state before, the action and the result, so a variable holding the last action, or a counter only a rule reads, does not belong in the state, where it multiplies the states.
- **Choices are parameters of actions** (`AcceptInvite(email, mailbox)`), and a counter with no limit is cut by `~within`.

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

## 8. Modules that come later

Everything under `hex/` ships with the compiler (section 2), so what used to be planned as official packages becomes built-in modules as they are written. `hex/postgres` and `hex/sqlite` are there now (section 6).

| Module | Purpose |
| --- | --- |
| `hex/mysql` | MySQL and MariaDB driver for `Sql`, with its dialect for `Query` |
| `hex/redis` | Redis client |
| `hex/grpc` | gRPC client and server with Protobuf code generation |
| `hex/websocket` | WebSocket client; the server is `Http.WebSocket` (section 5) |
| `hex/http3` | HTTP/3 over QUIC |
| `hex/yaml` | YAML parse and print |

## 9. Open questions

- Logs are written as text now, and JSON comes later (section 4). Once it does, which is the default: text in development and JSON in production, or one format everywhere?
- When does `Query` take a dialect from a package, so that a database without a built-in driver can use it? This waits for compile-time reflection (Language reference, section 8).
