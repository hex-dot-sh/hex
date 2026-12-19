# Strings

A `string` is text, in UTF-8. It does not change: every function that "changes" a string gives you a new one.

The functions live in the `String` module, and their names are the ones JavaScript uses.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let raw = "  Ada Lovelace  "
  let name = String.trim(raw)
  Console.log(name)
  Console.log(String.toUpperCase(name))
  Console.log(String.split(name, " "))
  Console.log(String.replaceAll(name, "a", "4"))
  Console.log(String.slice(name, 0, 3))
  Console.log(String.repeat("ab", 3))
  Console.log(String.padStart("7", 3, "0"))
  Ok()
}
```

```text
Ada Lovelace
ADA LOVELACE
["Ada", "Lovelace"]
Ad4 Lovel4ce
Some("Ada")
ababab
007
```

`String.split` gives an array of strings. Arrays have their own lesson.

`String.slice` answers with `Some("Ada")`, not `"Ada"`. It is an `option`, and the next part says what that is.

## Yes or no questions

`includes`, `startsWith` and `endsWith` answer with a `bool`.

`indexOf` has a different answer. The text may not be there, and Hex has no `-1` for that. It gives an `option`: `Some(4)` when found, `None` when not.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let name = "Ada Lovelace"
  Console.log(name->String.includes("Love"))
  Console.log(name->String.startsWith("Ada"))
  Console.log(String.indexOf(name, "Love"))
  Console.log(String.indexOf(name, "xyz"))
  Ok()
}
```

```text
true
true
Some(4)
None
```

## The arrow

`name->String.includes("Love")` is the same as `String.includes(name, "Love")`. The arrow `->` puts the value on its left in the first place of the call. It reads left to right, which helps when calls are chained.

## Templates

There is no `+` for strings. To join text, use a template string, in backticks. Inside `${...}` goes any expression.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let first = "Ada"
  let last = "Lovelace"
  let letters = String.length(first) + String.length(last)
  Console.log(`${first} ${last} has ${letters} letters`)
  Console.log(`2 + 2 = ${2 + 2}`)
  Ok()
}
```

```text
Ada Lovelace has 11 letters
2 + 2 = 4
```

A template can show a number, a bool or any other value that can be shown. You do not convert it first.

## Text and numbers

A template turns a number into text. To go the other way, use `parse`. The text may not be a number, so the answer is an `option`.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(Int.parse("42"))
  Console.log(Int.parse("4x"))
  Console.log(Float.parse("2.5"))
  Console.log(Int.toString(255))
  Console.log(Int.toString(255, ~radix=16))
  Console.log(Float.toFixed(3.14159, 2))
  Ok()
}
```

```text
Some(42)
None
Some(2.5)
255
ff
3.14
```

`Int.toString` gives the text of a number, in another base with `~radix`. `Float.toFixed` keeps a number of digits after the point.

## Quotes and new lines

A backslash starts a special character: `\n` is a new line, `\t` a tab, `\"` a quote and `\\` a backslash. `\u{...}` is a character by its number, as in `\u{e9}` for `é`.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log("one\ntwo")
  Console.log("a \"quoted\" word and a back\\slash")
  Console.log(`it costs $${5}`)
  Ok()
}
```

```text
one
two
a "quoted" word and a back\slash
it costs $5
```

In a template, only `${` starts an expression. A `$` alone is a `$`.

## Length is in bytes

`String.length` counts bytes. For English letters a byte is a letter. For other text it is not.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(String.length("hello"))
  Console.log(String.length("héllo"))
  Ok()
}
```

```text
5
6
```

`é` takes two bytes in UTF-8. For this reason a string has no `s[0]`. To go over the characters, use `String.chars`. `String.slice` takes byte positions. A position inside a character has no text to give, so the answer is `None`.

The exact rules are in the reference: [Primitive types and literals](/reference/2-primitive-types-and-literals). Every function is in the library: [String](/std/String).

Next: choices and loops.
