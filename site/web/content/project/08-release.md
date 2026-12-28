# One binary

`hex build` makes a program that is quick to build. `hex build --release` makes one that is quick to run. It takes longer, and it is the one to put on a server.

The settings of a server change from place to place: the database file and the port. They come from the environment, not from the code, so the same binary runs everywhere. `Env.get` gives an `option`, and the code says what the default is. A program with more settings reads them all at once with `Env.load`; the [system guide](/guides/system) shows it.

```hex file=src/main.hex
// A first note, so a new database has something to show.
let welcome = (db: Sql.t<'d>): result<unit, Error.t> => {
  let notes = try Store.all(db)->Error.context("reading the notes")
  if Array.length(notes) == 0 {
    let _ = try Store.add(db, "Welcome", "Your first note.")
    ->Error.context("writing the first note")
  }
  Ok()
}

// The settings come from the environment, so the same binary runs anywhere:
// `NOTES_DB` is the database file, `PORT` the port.
let port = (): result<int, Error.t> =>
  switch Env.get("PORT") {
  | None => Ok(8080)
  | Some(text) =>
    Int.parse(text)->Option.okOr(Error.make(`PORT is not a number: ${text}`))
  }

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let file = Env.get("NOTES_DB")->Option.getOr("notes.db")
  let db = try Sqlite.connect(file)->Error.context(`opening ${file}`)
  try db->Query.migrate(Schemas.notes)->Error.context("migrating")
  try welcome(db)
  let port = try port()
  Console.log(`listening on http://localhost:${port}`)
  try Http.serve(App.routes(db), ~port)
  Ok()
}
```

A port that is not a number is a mistake of whoever started the program, so it stops with a message. `Int.parse` gives `None` for text that is not a number, and `Option.okOr` turns that into an error with a sentence.

Build the release program.

```sh
hex build --release
```

It prints nothing when it works. The result is `notes`, one file. The migrations are inside it. It does not need Hex, the `src/` folder or the `migrations/` folder to run. Copy it to another folder, or to another machine of the same kind, and start it.

```sh
PORT=8099 NOTES_DB=/var/lib/notes/data.db ./notes
```

```text
listening on http://localhost:8099
```

A wrong port stops it.

```sh
PORT=abc ./notes
```

```text
error: PORT is not a number: abc
```

## The whole package

This is what the project holds now. The folder `examples/learn-notes/` in the Hex repository has the same files, and a test builds both and compares them.

```text
hex.toml
migrations/notes/0001_init.sql
migrations/notes/snapshot.json
src/app.hex
src/app.test.hex
src/main.hex
src/pages.hex
src/routes.hex
src/schemas.hex
src/store.hex
src/tables.hex
```

## Where to go from here

The app has no sign-in. Anyone who can reach it can add and delete. A real app also needs forms that carry a token against forged requests, a signed cookie for a session, and a login. `Http.Middleware.csrf` and `Http.Cookie.setSigned` are the parts for that, and the [security guide](/guides/security#signing-in) puts them together. The [web guide](/guides/web#on-a-server) says what a server needs. The `Store` functions take any `Sql.t`, so the same app can run on Postgres by connecting with `Postgres.connect` and a schema made with `Postgres.schema`.

This is the end of the project.
