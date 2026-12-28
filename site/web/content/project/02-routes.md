# Routes and links

The page should come from a server. The server needs to know its addresses, and in Hex an address is a case of a type. The lesson [A web server](/learn/web-server) explains the idea.

```hex file=src/routes.hex
/** The routes of the app. */
@deriving(Http.Route)
pub type t =
  | @Http.Route.get("/") Home
```

There is one route for now, `Home`, for `GET /`. A route is in its own file, `routes.hex`, so that the module `Routes` can be used by the pages and by the server.

The server is one function that answers a route, and a router built from it.

```hex file=src/app.hex
let handle = (_req: Http.request, route: Routes.t) =>
  switch route {
  | Routes.Home => Ok(Http.html(Pages.home()))
  }

/** The router of the app. */
pub let routes = () => Http.router()->Http.routes(handle)
```

`handle` is a `switch` on the route. When a route is added, this `switch` does not build until the new route has an answer. `Http.router()` is an empty router, and `Http.routes(handle)` adds the routes of the type.

The page now makes its link from the route, not from a string.

```hex file=src/pages.hex
open Html

/** The page of the app. */
pub let home = () =>
  html(
    [lang("en")],
    [
      head([], [meta([charset("utf-8")]), title([], [text("Notes")])]),
      body(
        [],
        [
          h1([], [a([href(Http.href(Routes.Home))], [text("Notes")])]),
          p([], [text("Nothing here yet.")]),
        ],
      ),
    ],
  )
```

`Http.href(Routes.Home)` is `/`. When a route changes its path, the link changes with it. A link to a route that does not exist does not build.

`main` starts the server.

```hex file=src/main.hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log("listening on http://localhost:8080")
  try Http.serve(App.routes(), ~port=8080)
  Ok()
}
```

`Http.serve` runs until the program is stopped. Run it with `hex dev`, which builds again each time you save a file, and open `http://localhost:8080`.

```sh
hex dev
```

You can also ask for it with `curl`. A path that is not a route gets a 404.

```sh
curl localhost:8080/
curl -s -o /dev/null -w "%{http_code}" localhost:8080/nope
```

```text
<!DOCTYPE html><html lang="en"><head><meta charset="utf-8"><title>Notes</title></head><body><h1><a href="/">Notes</a></h1><p>Nothing here yet.</p></body></html>
404
```

Next: a database for the notes.
