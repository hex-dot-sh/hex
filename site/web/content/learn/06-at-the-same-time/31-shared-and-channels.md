# Shared data and channels

Tasks cannot reach into each other's variables. Two ways let them work together: `Shared` holds one value that many tasks read and change, and `Channel` passes values from one task to another.

## Shared

`Shared.make` holds a value. `Shared.get` reads it. `Shared.update` changes it with a function, and no two updates mix: each sees the result of the one before.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let hits = Shared.make(0)
  Task.scope(s => {
    for _ in 1 to 100 {
      s->Task.spawn(() => {
        let _ = hits->Shared.update(n => n + 1)
      })
    }
  })
  Console.log(hits->Shared.get)
  Ok()
}
```

```text
100
```

A hundred tasks each add one. The answer is always 100. Without `Shared` this would be a data race, and Hex does not let such a program build.

`Shared.update` gives the new value. When you want to ignore it, write `let _ =`.

## Changing and answering

`Shared.modify` changes the value and also gives an answer. The function takes the value as `mut`, so it may change it in place.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let stock = Shared.make(Map.fromEntries([("tea", 5)]))
  let left = stock->Shared.modify((mut m) => {
    let now = m->Map.get("tea")->Option.getOr(0)
    m->Map.set("tea", now - 1)
    now - 1
  })
  Console.log(left)
  Console.log(stock->Shared.get->Map.get("tea"))
  Ok()
}
```

```text
4
Some(4)
```

The whole function runs as one step. No other task can look at `stock` in the middle of it.

## A map that many tasks change

A change to a `Shared` map copies the map, so it costs the size of the map. `SharedMap` is a map made for this: a change locks and copies one small part of it.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let counts = SharedMap.make()
  let words = ["a", "b", "a", "c", "a", "b"]
  let _ = words->Task.map(word => counts->SharedMap.update(word, 0, n => n + 1))
  Console.log(counts->SharedMap.get("a"))
  Console.log(counts->SharedMap.get("z"))
  Console.log(counts->SharedMap.size)
  Ok()
}
```

```text
Some(3)
None
3
```

`update` takes the key, the value to start from when the key is new, and the change. Six tasks count at once, and no count is lost.

A `SharedMap` changes one key at a time. A change that must cover several keys together belongs in a `Shared`.

## Channel

A channel is a queue between tasks. `Channel.bounded(n)` makes one that holds at most `n` values, and gives its two ends: one to send, one to receive.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let (tx, rx) = Channel.bounded(10)
  Task.scope(s => {
    s->Task.spawn(() => {
      for i in 1 to 5 {
        tx->Channel.send(i)
      }
    })
    s->Task.spawn(() => {
      for _ in 1 to 5 {
        switch rx->Channel.receive {
        | Some(n) => Console.log(n * n)
        | None => ()
        }
      }
    })
  })
  Ok()
}
```

```text
1
4
9
16
25
```

One task sends five numbers and the other prints their squares, in the order they were sent. `Channel.receive` waits when the queue is empty, and gives `None` when no more values can come.

`Channel.send` waits when the queue is full. A fast sender cannot run far ahead of a slow receiver.

## When full is not an answer

`Channel.trySend` does not wait. It gives an error when it cannot send.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let (tx, rx) = Channel.bounded(2)
  Console.log(tx->Channel.trySend(1))
  Console.log(tx->Channel.trySend(2))
  Console.log(tx->Channel.trySend(3))
  Console.log(rx->Channel.receive)
  Console.log(rx->Channel.receive)
  Ok()
}
```

```text
Ok()
Ok()
Error(Full)
Some(1)
Some(2)
```

The third value did not fit in a channel of two, so it was refused, and it did not wait.

The exact rules are in the reference: [Concurrency](/reference/12-concurrency). Every function is in the library: [Shared](/std/Shared) and [Channel](/std/Channel). The [concurrency guide](/guides/concurrency) goes on from here.

Next: panics.
