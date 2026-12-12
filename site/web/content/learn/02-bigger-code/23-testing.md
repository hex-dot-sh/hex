# Testing

Test files sit beside the code. `Geometry.test.hex` holds the tests of the module `Geometry`. It sees everything in `Geometry.hex`, private things too, and it is not part of the program.

A test is a function whose name starts with `test`. It checks with `Test.equal`.

```hex ignore
let testDistance = () => {
  let a: point = {x: 0.0, y: 0.0}
  let b: point = {x: 3.0, y: 4.0}
  Test.equal(distance(a, b), 5.0)
}

let testSquared = () => Test.equal(squared(3.0), 9.0)
```

This is `src/Geometry.test.hex` of the package from the lesson on modules. It is shown, not run. `hex test` runs it:

```text
$ hex test
ok    shapes  2 tests  0.00s
```

Only failures are printed, with one line for the package. A failing check says what it got and what it wanted. Suppose `testSquared` checked for `5.0`:

```text
--- FAIL: testSquared
    src/Geometry.test.hex:11:27: Test.equal
      got:  4.0
      want: 5.0
FAIL  shapes  1 of 4 tests failed  0.00s
```

`hex test -v` prints every test, passed or not.

## A table of cases

`Test.run(name, f)` gives each case its own name and result.

```hex ignore
let testSquared = () => {
  let cases = [(0.0, 0.0), (3.0, 9.0), (-2.0, 4.0)]
  for (input, want) in cases {
    Test.run(`squared ${input}`, () => Test.equal(squared(input), want))
  }
}
```

With `-v`, each case is listed:

```text
--- PASS: testSquared
--- PASS: testSquared/squared 0.0
--- PASS: testSquared/squared 3.0
--- PASS: testSquared/squared -2.0
```

## Examples in the docs

A comment that starts with `/**` before a function is its documentation. Under `## Examples` it may hold code, and `hex test` runs it. Each line that is a `bool` must be true.

````hex ignore
/**
The distance between two points.

## Examples

```hex
let a: Geometry.point = {x: 0.0, y: 0.0}
let b: Geometry.point = {x: 6.0, y: 8.0}
Geometry.distance(a, b) == 10.0
```
*/
pub let distance = (a: point, b: point): float =>
  Math.sqrt(squared(a.x - b.x) + squared(a.y - b.y))
````

The example is checked on every `hex test`, so the documentation cannot go out of date. If it is wrong, the failure points to the line in the comment:

```text
--- FAIL: Geometry.distance
    src/Geometry.hex:14:1: Geometry.distance(a, b) == 11.0
      got:  10.0
      want: 11.0
```

## Testing without the world

Code that reads files, calls a server or tells the time is hard to test. Every such module has a version for tests that replaces it for the length of one call, so a test needs no mocking tool. For example `Fs.withMemory` gives a call an in-memory file system, `Http.test` calls a router with no socket, and `Time.withFixed` freezes the clock. Tests run at the same time, and each one sees only its own fakes.

Next: tasks.
