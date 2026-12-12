# Tests

The router is a value, and `Http.test` calls it with no socket. A test of the app is a function that builds a request, asks, and compares. The database is a second value: `sqlite::memory:` is a database that lives in memory and starts empty, so each test has its own.

```hex file=src/app.test.hex
// A database in memory, migrated, so each test starts with no notes.
let database = (): Sqlite.t => {
  let made = Sqlite.connect("sqlite::memory:")->Result.flatMap(db => {
    db->Query.migrate(Schemas.notes)?
    Ok(db)
  })
  switch made {
  | Ok(db) => db
  | Error(e) => panic(Sql.message(e))
  }
}

// The router logs each request; the log is kept out of the test's output.
let ask = (app: Http.router<appError>, req: Http.request): Http.response => {
  let (res, _) = Log.collect(() => Http.test(app, req))
  res
}

let post = (title: string, body: string): Http.request =>
  Http.Request.post(
    "/notes",
    ~form=Form.fromEntries([("title", title), ("body", body)]),
  )

let testNoNotesAtFirst = () => {
  let res = ask(routes(database()), Http.Request.get("/"))
  Test.equal(res.status, 200)
  Test.equal(res->Http.Response.text->String.includes("<li>"), false)
}

let testAddANote = () => {
  let db = database()
  let res = ask(routes(db), post("Milk", "two litres"))
  Test.equal(res.status, 200)
  Test.equal(res->Http.Response.text->String.includes("Milk"), true)
  let saved = Store.all(db)
  Test.equal(
    saved->Result.map(notes => notes->Array.map(n => n.title)),
    Ok(["Milk"]),
  )
}

let testATitleIsRequired = () => {
  let db = database()
  let res = ask(routes(db), post("  ", "no title"))
  Test.equal(res.status, 400)
  Test.equal(res->Http.Response.text, "a title has 1 to 80 characters")
  Test.equal(Store.all(db)->Result.map(Array.length), Ok(0))
}

let testDeleteANote = () => {
  let db = database()
  let _ = Store.add(db, "Milk", "two litres")
  let res = ask(routes(db), Http.Request.delete("/notes/1"))
  Test.equal(res.status, 200)
  Test.equal(Store.all(db)->Result.map(Array.length), Ok(0))
}
```

A file named `app.test.hex` is the test file of `app.hex`. It sees the same names, so the tests use `routes`, `appError` and `Store` as they are written. A function whose name starts with `test` is a test.

`ask` runs a request inside `Log.collect`, so the log that the app writes for an error does not fill the output of the tests. `post` builds the request that a browser sends for the form.

Run them.

```sh
hex test
```

```text
ok    notes  4 tests  0.01s
```

Each test checks what it says: the page with no notes, a note added, a title refused, a note deleted. The tests of the title and of the delete check the database too, not only the answer.

Next: one file to run anywhere.
