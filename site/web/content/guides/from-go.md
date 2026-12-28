# Coming from Go

This page is for people who write Go. It says what Hex keeps, what it changes, and which lessons of the tour to read.

## What you already know

Hex builds one binary. An error is a value that a function returns. A function that waits is called like any other, and tasks talk through channels. `int` and `float` do not mix, and dividing two `int` gives an `int`. There is one formatter, `hex fmt`, and tests live beside the code.

| Go | Hex |
| --- | --- |
| `x := 1` | `let x = 1`, or `let mut x = 1` when it will change |
| `const x = 1` | `let x = 1` |
| `func area(w, h int) int` | `let area = (w: int, h: int): int =>` |
| `type User struct {Name string}` | `type user = {name: string}` |
| `[]int`, `map[string]int` | `array<int>`, `Map` |
| `strings.TrimSpace(s)` | `s->String.trim` |
| `fmt.Sprintf("a%s", name)` | `` `a${name}` `` |
| `for _, x := range xs` | `for x in xs` |
| `nil` | `None`, in an `option` |
| `v, ok := m[k]` | `m->Map.get(k)`, an `option` |
| `if err != nil { return err }` | `try` |
| `fmt.Errorf("reading: %w", err)` | `Error.context("reading")` |
| `const (Low = iota; High)` | `type level = Low \| High` |
| `func Area` with a capital | `pub let area` |
| `import "app/geometry"` | `Geometry.area`, with no import |
| `go f()` and a `WaitGroup` | `Task.spawn` in a `Task.scope` |
| `sync.Mutex` around a value | `Shared` |
| `make(chan int, 10)` | `Channel.bounded(10)` |
| `go build`, `go test`, `gofmt` | `hex build`, `hex test`, `hex fmt` |

## `try` in place of `if err != nil`

A function that can fail returns a `result`: `Ok(value)` or `Error(e)`. `try` gives the value, or returns the error from your function. `Error.context` adds what the program was doing, as `%w` does.

```go
text, err := os.ReadFile(path)
if err != nil {
	return 0, fmt.Errorf("reading the port: %w", err)
}
```

```hex
let port = (path: string): result<int, Error.t> => {
  let text = try Fs.readText(path)->Error.context("reading the port")
  Int.parse(String.trim(text))->Option.okOr(Error.make("not a number"))
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(port("nowhere.txt"))
  Ok()
}
```

```text
Error(reading the port
  caused by: NotFound("nowhere.txt"))
```

A `result` that is not used does not go away by itself. You handle it, pass it on with `try`, or write `let _ =` to say you ignore it.

## No nil and no zero value

There is no `nil`. A value that may be missing is an `option`: `Some(value)` or `None`. An `option<int>` is not an `int`, so the program does not build until you say what happens for `None`.

```go
ages := map[string]int{"ada": 36}
ages["bob"]            // 0
age, ok := ages["bob"] // 0, false
```

```hex
type user = {name: string, age: option<int>}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let ages = Map.fromEntries([("ada", 36)])
  Console.log(ages->Map.get("ada"))
  Console.log(ages->Map.get("bob"))
  Console.log(ages->Map.get("bob")->Option.getOr(0))
  let bob: user = {name: "Bob", age: None}
  Console.log(bob)
  Ok()
}
```

```text
Some(36)
None
0
{name: "Bob", age: None}
```

A record has no zero value. Every field is given when the record is made, and a field left out is an error when you build.

## Two names never share a value

In Go two slices can share one array, and a change through one shows through the other. In Hex it never does. A value changes only through a `let mut` name, and only for that name.

```go
a := []int{1, 2, 3}
b := a
b[0] = 9
fmt.Println(a) // [9 2 3]
```

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let a = [1, 2, 3]
  let mut b = a
  b[0] = 9
  Console.log(a)
  Console.log(b)
  Console.log(a == [1, 2, 3])
  Ok()
}
```

```text
[1, 2, 3]
[9, 2, 3]
true
```

There are no pointers. `==` compares what two values hold, for arrays, maps and records too.

## A variant where you wrote `iota`

A variant is a type with a fixed list of cases. A case can carry data, and a `switch` that forgets a case does not build.

```hex
type shape = Circle(float) | Rect({w: float, h: float}) | Dot

let area = (s: shape): float =>
  switch s {
  | Circle(r) => 3.14 * r * r
  | Rect({w, h}) => w * h
  | Dot => 0.0
  }

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(area(Circle(1.0)))
  Console.log(area(Rect({w: 2.0, h: 3.0})))
  Console.log(area(Dot))
  Ok()
}
```

```text
3.14
6.0
0.0
```

This is also what Hex has where Go uses an interface for "one of these types".

## Tasks, with an end

A task is what a goroutine is. `Task.scope` starts tasks and ends only when every one of them has ended, so there is no `WaitGroup` and no task left running by mistake.

```go
var wg sync.WaitGroup
var mu sync.Mutex
hits := 0
for i := 0; i < 100; i++ {
	wg.Add(1)
	go func() {
		defer wg.Done()
		mu.Lock()
		hits++
		mu.Unlock()
	}()
}
wg.Wait()
```

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let hits = Shared.make(0)
  Task.scope(s => {
    for _ in 1 to 100 {
      s->Task.spawn(() => {
        let _ = hits->Shared.update(n => n + 1)
      })
    }
  })
  Console.log(hits->Shared.get)
  let squares = [1, 2, 3, 4]->Task.map(n => n * n)
  Console.log(squares)
  Ok()
}
```

```text
100
[1, 4, 9, 16]
```

A task cannot change a `let mut` name of the code around it. Without `Shared` the program above does not build, so there is no race to find later.

## What is not there

- No methods and no struct embedding. Functions live in modules, and `->` chains them.
- No interface values. A trait is chosen while building: see [Traits](/learn/traits).
- No `defer` and no `recover`. A panic stops its task. `Task.isolate` runs a function and gives a panic inside it back as an `Error`.
- No `import`. A file is a module, used by its name.

## What to read

Skim these, they are close to Go: [Hello](/learn/hello), [Numbers and booleans](/learn/numbers), [Functions](/learn/functions), [Records](/learn/records), [Packages](/learn/packages), [Testing](/learn/testing).

Read these, they are where Hex differs: [Values](/learn/values), [Pipe](/learn/pipe), [Variants](/learn/variants), [Option](/learn/option), [Results and errors](/learn/results), [Pattern matching](/learn/patterns), [Changing data](/learn/changing-data), [Generics](/learn/generics), [Traits](/learn/traits), [Tasks](/learn/tasks), [Shared data and channels](/learn/shared-and-channels).
