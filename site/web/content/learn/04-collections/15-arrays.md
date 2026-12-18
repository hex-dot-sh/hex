# Arrays

An array holds many values of one type, in order. It is written with square brackets.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let nums = [3, 1, 4, 1, 5]
  Console.log(Array.length(nums))
  Console.log(nums[0])
  Console.log(nums[9])
  Console.log(nums->Array.at(-1))
  Console.log(nums->Array.unsafeGet(0))
  Ok()
}
```

```text
5
Some(3)
None
Some(5)
3
```

The first place is `0`. There are two ways to read one:

- `nums[0]` is an `option`: `Some(3)` here, and `None` when the place does not exist, as in `nums[9]`.
- `nums->Array.unsafeGet(0)` is the value. If the place does not exist, the program stops with a panic.

`Array.at(-1)` counts from the end, as in JavaScript, and is an `option` too. Use `[i]` and `at` when the index comes from outside, and `unsafeGet` only when you know the place is there.

## Changing every item, and picking some

The functions that work on a whole array take a function. They give a new array and leave the old one as it is.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let nums = [3, 1, 4, 1, 5]
  Console.log(nums->Array.map(n => n * 10))
  Console.log(nums->Array.filter(n => n > 2))
  Console.log(nums->Array.reduce(0, (sum, n) => sum + n))
  Console.log(nums)
  Ok()
}
```

```text
[30, 10, 40, 10, 50]
[3, 4, 5]
14
[3, 1, 4, 1, 5]
```

- `map` makes a new array by applying the function to each item.
- `filter` keeps the items for which the function says true.
- `reduce` folds the array into one value. It starts with `0`, and the function takes the value so far and the next item.

## Looking things up

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let nums = [3, 1, 4, 1, 5]
  Console.log(nums->Array.find(n => n > 3))
  Console.log(nums->Array.includes(4))
  Console.log(nums->Array.slice(1, 3))
  Console.log(Array.concat(nums, [9]))
  Console.log(["a", "b", "c"]->Array.join("-"))
  Console.log(Array.zip([1, 2], ["a", "b"]))
  Ok()
}
```

```text
Some(4)
true
[1, 4]
[3, 1, 4, 1, 5, 9]
a-b-c
[(1, "a"), (2, "b")]
```

`find` gives an `option`: the first item that matches, or `None`. `Array.concat` joins two arrays. Strings have no `+` and arrays have no `++`, so this is how to join them.

`Array.zip` pairs two arrays into an array of tuples.

## Sorting

`Array.toSorted` gives a new array and leaves the old one. It takes a function that compares two items.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let nums = [3, 1, 4, 1, 5]
  Console.log(nums->Array.toSorted((a, b) => compare(a, b)))
  Console.log(nums)
  Ok()
}
```

```text
[1, 1, 3, 4, 5]
[3, 1, 4, 1, 5]
```

`compare` works on any type that can be ordered.

`for name in names { ... }` goes over an array, as in the lesson on choices and loops.

An array never changes unless it is held by a `let mut` name. Adding and changing items is in the lesson on changing data.

Every function is in the library: [Array](/std/Array).

Next: maps and sets.
