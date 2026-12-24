# Records

A record groups named values. Write its type once, then build values of it.

```hex
type user = {id: int, name: string, age?: int}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let ada = {id: 1, name: "Ada"}
  let linus = {id: 2, name: "Linus", age: 54}
  Console.log(ada.name)
  Console.log(ada)
  Console.log(linus)
  Ok()
}
```

```text
Ada
{id: 1, name: "Ada", age: None}
{id: 2, name: "Linus", age: Some(54)}
```

`ada.name` reads a field. Hex works out that `ada` is a `user` from the fields it has. A record prints itself.

## Optional fields

`age?: int` is an optional field. You may leave it out when you build the record, as for `ada`. Reading it gives an `option<int>`: `Some(54)` or `None`.

```hex
type user = {id: int, name: string, age?: int}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let ada = {id: 1, name: "Ada"}
  let linus = {id: 2, name: "Linus", age: 54}
  Console.log(ada.age)
  Console.log(linus.age)
  Ok()
}
```

```text
None
Some(54)
```

A later lesson explains `option` and how to use it.

When you already hold an `option`, `age: ?value` passes it as it is.

```hex
type user = {id: int, name: string, age?: int}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let known = Some(36)
  let ada = {id: 1, name: "Ada", age: ?known}
  Console.log(ada)
  Ok()
}
```

```text
{id: 1, name: "Ada", age: Some(36)}
```

## A type made from another

`...user` in a type copies the fields of `user` into a new record type.

```hex
type user = {id: int, name: string, age?: int}

type admin = {...user, perms: array<string>}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let root: admin = {id: 2, name: "Linus", perms: ["all"]}
  Console.log(root)
  Ok()
}
```

```text
{id: 2, name: "Linus", age: None, perms: ["all"]}
```

An `admin` is not a `user`. They are two types that share field names, and a function that takes a `user` does not take an `admin`.

## A record does not change

A field of a record is fixed, like a value made with `let`. To get a record that differs in some fields, copy it with `...`:

```hex
type user = {id: int, name: string, age?: int}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let ada = {id: 1, name: "Ada"}
  let renamed = {...ada, name: "Ada L.", age: 36}
  Console.log(renamed)
  Console.log(ada)
  Ok()
}
```

```text
{id: 1, name: "Ada L.", age: Some(36)}
{id: 1, name: "Ada", age: None}
```

`{...ada, name: "Ada L.", age: 36}` is a new record with the fields of `ada`, and then the fields you write. `ada` is the same as before.

A later lesson shows fields that can change, marked `mut`.

## Taking a record apart

A pattern on the left of `let` takes the fields out, by their names:

```hex
type user = {id: int, name: string, age?: int}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let linus = {id: 2, name: "Linus", age: 54}
  let {id, name} = linus
  Console.log(`${id}: ${name}`)
  Console.log(linus == {id: 2, name: "Linus", age: 54})
  Ok()
}
```

```text
2: Linus
true
```

`==` compares the contents of two records.

## A record has its own type

A record type is its own type, even if another has the same fields. A value of one is not a value of the other. Hex finds the type from the field names, so when two types share field names, write the type you mean:

```hex ignore
type point = {x: float, y: float}
type vector = {x: float, y: float}

let origin: point = {x: 0.0, y: 0.0}
```

The exact rules are in the reference: [Data types](/reference/7-data-types).

Next: variants.
