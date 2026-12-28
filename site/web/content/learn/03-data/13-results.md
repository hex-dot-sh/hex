# Results and errors

A `result` says that something went wrong, and why; an `option` only says that a value is missing. It has two cases: `Ok(value)` when it worked and `Error(reason)` when it did not.

Hex has no exceptions. A function that can fail says so in its type, so the caller sees it and has to deal with it. There is a `try` and a `catch`, and they work on results: nothing is thrown.

```hex
type parseError = Empty | NotNumber(string)

let parseAge = (text: string): result<int, parseError> =>
  if text == "" {
    Error(Empty)
  } else {
    switch Int.parse(text) {
    | Some(n) => Ok(n)
    | None => Error(NotNumber(text))
    }
  }

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(parseAge("36"))
  Console.log(parseAge(""))
  Console.log(parseAge("abc"))
  Ok()
}
```

```text
Ok(36)
Error(Empty)
Error(NotNumber("abc"))
```

`result<int, parseError>` has two types: what you get when it works, and what you get when it does not. The error is a variant of your own, so each way to fail has a name.

You have seen results all along: `main` returns `result<unit, Error.t>`.

## Passing an error on with try

Calling a function that can fail, and failing yourself when it did, is so common that it has a short form. `try x` gives the `Ok` value, or returns the `Error` from your function at once.

```hex
type parseError = Empty | NotNumber(string)

let parseAge = (text: string): result<int, parseError> =>
  switch Int.parse(text) {
  | Some(n) => Ok(n)
  | None => Error(NotNumber(text))
  }

let nextYear = (text: string): result<int, parseError> => {
  let age = try parseAge(text)
  Ok(age + 1)
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(nextYear("36"))
  Console.log(nextYear("abc"))
  Ok()
}
```

```text
Ok(37)
Error(NotNumber("abc"))
```

After `try parseAge(text)`, `age` is a plain `int`. The happy path reads straight down, and the error path is already handled.

## Handling an error with catch

Sometimes the function can go on without the value. `catch` after a `try` handles the error in place. It has a case for each error, as a `switch` does.

```hex
type parseError = Empty | NotNumber(string)

let parseAge = (text: string): result<int, parseError> =>
  if text == "" {
    Error(Empty)
  } else {
    Int.parse(text)->Option.okOr(NotNumber(text))
  }

let ageOr = (text: string): int =>
  try parseAge(text) catch {
  | Empty => 0
  | NotNumber(_) => -1
  }

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(ageOr("36"))
  Console.log(ageOr(""))
  Console.log(ageOr("abc"))
  Ok()
}
```

```text
36
0
-1
```

If a case is missing, the program does not build. A case can also `return`. `catch` sees the error of that one `result` only: it is not a net under a whole block, and it does not catch a panic.

## Result functions

The `Result` module is like `Option`.

```hex
type parseError = Empty | NotNumber(string)

let parseAge = (text: string): result<int, parseError> =>
  switch Int.parse(text) {
  | Some(n) => Ok(n)
  | None => Error(NotNumber(text))
  }

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(parseAge("36")->Result.map(n => n * 2))
  Console.log(parseAge("abc")->Result.getOr(0))
  Console.log(parseAge("abc")->Result.mapError(e => "bad age"))
  Console.log(Result.isOk(parseAge("1")))
  Console.log(["1", "2", "3"]->Array.map(parseAge)->Result.all)
  Console.log(["1", "x", "3"]->Array.map(parseAge)->Result.all)
  Ok()
}
```

```text
Ok(72)
0
Error("bad age")
true
Ok([1, 2, 3])
Error(NotNumber("x"))
```

`Result.all` turns an array of results into one result. It stops at the first error.

## Many kinds of error

A function often calls others that fail in different ways. `try` can convert the error on the way out, if your error type says how. `@deriving(From)` writes that conversion for every case that wraps another error.

```hex
type parseError = Empty | NotNumber(string)

type rangeError = TooYoung(int) | TooOld(int)

@deriving(From)
type formError = Parse(parseError) | Range(rangeError)

let parseAge = (text: string): result<int, parseError> =>
  switch Int.parse(text) {
  | Some(n) => Ok(n)
  | None => Error(NotNumber(text))
  }

let checkAge = (age: int): result<int, rangeError> =>
  if age < 18 {
    Error(TooYoung(age))
  } else if age > 120 {
    Error(TooOld(age))
  } else {
    Ok(age)
  }

let readAge = (text: string): result<int, formError> => {
  let age = try parseAge(text)
  let valid = try checkAge(age)
  Ok(valid)
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(readAge("30"))
  Console.log(readAge("abc"))
  Console.log(readAge("9"))
  Ok()
}
```

```text
Ok(30)
Error(Parse(NotNumber("abc")))
Error(Range(TooYoung(9)))
```

`parseAge` fails with a `parseError`, and `checkAge` with a `rangeError`. `readAge` fails with a `formError`, and each `try` wraps the error in the right case. You write no conversion by hand.

## When you only want to report

A program that has no use for its own error types can use `Error.t`. It is the error type of the library: a message, and the errors that caused it. `main` returns it.

- `try` turns any other error into an `Error.t`. The message is the error as `Console.log` would print it.
- `Error.fail(message)` is an `Error` with your own message.

```hex
type parseError = Empty | NotNumber(string)

let parseAge = (text: string): result<int, parseError> =>
  if text == "" {
    Error(Empty)
  } else {
    Int.parse(text)->Option.okOr(NotNumber(text))
  }

let check = (text: string): result<int, Error.t> => {
  let age = try parseAge(text)
  if age > 150 {
    return Error.fail(`${age} is too old`)
  }
  Ok(age)
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(check("36"))
  Console.log(check("abc"))
  Console.log(check("200"))
  Ok()
}
```

```text
Ok(36)
Error(NotNumber("abc"))
Error(200 is too old)
```

`parseAge` fails with a `parseError`, and `check` returns an `Error.t`. The `try` in `check` converts one into the other.

`Error.context` adds what the program was doing. The error it is given becomes the cause. `Fs.readText` reads a file; a later lesson is about files.

```hex ignore
let readConfig = (path: string): result<string, Error.t> => {
  let text = try Fs.readText(path)->Error.context("reading config")
  Ok(text)
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let text = try readConfig("missing.toml")
  Console.log(text)
  Ok()
}
```

If `missing.toml` is not there, `main` returns the error. The program prints it and ends with status 1:

```text
error: reading config
  caused by: NotFound("missing.toml")
```

## Bugs are not results

A result is for a failure that can happen when everything is correct: a bad input, a missing file. A bug is different: `Array.unsafeGet` with an index past the end of an array, or a `panic` you write when a rule is broken. A bug stops the program with a message and the status 101.

```hex ignore
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let xs = [1, 2, 3]
  Console.log(xs->Array.unsafeGet(10))
  Ok()
}
```

```text
panic: index 10 out of bounds for array of length 3
  at panic.hex:3:15
```

Reading with `xs[10]` gives an `option` instead, so a missing index is not a bug.

`catch` alone does not see a panic. Where the program must go on after a bug, run that part with `Task.isolate`: a panic in it becomes an `Error` with the message, and `catch` handles that like any other error.

```hex
let third = (xs: array<int>): int => xs->Array.unsafeGet(2)

let thirdOr = (xs: array<int>, fallback: int): int =>
  try Task.isolate(() => third(xs)) catch {
  | bug => {
      Console.log(`a bug: ${bug.message}`)
      fallback
    }
  }

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(thirdOr([1, 2, 3], 0))
  Console.log(thirdOr([1, 2], 0))
  Ok()
}
```

```text
3
a bug: index 2 out of bounds for array of length 2
0
```

What the code did before the panic stays done: a line it printed, a file it wrote. Keep `Task.isolate` for the edges of a program, such as a runner of jobs. A `result` is better for a failure you expect.

A later lesson covers panics in programs with several tasks.

To look it up later: [Errors](/learn/syntax#errors). Every function is in the library: [Result](/std/Result) and [Error](/std/Error).

Next: pattern matching.
