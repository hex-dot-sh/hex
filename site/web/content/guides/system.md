# System

This guide is about the machine a program runs on: files with `Fs` and `Path`, other programs with `Process`, settings with `Env` and `Flag`, lines for the log with `Log`, and the clock with `Time` and `Date`. Each example on this page runs.

The lesson [Files and flags](/learn/files-and-flags) comes first.

## Files

`Fs.readText` and `Fs.writeText` read and write a whole file. `Fs.readDir` lists a folder. Each gives a `result`, because a disk can always say no.

`Fs.withMemory` runs a function on files that are only in memory. It returns what the function returned, and the files as they are at the end. The example uses it so that it writes nothing to the disk. A test does the same.

```hex
let report = (): result<string, Fs.fsError> => {
  let mut lines = []
  for entry in try Fs.readDir("notes") {
    let text = try Fs.readText(entry.path)
    lines->Array.push(`${entry.name}: ${String.length(text)} bytes`)
  }
  let summary = Array.join(lines, "\n")
  try Fs.writeText("summary.txt", summary)
  Ok(summary)
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let files = Map.fromEntries([("notes/a.md", "# A\n"), ("notes/b.md", "# Before\n")])
  let (summary, after) = Fs.withMemory(files, report)
  Console.log(summary)
  Console.log(Map.keys(after))
  let (missing, _) = Fs.withMemory(Map.make(), () => Fs.readText("nope.txt"))
  Console.log(missing)
  Ok()
}
```

```text
Ok("a.md: 4 bytes\nb.md: 9 bytes")
["notes/a.md", "notes/b.md", "summary.txt"]
Error(NotFound("nope.txt"))
```

To read a large file in parts, `Fs.openFile` gives a `File`, with `File.read`, `File.write` and `File.seek`.

## Paths

`Path` joins and takes apart paths as text. It does not look at the disk.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let path = Path.join(["site", "content", "..", "public", "logo.svg"])
  Console.log(path)
  Console.log(Path.dirname(path))
  Console.log(Path.basename(path))
  Console.log(Path.extname(path))
  Console.log(Path.isAbsolute(path))
  Ok()
}
```

```text
site/public/logo.svg
site/public
logo.svg
.svg
false
```

Build a path with `Path.join`, not with a template. It drops the `..` and the doubled `/` for you.

## Other programs

`Process.run` starts a program, waits for it, and gives its output. The arguments are an array and no shell reads them, so a file name with a space or a `;` in it is still one argument.

`Process.withMock` runs a function with programs you describe. It also returns the calls that were made. The example uses it, so it needs no `git` on the machine.

```hex
let commit = (): result<string, Process.processError> => {
  let out = try Process.run("git", ["rev-parse", "--short", "HEAD"])
  Ok(String.trim(out.stdout))
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let programs = [("git", Process.output("4f2a9c1\n"))]
  let (found, calls) = Process.withMock(programs, commit)
  Console.log(found)
  Console.log(calls->Array.map(call => call.args))
  let (none, _) = Process.withMock([], commit)
  Console.log(none)
  Ok()
}
```

```text
Ok("4f2a9c1")
[["rev-parse", "--short", "HEAD"]]
Error(NotFound("git"))
```

A program that exits with a status other than 0 is `Error(Process.Failed(output))`, with what it wrote. `Process.spawn` starts a program and does not wait: you write to it and read from it while it runs.

## Settings from the environment

`Env.get` reads one variable. `Env.load` reads all the settings of a program into one record and checks them: each field comes from the variable of its name in upper snake case, and the rules of `Validate` apply.

```hex
@deriving(Json, Validate)
type config = {
  @min(1) @max(65535) port: int,
  databaseUrl: string,
  debug?: bool,
}

let load = (): result<config, Env.loadError> => Env.load()

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let good = [("PORT", "8080"), ("DATABASE_URL", "sqlite:notes.db")]
  Console.log(Env.withVars(good, load))
  Console.log(Env.withVars([("PORT", "8080")], load)->Result.isError)
  Console.log(Env.withVars([("PORT", "0"), ("DATABASE_URL", "x")], load)->Result.isError)
  Ok()
}
```

```text
Ok({port: 8080, databaseUrl: "sqlite:notes.db", debug: None})
true
true
```

`Env.withVars` runs a function with only the variables you give it. A program with many settings calls `Env.load()` once, at the start of `main`, and passes the record on. The rest of the code takes the record and does not read the environment itself.

## Flags

`Flag.parse` reads the command line into a record with `@deriving(Flag)`. The lesson [Files and flags](/learn/files-and-flags#flags) shows it whole, with the usage text of `--help`.

## Logs

`Log.info`, `Log.warn` and `Log.error` write one line each to standard error: the time, the level, the message, and the fields you give. Standard output stays free for what the program is asked to print.

```hex
let work = (jobs: int): int => {
  Log.info("start", ~fields=[("jobs", Int.toString(jobs))])
  if jobs > 2 {
    Log.warn("many jobs", ~fields=[("jobs", Int.toString(jobs)), ("most", "2")])
  }
  Log.error("could not save", ~fields=[("file", "my notes.txt")])
  jobs * 2
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let (answer, entries) = Log.collect(() => work(3))
  Console.log(answer)
  for e in entries {
    Console.log(`${e.level} ${e.msg} ${e.fields}`)
  }
  Ok()
}
```

```text
6
INFO start [("jobs", "3")]
WARN many jobs [("jobs", "3"), ("most", "2")]
ERROR could not save [("file", "my notes.txt")]
```

`Log.collect` runs a function and keeps its entries in place of writing them. The example uses it so that it prints the same thing each time, and a test uses it to check what was logged.

Without `Log.collect`, the lines look like this:

```text
time=2026-12-18T07:56:08.428Z level=INFO msg=start jobs=3
time=2026-12-18T07:56:08.428Z level=ERROR msg="could not save" file="my notes.txt"
```

A value with a space is quoted, so an entry is always one line of `key=value` pairs. A field is text: turn a number into text with `Int.toString`. Put what changes in the fields and keep the message fixed, so that the lines of one kind can be found by their message.

## The clock

`Time` measures. `Time.now` is a moment and `Time.since` is how long ago it was, a `Duration`. It uses a clock that never goes back, so the answer is right when the machine's date is changed.

`Date` is for the calendar: years, months, time zones and text. Its names are those of JavaScript, and months count from 0.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let start = Time.now()
  let took = Time.withFixed(start, () => {
    Task.sleep(~ms=1500)
    Time.since(start)
  })
  Console.log(took)
  Console.log(took > Duration.seconds(1))

  let d = Date.utc(2026, 11, ~day=17, ~hours=9, ~minutes=30)
  Console.log(Date.toISOString(d))
  Console.log(Date.toLocaleString(d, ~timeZone="Asia/Jakarta"))
  Console.log(Date.getUTCDay(d))
  Ok()
}
```

```text
1.5s
true
2026-12-17T09:30:00.000Z
Ok("12/17/2026, 4:30:00 PM")
4
```

`Time.withFixed` stops the clock for a function: `Task.sleep` returns at once and the clock moves by the time asked. A test of code that waits takes no time. The month `11` is December.

## Where to go next

- `Compress`, for gzip and brotli.
- `Net`, `Dns` and `Dgram`, for sockets below HTTP.
- The [testing guide](/guides/testing), for more on `withMemory`, `withMock` and `withFixed`.
