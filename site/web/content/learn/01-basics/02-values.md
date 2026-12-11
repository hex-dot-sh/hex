# Values

This lesson is a placeholder for the test of the site; LRN5 replaces it.

`let` names a value. It cannot change. A template string puts values in text.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let count = 3
  let price = 2.5
  let name = "tea"
  let ready = true
  Console.log(`${count} x ${name} at ${price}, ready: ${ready}`)
  Ok()
}
```

```text
3 x tea at 2.5, ready: true
```
