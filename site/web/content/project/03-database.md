# A database

The notes must stay when the server stops. The project keeps them in SQLite, a database in one file. It is built into Hex, and there is nothing to install.

## A table is a type

A note is a record. Three attributes turn the record into a table: `@deriving(Query.Table)` makes the table from the fields, `@name` names it, and the attributes on the fields say how each column is kept.

```hex file=src/tables.hex
/** A note. */
@deriving(Query.Table)
@name("notes")
pub type note = {
  @primary @autoIncrement id: int,
  @maxLength(80) title: string,
  body: string,
  @defaultNow added: Date.t,
}
```

`@primary @autoIncrement` makes `id` the key that the database fills in. `@maxLength(80)` is a check on the title. `@defaultNow` fills `added` with the time of the insert. The module is `Tables`, and `Tables.notes` is the table.

## A schema, and a migration

A schema names the tables of a database.

```hex file=src/schemas.hex
/** The database of the app: one table. */
pub let notes = Sqlite.schema("notes", [Tables.notes])
```

A database changes over time, and the changes are kept as numbered files, the migrations. You do not write them. `hex db generate` compares the schema with what it knew before, and writes the next file.

```sh
hex db generate
```

```text
wrote migrations/notes/0001_init.sql
```

It writes `migrations/notes/0001_init.sql`, and `snapshot.json` beside it, which is what the tables looked like then. The SQL is plain, and you can read it.

```sql file=migrations/notes/0001_init.sql
-- Migration 0001_init of the schema "notes" (SQLite), written by `hex db generate`.
-- It may be edited, for instance to fill a table.

create table "notes" (
  "id" integer not null primary key,
  "title" text not null check (length("title") <= 80),
  "body" text not null,
  "added" text not null default (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);
```

Add a column to the type later, run `hex db generate` again, and a `0002` file appears. `hex build` puts the migration files inside the binary.

## Asking the database

`Query` is the way to ask. A query is built from the table with functions you know from arrays, and `Query.all` and `Query.first` run it. They give a `result`, because a database can fail.

```hex file=src/store.hex
/** Every note, the newest first. */
pub let all = (db: Sql.t<'d>): result<array<Tables.note>, Sql.sqlError> =>
  db->Query.all(Tables.notes->Query.sortBy(n => n.id, Query.Desc))

/** Saves a note and gives it back, with its id. */
pub let add = (
  db: Sql.t<'d>,
  title: string,
  body: string,
): result<Tables.note, Sql.sqlError> => {
  let saved = db->Query.first(Query.insert(Tables.notes, {title, body}))?
  saved->Option.okOr(Sql.Decode(`${title} was not saved`))
}
```

`db` has the type `Sql.t<'d>`, with a type variable for the kind of database. Nothing in `Store` is only for SQLite. `Query.insert` gives the saved row, with the `id` the database chose.

## The page shows them

The server needs the database, and an error type for what can go wrong with it.

```hex file=src/app.hex
pub type appError = Database(Sql.sqlError)

// What the visitor sees when something fails inside. The cause goes to the
// log, not to the page.
let toResponse = (e: appError): Http.response =>
  switch e {
  | Database(e) => {
    Log.error("database", ~fields=[("error", Sql.message(e))])
    Http.html(Html.text("internal server error"), ~status=500)
  }
  }

let home = (db: Sql.t<'d>): result<Http.response, appError> => {
  let notes = Store.all(db)->Result.mapError(e => Database(e))?
  Ok(Http.html(Pages.home(notes)))
}

/** The router of the app, over any database. */
pub let routes = (db: Sql.t<'d>): Http.router<appError> => {
  let handle = (_req: Http.request, route: Routes.t) =>
    switch route {
    | Routes.Home => home(db)
    }
  Http.router(~onError=toResponse)->Http.routes(handle)
}
```

`Database` wraps the error of the database. What it says is for the log. The visitor gets a plain 500, because the text of a database error is not for them. `Http.router(~onError=toResponse)` says how to answer an error.

The page takes the notes.

```hex file=src/pages.hex
open Html

/** One note. */
let note = (n: Tables.note) =>
  li([], [strong([], [text(n.title)]), p([], [text(n.body)])])

/** The page of the app, with the notes it shows. */
pub let home = (notes: array<Tables.note>) =>
  html(
    [lang("en")],
    [
      head([], [meta([charset("utf-8")]), title([], [text("Notes")])]),
      body(
        [],
        [
          h1([], [a([href(Http.href(Routes.Home))], [text("Notes")])]),
          ul([id("notes")], notes->Array.map(note)),
        ],
      ),
    ],
  )
```

`main` opens the file, runs the migrations, and starts the server. A new database has no notes, so it writes a first one.

```hex file=src/main.hex
// A first note, so a new database has something to show.
let welcome = (db: Sql.t<'d>): result<unit, Error.t> => {
  let notes = Store.all(db)->Error.context("reading the notes")?
  if Array.length(notes) == 0 {
    let _ =
      Store.add(db, "Welcome", "Your first note.")
      ->Error.context("writing the first note")?
  }
  Ok()
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let db = Sqlite.connect("notes.db")->Error.context("opening notes.db")?
  db->Query.migrate(Schemas.notes)->Error.context("migrating")?
  welcome(db)?
  Console.log("listening on http://localhost:8080")
  Http.serve(App.routes(db), ~port=8080)?
  Ok()
}
```

`Query.migrate` runs the migration files that the database has not run yet, so running it each time is safe. Start the server again. The page lists the note, and the file `notes.db` is next to the program.

Next: a form for new notes.
