# Concurrency

This guide shows how to put `Task`, `Shared` and `Channel` to work: many calls at once, a pool of workers, a cache that tasks share, and jobs that may fail. Each example on this page runs.

The lessons [Tasks](/learn/tasks), [Shared and channels](/learn/shared-and-channels) and [Panics](/learn/panics) come first.

There is no `async` and no `await`. A function that waits looks like any other function, and the task that calls it is set aside until the answer is there.

## Many calls at once

`Task.map` runs a function on every item of an array at the same time, and gives the results in the order of the array.

```hex
let fetch = (id: int): string => {
  Task.sleep(~ms=100)
  `user ${id}`
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let start = Time.now()
  let users = [1, 2, 3, 4, 5]->Task.map(fetch)
  Console.log(users)
  Console.log(Time.since(start) < Duration.milliseconds(400))
  Ok()
}
```

```text
["user 1", "user 2", "user 3", "user 4", "user 5"]
true
```

Five calls of 100 ms took less than 400 ms, because they waited together. `fetch` stands for a call to a database or to another server.

## A pool of workers

`Task.map` starts a task for every item. For a thousand items that call one server, that is too many at once. A channel and a few workers set a limit: each worker takes the next job when it is free.

```hex
let work = (job: int): int => {
  Task.sleep(~ms=20)
  job * job
}

let pool = (jobs: array<int>, ~workers: int): array<int> => {
  let (tx, rx) = Channel.bounded(8)
  let done = Shared.make([])
  Task.scope(s => {
    for _ in 1 to workers {
      s->Task.spawn(() => {
        let mut more = true
        while more {
          switch rx->Channel.receive {
          | Some(Some(job)) => {
            let answer = work(job)
            let _ = done->Shared.update(all => Array.concat(all, [answer]))
          }
          | _ => more = false
          }
        }
      })
    }
    for job in jobs { tx->Channel.send(Some(job)) }
    for _ in 1 to workers { tx->Channel.send(None) }
  })
  Shared.get(done)->Array.toSorted((a, b) => a - b)
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(pool([1, 2, 3, 4, 5, 6, 7, 8, 9, 10], ~workers=3))
  Ok()
}
```

```text
[1, 4, 9, 16, 25, 36, 49, 64, 81, 100]
```

The channel holds 8 jobs. When it is full, `Channel.send` waits, so the code that makes jobs cannot run ahead of the workers. After the jobs, one `None` for each worker tells it to stop. `Task.scope` returns when every worker has stopped.

The workers finish in any order, so the example sorts the answers.

## A cache that tasks share

A `Shared` holds one value that many tasks read and change. `Shared.get` never waits. A `SharedMap` is the same for a map with many keys: a change locks only a part of the map.

```hex
let slow = (key: string): int => {
  Task.sleep(~ms=50)
  String.length(key)
}

let cached = (cache: SharedMap.t<string, int>, calls: Shared.t<int>, key: string): int =>
  switch cache->SharedMap.get(key) {
  | Some(known) => known
  | None => {
    let _ = calls->Shared.update(n => n + 1)
    let found = slow(key)
    cache->SharedMap.set(key, found)
    found
  }
  }

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let cache = SharedMap.make()
  let calls = Shared.make(0)
  let first = ["tea", "coffee", "water"]->Task.map(key => cached(cache, calls, key))
  let again = ["tea", "coffee", "water", "tea"]->Task.map(key => cached(cache, calls, key))
  Console.log(first)
  Console.log(again)
  Console.log(Shared.get(calls))
  Ok()
}
```

```text
[3, 6, 5]
[3, 6, 5, 3]
3
```

The second round made no slow call. Two tasks that ask for the same new key at the same moment would both make the call; the cache is still right, because both write the same answer.

Data in Hex does not change under you. A task that got a value from a `Shared` keeps that value, whatever other tasks do next. There are no data races to find.

## Jobs that may fail

`Task.timeout` gives a function a time limit. `Task.isolate` turns a panic into an `Error`. A runner of jobs uses both, so that one slow or broken job does not stop the rest.

```hex
let job = (n: int): int => {
  if n == 2 { Task.sleep(~ms=5000) }
  if n == 3 { panic("job 3 is broken") }
  n * 10
}

let attempt = (n: int): string =>
  switch Task.isolate(() => Task.timeout(~ms=200, () => job(n))) {
  | Ok(Ok(answer)) => `job ${n}: ${answer}`
  | Ok(Error(_)) => `job ${n}: too slow`
  | Error(panic) => `job ${n}: ${panic.message}`
  }

pub let main = (_args: array<string>): result<unit, Error.t> => {
  for line in [1, 2, 3, 4]->Task.map(attempt) {
    Console.log(line)
  }
  Ok()
}
```

```text
job 1: 10
job 2: too slow
job 3: job 3 is broken
job 4: 40
```

Without `Task.isolate`, the panic of job 3 would cancel the other jobs and then stop the program. A web server does this for you: a panic in a handler is a 500 for that request, and the server goes on.

## Which one to use

| You want | Use |
| --- | --- |
| Two answers at once | `Task.both` |
| An answer for each item | `Task.map` |
| Tasks that live as long as a block | `Task.scope` and `Task.spawn` |
| A limit on how much runs at once | a `Channel` and a few workers |
| One value that tasks change | `Shared` |
| A map that tasks change | `SharedMap` |
| A time limit | `Task.timeout` |
| To go on after a panic | `Task.isolate` |

## Where to go next

- `Iter.fromChannel`, to use `map` and `filter` on what a channel receives.
- `Http.Sse` and `Http.WebSocket`, where each connection is a task.
- The [testing guide](/guides/testing): `Time.withFixed` makes `Task.sleep` return at once.
