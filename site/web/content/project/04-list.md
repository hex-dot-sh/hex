# Notes on the page

The notes are in the database. Now the page shows them. A query can fail, so the server needs an answer for an error too.

## An error of the app

The router now takes the database, and the app gets an error type for what can go wrong.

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
  let notes = try Store.all(db)->Result.mapError(e => Database(e))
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

A handler returns a `result`. `home` asks `Store` for the notes, and `Result.mapError` wraps the error of the database in `Database`, the one case of `appError` for now.

`Http.router(~onError=toResponse)` says how to answer an error. `Log.error` writes a line to the log, with the cause as a field. The visitor gets a plain 500, because the text of a database error is not for them.

## The list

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

`main` gives the database to the router, and no longer counts the notes.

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

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let db = try Sqlite.connect("notes.db")->Error.context("opening notes.db")
  try db->Query.migrate(Schemas.notes)->Error.context("migrating")
  try welcome(db)
  Console.log("listening on http://localhost:8080")
  try Http.serve(App.routes(db), ~port=8080)
  Ok()
}
```

Start the server again. The page lists the note.

Next: a form for new notes.
