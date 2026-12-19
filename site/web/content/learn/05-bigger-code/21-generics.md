# Generics

Some code does not care what type it works on. The first item of an array is the first item, whatever the items are. A generic function says so with a type variable, written `'a`.

```hex
let first = (xs: array<'a>): option<'a> => xs->Array.get(0)

let pair = (a: 'a, b: 'b): ('a, 'b) => (a, b)

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(first([1, 2]))
  Console.log(first(["a"]))
  Console.log(pair(1, "one"))
  Ok()
}
```

```text
Some(1)
Some("a")
(1, "one")
```

`'a` stands for any type. In `first`, the item type of the array and of the answer are the same `'a`: an array of ints gives an `option<int>`. `pair` has two variables, so its two values may have different types.

You rarely write these. Hex works them out, as it works out the rest.

## When the type must be able to do something

A function that compares items cannot take just any type: it needs one that can be ordered. `where 'a: Ord` says so.

```hex
let largest = (xs: array<'a>): option<'a> where 'a: Ord =>
  xs->Array.reduce(None, (best, x) =>
    switch best {
    | Some(b) if b >= x => best
    | _ => Some(x)
    })

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(largest([3, 9, 2]))
  Console.log(largest(["pear", "apple"]))
  Ok()
}
```

```text
Some(9)
Some("pear")
```

`Ord` is a trait. The next lesson is about traits. Numbers and strings are ordered, so both calls work.

## Generic types

A type can have a variable too.

```hex
type box<'a> = {value: 'a}

type rec tree<'a> = Leaf | Node(tree<'a>, 'a, tree<'a>)

let rec size = (t: tree<'a>): int =>
  switch t {
  | Leaf => 0
  | Node(l, _, r) => size(l) + 1 + size(r)
  }

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let a = {value: 3}
  let b = {value: "x"}
  Console.log(a)
  Console.log(b)
  Console.log(size(Node(Node(Leaf, 1, Leaf), 2, Leaf)))
  Ok()
}
```

```text
{value: 3}
{value: "x"}
2
```

`box<int>` and `box<string>` are different types made from one definition. `option<'a>` and `array<'a>` are generic types you have used all along.

`type rec` is needed when a type uses itself, as `tree` does.

There is no cost for this at run time. Hex makes a copy of the function for each type it is used with, so a generic call is as fast as one written for that type.

The exact rules are in the reference: [Functions](/reference/5-functions) and [Traits](/reference/8-traits).

Next: traits.
