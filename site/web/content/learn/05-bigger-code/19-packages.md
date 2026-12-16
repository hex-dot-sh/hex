# Packages

A package is a folder with a `hex.toml` and a `src/` folder. `hex new` makes one.

```text
$ hex new demo
Created program package `demo` in `demo/`
  cd demo && hex build && ./demo
  cd demo && hex test
```

It writes four files:

```text
demo/
  hex.toml
  src/
    main.hex
    main.test.hex
  .gitignore
```

## hex.toml

```toml
[package]
name = "demo"
version = "0.1.0"
hex = "0.1"
```

`name` and `version` say what the package is. `hex` is the version of the language it is written for.

A package that uses another one lists it:

```toml
[dependencies]
slugify = "1.2"
```

Its modules are then used by name, like your own. A package sees its own dependencies only, not those of the packages it depends on. `hex` writes `hex.lock` with the exact versions it chose.

## src/main.hex

A program is a package whose `src/main.hex` has a `pub let main`. This is the file `hex new` made:

```hex
/** The greeting for `name`. */
pub let greeting = (name: string): string => `Hello, ${name}!`

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(greeting("Hex"))
  Ok()
}
```

```text
Hello, Hex!
```

`hex build` makes one static binary, named after the package: `./demo`. It writes its work in `target/`, which `.gitignore` leaves out.

A package without a `main` is a library that other packages can depend on.

## src/main.test.hex

The test file beside it is the module `Main`'s tests. Its name says what it tests, and it can see everything in `main.hex`, private things too.

```hex run=greeting file=src/main.hex
/** The greeting for `name`. */
pub let greeting = (name: string): string => `Hello, ${name}!`

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(greeting("Hex"))
  Ok()
}
```

```hex run=greeting file=src/main.test.hex
let testGreeting = () => Test.equal(greeting("Hex"), "Hello, Hex!")
```

```toml run=greeting file=hex.toml
[package]
name = "demo"
version = "0.1.0"
hex = "0.1"
```

`hex test` runs every function whose name starts with `test`:

```text
ok    demo  1 test  0.00s
```

Only failures are printed, then one line for the package. The next lessons come back to tests.

## Commands you will use

| Command | What it does |
| --- | --- |
| `hex new name` | a new package in a new folder |
| `hex build` | build the program |
| `hex dev` | build, run, and again on every save |
| `hex test` | run the tests |
| `hex fmt` | format the code |

Next: generics.
