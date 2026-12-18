# Data

This guide shows how data comes in and goes out: `Json` and `Toml` for text, `Sqlite` and `Postgres` for a database, `Sql` to run statements and `Query` to write them with types. `Markdown` is here too. Each example on this page runs.

The lesson on [JSON](/learn/json) and the step [A database](/learn/project/database) of the project come first.

## JSON

A type with `@deriving(Json)` is written and read as JSON. `Json.toJson` gives the JSON form, and `Json.print` its text. `Json.fromJson` reads into the type that the annotation names, and says where the JSON is wrong.

```hex
@deriving(Json)
@case("snake_case")
type user = {
  id: int,
  fullName: string,
  @skip password?: string,
  @default(false) admin: bool,
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let ada = {id: 1, fullName: "Ada", password: "secret", admin: true}
  Console.log(Json.print(Json.toJson(ada)))

  let read = (text: string): result<user, Json.decodeError> =>
    Json.parse(text)->Result.flatMap(Json.fromJson)
  Console.log(read("{\"id\": 2, \"full_name\": \"Grace\"}"))
  Console.log(read("{\"id\": \"two\", \"full_name\": \"Grace\"}"))
  Console.log(read("{\"id\": 2"))
  Ok()
}
```

```text
{"id":1,"full_name":"Ada","admin":true}
Ok({id: 2, fullName: "Grace", password: None, admin: false})
Error(expected int at $.id, found string)
Error(invalid JSON at line 1, column 9: unexpected end of input)
```

`@case` names the keys in snake case. `@skip` keeps the password out of the JSON. `@default(false)` fills `admin` when the key is missing. An error has a path: `$.id` is the field `id` of the whole value.

`Http.json` and `Http.Request.jsonAs` use the same derive, so a server seldom calls `Json` by name.

## TOML

`Toml.parse` reads a document into a `Toml.t`. `Toml.get` takes a key, and the `as...` functions give a value when it has that type.

```hex
let text = "name = \"notes\"\nport = 8080\n\n[database]\nurl = \"sqlite:notes.db\"\n"

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let doc = Toml.parse(text)->Result.mapError(Toml.message)?
  Console.log(doc->Toml.get("name")->Option.flatMap(Toml.asString))
  Console.log(doc->Toml.get("port")->Option.flatMap(Toml.asInt))
  let url =
    doc
    ->Toml.get("database")
    ->Option.flatMap(db => db->Toml.get("url"))
    ->Option.flatMap(Toml.asString)
  Console.log(url)
  Console.log(doc->Toml.get("port")->Option.flatMap(Toml.asString))
  Ok()
}
```

```text
Some("notes")
Some(8080)
Some("sqlite:notes.db")
None
```

The last line is `None`: `port` is there, but it is not a string.

## A database with SQL

`Sqlite.connect` opens a database and gives a `Sql.t`. `Sql.execute` runs one statement, with a value for each `?`. Values never go into the text of the statement, so a visitor's text cannot change it. `Sql.rows` reads the rows into a record with `@deriving(Sql)`.

```hex
@deriving(Sql)
type note = {id: int, title: string, done: bool}

let run = (): result<array<note>, Sql.sqlError> => {
  let db = Sqlite.connect("sqlite::memory:")?
  db->Sql.executeMultiple("create table notes (id integer primary key, title text, done integer)")?
  let insert = "insert into notes (title, done) values (?, ?)"
  let _ = db->Sql.execute(insert, [Sql.Text("Buy milk"), Sql.Bool(false)])?
  let _ = db->Sql.execute(insert, [Sql.Text("Write"), Sql.Bool(true)])?
  let found = db->Sql.execute("select id, title, done from notes where done = ?", [Sql.Bool(true)])?
  Sql.rows(found)
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  switch run() {
  | Ok(notes) => Console.log(notes)
  | Error(e) => Console.log(Sql.message(e))
  }
  Ok()
}
```

```text
[{id: 2, title: "Write", done: true}]
```

`sqlite::memory:` is a database in memory, which is what a test wants. `sqlite:notes.db` is a file, and so is a plain path such as `notes.db`. `Postgres.connect` gives a `Sql.t` too, and the code after it stays the same, except that Postgres writes its placeholders `$1`, `$2`.

`Sql.transaction` runs a function inside a transaction: an `Error` or a panic rolls everything back.

## Queries with types

With `Query` you do not write SQL. A record with `@deriving(Query.Table)` is a table. `Query.filter` and `Query.sortBy` take functions on a row, and the compiler turns them into SQL when it builds the program. A column that does not exist, or a comparison of a number with text, does not build.

```hex
@deriving(Query.Table)
@name("notes")
type note = {
  @primary @autoIncrement id: int,
  title: string,
  done: bool,
}

let run = (): result<array<string>, Sql.sqlError> => {
  let db = Sqlite.connect("sqlite::memory:")?
  db->Sql.executeMultiple("create table notes (id integer primary key autoincrement, title text not null, done integer not null)")?
  let _ = db->Query.first(Query.insert(notes, {title: "Buy milk", done: false}))?
  let _ = db->Query.first(Query.insert(notes, {title: "Write", done: true}))?
  let _ = db->Query.first(Query.insert(notes, {title: "Call Ada", done: false}))?
  let open_ = notes->Query.filter(n => !n.done)->Query.sortBy(n => n.title, Query.Asc)
  let found = db->Query.all(open_)?
  Ok(found->Array.map(n => `${n.id} ${n.title}`))
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  switch run() {
  | Ok(titles) => Console.log(titles)
  | Error(e) => Console.log(Sql.message(e))
  }
  Ok()
}
```

```text
["1 Buy milk", "3 Call Ada"]
```

`notes` is the table: the derive adds it beside the type, named by `@name`. `Query.insert` gives back the row as the database stored it, with its `id`.

This example makes the table by hand, to stay in one file. A real program does not. It lists its tables in a schema, `hex db generate` writes the migrations, and `Query.migrate` runs them when the program starts. The step [A database](/learn/project/database) does all of that.

## Changing rows, and a page of them

`Query.update` and `Query.delete` take a query that says which rows. `Query.take` and `Query.skip` cut a sorted query into pages.

```hex
@deriving(Query.Table)
@name("notes")
type note = {
  @primary @autoIncrement id: int,
  title: string,
  done: bool,
}

let titles = (rows: array<note>): array<string> => rows->Array.map(n => n.title)

let run = (): result<unit, Sql.sqlError> => {
  let db = Sqlite.connect("sqlite::memory:")?
  db->Sql.executeMultiple("create table notes (id integer primary key autoincrement, title text not null, done integer not null)")?
  for title in ["Buy milk", "Write", "Call Ada", "Walk", "Read"] {
    let _ = db->Query.first(Query.insert(notes, {title, done: false}))?
  }

  let changed = notes->Query.filter(n => n.id == 2)->Query.update(n => {...n, done: true})
  Console.log(db->Query.all(changed)?)
  Console.log(db->Query.run(notes->Query.filter(n => n.done)->Query.delete)?)

  let byTitle = notes->Query.sortBy(n => n.title, Query.Asc)
  Console.log(db->Query.first(Query.count(notes))?)
  Console.log(titles(db->Query.all(byTitle->Query.take(2))?))
  Console.log(titles(db->Query.all(byTitle->Query.skip(2)->Query.take(2))?))
  Console.log(titles(db->Query.all(byTitle->Query.skip(4)->Query.take(2))?))
  Ok()
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  switch run() {
  | Ok() => ()
  | Error(e) => Console.log(Sql.message(e))
  }
  Ok()
}
```

```text
[{id: 2, title: "Write", done: true}]
1
Some(4)
["Buy milk", "Call Ada"]
["Read", "Walk"]
[]
```

- `Query.update` takes a function from the row to the new row. `{...n, done: true}` keeps the other fields. Like the function of `filter`, it is turned into SQL and never run. The query before `update` or `delete` is written in the same expression, from the table: a query kept in a name first does not build.
- `Query.all` gives the rows that were changed or deleted. `Query.run` gives only how many, here `1`.
- `Query.count` is a query of one row, so `Query.first` gives `Some(4)`.
- A page is `skip` and then `take`, on a query that is sorted. Without `sortBy` a database may give the rows in any order, and two pages may share a row. A page past the end is empty.

## A second migration

When a table changes, change the type and run `hex db generate` again. Here the `note` of the [project](/learn/project/database) gets a new field:

```hex ignore
@deriving(Query.Table)
@name("notes")
pub type note = {
  @primary @autoIncrement id: int,
  @maxLength(80) title: string,
  body: string,
  @default(false) pinned: bool,
  @defaultNow added: Date.t,
}
```

```text
$ hex db generate
wrote migrations/notes/0002_add_notes_pinned.sql
```

```sql
-- Migration 0002_add_notes_pinned of the schema "notes" (SQLite), written by `hex db generate`.
-- It may be edited, for instance to fill a table.

alter table "notes" add column "pinned" integer not null default 0;
```

The rows that are there get the default. A new field with no default is not optional for `Query.insert`, so each insert in the program must give it, or the program does not build.

`Query.migrate` runs `0002` on a database that has only run `0001`, when the program starts. `hex db generate --check` writes nothing. It fails when a type changed and no migration says so, which is a check for CI.

## Markdown

`Markdown.parse` reads CommonMark, with the tables and task lists of GitHub. `Markdown.toHtml` gives an `Html.t`, which goes into a page like any other element. This site is written that way.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let doc = Markdown.parse("# Notes\n\nBuy *milk*.\n\n- [x] Write\n- [ ] Call Ada\n")
  Console.log(Html.toString(Markdown.toHtml(doc)))
  Ok()
}
```

```text
<h1 id="notes">Notes</h1>
<p>Buy <em>milk</em>.</p>
<ul>
<li><input type="checkbox" disabled checked> Write</li>
<li><input type="checkbox" disabled> Call Ada</li>
</ul>

```

HTML inside the Markdown is escaped unless you pass `~allowHtml=true`. Do that only for text you wrote yourself.

## Where to go next

- `Sql.Pool` and the `max` of a Postgres URL, for many requests at once.
- `Turso`, for transactions that write at the same time. It is experimental.
- `Validate`, to check what a form or a JSON body holds: the [web guide](/guides/web).
- `Compress` and `Bytes`, for data that is not text.
