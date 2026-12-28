# Start the package

The project is a small web app: a page of notes. You add a note with a form and delete one with a button, and the page does not reload. The notes live in a database. At the end the app is one file that you can copy to a server.

The project uses what the tour taught: packages, the web server, `result` and `try`, tests. Each step ends with a program that builds, and the next step adds to it.

## A new package

```sh
hex new notes
cd notes
```

`hex new` writes `hex.toml`, `src/main.hex` and `src/main.test.hex`. This project does not use the greeting that they hold, so delete the test and replace `main.hex`.

```sh
rm src/main.test.hex
```

`hex.toml` stays as it is.

```toml file=hex.toml
[package]
name = "notes"
version = "0.1.0"
hex = "0.1"
```

## A first page

A page is a value of the type `Html.t`. It is made with functions that have the names of HTML tags: `h1`, `p`, `body`. Each takes an array of attributes and an array of children. `open Html` at the top of the file brings the names in.

```hex file=src/pages.hex
open Html

/** The page of the app. */
pub let home = () =>
  html(
    [lang("en")],
    [
      head([], [meta([charset("utf-8")]), title([], [text("Notes")])]),
      body([], [h1([], [text("Notes")]), p([], [text("Nothing here yet.")])]),
    ],
  )
```

For now `main` only prints the page, so you can see what `Html` makes.

```hex file=src/main.hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(Html.toString(Pages.home()))
  Ok()
}
```

Build it and run it.

```sh
hex build
./notes
```

```text run
<!DOCTYPE html><html lang="en"><head><meta charset="utf-8"><title>Notes</title></head><body><h1>Notes</h1><p>Nothing here yet.</p></body></html>
```

The text of the page is escaped, so a note that holds `<script>` shows as text and does not run. You do not have to remember that: `Html.text` does it.

Next: a server that sends the page.
