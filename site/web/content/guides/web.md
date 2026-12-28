# Web

This guide shows how the web modules fit together: `Http` answers requests, `Html` writes pages, `Htmx`, a package, updates a page without a reload. Each example on this page runs.

The last lesson of the tour, [A web server](/learn/web-server), is the place to start. The [project](/learn/project) builds a whole app.

## Routes and answers

The lesson shows routes as a type, the `switch` that answers them, and `Http.test`. This example adds two things: a method that is not `GET`, and a handler that fails with an error of its own.

```hex
@deriving(Http.Route)
type route =
  | @Http.Route.get("/") Home
  | @Http.Route.get("/notes/:id") Note({id: int})
  | @Http.Route.delete("/notes/:id") Remove({id: int})

let handle = (_req: Http.request, r: route): result<Http.response, string> =>
  switch r {
  | Home => Ok(Http.text("home"))
  | Note({id}) => if id == 1 { Ok(Http.text("first note")) } else { Error("no such note") }
  | Remove({id}) => Ok(Http.text(`removed ${id}`))
  }

let app = Http.router(~onError=message => Http.text(message, ~status=404))->Http.routes(handle)

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let requests = [
    ("GET /", Http.Request.get("/")),
    ("GET /notes/1", Http.Request.get("/notes/1")),
    ("GET /notes/2", Http.Request.get("/notes/2")),
    ("DELETE /notes/1", Http.Request.delete("/notes/1")),
    ("POST /notes/1", Http.Request.post("/notes/1")),
  ]
  for (name, req) in requests {
    let res = Http.test(app, req)
    Console.log(`${name} -> ${res.status} ${Http.Response.text(res)}`)
  }
  Console.log(Http.href(Note({id: 7})))
  Ok()
}
```

```text
GET / -> 200 home
GET /notes/1 -> 200 first note
GET /notes/2 -> 404 no such note
DELETE /notes/1 -> 200 removed 1
POST /notes/1 -> 405 method not allowed
/notes/7
```

A handler returns a `result`. Its error is your own type: `~onError` turns it into an answer. Without `~onError` an error is logged and the answer is a plain 500, so no detail leaks.

`POST /notes/1` matches no route with that method, so the answer is 405.

## Pages

A page is a value of `Html`. An element is a function of its attributes and its children. `open Html` brings the elements and the attributes into the file. `text` escapes what it is given.

```hex
open Html

let page = (name: string, items: array<string>) =>
  html([lang("en")], [
    head([], [title([], [text("Notes")])]),
    body([], [
      h1([class("top")], [text(`Notes of ${name}`)]),
      ul([], items->Array.map(item => li([], [text(item)]))),
    ]),
  ])

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(Html.toString(page("<Ada>", ["Buy milk", "Write"])))
  Ok()
}
```

```text
<!DOCTYPE html><html lang="en"><head><title>Notes</title></head><body><h1 class="top">Notes of &lt;Ada&gt;</h1><ul><li>Buy milk</li><li>Write</li></ul></body></html>
```

`<Ada>` came out as `&lt;Ada&gt;`. Text from a visitor cannot become markup. `Http.html(page(...))` is the answer of a handler.

## Forms

`Http.Request.formAs` reads a form into a record with `@deriving(Json)`. `Validate.check` checks the rules written on its fields and returns every rule that is broken.

```hex
@deriving(Json, Validate)
type signup = {@maxLength(8) name: string, @min(13) age: int}

@deriving(Http.Route)
type route = | @Http.Route.post("/signup") Signup

let handle = (req: Http.request, r: route): result<Http.response, Http.httpError> =>
  switch r {
  | Signup => {
    let input: signup = try req->Http.Request.formAs
    switch Validate.check(input) {
    | Ok(s) => Ok(Http.text(`Welcome, ${s.name}!`))
    | Error(errors) => Ok(Http.json(errors, ~status=422))
    }
  }
  }

let refuse = (e: Http.httpError) => Http.text(`${e}`, ~status=Http.errorStatus(e))

let app = Http.router(~onError=refuse)->Http.routes(handle)

let send = (fields: array<(string, string)>) => {
  let res = Http.test(app, Http.Request.post("/signup", ~form=Form.fromEntries(fields)))
  Console.log(`${res.status} ${Http.Response.text(res)}`)
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  send([("name", "Ada"), ("age", "36")])
  send([("name", "Ada Lovelace"), ("age", "9")])
  send([("name", "Ada"), ("age", "old")])
  Ok()
}
```

```text
200 Welcome, Ada!
422 [{"path":"$.name","rule":"maxLength","message":"must have at most 8 characters"},{"path":"$.age","rule":"min","message":"must be at least 13"}]
400 JsonBody(expected int at $.age, found "old")
```

The first form is good. The second breaks two rules, and the answer names both. The third has an age that is not a number: `formAs` fails, `try` returns the error, and `~onError` answers with the status `Http.errorStatus` gives it.

## Without a reload

`Htmx` writes the attributes of htmx. It is a package, which `hex add github.com/hex-dot-sh/htmx` puts in your `hex.toml`. A request names a route, so its method and its path come from the type. The answer is a piece of HTML that htmx puts into the page.

```hex
open Html

@deriving(Http.Route)
type route =
  | @Http.Route.get("/") Home
  | @Http.Route.post("/likes") Like

let count = Htmx.Id("count")

let home = () =>
  html([lang("en")], [
    head([], [title([], [text("Likes")]), Htmx.script()]),
    body([], [
      span([id("count")], [text("0")]),
      button(
        [Htmx.request(Like), Htmx.target(count), Htmx.swap(Htmx.InnerHTML)],
        [text("Like")],
      ),
    ]),
  ])

let handle = (req: Http.request, r: route): result<Http.response, string> =>
  switch r {
  | Home => Ok(Http.html(home()))
  | Like => Ok(Http.html(text(if Htmx.Request.isHtmx(req) { "1" } else { "?" })))
  }

let app = Http.router()->Http.routes(handle)

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let page = Http.Response.text(Http.test(app, Http.Request.get("/")))
  let from = page->String.indexOf("<button")->Option.getOr(0)
  let stop = page->String.indexOf("</button>")->Option.getOr(0)
  Console.log(page->String.slice(from, stop)->Option.getOr(""))
  let click = Http.Request.post("/likes", ~headers=[("hx-request", "true")])
  Console.log(Http.Response.text(Http.test(app, click)))
  Ok()
}
```

```text
<button hx-post="/likes" hx-target="#count" hx-swap="innerHTML">Like
1
```

The button carries `hx-post="/likes"`. If the path of `Like` changes, the button changes with it. `Htmx.script()` is the tag that loads htmx.

## Middleware

A middleware is a function of the request and the rest of the server. `Http.use` adds one. `Http.Middleware` has the usual ones: `logger`, `recover`, `requestId`, `cors`, `csrf` and `rateLimit`.

```hex
let stamp = (req: Http.request, next: Http.request => Http.response): Http.response => {
  let res = next(req)
  let mut headers = res.headers
  headers->Http.Headers.set("x-served-by", "hex")
  {...res, headers}
}

let app =
  Http.router()
  ->Http.use(stamp)
  ->Http.get("/", _ => Ok(Http.text("hi")))

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let res = Http.test(app, Http.Request.get("/"))
  Console.log(Http.Headers.get(res.headers, "x-served-by"))
  Ok()
}
```

```text
Some("hex")
```

## Serving

`Http.serve` runs the router until the program stops. `Http.static` serves the files of a folder. Run starts the server, asks it for `/`, and stops it.

```hex ignore
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let site = app->Http.static("public")
  Console.log("listening on http://localhost:8080")
  try Http.serve(site, ~port=8080)
  Ok()
}
```

`hex dev` rebuilds and restarts the server on each save.

## On a server

To put the app on a server, build it for that machine and copy one file.

```text
$ hex build --release --target x86_64-linux
```

- **The binary.** A Linux build is one static binary that runs on any distribution. It needs no Hex on the server. The migrations of a database are inside it.
- **Files.** `Http.static` reads its folder when a request comes, so the folder goes to the server beside the binary.
- **Settings.** The port, the address of the database and the keys come from the environment, so the same binary runs everywhere. The step [One binary](/learn/project/release) reads two of them, and `Env.load` in the [system guide](/guides/system) reads many.
- **TLS.** Give `Http.serve` a certificate with `~tls`, or serve plain HTTP on a local port behind a proxy that holds the certificate. The [security guide](/guides/security#tls) shows the first.
- **Stopping.** `Http.serve` listens on every address of the machine, and runs until the program gets SIGTERM or SIGINT. That is what a service manager sends to stop it.
- **Logs.** `Log` writes to standard error, one line an entry. The service manager keeps what the program writes there.
- **Smaller answers.** `Http.serve(app, ~port, ~compress=true)` sends text of 1 KB or more as brotli or gzip when the browser takes it.

## Where to go next

- `Http.Cookie` for cookies, and the [security guide](/guides/security) for signed ones.
- `Http.fetch` to call another server, and `Http.withMock` to test code that does.
- `Http.Sse` and `Http.WebSocket` for answers that stay open.
- `PageTest` to test a page as a visitor uses it: the [testing guide](/guides/testing).
- `Html.Css` to write a style sheet with types.
