# Coming from JavaScript

This page is for people who write JavaScript or TypeScript. It says what Hex keeps, what it changes, and which lessons of the tour to read.

## What you already know

The library uses the names of JavaScript: `Array.map`, `String.trim`, `Math.floor`, `Map`, `Set`, `Console.log`. Arrow functions, template strings and the spread `{...user}` are written the same way.

| JavaScript | Hex |
| --- | --- |
| `const x = 1` | `let x = 1` |
| `let x = 1` | `let mut x = 1` |
| `xs.map(f)` | `xs->Array.map(f)` |
| `s.trim()` | `s->String.trim` |
| `"a" + name` | `` `a${name}` `` |
| `a === b` | `a == b` |
| `for (const x of xs)` | `for x in xs` |
| `null`, `undefined` | `None`, in an `option` |
| `a ?? b` | `a ?? b`, where `a` is an `option` |
| `throw`, `try`, `catch` | `Error(e)` in a `result`, and `try` and `catch` for one `result` |
| `import {f} from "./geometry"` | `Geometry.f`, with no import |
| `await f()` | `f()` |
| `Promise.all([a(), b()])` | `Task.both(a, b)` |
| `type Status = "open" \| "done"` | `type status = Open \| Done` |
| `interface User {name: string}` | `type user = {name: string}` |

## A missing value is an option

There is no `null` and no `undefined`. What JavaScript answers with `undefined`, `NaN` or `-1`, Hex answers with an `option`: `Some(value)` or `None`.

```js
names[5]              // undefined
names[5] ?? "nobody"  // "nobody"
names[0]?.length      // 3
parseInt("abc")       // NaN
"hex".indexOf("z")    // -1
```

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let names = ["Ada", "Linus"]
  Console.log(names[5])
  Console.log(names[5] ?? "nobody")
  Console.log(names[0]->Option.map(String.length))
  Console.log(Int.parse("abc"))
  Console.log(String.indexOf("hex", "z"))
  Ok()
}
```

```text
None
nobody
Some(3)
None
None
```

An `option<int>` is not an `int`. The program does not build until you say what happens for `None`.

## An error is a result

There is no `throw`. A function that can fail returns a `result`, and its type says so. `try` before a call gives the value, or returns the error from your function. `try x catch { ... }` handles the error there; it is for that one `result`, not for a whole block.

```js
function url(text) {
  const n = Number(text)
  if (Number.isNaN(n)) throw new Error(`not a number: ${text}`)
  return `http://localhost:${n}`
}
```

```hex
let port = (text: string): result<int, string> =>
  Int.parse(text)->Option.okOr(`not a number: ${text}`)

let url = (text: string): result<string, string> => {
  let n = try port(text)
  Ok(`http://localhost:${n}`)
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(url("8080"))
  Console.log(url("abc"))
  Ok()
}
```

```text
Ok("http://localhost:8080")
Error("not a number: abc")
```

## Two names never share a value

In JavaScript two names can hold the same array, and a change through one shows through the other. In Hex it never does. A value changes only through a `let mut` name, and only for that name.

```js
const a = [1, 2, 3]
const b = a
a.push(4)
b                   // [1, 2, 3, 4]
[1, 2] === [1, 2]   // false
```

```hex
type user = {name: string}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let mut a = [1, 2, 3]
  let b = a
  a->Array.push(4)
  Console.log(a)
  Console.log(b)
  Console.log([1, 2] == [1, 2])
  let ada: user = {name: "Ada"}
  Console.log(ada == {name: "Ada"})
  Ok()
}
```

```text
[1, 2, 3, 4]
[1, 2, 3]
true
true
```

`==` compares what the values hold. There is no `===`, and no equality of identity.

## Whole numbers and decimal numbers

JavaScript has one `number`. Hex has `int` and `float`, and they do not mix: `1 + 2.5` does not build. Dividing two `int` gives an `int`.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(7 / 2)
  Console.log(7.0 / 2.0)
  Console.log(Int.toFloat(7) / 2.0)
  Ok()
}
```

```text
3
3.5
3.5
```

## A variant where you wrote strings

A union of strings in TypeScript is a variant in Hex. A case can carry data, and a `switch` that forgets a case does not build.

```hex
type status = Open | Done({by: string})

let label = (s: status): string =>
  switch s {
  | Open => "open"
  | Done({by}) => `done by ${by}`
  }

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(label(Open))
  Console.log(label(Done({by: "Ada"})))
  Ok()
}
```

```text
open
done by Ada
```

## No await

A function that waits is called like any other. There is no `async`, no `await` and no promise. To run two things at once, give them to `Task.both`.

```js
const [a, b] = await Promise.all([slowSquare(3), slowSquare(4)])
```

```hex
let slowSquare = (n: int): int => {
  Task.sleep(~ms=50)
  n * n
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let (a, b) = Task.both(() => slowSquare(3), () => slowSquare(4))
  Console.log(`${a} ${b}`)
  Ok()
}
```

```text
9 16
```

## What is not there

- No classes, no `this` and no methods. Functions live in modules, and `->` chains them.
- No `import`. A file is a module, used by its name.
- No `node_modules` and no runtime to install. `hex build` makes one binary.

## What to read

Skim these, the names are the ones you know: [Hello](/learn/hello), [Strings](/learn/strings), [Functions](/learn/functions), [Arrays](/learn/arrays), [Maps and sets](/learn/maps).

Read these, they are where Hex differs: [Values](/learn/values), [Numbers and booleans](/learn/numbers), [Variants](/learn/variants), [Option](/learn/option), [Results and errors](/learn/results), [Pattern matching](/learn/patterns), [Changing data](/learn/changing-data), [Modules](/learn/modules), [Tasks](/learn/tasks).
