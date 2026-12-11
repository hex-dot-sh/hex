# Hello

A Hex program is one file with a `main` function. This one prints a line.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log("Hello, Hex!")
  Ok()
}
```

Save it as `hello.hex`. Build it with `hex build hello.hex`, then run `./hello`:

```text
Hello, Hex!
```

`hex build` makes one static binary.

## What main is

`main` takes the command line arguments, an `array<string>`. This program does not use them, so the name starts with `_`.

`main` returns a `result`. `Ok()` means it worked. A program that has nothing to report returns `Ok()` at the end.

`pub` exports `main`, so the program can start there.

## Rebuilding on save

`hex dev` builds the program, runs it, and does it again on every save. Use it while you write.

Next: values.
