# Derives and attributes

This page is for looking things up: each derive of the library, and the attributes it reads.

An attribute belongs to its derive. `@key("id")` is short for `@Json.key("id")`. When two derives of one type have the same attribute, write the long form.

## Json

`@deriving(Json)` gives `Json.toJson` and `Json.fromJson`.

```hex
@deriving(Json)
@case("snake_case")
type user = {
  userId: int,
  @key("full_name") name: string,
  @skip password?: string,
  @default(false) admin: bool,
  @string big: int,
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let ada = {userId: 1, name: "Ada", password: "x", admin: true, big: 7}
  Console.log(Json.print(Json.toJson(ada)))
  let text = `{"user_id": 2, "full_name": "Eve", "big": "9"}`
  let read: user = try Json.fromJson(try Json.parse(text))
  Console.log(read)
  Ok()
}
```

```text
{"user_id":1,"full_name":"Ada","admin":true,"big":"7"}
{userId: 2, name: "Eve", password: None, admin: false, big: 9}
```

| Attribute | On | Does |
| --- | --- | --- |
| `@case("snake_case")` | the type | renames every key; also `"camelCase"` and `"kebab-case"` |
| `@key("id")` | a field | gives this key |
| `@skip` | an optional field | is never written, and reads as `None` |
| `@default(value)` | a field | the value when the key is missing |
| `@string` | a number | writes it as text, for ids that JavaScript would round |

| Hex | JSON |
| --- | --- |
| a number | a number; `i128` and `u128` as text; NaN and infinity as `null` |
| `string`, `bool`, `array` | the same |
| a record, `Map.t<string, 'a>` | an object |
| a field that is `None` | left out |
| `None` anywhere else | `null` |
| `Loading`, a case with no payload | `"Loading"` |
| `Failed("why")` | `{"tag": "Failed", "value": "why"}` |

Lesson: [JSON](/learn/json).

## Validate

`@deriving(Validate)` gives `Validate.check`, which returns the value or every rule it breaks.

| Attribute | The value |
| --- | --- |
| `@min(n)`, `@max(n)` | is at least, or at most, `n` |
| `@minLength(n)`, `@maxLength(n)` | has that many characters, or items |
| `@nonEmpty` | is not empty |
| `@pattern("^[a-z]+$")` | matches a regular expression |
| `@email`, `@url` | is an email address, or an http address |
| `@oneOf(["a", "b"])` | is one of these |
| `@with(f)` | passes your own `f`, which gives `Ok()` or `Error(message)`; also on the type, for a rule across fields |
| `@nested` | is checked by the rules of its own type |

Every rule takes `~message="..."`, but for `@with` and `@nested`. On an optional field a rule looks at the value when there is one.

Lesson: [Deriving](/learn/deriving).

## Http.Route

`@deriving(Http.Route)` on a variant makes its cases the routes of a server. `Http.routes` answers them, and `Http.href` makes a link to one.

| Attribute | Answers |
| --- | --- |
| `@get("/users/:id")` | `GET`; also `@post`, `@put`, `@patch`, `@delete` and `@query` |

A field named in the path is read from the path. The other fields are read from the query string, and may be optional. Two routes that take the same request do not build.

Lesson: [A web server](/learn/web-server).

## Query.Table

`@deriving(Query.Table)` makes a record a table of a database. Beside the type `user` it writes the table, named by `@name`, and `userInsert`, the type of a row to insert.

| Attribute | On | Does |
| --- | --- | --- |
| `@name("users")` | the type | names the table |
| `@index(["a", "b"])`, `@unique(["a", "b"])` | the type | an index, or a unique pair, over several columns |
| `@primary` | a field | the primary key |
| `@autoIncrement` | an `int` key | the database numbers it |
| `@uuid` | a `string` | the database makes a UUID |
| `@default(value)` | a field | the value when an insert leaves it out |
| `@defaultNow` | a `Date.t` | the time of the insert |
| `@unique`, `@index` | a field | a unique column, or an index on it |
| `@maxLength(n)` | a `string` | the most characters it holds |
| `@column("name")` | a field | names the column; without it, `createdAt` is `created_at` |
| `@references(user)` | a field | the key of another table |
| `@onDelete(Cascade)` | beside `@references` | what deleting that row does; also `SetNull` and `Restrict` |

Guide: [Data](/guides/data). Step of the project: [A database](/learn/project/database).

## Sql

`@deriving(Sql)` reads the rows of SQL that you write yourself into a record, with `Sql.rows`.

| Attribute | On | Does |
| --- | --- | --- |
| `@case("snake_case")` | the type | names every column that way |
| `@column("name")` | a field | names this column |

Guide: [Data](/guides/data).

## Flag

`@deriving(Flag)` reads the command line into a record, with `Flag.parse`. A field `maxConn` is the flag `--max-conn`.

| Attribute | Does |
| --- | --- |
| `@short("p")` | adds `-p` |
| `@name("listen")` | renames the flag |
| `@help("the port")` | the text for `--help` |
| `@rest` | on an `array<string>`: the arguments that are not flags |

Lesson: [Files and flags](/learn/files-and-flags).

## The others

| Derive | Gives |
| --- | --- |
| `@deriving(From)` | the conversion of errors that `try` does |
| `@deriving(Http.Contract)` | the body and the answer of each route, and a client with types: [Http](/std/Http) |
| `@deriving(Http.Schema)` | the schema of a type's JSON, for `hex api` |
| `@deriving(Values)` | every small value of a type: [Values](/std/Values) |
| `@deriving(Symmetry)` | interchangeable ids, for a model: [Symmetry](/std/Symmetry) |
| `@deriving(Doc)` | the doc comment of a case, while the program runs: [Doc](/std/Doc) |

You can write your own too: [Your own derive](/learn/your-own-derive).

Next: how Hex works.
