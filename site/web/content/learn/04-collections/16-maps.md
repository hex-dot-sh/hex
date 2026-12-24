# Maps and sets

A `Map` holds values by key. A `Set` holds values with no repeats. Both keep the order in which things were added, as JavaScript's `Map` and `Set` do.

## Map

A map is built empty and then filled, so it is held by a `let mut` name. `Map.set` changes the map in place. The lesson on changing data, after this one, has the rules.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let mut stock = Map.make()
  stock->Map.set("tea", 5)
  stock->Map.set("coffee", 2)
  Console.log(stock->Map.get("tea"))
  Console.log(stock->Map.get("milk"))
  Console.log(stock->Map.has("coffee"))
  Console.log(stock->Map.size)
  Ok()
}
```

```text
Some(5)
None
true
2
```

`Map.get` gives an `option`, as every lookup does: a key that is not there is `None`, not an error. The key and value types are worked out from what you put in.

Setting a key again replaces its value. `Map.delete` removes a key.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let mut stock = Map.make()
  stock->Map.set("tea", 5)
  stock->Map.set("coffee", 2)
  stock->Map.set("tea", 4)
  Console.log(stock->Map.keys)
  for (name, count) in stock->Map.entries {
    Console.log(`${name}: ${count}`)
  }
  stock->Map.delete("coffee")
  Console.log(stock)
  Ok()
}
```

```text
["tea", "coffee"]
tea: 4
coffee: 2
Map.fromEntries([("tea", 4)])
```

`Map.entries` gives the pairs of key and value, and `for (name, count) in ...` takes each pair apart with a tuple pattern.

When you already have the pairs, `Map.fromEntries` builds the map in one step, and it needs no `mut`:

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let prices = Map.fromEntries([("tea", 2.5), ("cake", 4.0)])
  Console.log(prices->Map.get("cake"))
  Ok()
}
```

```text
Some(4.0)
```

A key can be of any type but a function: a string, a number, a tuple, a record of your own.

## Set

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let mut seen = Set.make()
  seen->Set.add(3)
  seen->Set.add(1)
  seen->Set.add(3)
  Console.log(seen->Set.size)
  Console.log(seen->Set.has(1))
  Console.log(Set.values(seen))
  Ok()
}
```

```text
2
true
[3, 1]
```

Adding `3` twice leaves one `3`. `Set.values` gives the items as an array.

Sets can be combined:

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let a = Set.fromArray([1, 2, 3])
  let b = Set.fromArray([2, 3, 4])
  Console.log(Set.values(Set.union(a, b)))
  Console.log(Set.values(Set.intersection(a, b)))
  Ok()
}
```

```text
[1, 2, 3, 4]
[2, 3]
```

`Set.difference` and `Set.isSubsetOf` are there too.

Every function is in the library: [Map](/std/Map) and [Set](/std/Set).

Next: changing data.
