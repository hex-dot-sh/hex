# A web server

A web server answers requests. In Hex you write the addresses it knows as a type, and one function that answers them.

```hex
@deriving(Json)
type total = {sum: int}

@deriving(Http.Route)
type route =
  | @Http.Route.get("/") Home
  | @Http.Route.get("/hello/:name") Hello({name: string})
  | @Http.Route.get("/add") Add({a: int, b: int})

let handle = (_req: Http.request, r: route) =>
  switch r {
  | Home => Ok(Http.html(Html.h1([], [Html.text("Home")])))
  | Hello({name}) => Ok(Http.text(`Hello, ${name}!`))
  | Add({a, b}) => Ok(Http.json({sum: a + b}))
  }

let app = Http.router()->Http.routes(handle)

pub let main = (_args: array<string>): result<unit, Error.t> => {
  for path in ["/", "/hello/Ada", "/add?a=2&b=3", "/add?a=x&b=3", "/nope"] {
    let res = Http.test(app, Http.Request.get(path))
    Console.log(`${path} -> ${res.status} ${Http.Response.text(res)}`)
  }
  Console.log(Http.href(Hello({name: "Ada"})))
  Console.log(Http.href(Add({a: 1, b: 2})))
  Ok()
}
```

```text
/ -> 200 <h1>Home</h1>
/hello/Ada -> 200 Hello, Ada!
/add?a=2&b=3 -> 200 {"sum":5}
/add?a=x&b=3 -> 404 not found
/nope -> 404 not found
/hello/Ada
/add?a=1&b=2
```

## Routes are a type

Each case of `route` is an address. `@Http.Route.get("/hello/:name")` says that a `GET` to `/hello/` and some text is `Hello`, and the text is the field `name`. A field that is not in the path, as `a` and `b` in `/add`, comes from the query: `/add?a=2&b=3`.

The fields have types. `/add?a=x&b=3` does not match `Add`, because `x` is not an `int`, so the server answers 404.

## One switch answers them all

`handle` is a `switch` on the route. If you add a case to `route` and forget its answer, the program does not build. A route cannot exist without a handler.

A handler answers with `Http.html`, `Http.text` or `Http.json`. `Http.json` uses the `@deriving(Json)` of the lesson on JSON.

## Links are checked too

`Http.href(Hello({name: "Ada"}))` is `/hello/Ada`. A page makes its links from the route, so a path is not written as text in two places, and a link to a route that does not exist does not build.

## Testing without a server

`Http.test` calls the router directly, with no socket. That is why this page could run it, and why tests of a server are fast. The lesson on testing has more.

## Starting it

To serve for real, give the router and a port to `Http.serve`. It runs until the program is stopped. Run starts it, asks it for `/`, and stops it.

```hex ignore
pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log("listening on http://localhost:8080")
  try Http.serve(app, ~port=8080)
  Ok()
}
```

Built into the same program, with the same `app`, it answers:

```text
$ curl localhost:8080/hello/Ada
Hello, Ada!
$ curl -s -o /dev/null -w "%{http_code}" localhost:8080/nope
404
```

`hex dev` rebuilds and restarts the server on each save. That is the way to work on one.

Every function is in the library: [Http](/std/Http). The [web guide](/guides/web) goes on from here.

This is the last lesson. Go on with [the project](/learn/project): it builds a whole web app with a database, a form and a page that updates. The three pages after this one are for looking things up.
