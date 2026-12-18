# Changing data

Two rules so far: a name made with `let` keeps its value, and a record never changes. Programs still need to change things: a counter, an item in a list, the name of a user. Hex lets you, in a few marked places.

## let mut

You know `let mut` from the first lessons. A `let mut` name can be given a new value, and the value it holds can be changed in place.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let mut items = [1, 2, 3]
  items[0] = 10
  items->Array.push(4)
  Console.log(items)
  Ok()
}
```

```text
[10, 2, 3, 4]
```

`items[0] = 10` changes the first place. `Array.push` adds to the end. Both need `items` to be `let mut`.

`Array.push` is one of the functions of the library that change the collection they are given: `Array.push`, `Array.sort`, `Map.set`, `Set.add` and others like them. They work only on a `let mut` name, so the line that changes `items` always names `items`.

## Fields marked mut

A record field changes only when two things are true: the name is `let mut`, and the field is marked `mut` in the type.

```hex
type user = {id: int, mut name: string, mut tags: array<string>}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let ada = {id: 1, name: "Ada", tags: []}
  let mut u = ada
  u.name = "Ada L."
  u.tags->Array.push("admin")
  Console.log(u)
  Console.log(ada)
  Ok()
}
```

```text
{id: 1, name: "Ada L.", tags: ["admin"]}
{id: 1, name: "Ada", tags: []}
```

`u` was changed, and `ada` was not. They were the same record at first, and the first change made `u` its own copy. This is copy-on-write: a change never reaches another name.

The type says which fields may change, so a reader sees it without reading the code. Fields without `mut` can never change:

```hex ignore
type user = {id: int, mut name: string}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let mut u = {id: 1, name: "Ada"}
  u.id = 99
  Console.log(u)
  Ok()
}
```

```text
error: cannot change field `id`, which is not `mut`
 --> c2.hex:5:5
  |
1 | type user = {id: int, mut name: string}
  |              -- declared here without `mut`
...
5 |   u.id = 99
  |     ^^ not a `mut` field
  |
  = help: declare it as `mut id` in `user`, or build a new record: `{...u, id: ...}`
```

The help line gives the other way. The spread `{...u, id: 99}` builds a new record, and that always works.

The name must be `let mut` too. A `mut` field behind a plain `let` is still fixed:

```hex ignore
type user = {id: int, mut name: string}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let u = {id: 1, name: "Ada"}
  u.name = "Grace"
  Console.log(u)
  Ok()
}
```

```text
error: cannot change `u`, which is not mutable
 --> c3.hex:5:3
  |
4 |   let u = {id: 1, name: "Ada"}
  |       - declared here without `mut`
5 |   u.name = "Grace"
  |   ^^^^^^ changed here
  |
  = help: declare it with `let mut u = ...`
```

## A function you write cannot change your data

A function that receives a record gets a value, not the name. To change it, it makes its own `let mut` copy, and gives the result back. The caller's value stays as it was.

```hex
type user = {id: int, mut name: string}

let rename = (u: user): user => {
  let mut copy = u
  copy.name = "Grace"
  copy
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let a = {id: 1, name: "Ada"}
  let b = rename(a)
  Console.log(a.name)
  Console.log(b.name)
  Ok()
}
```

```text
Ada
Grace
```

A parameter marked `mut` saves the line with the copy. The function may change the parameter, and the caller's value still stays as it was.

```hex
let withZero = (mut xs: array<int>): array<int> => {
  xs->Array.push(0)
  xs
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let mut a = [1, 2, 3]
  let b = withZero(a)
  a->Array.push(4)
  Console.log(a)
  Console.log(b)
  Ok()
}
```

```text
[1, 2, 3, 4]
[1, 2, 3, 0]
```

`withZero` added `0` to its own `xs`, and `a` did not get it. So a call changes a name of yours in one case only: a library function such as `Array.push`, called on a `let mut` name. A function you write gives its result back.

## Changing from inside a function you pass

A function you pass to `Array.forEach`, `Array.sort` and others runs on the spot, so it may change a `let mut` name of the code around it.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let mut total = 0
  [10, 2, 3, 4]->Array.forEach(n => total = total + n)
  Console.log(total)
  Ok()
}
```

```text
19
```

Not every function may do this. A function that is kept for later, such as a route handler or a callback stored in a map, cannot change a `let mut` name: it might run after the code around it is gone. Data that many requests change goes in `Shared`, in a later lesson.

The exact rules are in the reference: [Mutable variables](/reference/4-bindings-and-blocks#mutable-variables) and [Ownership and memory](/reference/10-ownership-and-memory).

Next: modules.
