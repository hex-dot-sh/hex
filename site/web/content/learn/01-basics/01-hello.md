# Hello

This lesson is a placeholder for the test of the site; LRN5 replaces it.

A Hex program is a file with a `main` function. It prints with `Console.log`.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log("Hello, Hex!")
  Ok()
}
```

Build it with `hex build hello.hex` and run `./hello`:

```text
Hello, Hex!
```

## What main returns

`main` returns a `result`: `Ok()` when it worked.

Next: values.
