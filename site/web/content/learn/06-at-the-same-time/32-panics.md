# Panics

A `result` is for failures you expect. A `panic` is for bugs: a rule that the code assumes was broken. You can write one yourself, and some things panic on their own: a write to an index past the end of an array, a division by zero, an `int` that goes too far.

```hex ignore
pub let main = (_args: array<string>): result<unit, Error.t> => {
  panic("this should not happen")
}
```

This one stops the program with a message, and the status 101:

```text
panic: this should not happen
  at panic.hex:2:3
```

A panic is not in a function's type, and nothing needs to be done for it to travel up. It only stops the task it happens in.

## In a server

A web server runs each request in its own task. A panic in one request makes that request fail with a 500, and the others go on.

## In a scope

A panic in a task of a scope cancels the other tasks of the scope, and then the code that started the scope panics with the same message. A cancelled task stops at its next wait.

## Catching one

`Task.isolate` runs a function and turns a panic into an `Error`. Use it where code must go on after a bug elsewhere, such as a runner of jobs.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let failed = Task.isolate(() => {
    Task.scope(s => {
      s->Task.spawn(() => {
        Task.sleep(~ms=10)
        panic("worker failed")
      })
      s->Task.spawn(() => {
        Task.sleep(~ms=2000)
        Console.log("never printed")
      })
    })
  })
  Console.log(failed)
  let fine = Task.isolate(() => 1 + 1)
  Console.log(fine)
  Ok()
}
```

```text
Error({message: "worker failed"})
Ok(2)
```

The first task panicked, so the second was cancelled before it printed anything. `isolate` gave the message as an `Error`.

## Which one to use

- Bad input, a missing file, a server that does not answer: a `result`.
- A broken rule inside your own code: a `panic`.

Do not use `isolate` to handle errors you expect. It is for a program that must survive bugs, and a `result` is better for the rest.

The exact rules are in the reference: [Errors](/reference/11-errors) and [Concurrency](/reference/12-concurrency).

Next: files and flags.
