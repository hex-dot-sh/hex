# Files and flags

A program often reads and writes files, and takes options from the command line.

## Files

`Fs.writeText` and `Fs.readText` write and read a whole file as text. Both give a `result`, because a file may not be there.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  try Fs.writeText("learn-demo.txt", "hello\nfiles\n")
  let text = try Fs.readText("learn-demo.txt")
  Console.log(String.length(text))
  Console.log(text->String.split("\n"))
  Console.log(Fs.readText("nope.txt"))
  try Fs.remove("learn-demo.txt")
  Ok()
}
```

```text
12
["hello", "files", ""]
Error(NotFound("nope.txt"))
```

The `try` before `writeText` means: if the write fails, `main` fails with that error. The last `readText` has no `try` before it, because we want to look at its result.

The error says what went wrong: `NotFound`, or a permission error.

## Paths

Do not build paths by joining text with `/`. `Path` does it for the system you are on.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(Path.join(["target", "learn-demo"]))
  Console.log(Path.basename("src/notes/main.hex"))
  Console.log(Path.extname("src/notes/main.hex"))
  Ok()
}
```

```text
target/learn-demo
main.hex
.hex
```

## Arguments and the environment

The words after the program's name reach `main` as an `array<string>`. `Env.get` reads a variable of the environment, and gives `None` when it is not set.

```hex
pub let main = (args: array<string>): result<unit, Error.t> => {
  Console.log(args)
  Console.log(Env.get("APP_MODE"))
  let port = Env.get("APP_PORT")->Option.flatMap(Int.parse(_))->Option.getOr(8080)
  Console.log(port)
  Ok()
}
```

```text
[]
None
8080
```

This is the output with no arguments and no variables. Run as `APP_MODE=test APP_PORT=9000 ./tool notes.txt --fast`, the program prints:

```text
["notes.txt", "--fast"]
Some("test")
9000
```

## Flags

Reading `--port 9000` from the arguments by hand is tedious. Hex reads them into a record: put `@deriving(Flag)` above the type, and each field is a flag.

```hex
@deriving(Flag)
type options = {
  @Flag.short("p") @Flag.help("port to listen on") port: int,
  verbose: bool,
  name?: string,
  @Flag.rest files: array<string>,
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let defaults = {port: 8080, verbose: false, files: []}
  let args = ["-p", "9000", "--verbose", "a.txt", "b.txt"]
  let opts: options = try Flag.parse(args, ~defaults=defaults)
  Console.log(opts)
  let none: options = try Flag.parse([], ~defaults=defaults)
  Console.log(none.port)
  Console.log(Flag.parse(["--prot", "1"], ~defaults=defaults)->Result.isError)
  Ok()
}
```

```text
{port: 9000, verbose: true, name: None, files: ["a.txt", "b.txt"]}
8080
true
```

A real program passes the arguments of `main` to `Flag.parse`. Here they are written in the code so that the example gives the same answer every time.

- A field `maxConn` is the flag `--max-conn`, given as `--max-conn 5` or `--max-conn=5`.
- `@Flag.short("p")` adds `-p`.
- A `bool` is set by `--verbose` and cleared by `--no-verbose`.
- An optional field is `None` when it is not given.
- `@Flag.rest` collects the arguments that are not flags.
- A field with no default and no value is an error.

A mistyped flag is an error that suggests the right one: `unknown flag --prot; did you mean --port?`.

`-h` and `--help` print a usage text made from the fields and their `@Flag.help`:

```text
Usage: tool [flags] [files...]

Flags:
  -p, --port <int>     port to listen on (default 8080)
      --verbose
      --name <string>
  -h, --help           Show this help
```

Every function is in the library: [Fs](/std/Fs), [Path](/std/Path), [Env](/std/Env) and [Flag](/std/Flag). The [system guide](/guides/system) goes on from here.

Next: a web server.
