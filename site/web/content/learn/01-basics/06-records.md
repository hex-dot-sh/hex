# Records

A record groups named values. Write its type once, then build values of it.

```hex
type user = {id: int, name: string, age?: int}

let describe = (u: user): string =>
  switch u.age {
  | Some(age) => `${u.name} is ${age}`
  | None => `${u.name}, age unknown`
  }

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let ada = {id: 1, name: "Ada"}
  let linus = {id: 2, name: "Linus", age: 54}
  Console.log(ada.name)
  Console.log(describe(ada))
  Console.log(describe(linus))
  Ok()
}
```

```text
Ada
Ada, age unknown
Linus is 54
```

`ada.name` reads a field. Hex works out that `ada` is a `user` from the fields it has.

## Optional fields

`age?: int` is an optional field. You may leave it out when you build the record, as for `ada`. Reading it gives an `option<int>`: `Some(54)` or `None`.

That is why `describe` has a `switch` on `u.age`, with a case for each. A later lesson explains `option`.

## A record does not change

A field of a record is fixed, like a value made with `let`. To get a record that differs in some fields, copy it with `...`:

```hex
type user = {id: int, name: string, age?: int}

let describe = (u: user): string =>
  switch u.age {
  | Some(age) => `${u.name} is ${age}`
  | None => `${u.name}, age unknown`
  }

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let ada = {id: 1, name: "Ada"}
  let renamed = {...ada, name: "Ada L.", age: 36}
  Console.log(describe(renamed))
  Console.log(describe(ada))
  Ok()
}
```

```text
Ada L. is 36
Ada, age unknown
```

`{...ada, name: "Ada L.", age: 36}` is a new record with the fields of `ada`, and then the fields you write. `ada` is the same as before.

A later lesson shows fields that can change, marked `mut`.

## Taking a record apart

A pattern on the left of `let` takes the fields out:

```hex
type user = {id: int, name: string, age?: int}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let linus = {id: 2, name: "Linus", age: 54}
  let {id, name} = linus
  Console.log(`${id}: ${name}`)
  Console.log(linus == {id: 2, name: "Linus", age: 54})
  Console.log(linus)
  Ok()
}
```

```text
2: Linus
true
{id: 2, name: "Linus", age: Some(54)}
```

`==` compares the contents of two records. There is no other kind of equality in Hex. A record also prints itself.

Next: variants.
