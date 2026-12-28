# Your own derive

Not every derive is built into the compiler. `Validate` is written in Hex, and you can write one too: a trait, and a `derive` that says how any record, or any variant, gets it.

## For every record

`Describe` gives a line of text for a value. The `derive` writes it for a record from its fields.

```hex
trait Describe = {
  let describe: self => string
}

impl Describe for int = {
  let describe = n => `${n}`
}

impl Describe for string = {
  let describe = s => `"${s}"`
}

derive Describe for record where 'field: Describe = {
  let describe = value =>
    Fields.map(value, f => `${f.name} is ${Describe.describe(f.value)}`)
    ->Array.join(", ")
}

@deriving(Describe)
type user = {id: int, name: string}

@deriving(Describe)
type point = {x: int, y: int}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(Describe.describe({id: 1, name: "Ada"}))
  Console.log(Describe.describe({x: 3, y: 4}))
  Ok()
}
```

```text
id is 1, name is "Ada"
x is 3, y is 4
```

- `derive Describe for record` is written once and serves every record that asks with `@deriving(Describe)`.
- `Fields.map` calls its function for each field, in order. `f.name` is the name of the field and `f.value` its value.
- `'field` is the type of the field at hand. `where 'field: Describe` says each field must have `Describe` too, which is why `Describe.describe(f.value)` is allowed.

The derive is written for every record, so it cannot name a field: `value.id` is an error there.

## For every variant

A second block serves variants. `Constructors.match` gives the case the value is, and `Fields.map` reads what the case carries.

```hex
trait Describe = {
  let describe: self => string
}

impl Describe for int = {
  let describe = n => `${n}`
}

derive Describe for variant where 'field: Describe = {
  let describe = value =>
    Constructors.match(value, c => {
      let inside = Fields.map(c, f => Describe.describe(f.value))
      if Array.length(inside) == 0 {
        c.name
      } else {
        `${c.name} with ${inside->Array.join(" and ")}`
      }
    })
}

@deriving(Describe)
type shape = Circle(int) | Rect(int, int) | Dot

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(Describe.describe(Circle(3)))
  Console.log(Describe.describe(Rect(2, 5)))
  Console.log(Describe.describe(Dot))
  Ok()
}
```

```text
Circle with 3
Rect with 2 and 5
Dot
```

A trait with only a `record` block refuses a variant, and the error is at the `@deriving` that asked.

## An attribute

A derive can have attributes of its own. `@attribute(Field)` on a name of the block makes it an attribute for fields, and `f.attrs` reads it: `Some` where it was written, `None` elsewhere.

```hex
trait Describe = {
  let describe: self => string
}

impl Describe for int = {
  let describe = n => `${n}`
}

impl Describe for string = {
  let describe = s => `"${s}"`
}

derive Describe for record where 'field: Describe = {
  @attribute(Field)
  let hide = ()

  let describe = value =>
    Fields.map(value, f =>
      switch f.attrs.hide {
      | Some(_) => `${f.name} is hidden`
      | None => `${f.name} is ${Describe.describe(f.value)}`
      })
    ->Array.join(", ")
}

@deriving(Describe)
type login = {user: string, @hide password: string, tries: int}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(Describe.describe({user: "ada", password: "hunter2", tries: 3}))
  Ok()
}
```

```text
user is "ada", password is hidden, tries is 3
```

## When a field does not fit

A type that asks for the derive is checked field by field. This one has a `float`, and no `impl Describe for float` was written. It does not build:

```hex ignore
@deriving(Describe)
type reading = {sensor: string, value: float}
```

```text
error: field `value` of `reading` is a `float`, which has no `Describe`
```

The error points at the field, not into the code of the derive.

## What it costs

The compiler writes the code for each type while building, field by field, as if you had written it by hand. Nothing looks at the type while the program runs.

A derive reads and builds values. It cannot make new types or run code while building. Hex has no macros that rewrite source code.

Every function that a derive is written with is in the library: [Fields](/std/Fields), [Constructors](/std/Constructors) and [Type](/std/Type).

Next: testing.
