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

## Comments

A comment is a note for the reader. The program ignores it. `//` runs to the end of the line, and `/* ... */` can span several lines. A comment that starts with `/**` is documentation for the thing below it.

```hex
/** Prints a greeting. */
pub let main = (_args: array<string>): result<unit, Error.t> => {
  // This line is a comment.
  /* So is this one. */
  Console.log("Hello, Hex!")
  Ok()
}
```

```text
Hello, Hex!
```

## Rebuilding on save

`hex dev` builds the program, runs it, and does it again on every save. Use it while you write.

Next: values.
