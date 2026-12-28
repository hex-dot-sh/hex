# A form

A note comes from a form. The browser sends it as `POST /notes`, so the app needs a route for that.

```hex file=src/routes.hex
/** The routes of the app. */
@deriving(Http.Route)
pub type t =
  | @Http.Route.get("/") Home
  | @Http.Route.post("/notes") AddNote
```

## Reading the form

The answer to `AddNote` reads the form, checks the title, saves the note and sends the browser back to the page. Many things can go wrong on the way, and each one is a case of one error type.

```hex file=src/app.hex
pub type appError =
  | Database(Sql.sqlError)
  | Form(Http.httpError)
  | Invalid(string)

// What the visitor sees when something fails. A bad form says why; what
// went wrong inside goes to the log, not to the page.
let toResponse = (e: appError): Http.response =>
  switch e {
  | Invalid(why) => Http.html(Pages.problem(why), ~status=400)
  | Form(e) => Http.html(Pages.problem(`${e}`), ~status=Http.errorStatus(e))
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

// The browser sends the form, and gets sent back to the page.
let addNote = (
  db: Sql.t<'d>,
  req: Http.request,
): result<Http.response, appError> => {
  let form = try req->Http.Request.formData->Result.mapError(e => Form(e))
  let title = try validTitle(form->Form.get("title")->Option.getOr(""))
  let body = form->Form.get("body")->Option.getOr("")->String.trim
  let _ = try Store.add(db, title, body)->database
  Ok(
    {
      ...Http.text("", ~status=303),
      headers: Http.Headers.fromArray([("location", Http.href(Routes.Home))]),
    },
  )
}

/** The router of the app, over any database. */
pub let routes = (db: Sql.t<'d>): Http.router<appError> => {
  let handle = (req: Http.request, route: Routes.t) =>
    switch route {
    | Routes.Home => home(db)
    | Routes.AddNote => addNote(db, req)
    }
  Http.router(~onError=toResponse)->Http.routes(handle)
}
```

Read `addNote` from the top. `Http.Request.formData` can fail, and `try` stops there and gives the error to the router. `validTitle` is a function that gives a `result`: the trimmed title, or `Invalid` with a sentence. `Store.add` is the database again. Each step that can fail ends with `try`, and the rest of the function reads as if nothing could go wrong.

`toResponse` is where the errors turn into answers. `Invalid` is for the visitor, so its text goes into a page, with the status 400. A `Database` error is not, so its text goes to the log.

The answer that follows a good form is a redirect: status 303, and the header `location`. The browser asks for `/` again and sees the new note. This way a reload does not send the form twice.

## The form on the page

```hex file=src/pages.hex
open Html

let layout = (~title: string, children: array<Html.t>) =>
  html(
    [lang("en")],
    [
      head([], [meta([charset("utf-8")]), Html.title([], [text(title)])]),
      body(
        [],
        Array.concat(
          [h1([], [a([href(Http.href(Routes.Home))], [text("Notes")])])],
          children,
        ),
      ),
    ],
  )

/** One note. */
let note = (n: Tables.note) =>
  li([], [strong([], [text(n.title)]), p([], [text(n.body)])])

// A plain form: the browser posts it to `AddNote`.
let addNote = () =>
  form(
    [action(Http.href(Routes.AddNote)), method("post")],
    [
      input([name("title"), placeholder("Title"), required(true)]),
      textarea([name("body"), placeholder("What it says")], []),
      button([], [text("Add a note")]),
    ],
  )

/** The page of the app, with the notes it shows. */
pub let home = (notes: array<Tables.note>) =>
  layout(~title="Notes", [addNote(), ul([id("notes")], notes->Array.map(note))])

/** The page for a form that cannot be saved, with why. */
pub let problem = (why: string) =>
  layout(
    ~title="Not saved",
    [
      p([role("alert")], [text(why)]),
      a([href(Http.href(Routes.Home))], [text("Back to the notes")]),
    ],
  )
```

`layout` is the part that every page shares, so the page for an error looks like the others. The form is a plain HTML form: the browser posts it to the path of `AddNote`.

Start the server and try it. A note with a title is saved. An empty title gets the page `Not saved`.

```sh
curl -i -d "title=Milk&body=two+litres" localhost:8080/notes
curl -d "title=&body=none" localhost:8080/notes
```

```text
HTTP/1.1 303 See Other
location: /
...
<!DOCTYPE html><html lang="en"><head><meta charset="utf-8"><title>Not saved</title></head><body><h1><a href="/">Notes</a></h1><p role="alert">a title has 1 to 80 characters</p><a href="/">Back to the notes</a></body></html>
```

This works in any browser. Next: make it feel faster, with htmx.
