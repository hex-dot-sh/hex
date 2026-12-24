# Tasks

A task is a piece of work that runs at the same time as other work. There is no `async` and no `await` in Hex. A function that waits, for a file or a server, is written like any other function: while it waits, the other tasks go on.

## Two things at once

`Task.both` runs two functions at the same time and gives both answers, as a tuple.

```hex
let slowSquare = (n: int): int => {
  Task.sleep(~ms=50)
  n * n
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let (a, b) = Task.both(() => slowSquare(3), () => slowSquare(4))
  Console.log(`${a} ${b}`)
  Ok()
}
```

```text
9 16
```

Each call takes 50 ms. Run one after the other they would take 100, and run together they take about 50.

## Many at once

`Task.map` is `Array.map` with a task for each item. The answers come back in the order of the items.

```hex
let slowSquare = (n: int): int => {
  Task.sleep(~ms=50)
  n * n
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let squares = [1, 2, 3, 4]->Task.map(n => slowSquare(n))
  Console.log(squares)
  Ok()
}
```

```text
[1, 4, 9, 16]
```

## A scope

`Task.scope` starts tasks of your own with `Task.spawn`. The scope ends only when every task in it has ended. No task is left running by mistake.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  Task.scope(s => {
    s->Task.spawn(() => Console.log("child"))
  })
  Console.log("all done")
  Ok()
}
```

```text
child
all done
```

`all done` comes after `child`, because the scope waits for it.

A task cannot change a `let mut` name of the code around it: it may run when that code has moved on. Data that tasks share goes in `Shared`, which is the next lesson.

## A time limit

`Task.timeout` gives up when the work takes too long. It gives a `result`.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let slow = Task.timeout(~ms=20, () => {
    Task.sleep(~ms=500)
    1
  })
  Console.log(slow)
  let fast = Task.timeout(~ms=500, () => 2)
  Console.log(fast)
  Ok()
}
```

```text
Error(Timeout)
Ok(2)
```

A web server runs every request in its own task, so most programs never start one by hand.

The exact rules are in the reference: [Concurrency](/reference/12-concurrency). Every function is in the library: [Task](/std/Task).

Next: shared data and channels.
