# Deriving

`@deriving(...)` above a type asks for code that is written from the shape of the type: its fields, or its cases. You do not write that code, and it follows the type when the type changes.

You have met one. `@deriving(From)`, in the lesson on results, writes the conversion of errors for `?`. `Eq`, `Ord`, `Hash` and `Show` are not asked for: every type has them.

## Checking a value

`@deriving(Validate)` writes the checks of a record. The rules are attributes on its fields. `Validate.check` gives the value back, or every rule it breaks.

```hex
@deriving(Validate)
type signup = {
  @minLength(3) name: string,
  @min(18) @max(120) age: int,
  @email contact: string,
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(Validate.check({name: "Ada", age: 36, contact: "ada@example.com"}))
  switch Validate.check({name: "Al", age: 9, contact: "nowhere"}) {
  | Ok(_) => Console.log("fine")
  | Error(broken) =>
    for rule in broken {
      Console.log(`${rule.path} ${rule.message}`)
    }
  }
  Ok()
}
```

```text
Ok({name: "Ada", age: 36, contact: "ada@example.com"})
$.name must have at least 3 characters
$.age must be at least 18
$.contact must be an email address
```

All three broken rules are reported, not only the first, so a form can mark each field.

An attribute belongs to its derive. `@min(18)` is short for `@Validate.min(18)`, and it is an error on a type that does not ask for `Validate`.

## Several at once

A type can ask for several derives. Here one reads the value from JSON, which is the next lesson, and the other checks it.

```hex
@deriving(Json, Validate)
type signup = {@minLength(3) name: string, @min(18) age: int}

let read = (text: string): result<signup, Error.t> => {
  let form: signup = Json.fromJson(Json.parse(text)?)?
  let checked = Validate.check(form)?
  Ok(checked)
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(read(`{"name": "Ada", "age": 36}`)->Result.isOk)
  Console.log(read(`{"name": "Ada", "age": 9}`)->Result.isOk)
  Console.log(read(`{"name": "Ada"}`)->Result.isOk)
  Ok()
}
```

```text
true
false
false
```

The second text is good JSON with a value that breaks a rule. The third has no `age`, so it is not a `signup` at all.

The order does not matter: `@deriving(Validate, Json)` is the same. A derive never turns on another one. What is written above the type is all that happens to it.

## The derives of the library

| Derive | What it writes | Lesson |
| --- | --- | --- |
| `@deriving(From)` | the conversion of errors for `?` | [Results and errors](/learn/results) |
| `@deriving(Json)` | to JSON and back | [JSON](/learn/json) |
| `@deriving(Validate)` | the checks of a value | this one |
| `@deriving(Flag)` | a reader of command line flags | [Files and flags](/learn/files-and-flags) |
| `@deriving(Http.Route)` | routing and links for a web server | [A web server](/learn/web-server) |
| `@deriving(Query.Table)` | a table of a database | [A database](/learn/project/database) |

You can write a derive of your own, in Hex. That lesson comes after JSON.

The exact rules are in the reference: [Deriving](/reference/8-traits#deriving).

Next: JSON.
