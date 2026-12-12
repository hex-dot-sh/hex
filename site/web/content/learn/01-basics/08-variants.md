# Variants

A variant is a value that is one of several named cases. A case may carry data.

The programs here take a variant apart with `switch`, and put the code in a function. Both have their own lessons: for now, read `switch` as "do the line of the case that matches".

```hex
type shape = Circle({radius: float}) | Square(float) | Rect(float, float)

let area = (s: shape): float =>
  switch s {
  | Circle({radius}) => 3.14 * radius * radius
  | Square(side) => side * side
  | Rect(w, h) => w * h
  }

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(area(Circle({radius: 2.0})))
  Console.log(area(Square(3.0)))
  Console.log(area(Rect(2.0, 4.5)))
  Ok()
}
```

```text
12.56
9.0
9.0
```

`shape` has three cases. `Circle` carries a record, `Square` a float, `Rect` two floats. A case with a name only is a case with no data.

## switch must cover every case

`switch` on a variant names what to do for each case. Matching is how you take the data out: `Rect(w, h)` binds the two floats to `w` and `h`.

If a case is missing, the program does not build. Saved as `colors.hex`:

```hex ignore
type color = Red | Green | Rgb(int, int, int)

let name = (c: color): string =>
  switch c {
  | Red => "red"
  | Rgb(r, g, b) => `rgb(${r}, ${g}, ${b})`
  }

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(name(Green))
  Ok()
}
```

```text
error: `switch` does not handle every case
 --> colors.hex:4:10
  |
4 |   switch c {
  |          ^ missing case: `Green`
  |
  = help: add a case for each, or `| _ => ...` for everything else
```

This is a good thing. When you add a case to a variant later, Hex shows you each `switch` you must change.

## Variants print themselves

```hex
type color = Red | Green | Rgb(int, int, int)

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(Red)
  Console.log(Rgb(1, 2, 3))
  Ok()
}
```

```text
Red
Rgb(1, 2, 3)
```

## Use a variant instead of a string

A string can say "red" or "reed" and nothing stops the typo. A variant has a fixed set of cases, so a typo is an error when you build, and `switch` checks that you handled every case.

You have already seen variants: `option` is `Some(x)` or `None`, and `result` is `Ok(x)` or `Error(e)`.

Next: option.
