# Without reloading

A form that reloads the page works, and it is slow for a note. htmx is a small JavaScript library that sends a request from an attribute and puts the answer into the page. The server still builds the HTML. There is no JavaScript to write.

The package `htmx` makes the attributes from the routes you have, so a path is not written twice. Add it:

```sh
hex add github.com/hex-dot-sh/htmx
```

That writes one line in `hex.toml`, and the exact version in `hex.lock`. Commit both.

```toml file=hex.toml
[package]
name = "notes"
version = "0.1.0"
hex = "0.1"

[dependencies]
htmx = { git = "https://github.com/hex-dot-sh/htmx", tag = "v0.0.2" }
```

The module of the package is `Htmx`. Two things change on the server. The answer to `AddNote` is only the new note, and there is a route to delete one.

```hex file=src/routes.hex
/** The routes of the app. */
@deriving(Http.Route)
pub type t =
  | @Http.Route.get("/") Home
  | @Http.Route.post("/notes") AddNote
  | @Http.Route.delete("/notes/:id") DeleteNote({id: int})
```

`Store` learns to remove a note.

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
  let saved = try db->Query.first(Query.insert(Tables.notes, {title, body}))
  saved->Option.okOr(Sql.Decode(`${title} was not saved`))
}

/** Removes the note with `id`; nothing happens when there is none. */
pub let remove = (db: Sql.t<'d>, id: int): result<unit, Sql.sqlError> => {
  let doomed = Tables.notes->Query.filter(n => n.id == id)->Query.delete
  let _ = try db->Query.run(doomed)
  Ok()
}
```

The answers change.

```hex file=src/app.hex
pub type appError =
  | Database(Sql.sqlError)
  | Form(Http.httpError)
  | Invalid(string)

// What the visitor sees when something fails. A bad form says why, as text
// htmx puts beside the form; what went wrong inside goes to the log.
let toResponse = (e: appError): Http.response =>
  switch e {
  | Invalid(why) => Http.html(Html.text(why), ~status=400)
  | Form(e) => Http.html(Html.text(`${e}`), ~status=Http.errorStatus(e))
  | Database(e) => {
    Log.error("database", ~fields=[("error", Sql.message(e))])
    Http.html(Html.text("internal server error"), ~status=500)
  }
  }

let database = (r: result<'a, Sql.sqlError>): result<'a, appError> =>
  r->Result.mapError(e => Database(e))

let home = (db: Sql.t<'d>): result<Http.response, appError> => {
  let notes = try Store.all(db)->database
  Ok(Http.html(Pages.home(notes)))
}

// A title is 1 to 80 characters, as the table keeps it.
let validTitle = (title: string): result<string, appError> => {
  let t = title->String.trim
  if t == "" || String.length(t) > 80 {
    Error(Invalid("a title has 1 to 80 characters"))
  } else {
    Ok(t)
  }
}

// The answer is the new note, which htmx puts at the top of the list.
let addNote = (
  db: Sql.t<'d>,
  req: Http.request,
): result<Http.response, appError> => {
  let form = try req->Http.Request.formData->Result.mapError(e => Form(e))
  let title = try validTitle(form->Form.get("title")->Option.getOr(""))
  let body = form->Form.get("body")->Option.getOr("")->String.trim
  let saved = try Store.add(db, title, body)->database
  Ok(Http.html(Pages.added(saved)))
}

// An empty answer: htmx takes the note out of the page.
let deleteNote = (db: Sql.t<'d>, id: int): result<Http.response, appError> => {
  try Store.remove(db, id)->database
  Ok(Http.text(""))
}

/** The router of the app, over any database. */
pub let routes = (db: Sql.t<'d>): Http.router<appError> => {
  let handle = (req: Http.request, route: Routes.t) =>
    switch route {
    | Routes.Home => home(db)
    | Routes.AddNote => addNote(db, req)
    | Routes.DeleteNote({id}) => deleteNote(db, id)
    }
  Http.router(~onError=toResponse)->Http.routes(handle)
}
```

`addNote` gives the new note and nothing around it. `deleteNote` gives an empty answer. An error is only a sentence now, because htmx puts it in the page, and a whole page would be in the wrong place.

The form of this step needs htmx: with JavaScript off it does not post. To serve both, give the form the `action` and `method` of the last step as well, and let the handler ask `Htmx.Request.isHtmx(req)` to choose between a whole page and a part.

## The attributes

```hex file=src/pages.hex
open Html

/** Where the notes are. */
pub let notes = Htmx.Id("notes")

/** Where the form says why a note was not saved. */
pub let problem = Htmx.Id("problem")

/** Where the fields of the form are. */
pub let fields = Htmx.Id("fields")

let layout = (~title: string, children: array<Html.t>) =>
  html(
    [lang("en")],
    [
      head(
        [],
        [
          meta([charset("utf-8")]),
          Html.title([], [text(title)]),
          Htmx.script(),
        ],
      ),
      body(
        [],
        Array.concat(
          [h1([], [a([href(Http.href(Routes.Home))], [text("Notes")])])],
          children,
        ),
      ),
    ],
  )

/** One note, with a button that deletes it. */
let note = (n: Tables.note) =>
  li(
    [],
    [
      strong([], [text(n.title)]),
      p([], [text(n.body)]),
      button(
        [
          Htmx.request(Routes.DeleteNote({id: n.id})),
          Htmx.target(Htmx.Closest(Htmx.Css.Li)),
          Htmx.swap(Htmx.OuterHTML),
        ],
        [text("Delete")],
      ),
    ],
  )

// The two fields of the form, empty.
let blank = () => [
  input([name("title"), placeholder("Title"), required(true)]),
  textarea([name("body"), placeholder("What it says")], []),
]

/**
The answer to a note added: the note, an empty `problem`, and new empty
fields, so that the form is ready for the next note.
*/
pub let added = (n: Tables.note) =>
  fragment([note(n), Htmx.partial(problem, []), Htmx.partial(fields, blank())])

// htmx posts the form and puts the answer at the top of the notes. An
// answer that is an error goes to `problem` instead.
let addNote = () =>
  form(
    [
      Htmx.request(Routes.AddNote),
      Htmx.target(notes),
      Htmx.swap(Htmx.AfterBegin),
      Htmx.status("4xx", ~target=problem, ~swap=Htmx.InnerHTML),
    ],
    [
      div([id("fields")], blank()),
      button([], [text("Add a note")]),
      p([id("problem"), role("alert")], []),
    ],
  )

/** The page of the app, with the notes it shows. */
pub let home = (notes: array<Tables.note>) =>
  layout(~title="Notes", [addNote(), ul([id("notes")], notes->Array.map(note))])
```

Read the form from the top. `Htmx.request(Routes.AddNote)` is `hx-post="/notes"`. `Htmx.target(notes)` says where the answer goes, the list, and `Htmx.swap(Htmx.AfterBegin)` says how: at the start of it. So a new note shows at the top.

`Htmx.status("4xx", ~target=problem, ~swap=Htmx.InnerHTML)` is for an answer that is an error. It goes to the `p` called `problem`, not to the list. A good answer carries `Htmx.partial(problem, [])`, which empties that `p`, so an old error does not stay. It carries a second partial, which puts two new empty fields into `fields`, so the form is ready for the next note. A partial is a part of the answer that goes to a place of its own.

The button of each note is `hx-delete="/notes/2"`. Its target is the closest `li`, and `OuterHTML` replaces that whole element with the answer. The answer is empty, so the note is gone.

The head of the page loads htmx with `Htmx.script()`. Start the server, add a note, and delete one. The page does not reload.

```sh
curl -d "title=Milk&body=two+litres" localhost:8080/notes
curl -i -X DELETE localhost:8080/notes/2
```

```text
<li><strong>Milk</strong><p>two litres</p><button hx-delete="/notes/2" hx-target="closest li" hx-swap="outerHTML">Delete</button></li><hx-partial hx-target="#problem"></hx-partial><hx-partial hx-target="#fields"><input name="title" placeholder="Title" required><textarea name="body" placeholder="What it says"></textarea></hx-partial>
HTTP/1.1 200 OK
```

Next: tests, so that you can change the app without fear.
