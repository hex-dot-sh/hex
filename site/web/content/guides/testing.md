# Testing

This guide shows how to test a program: checks with `Test`, the fakes that stand in for files, the clock and other programs, whole pages with `PageTest`, and then benchmarks, fuzzing and the profiler. Each package on this page is built and its tests are run.

The lesson [Testing](/learn/testing) comes first.

## A table of cases

A test is a function whose name starts with `test`, in a file named after its module: `Slug.test.hex` tests `Slug.hex`. `Test.run` gives each case of a table a name of its own, so a failure says which case it was.

```hex run=slug file=src/Slug.hex
/** `of(title)` is `title` as part of an address: lower case, with `-` for each space. */
pub let of = (title: string): string =>
  title->String.trim->String.toLowerCase->String.replaceAll(" ", "-")
```

```toml run=slug file=hex.toml
[package]
name = "slug"
version = "0.1.0"
hex = "0.1"
```

```hex run=slug file=src/Slug.test.hex
let testCases = () => {
  let cases = [("Hello World", "hello-world"), ("  Tea  ", "tea"), ("", "")]
  for (title, want) in cases {
    Test.run(`of "${title}"`, () => Test.equal(of(title), want))
  }
}
```

`hex test -v` prints every test and every case:

```text
--- PASS: testCases
--- PASS: testCases/of "Hello World"
--- PASS: testCases/of "  Tea  "
--- PASS: testCases/of ""
ok    slug  1 test (3 subtests)  0.00s
```

`Test.equal` stops the test when two values differ, and prints both. `Test.error` records a failure and goes on. `Test.golden` compares a long text with a file in `testdata`, and `hex test -update` writes that file.

## Files and the clock

This function reads a file, writes one, and asks for the date. A test of it should not touch the disk, and should give the same answer tomorrow.

```hex run=diary file=src/Diary.hex
/** Adds a line to today's page of the diary, and returns the page. */
pub let write = (line: string): result<string, Fs.fsError> => {
  let day = Date.make()->Date.toISOString->String.unsafeSlice(0, 10)
  let path = Path.join(["diary", `${day}.md`])
  let before = switch Fs.readText(path) {
  | Ok(text) => text
  | Error(_) => `# ${day}\n`
  }
  let page = `${before}- ${line}\n`
  Fs.writeText(path, page)?
  Ok(page)
}
```

```toml run=diary file=hex.toml
[package]
name = "diary"
version = "0.1.0"
hex = "0.1"
```

`Fs.withMemory` runs a function on files in memory, and returns the files as they are at the end. `Time.withFixed` stops the clock at a moment. Nothing in `Diary.hex` knows about either.

```hex run=diary file=src/Diary.test.hex
// The 17th of December 2026, at noon.
let noon = Time.fromDate(Date.utc(2026, 11, ~day=17, ~hours=12))

let testWritesTodaysPage = () => {
  let (page, files) = Fs.withMemory(Map.make(), () =>
    Time.withFixed(noon, () => write("Wrote a guide")))
  Test.equal(page, Ok("# 2026-12-17\n- Wrote a guide\n"))
  Test.equal(Map.keys(files), ["diary/2026-12-17.md"])
}

let testAddsToAPage = () => {
  let files = Map.fromEntries([("diary/2026-12-17.md", "# 2026-12-17\n- Woke up\n")])
  let (page, _) = Fs.withMemory(files, () => Time.withFixed(noon, () => write("Slept")))
  Test.equal(page, Ok("# 2026-12-17\n- Woke up\n- Slept\n"))
}
```

```text
ok    diary  2 tests  0.00s
```

Every module that reaches outside the program has such a function:

| The real thing | In a test |
| --- | --- |
| Files | `Fs.withMemory` |
| The clock, `Task.sleep` | `Time.withFixed` |
| Other programs | `Process.withMock` |
| Calls to other servers | `Http.withMock` |
| Your own server | `Http.test` |
| Environment variables | `Env.withVars` |
| Random values | `Crypto.withSeed` |
| Log lines | `Log.collect` |
| A database | `Sqlite.connect("sqlite::memory:")` |

Tests run at the same time. Each one sees only its own fakes, so they do not disturb each other.

## Whole pages

`Http.test` calls a router and gives the answer. `PageTest` goes further: it reads the page as a visitor does. It finds a field by its label and a button by its name, fills, clicks, and follows the form to the next page. There is no browser.

```hex run=guestbook file=src/Guestbook.hex
open Html

@deriving(Json)
type entry = {name: string}

/** The routes of the guest book. */
@deriving(Http.Route)
pub type route =
  | @Http.Route.get("/") Home
  | @Http.Route.post("/sign") Sign

let page = (names: array<string>) =>
  html([lang("en")], [
    head([], [title([], [text("Guest book")])]),
    body([], [
      h1([], [text("Guest book")]),
      form([action(Http.href(Sign)), method("post")], [
        label([], [text("Your name"), input([name("name")])]),
        button([], [text("Sign")]),
      ]),
      ul([], names->Array.map(n => li([], [text(n)]))),
    ]),
  ])

/** The guest book, with the names kept in `names`. */
pub let app = (names: Shared.t<array<string>>): Http.router<Http.httpError> =>
  Http.router()->Http.routes((req, r: route) =>
    switch r {
    | Home => Ok(Http.html(page(Shared.get(names))))
    | Sign => {
      let entry: entry = req->Http.Request.formAs?
      let all = names->Shared.update(before => Array.concat(before, [entry.name]))
      Ok(Http.html(page(all)))
    }
    })
```

```toml run=guestbook file=hex.toml
[package]
name = "guestbook"
version = "0.1.0"
hex = "0.1"
```

```hex run=guestbook file=src/Guestbook.test.hex
let testAVisitorSigns = () => {
  let s = PageTest.visit(app(Shared.make([])), "/")
  s->PageTest.expect(PageTest.Role(PageTest.Heading, "Guest book"))
  s->PageTest.expectNone(PageTest.Any(PageTest.ListItem))

  let signed =
    s
    ->PageTest.fill(PageTest.Label("Your name"), "Ada")
    ->PageTest.click(PageTest.Role(PageTest.Button, "Sign"))
  Test.equal(PageTest.path(signed), "/sign")
  Test.equal(signed->PageTest.text(PageTest.Any(PageTest.ListItem)), "Ada")
}

let testTheRouterAlone = () => {
  let book = app(Shared.make(["Grace"]))
  let res = Http.test(book, Http.Request.get("/"))
  Test.equal(res.status, 200)
  Test.equal(res->Http.Response.text->String.includes("<li>Grace</li>"), true)
}
```

```text
ok    guestbook  2 tests  0.00s
```

The test names what a visitor sees: a heading, a field called "Your name", a button called "Sign". It does not name ids or classes, so it still passes when the markup changes and the page works the same. A field with no label is a field the test cannot find, and a visitor with a screen reader cannot find it either.

`PageTest` follows htmx too: a click on a button with `Htmx.request` sends the request and puts the answer into the page, as htmx does.

## Benchmarks

A function whose name starts with `bench` calls `Bench.loop` with the code to measure. `hex test -bench .` runs the benchmarks. This page does not run them.

```hex ignore
let benchOf = () => Bench.loop(() => of("The Quick Brown Fox"))
```

```text
benchOf        1000           970 ns/op       153 B/op       3 allocs/op
```

The line gives the runs, and for one run the time, the bytes and the allocations. The numbers move from run to run and from machine to machine.

## Fuzzing

A function whose name starts with `fuzz` takes parameters. `hex test -fuzz` calls it with values it makes up from their types, and looks for one that fails. This page does not run it.

```hex ignore
let fuzzNoSpaces = (title: string) => Test.equal(of(title)->String.includes(" "), false)
```

```text
$ hex test -fuzz fuzzNoSpaces -fuzztime 2000x
fuzzNoSpaces  2000 runs, no failure
```

An input that fails is made as small as it can be, and saved under `testdata/fuzz/`. From then on `hex test` runs it as an ordinary test.

## Commands

| Command | What it does |
| --- | --- |
| `hex test` | Runs every test, and prints the failures |
| `hex test -v` | Prints every test |
| `hex test -run Split` | Runs the tests whose name matches |
| `hex test -bench .` | Runs the benchmarks |
| `hex test -fuzz fuzzName` | Fuzzes one target until stopped |
| `hex test -update` | Writes the files of `Test.golden` |
| `hex test -cover` | Says which statements the tests ran |
| `hex prof` | Says where a program spends its time |

The lesson [Tools](/learn/tools) shows `hex prof`.

## Where to go next

- The step [Tests](/learn/project/tests) of the project tests an app with a database.
- `Test.serial`, for a test that must touch something real that other tests touch.
- Examples in doc comments are tests too: the lesson [Testing](/learn/testing) shows one.
