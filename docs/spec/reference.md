# Hex Language Reference v0.1

The Language reference defines Hex v0.1 construct by construct, from tokens up to whole programs. Its main choices, with their alternatives, are collected in section 14.

## 1. Lexical structure

Source files are UTF-8 text with the `.hex` extension. Newlines and whitespace separate tokens, and there are no semicolons.

- **Comments** are those of JavaScript: `//` runs to the end of the line, and `/* ... */` is a block, which unlike JavaScript's can nest.
- **Doc comments** (D103): `/** ... */` documents the item below it, also from above a decorator, and `/*** ... */` before the first item of a file documents the file's module. It also documents a constructor of a variant from above its `|`, or, for a first constructor written without one, from above its name or its attributes; a doc comment between the `|` and the name is the same, and `hex fmt` moves it above the `|` (D267 (j)). Like an item's, it is directly above, with no blank line in between; one that documents nothing is a warning. The text is Markdown, with examples under `## Examples`; its lines may start with `*`, as in JSDoc, or not. `hex doc` and an editor's hover show it without the markers: `hex doc` under the type, for each constructor that has one, and the hover on a constructor where it is declared, built or matched.
- **Lowercase names:** values, functions, record fields and types, as in ReScript: `count`, `parseUser`, `option<'a>`.
- **Uppercase names:** variant constructors, modules and traits: `Some`, `Http`, `Eq`, `Log`.
- **Prefixed names:** type variables start with an apostrophe (`'a`, `'err`).
- **Line continuation:** a newline ends an expression unless the line ends with, or the next line starts with, a binary operator or `->`.

Doc comments on a type and its constructors:

```rescript
/** Where an order is. */
pub type status =
  /** Nothing is paid yet; the cart can still change. */
  | Cart
  /** The provider was asked to charge, and has not answered. */
  | AwaitingPayment
  | Paid
```

Reserved keywords:

```
and as break catch continue derive downto else false for if impl in include
let module mut opaque open pub rec return self switch to trait true try type
where while
```

## 2. Primitive types and literals

Hex has fixed-size numeric types, `bool`, `char`, immutable UTF-8 `string` and `unit`. Nothing converts implicitly between them.

| Type | Representation | Literals | Notes |
| --- | --- | --- | --- |
| `unit` | 0 bytes | `()` | Value of expressions with no result |
| `bool` | 1 byte | `true`, `false` |  |
| `int` | 64-bit signed | `42`, `1_000_000`, `0xff`, `0o17`, `0b1010` | Default integer type |
| `i8` `i16` `i32` `i64` `i128` | Signed, fixed width | `42i8`, `7i32` |  |
| `u8` `u16` `u32` `u64` `u128` | Unsigned, fixed width | `255u8`, `0xffu32` |  |
| `float` | 64-bit IEEE 754 | `3.14`, `1e9`, `2.5e-3` | Default float type |
| `f32` | 32-bit IEEE 754 | `1.5f32` |  |
| `char` | 32-bit Unicode scalar | `'a'`, `'\n'`, `'\u{1F600}'` |  |
| `string` | Pointer + byte length, UTF-8 | `"hi"`, `` `total: ${n}` `` | Backtick strings interpolate any `Show` value |

- **Escapes:** `\n`, `\t`, `\\`, `\"`, `\'` and `\u{...}` work in char and string literals. In a template string, ``\` `` is a backtick and `\$` a dollar sign, so `` `a \` b \${c}` `` is the text ``a ` b ${c}`` (D345).
- **Lines:** a template string may span lines, and its text is kept as written, line breaks and indentation included, as in JavaScript; a `"..."` string, and the code inside `${ }`, stay on one line. A backtick that is never closed is reported at the line that opens it, and `hex fmt` leaves the text inside unchanged (D325).
- **Conversions:** widening is a total function (`Int.toFloat(n)`); narrowing returns `option` (`I32.fromInt(n)`).
- **Overflow:** integer overflow panics in every build. `+%`, `-%` and `*%` wrap on purpose. `Int.checkedAdd` and the other `checked` operations (`checkedSub`, `checkedMul`, `checkedDiv`, `checkedPow`, `checkedAbs`, `checkedShiftLeft`, `checkedShiftRight`) return `option`.
- **Division:** integer `/` truncates toward zero, and dividing by zero panics. Floats follow IEEE 754, so `0.0 / 0.0` is NaN; for `==`, ordering and hashing, every NaN equals every other NaN, `0.0` equals `-0.0`, and NaN sorts after infinity (section 8).
- **Strings:** there is no integer indexing; use `String.chars` to iterate and `String.slice` for byte ranges. `String.slice` returns `option`, `None` when a bound falls inside a character; `String.unsafeSlice` returns the text and panics there.

## 3. Operators

Operators are trait methods (section 8): `+` works on every type that implements `Num`, and both operands must have the same type. The table runs from tightest to loosest binding.

| Level | Operators | Associativity | Meaning |
| --- | --- | --- | --- |
| 1 | `f(x)` `a.b` `a[i]` `x->f(a)` | Left | Call, field, index, pipe first (`x->f(a)` is `f(x, a)`) |
| 2 | `-x` `!x` `try x` | Prefix | Negate, logical not, error propagation (section 11) |
| 3 | `*` `/` `%` `*%` | Left | Multiply, divide, remainder, wrapping multiply |
| 4 | `+` `-` `+%` `-%` | Left | Add, subtract, wrapping forms |
| 5 | `==` `!=` `<` `<=` `>` `>=` | None | Structural comparison through `Eq` and `Ord` |
| 6 | `&&` | Left | Short-circuit and |
| 7 | `\|\|` | Left | Short-circuit or |
| 8 | `??` | Right | Value of an `option`, or a fallback for `None` |
| 9 | `=` | Right | Assign to a `let mut` variable, or to a `mut` field or an index through one |

- Level 1 forms chain strictly left to right, and `try` takes the whole chain, as `await` does in JavaScript: `try x->f(a)` is `try (x->f(a))`. To go on with the value, use parentheses: `(try x->f(a))->g`. Comparisons do not chain: `a < b < c` is a syntax error.
- Operands, arguments, fields and elements are evaluated left to right, and a variable read gives its value at that point. In `place = value`, the indexes in `place` are evaluated before `value` (D203).
- `a ?? b` is what the `option` `a` holds, or `b` when it is `None` (D409). `b` is evaluated only then, so it can also be a `return`, as in `age ?? return None`, and a call in it can be a tail call; `Option.getOr` is an ordinary function, whose fallback is always evaluated. `b` has the type of the value, not an `option`, and `??` groups from the right: in `a ?? b ?? 0` both `a` and `b` are options. As in JavaScript, `??` next to `&&` or `||` is a syntax error without parentheses. It does not work on a `result`, whose error it would drop: use `Result.getOr`, or `try`, as in `try find(id) ?? guest`, which is `(try find(id)) ?? guest`.
- There is no reference equality. `==` always compares structure, and functions cannot be compared.
- `=` assigns to a `let mut` variable, or to a field or index through one; names bound with plain `let` are never reassigned (section 4).
- v0.1 has no user-defined operators, but implementing `Num` gives the arithmetic operators new types. There is no concatenation operator: build strings with interpolation (`` `${a}${b}` ``) or `Array.join`, and join arrays with `Array.concat`.
- There are no bitwise operators. Bit operations will be ordinary library functions, so `|` only appears in `switch` cases, variant declarations and or-patterns, and a line that starts with `|` never continues the line before it.

## 4. Bindings and blocks

`let` binds a name to a value that never changes, and a later `let` with the same name shadows the earlier one. `let mut` declares a variable that can be reassigned and changed in place (see Mutable variables below).

```rescript
let port = 8080
let port: int = port + 1               // shadows; the annotation is optional
let (host, path) = ("hex.sh", "/docs")  // tuple destructuring
let {name, id} = user                   // record destructuring

let total = {
  let base = 100
  let tax = base * 2 / 10
  base + tax                            // last line is the block's value
}

let Some(owner) = repo.owner else { return Error(NoOwner(repo.id)) }

let rec isEven = n => n == 0 || isOdd(n - 1)
and isOdd = n => n != 0 && isEven(n - 1)
```

- A block `{ ... }` is an expression whose value is its last line; an empty block is `()`.
- Patterns in `let` must always match. For a pattern that might not, use `let ... else`; its else block must leave the surrounding code with `return`, `panic`, `break` or `continue`, and the compiler checks that it cannot finish normally.
- `let rec` makes a function visible in its own body, and `and` joins mutually recursive definitions.

### Early return

The last line of a function is its result, and `return` leaves earlier with any value. Errors are ordinary values, so returning one early needs nothing special.

```rescript
let register = (form: form): result<user, signupError> => {
  if form.password->String.length < 8 { return Error(PasswordTooShort) }
  let Some(email) = Email.parse(form.email) else { return Error(InvalidEmail) }
  Ok({email, name: form.name})
}

let firstAdmin = (users: array<user>): option<user> => {
  for u in users {
    if u.role == Some(Admin) { return Some(u) }
  }
  None
}
```

- **`return` leaves the nearest function.** Inside a closure, it leaves that closure only, as in a JavaScript arrow function.
- **`return`, `panic`, `break` and `continue` fit wherever a value is expected,** because the code after them never runs; that is why they work in `let ... else` blocks and in any branch of an `if` or `switch`.
- **The returned value must match the function's return type,** like any other result.
- **`hex fmt`** removes a `return` on the last line, where it adds nothing. A `where` clause that would pass 80 columns breaks before `where`, and between its bounds when one line of them still would not.

### Mutable variables

```rescript
let mut total = 0
for x in scores { total = total + x }

let mut items = loadItems()
items[0] = {...items->Array.unsafeGet(0), done: true}
items->Array.push(newItem)

let mut u = ada
u.age = u.age + 1        // age is a mut field; ada is unchanged
```

- **Changes never leak.** If the data is also held through another name, the first write copies it, and later writes change it in place. This is copy-on-write, as in Swift.
- **Variables stay local.** A `let mut` variable cannot be returned as a variable or sent to another task. Closures that run on the spot can change it (section 5), and its current value can be passed anywhere.
- **Parameters** can be mutable too: `(mut v: array<float>) => ...` (section 10).
- `let x = x` turns a mutable variable back into an immutable one at no cost.

## 5. Functions

Functions are values written `(params) => body`. They are uncurried, so calling one with too few arguments is a type error unless you ask for partial application with `...`.

```rescript
let add = (a, b) => a + b                     // inferred for any 'a where 'a: Num
let area = (w: float, h: float): float => w * h

let greet = (~name, ~greeting="Hello") => `${greeting}, ${name}`
let dial = (~host, ~port: option<int>=?) => Net.dial(host, port->Option.getOr(443))
greet(~name="Ada")                            // "Hello, Ada"

let add10 = add(10, ...)                      // explicit partial application
let tagged = items->Array.map(Tag.apply(_, New))  // pipe placeholder

let max = (a: 'a, b: 'a): 'a where 'a: Ord => if a > b { a } else { b }
let read = (path: string): result<string, Fs.fsError> => Fs.readText(path)
```

- **Labeled arguments** (`~name`) can be passed in any order, after the positional ones.
- **Optional arguments** take a default (`~greeting="Hello"`) or arrive as `option` when declared with `=?`. A default is computed at each call that leaves the argument out, and may use what is around the function. It only gives the parameter its value: `return`, `try`, `break` and `continue` in it are compile errors, except inside a function or a loop of its own (D433).
- **Signature order:** parameters, then return type, then trait bounds after `where`.
- **No arguments:** a function without arguments is `() => body`, and its type is `() => t`, as in `let make: () => t` or a trait's `let zero: () => self`. `unit => t` is a function of one argument of type `unit`, called `f(())`; unlike ReScript, the two are different types, and the error for one in place of the other says so (D368).
- **Type variables** such as `'a` stand for any type the caller chooses, and mean the same type throughout the definition that names them first. A local function can be generic too: in `let id = (x: 'b): 'b => x` inside another function, `'b` is `id`'s own, unless an enclosing annotation already names `'b`.
- **Closures** capture values by reference count. A closure may change a `let mut` variable when the function it is passed to neither stores it nor runs it on another task, as with `Array.forEach`, `Array.sort` or `Shared.modify`. The compiler infers this for every function parameter, with no annotation, and `hex doc` shows it (not built yet). Other closures capture the variable's value at the moment they are created. A closure handed over as a value is kept: `Array.push`, `Map.set`, `Channel.send` and `Shared.make` take what they are given, so a closure passed to one cannot change a `let mut` variable. And while a function changes a variable in place, as `xs->Array.sort(...)` does, the closure it runs may read that variable but not change it.
- **Tuple parameters:** a parameter can be a tuple pattern, so pairs read as in JavaScript's `([k, v]) => ...`: ``m->Map.entries->Array.map(((k, v)) => `${k}=${v}`)``.
- **Tail calls** never grow the stack, including mutual recursion, so recursion is a safe replacement for loops.

```rescript
let mut total = 0
items->Array.forEach(item => total = total + item.price)     // allowed: forEach runs it on the spot

// router->Http.get("/hit", _ => {
//   total = total + 1
//   Ok(Http.text("ok"))
// })
// error: Http.get stores this closure and may call it after this function returns;
// keep data that many requests change in Shared
```

## 6. Control flow

`if` and `switch` are expressions: every branch must have the same type, and a `switch` that misses a case does not compile.

```rescript
let sign = if n < 0 { "negative" } else if n == 0 { "zero" } else { "positive" }

let route = (req: request) =>
  switch (req.method, req.path) {
  | (Get, "/") => Home
  | (Get, path) if path->String.startsWith("/users/") => UserPage(path)
  | (Post | Put, _) => Write
  | _ => NotFound
  }
```

| Pattern | Example | Matches |
| --- | --- | --- |
| Literal | `0`, `"GET"`, `'a'` | That exact value |
| Wildcard | `_` | Anything; binds nothing |
| Name | `n` | Anything; binds it to `n` |
| Constructor | `Some(x)`, `Node(l, v, r)` | That variant case |
| Tuple | `(0, y)` | Tuples by position |
| Record | `{name, age: 18}` | Records by field; unlisted fields are ignored |
| Array | `[a, b]`, `[first, ...rest]` | Exact length, or leading elements plus the rest as a slice, with no copy |
| Range | `'a'..'z'`, `1..9` | Inclusive range of chars or integers |
| Or | `A \| B` | Either side; both must bind the same names |
| Alias | `Some(x) as whole` | The pattern, and binds the whole value |

- **Constructors** in a pattern are found from the type of the value matched (section 7), so `| Home =>` over a `Routes.t` needs no `open Routes` and no `Routes.` (D331).
- **Guards** (`if cond` after a pattern) do not count toward exhaustiveness. A guard is asked once, with the names of the first alternative that matches: `| Pair(x, _) | Pair(_, x) if x > 0` over `Pair(0, 1)` asks with `0`, and goes on to the next case (D439).
- **Missing cases** are a compile error that names an uncovered value; unreachable cases are warnings.
- **`@noWildcard`** on a variant type (D267 (v)) makes a `switch` name its constructors: outside `.test.hex` files, no `_` in an arm may stand for a value of the type, alone or inside a tuple (`| _ =>` over `(s.status, a)` is an error, as is `Some(_)` over an `option<status>`), and the error lists the constructors that `_` would take; an `opaque` one is held to this only where its constructors can be named. A name the case uses still matches anything (`| (Paid, a) => handle(a)`); one it does not use, in its guard or body, counts as `_`. A `_` over another type is fine (`Checkout(_)`). It is meant for the states and actions of a model, so a constructor added later makes every `switch` over them be read again. On a record or an alias it is an error, and a `let ... else` is not checked.
- **`if` without `else`** has type `unit`.

```rescript
for i in 0 to 9 { Console.log(i) }            // inclusive
for i in 9 downto 0 { Console.log(i) }
for user in users { Console.log(user.name) }  // any Iterable: arrays, maps, ranges, channels
for (key, count) in counts->Map.entries { Console.log(`${key}: ${count}`) }  // a tuple pattern
while Time.now() < deadline { poll() }
```

The name after `for` can be any pattern that always matches, such as a tuple or a record. The bounds of `for i in a to b` are evaluated once, before the first round (D204). A `Map` gives its `(key, value)` pairs and a `Set` its values, in insertion order, as `Map.entries` and `Set.values` do; like an array, the collection is walked as it was when the loop started, so a body that changes it through `let mut` does not change the rounds. Loops have type `unit`, and `break` and `continue` work in all of them. The condition of a `while` is not inside its loop, so neither can be written there; the head of a `for` belongs to the loop around it, if there is one (D433). A loop usually updates `let mut` variables, does io or sends on channels.

## 7. Data types

Record fields are immutable unless marked `mut`. Changing a field needs both a `let mut` variable and a `mut` field, and the change is never visible through another name. Fields marked `?` are optional.

```rescript
type point = {x: float, y: float}
type user = {id: int, mut name: string, mut tags: array<string>, age?: int}
type admin = {...user, perms: array<string>}         // user's fields, then perms
type shape = Circle({radius: float}) | Square(float)
type rec tree<'a> = Leaf | Node(tree<'a>, 'a, tree<'a>)
type color = Red | Green | Rgb(int, int, int)
type pair<'a, 'b> = ('a, 'b)

let ada = {id: 1, name: "Ada", tags: []}               // age left out: None
let linus = {id: 2, name: "Linus", tags: [], age: 54}  // stored as Some(54)

let mut u = ada
u.name = "Ada L."              // allowed: u is let mut and name is mut
u.tags->Array.push("admin")    // allowed: tags is mut
// u.id = 99                   // error: id is not mut
let copy = {...u, id: 99}      // allowed: spread builds a new record
```

- **Changing a field** needs a `let mut` variable and a `mut` field. Spread always works, because it builds a new record rather than changing one.
- **Optional fields** (`age?: int`) can be left out when building a record and are read as `option<int>`. Writing `age: 54` stores `Some(54)`, and `age: ?maybeAge` passes an existing `option`. Where a record whose fields are all optional is expected, `{}` is that record, every field `None`: `Search({})` is `Search({q: ?None})`, and so are `let o: opts = {}` and `render({})` (D331). Anywhere else `{}` is an empty block, of type `unit` (`let u = {}`, `Some({})`). In a pattern, `Search({})` matches any payload, as a record pattern may name only some fields, each once; `Search` alone is the constructor as a function in an expression, and an error in a pattern.
- **Constructor names** are unique per type, not per module: two types of one module may each have a `Center` (D331). A constructor written without its module is chosen in three steps, in an expression and in a pattern alike:
  1. where the expected type is known and is a variant, that type's constructor, whether it is in scope or not: `let r: Routes.t = Home` needs no `open Routes`;
  2. otherwise the one constructor of that name in scope;
  3. when more than one is in scope, an error that names them (`` `Center` is a constructor of `align` and of `textAlign` ``) and suggests an annotation (`let x: align = Center`).

  The expected type is known from an annotation, a parameter of the function called (also for the value on the left of `->`, which goes to the first parameter: `Center->rank`), a generic parameter whose type the arguments before it fix (`xs->Array.push(Center)` with `xs: array<align>`; arguments are read from left to right), a record field whose type is known, the function's return type, the other side of a comparison, the elements before it in an array (or the array's expected type), its place in a tuple whose type is expected (`let t: (align, int) = (Center, 1)`), the payload of a constructor whose own type is expected (`Some(Center)` where an `option<align>` is expected), and a `switch` over a value whose type is known, read from top to bottom (D367). `let x = Center`, and a parameter without an annotation that is switched on at once, give none, so steps 2 and 3 decide. A module name chooses as always (`Display.None`). A `switch` that misses a constructor names its type beside it when the name belongs to more than one type in scope.
- **In JSON,** an optional field that is `None` is left out entirely, and so is a field of an `option` type (D335). A `None` that is not a field, such as an item of an array, is sent as `null`.
- **Field shorthand:** a field whose value is the variable of the same name is written once, in a record as in a pattern: `{email, name: form.name}` is `{email: email, name: form.name}`, and `let {name, id} = user` binds both fields. One name alone in braces is a block, as in ReScript: `{name}` is the value of `name`, so a record with one field is written `{name: name}`. In a pattern, `{name}` is that one field, as in `Circle({radius})`.

| Type | Literal | Notes |
| --- | --- | --- |
| `option<'a>` | `Some(x)`, `None` | Replaces null; `option` of a pointer type costs no extra space |
| `result<'a, 'e>` | `Ok(x)`, `Error(e)` | Errors as values |
| Tuple | `(1, "a")` | Fixed size, by position |
| `array<'a>` | `[1, 2, 3]` | Contiguous; grows and changes through `let mut` |
| `Map.t<'k, 'v>`, `Set.t<'a>` | `Map.make()`, `Map.fromEntries(...)` | Hash tables in insertion order, like JavaScript's `Map` and `Set`; change through `let mut`; keys need `Hash` |

- **Records** are nominal. A literal is of the record type expected where it stands, in the same places as for a constructor: `Ok({x: 1, y: 1})` in a function that returns a `result<step, string>` is a `step` (D447). Where none is, the type is inferred from the fields used, in a literal, in a pattern and in `x.name` where the type of `x` is not known yet (D373, D411):
  1. only a type that the file could write in an annotation, and whose fields it may read, is a candidate: its own types, and the `pub` types of other modules (`pub(package)` in the same package), but not an `opaque` one. The module need not be named in the file, and the order in which files are read does not matter. The standard library never finds a type of the program;
  2. of those with every field used, one that needs no other field comes first, and then the nearest one: declared in the file itself, then in a module it uses, directly or through others, then in any other file;
  3. when more than one is left that near, an error names them and suggests an annotation (`let x: user = {...}`). When only a private type of the package has the fields, the error names it.
- **Type spread:** `{...user, perms: array<string>}` copies the fields of another record type, with their `mut`, `?` and field attributes, into a new type. The new type is still nominal: an `admin` is not a `user`, and converting one into the other is an ordinary function. A field may appear only once, and an `opaque` type from another module cannot be spread.
- **Variants** are nominal and closed; v0.1 has no polymorphic variants.
- **Indexing:** `a[i]` returns `option`, `None` when `i` is outside the array, and a negative `i` is outside it. `a->Array.get(i)` is the same, and `a->Array.at(-1)` counts from the end as in JavaScript. `a->Array.unsafeGet(i)` returns the element and panics when `i` is outside. `a[i] = v` writes that element and panics the same way: a write names a slot that is there.
- **Layout:** small records and variants are stored unboxed, and `type rec` is required for recursive types.
- **Mutually recursive types** are written together, `type rec a = ... and b = ...`. The decorators above `type` belong to the first type; each later type has its own, written after its `and`: `and @deriving(Json) b = {items: array<a>}` (D368).

## 8. Traits

A trait names operations a type supports. Implementations are resolved at compile time, so a trait call costs the same as a direct call. `Eq`, `Ord`, `Hash` and `Show` are derived automatically and structurally, so most types never need an `impl`.

```rescript
// Built in:
// trait Show = {
//   let show: self => string
// }

type point = {x: float, y: float}

impl Show for point = {
  let show = p => `(${p.x}, ${p.y})`
}

let largest = (xs: array<'a>): option<'a> where 'a: Ord =>
  xs->Array.reduce(None, (best, x) =>
    switch best {
    | Some(b) if b >= x => best
    | _ => Some(x)
    })

@deriving(From, Json)
type appError = Database(dbError) | Network(netError)
```

| Trait | Provides | Implemented |
| --- | --- | --- |
| `Eq` | `==`, `!=` | Automatically for all types except functions |
| `Ord` | `<`, `<=`, `>`, `>=`, `compare` | Automatically: records by field order, variants by case order |
| `Hash` | Keys for `Map` and `Set` | Automatically for all types except functions |
| `Show` | `${}` interpolation, `Console.log` | Automatically; functions print as `<function>` |
| `Num` | `+`, `-`, `*`, `/`, `%`, unary `-` | Built-in numeric types; other types by `impl` |
| `Iterable<'a>` | `for x in ...` | Collections, ranges, channels; other types by `impl` |
| `From<'a>` | Error conversion used by `try` | `@deriving(From)`, or `impl` |
| `Http.Route` | Routing, links and htmx attributes from a value | `@deriving(Http.Route)` |
| `Json.Codec` | A value's JSON form, both ways | `@deriving(Json)`; `Json.t` itself, `string`, `bool`, the numbers, and `array`, `option` and `Map.t<string, 'a>` of such types (D323) |
| `Query.Table` | A record as a table that `Query` reads and writes | `@deriving(Query.Table)` |
| `Validate.Rules` | Checks of a value's contents, run by `Validate.check` | `@deriving(Validate)` |
| `Http.Schema` | The schema of a type's JSON, for `hex api` | `@deriving(Http.Schema)`; the built-in types beside the trait, as for `Json.Codec` |
| `Http.Contract` | A record as the contract of routes: the body and the answer of each | `@deriving(Http.Contract)` |

- **Overriding:** an `impl` of an automatic trait replaces the structural one, for example to compare users by id only. A type with its own `Eq` needs its own `Ord` and `Hash` too before it is ordered or used as a key. A type with only its own `Ord`, to sort by name for example, keeps the structural `==`: two values may then be neither less nor greater than each other and still not be equal.
- **Opting out:** `@noShow` prints a type as `<hidden>`, useful for secrets; `@noEq` removes equality, ordering and hashing. (`@noWildcard`, the third bare attribute of a type, is about `switch`; see section 6.)
- **Coherence:** a program has at most one implementation of a trait for a type, and an `impl` must live in the trait's module or the type's module; a module's test file counts as the module.
- **Left out of v0.1:** associated types, trait objects (`dyn`) and specialization.
- **Speed:** monomorphization specializes every use, so derived comparisons run as fast as hand-written code.

**Floats** follow one rule for `Eq`, `Ord` and `Hash`: every NaN equals every other NaN, `0.0` equals `-0.0` and hashes the same, and NaN sorts after infinity. This is the SameValueZero rule JavaScript's `Map` uses, so `Map`, `Set` and sorting stay correct even for records that contain floats. `Float.ieeeEqual` and `Float.isNaN` give plain IEEE behaviour when it is needed.

```rescript
let mut labels = Map.make()
labels->Map.set(Float.nan, "empty")
labels->Map.get(Float.nan)                    // Some("empty")
[3.0, Float.nan, 1.0]->Array.toSorted(compare) // [1.0, 3.0, NaN]
Float.ieeeEqual(Float.nan, Float.nan)    // false
```

### Deriving

`@deriving(...)` asks for routine code written from the shape of a type, so it never has to be written by hand: by the compiler, or by a derive written in Hex (Custom deriving, below). `Eq`, `Ord`, `Hash` and `Show` need no annotation; the others are opt-in, because not every type should become JSON or a database row.

| Annotation | Writes |
| --- | --- |
| `@deriving(Json)` | The trait `Json.Codec`, so `Json.toJson(value)`, `Json.fromJson(json)` (its type from an annotation), `Http.json` and `Http.Request.jsonAs` take the type (D207, D329); written in Hex, in `Json` |
| `@deriving(From)` | `From` implementations for each wrapped error, so `try` converts errors; two constructors may not wrap types that can be the same one (D439) |
| `@deriving(Flag)` | A command-line parser for a record (`--port 8080`) |
| `@deriving(Sql)` | Conversion between database rows and a record |
| `@deriving(Query.Table)` | A table for typed queries, its value, and the type of a row to insert |
| `@deriving(Http.Route)` | Routing and links for a variant of HTTP routes |
| `@deriving(Http.Contract)` | For a record of routes: the body and answer of each, the type of their handlers and a typed client (Standard library, section 5) |
| `@deriving(Http.Schema)` | The trait `Http.Schema`: the schema of the type's JSON, for `hex api` |
| `@deriving(Validate)` | The trait `Validate.Rules`: checks of a value's contents, from rules written as attributes (Standard library, section 6) |
| `@deriving(Values)` | The trait `Values.Values`: every small value of the type, listed by `Values.all` and `Formal.values` (Standard library, sections 3 and 7; D267 (ah)) |
| `@deriving(Symmetry)` | The trait `Symmetry.Rename`: the value as a tree and back, so that `Symmetry.canonical` and `Formal.symmetric` rename the interchangeable ids inside it, found by value (Standard library, sections 3 and 7; D267 (am)) |
| `@deriving(Doc)` | The trait `Doc.Documented`, on a variant: `Doc.of(value)` gives the doc comment of the constructor `value` was built with, as `c.doc` does (Standard library, section 3; D267 (j), (aq)) |

A derive is named by what declares it, and the name is looked for like any other (section 9): a trait, such as `From`, or a module that declares exactly one derive, such as `Json`, whose derive implements `Json.Codec`. A module that declares several is named by trait (D329). A name that `[modules]` gives a built-in module works too (`@deriving(HexSql)`), and a module of the package named `Json` hides the core one. The attributes of a derive are named after it: `@Json.key` belongs to `@deriving(Json)` (D151).

On a type with derives, and on its constructors and fields, an attribute may also be written without the derive's name (D177): `@key("id")` is looked for among the attributes of the derives the type names, and is `@Json.key` when `Json` is the one that has it. Both forms are valid and mix on one type. When two of the type's derives have the attribute, as `@case` of `Json` and `Sql`, the short form is an error that names both full forms (`@Json.case` or `@Sql.case`). The decorators of the language (`@deriving`, `@noShow`, `@noEq`, `@noWildcard`, `@attribute`) always mean the language's: no derive has an attribute named like one.

- **No order:** `@deriving(Json, Sql)` is the same as `@deriving(Sql, Json)` and as two `@deriving` lines. Each derive reads the type alone and is checked on its own, so one that fails leaves the others (D152).
- **Errors:** a derive named twice on one type; a derive together with an `impl` of the same trait written by hand for the type; an attribute whose derive the type does not have, such as `@Json.key`, or `@key`, without `@deriving(Json)`; and a short attribute that more than one derive of the type has.
- **Nothing implied:** a derive never turns on another one. What the annotations of a type say is all that happens to it.

`@deriving(Json)` maps a type field by field with fixed rules. Every field's type must also implement `Json.Codec`, or compilation fails; a type with parameters gets the trait where its parameters have it (`type page<'a> = {items: array<'a>}` is JSON when `'a` is). It writes no functions by name: `Json.toJson(user)` and `Json.fromJson(json)` work for every type with the trait, and the old `userToJson` and `userFromJson` are errors that name them (D329).

| Hex type | JSON |
| --- | --- |
| `int`, `float` and other numbers | number, a `u64` exactly up to its largest; `i128` and `u128` as strings; NaN and infinity as `null`; an `f32` by its shortest text (`0.1f32` is `0.1`) |
| `string` | string |
| `bool` | `true` or `false` |
| `option` | The value, or `null` for `None`; a field of an `option` type is like an optional field: its key is left out when `None`, and a missing key decodes as `None` (D335) |
| Optional field (`age?: int`) | Key left out when `None`; a missing key decodes as `None` |
| `array` | array |
| Record | object, with field names as keys |
| Variant without payload | string: `"Loading"` |
| Variant with payload | `{"tag": "Failed", "value": ...}` |

Attributes adjust the format without a new derive:

```rescript
@deriving(Json)
@Json.case("snake_case")
type user = {
  userId: int,                          // "user_id"
  @Json.key("full_name") name: string,  // "full_name"
  @Json.skip password?: string,         // never sent; decodes as None
  @Json.default(false) admin: bool,     // false when the key is missing
}
```

- `@Json.case` renames every key of a type: `"snake_case"`, `"camelCase"` or `"kebab-case"`.
- `@Json.key(name)` renames one field; `@Json.skip` leaves an optional field out; `@Json.default(value)` fills a missing key of a required field, with a value of the field's type (`@Json.default(0u8)` for a `u8`, D209). On an optional field, or one of an `option` type, it is a compile error: a missing key is `None` there (D476).
- `@Json.string` sends a number as a string, for 64-bit ids read by JavaScript clients, which lose precision above 2^53. It works on every number type, and on an `option` of one.
- A number outside its type's range, a fraction for an integer type, or a number beyond the range of `f32` does not decode: the error names the type, its range and the number, as in `expected u8 (0 to 255) at $.age, found 300` (D209).

**`Json.Codec` for the built-in types** (D323). `Json` implements the trait for `string`, `bool` and every number type, and, where `'a` implements it, for `array<'a>`, `option<'a>` and `Map.t<string, 'a>`. A field of these types is read and written through them, and a value of them goes where a `Json.Codec` is expected: `Http.json(notes)` takes an `array<note>`, and `let ids: array<int> = try Json.fromJson(json)` reads one. A `Map.t<string, 'a>` is an object whose members are its entries, in the map's order, and an `option` that is not a field is its value or `null`. `Set`, tuples and `result` have none.

```rescript
@deriving(Json)
type note = {id: int, title: string}

let send = (notes: array<note>) => Http.json(notes)
let print = (n: note) => Json.print(Json.toJson(n))
let read = (json: Json.t): result<note, Json.decodeError> => Json.fromJson(json)
```

`@deriving(Sql)` (D115) works on a record: `userToSql(user)` gives its fields as named arguments for `:name` placeholders (`array<(string, Sql.value)>`), and `Sql.rows` reads each row of a result into the record. A column holds `int`, `float`, `string`, `bool`, `bytes`, an `option` of one of them (NULL is `None`), or a variant without payloads (the constructor's name as text); any other field is a compile error. Columns are named like the fields; `@Sql.case("snake_case")` renames all of a type's columns and `@Sql.column(name)` one. A missing column, or a value of another type, is `Sql.Decode`, naming the column.

```rescript
@deriving(Sql)
@Sql.case("snake_case")
type user = {
  id: int,
  fullName: string,                      // column full_name
  @Sql.column("seen") lastSeen?: float,  // NULL reads as None
}

let copy = (db: Sql.t<'d>, ann: user): result<array<user>, Sql.sqlError> => {
  let _ = try db->Sql.execute("insert into users values (:id, :full_name, :seen)", [], ~named=userToSql(ann))
  (try db->Sql.execute("select * from users", []))->Sql.rows
}
```

`@deriving(Query.Table)` (D102, D179) works on a record, and makes it a table that `Query` reads and writes. It adds two names beside the type: the value of the table, a `Query.table<user>` named by `@Query.Table.name` or like the type, and the type of a row to insert, `userInsert` (`insert` for a type `t`), in which a field the database can fill in is optional, and one it always numbers (`@Query.Table.autoIncrement`) is left out (D181). Each field is a column named like it in snake case (`createdAt` is `created_at`), or by `@Query.Table.column(name)`; a table without a name is named after its type in snake case too, but a `type t` must write `@Query.Table.name`, since a table's name is a contract with the database and the name of a file is not (D179). The other attributes are `@Query.Table.primary` (one per table), `@Query.Table.uuid`, `@Query.Table.autoIncrement` (on an `int` primary key, numbered by the database), `@Query.Table.default(value)` (a literal, or a constructor of the field's variant), `@Query.Table.defaultNow` (on a `Date.t`, the time the row is inserted), `@Query.Table.unique`, `@Query.Table.maxLength(n)`, `@Query.Table.references(type)`, which names a table above it, or below it in the same file (one field of a cycle must be optional, D186, and so must a field that references its own table, D189), with one primary key of the field's type, and beside it `@Query.Table.onDelete(Cascade)`, `SetNull` (on an optional field) or `Restrict`: what deleting the referenced row does. `@Query.Table.index` on a field indexes its column; on the type, `@Query.Table.index([...])` and `@Query.Table.unique([...])` take two field names or more, required ones for `unique`; each takes the index's name as its last argument, `@Query.Table.index("name")`, or is named after the table and its columns (D185, D187); the names of the constraints the database makes from the table and column (`users_email_key`) are at most 63 bytes, the most Postgres keeps (D189), and each is used once in a Postgres schema. On the type they are usually written short, as `@primary`. A field holds what a column of `@deriving(Sql)` holds, or a `Date.t`; a variant with a payload, a nested record or an array is a compile error. The derive stands alone (D153): `Query` reads and writes the rows of a table without `@deriving(Sql)`, which is written as well only for `userToSql` and `Sql.rows`. The Standard library, section 6, shows queries, schemas and migrations.

```rescript
@deriving(Query.Table)
@name("users")
type user = {
  @primary @uuid id: string,     // filled in by the database
  @unique email: string,
  @maxLength(40) name?: string,  // a nullable column
  @defaultNow joined: Date.t,    // the time of the insert
}

@deriving(Query.Table)
@name("posts")
type post = {
  @primary @autoIncrement id: int,
  @references(user) @onDelete(Cascade) @index author: string,  // indexed for joins
  title: string,
}

let table: Query.table<user> = users
let row: userInsert = {email: "ana@example.com"}   // without id, name and joined
let first: postInsert = {author: "…", title: "Hello"}
```

`@deriving(Http.Route)` (D109, D143) works on a variant whose constructors are HTTP routes. Each has `@Http.Route.get`, `@Http.Route.post`, `@Http.Route.put`, `@Http.Route.patch`, `@Http.Route.delete` or `@Http.Route.query` with a literal path, and carries one record of parameters, or nothing. On the type they are usually written short, as `@get`:

```rescript
@deriving(Http.Route)
type t =
  | @get("/") Home
  | @get("/users/:id") User({id: int})
  | @get("/search") Search({q?: string})
  | @post("/todos") AddTodo
```

- **Parameters.** A field named in the path (`:id`) is read from the path, and the others from the query string. Its type must be one that text can be read into: `int`, `string`, another number, or a variant without payloads, read by the name of its constructor. A field of the path cannot be optional; one of the query string can, and is `None` when the query leaves it out.
- **Checked when compiling:** every path starts with `/` and has no empty segment, every `:name` of a path is a field of the record, and two routes that the same request could match are an error: the same method and the same segments, whatever the parameters are named. A static segment beside a parameter (`/users/me` and `/users/:id`) is not: the static one is taken first. Errors point at the path or the field.
- **The derive implements `Http.Route` for the type** (D150), a trait with a route's method (`Http.Route.method`), its path with its query string (`Http.Route.href`), and the reading of a request into a route (`Http.Route.parse`). `Http.routes`, `Http.href` and the package htmx use it (Standard library, section 5). What a route is answered with is not part of the type: a contract beside it, a record with `@deriving(Http.Contract)`, gives that (D330; Standard library, section 5).

### Custom deriving

A derive written in Hex implements a trait from the shape of a type (D150, D329). It is an item, `derive Trait for record` or `derive Trait for variant`, written in the module of its trait, one block per shape, and `@deriving(Trait)` on a type asks for it.

```rescript
pub trait Encode = { let encode: self => Json.t }

impl Encode for int = { let encode = n => Json.int(n) }
impl Encode for string = { let encode = s => Json.string(s) }

pub derive Encode for record where 'field: Encode = {
  let encode = value =>
    Json.object(Fields.map(value, f => (f.name, Encode.encode(f.value))))
}

pub derive Encode for variant where 'field: Encode = {
  let encode = value =>
    Constructors.match(value, c =>
      Json.object([
        ("tag", Json.string(c.name)),
        ("value", Json.array(Fields.map(c, f => Encode.encode(f.value)), x => x)),
      ]))
}

@deriving(Encode)
type user = {id: int, name: string}
```

- **`self` and `'field`.** Inside a block, `self` is the type that asks for the derive, as in a trait, and `'field` is the type of the field at hand, which has what the `where` requires; a block without `where` requires nothing of the fields. There is a field at hand in an attribute and in the lambda of an intrinsic of `Fields`; elsewhere in the block `'field` is an error. The `where` names traits with no type parameter. A function inside the block, as inside an `impl`, asks in its own `where` for no more of the types of the block than the block does (D459). A derive with only a `record` block refuses a variant, with an error at its `@deriving`.
- **Checked once.** The body is checked where it is written, with `self` and `'field` abstract, so a field is used only through the traits the `where` names, and `value.id` is an error: "a derive is written for every record, so it cannot name a field". When a type that asks for the derive is made concrete, the lambda of each intrinsic is unrolled into code for each field and inlined, as fast as hand-written code, and nothing is left to reflect on while the program runs. These lambdas run on the spot, so they may change a `let mut` variable (section 5).
- **Generic types.** A derive puts the requirement of its `where` on each type parameter too (D152): a `page<'a>` with `@deriving(Encode)` implements `Encode` where `'a` does.

The intrinsics are in the core modules `Fields` and `Constructors`:

| Intrinsic | Gives |
| --- | --- |
| `Fields.map(v, f => x)` | An array of one result per field of `v`, in order |
| `Fields.fold(v, init, (acc, f) => acc)` | The fields of `v` folded in order |
| `Fields.build(f => x)` | A new value; the lambda gives each field's value, a `'field` |
| `Fields.tryBuild(f => r)` | The same from a lambda that gives a `result<'field, 'e>`: a `result<self, 'e>`, stopping at the first `Error` |
| `Fields.list(f => x)` | The fields walked without a value: an array of one result per field |
| `Constructors.match(v, c => x)` | Which constructor `v` is; its payload is read with `Fields.map(c, ...)` and `Fields.fold(c, ...)` |
| `Constructors.find(name, c => x)` | An `option`: the constructor of that name, whose value `Fields.build(c, ...)` and `Fields.tryBuild(c, ...)` build inside it |
| `Constructors.list(c => x)` | The constructors walked without a value: an array of one result per constructor |

- **A field** `f` has `f.name`, `f.index`, `f.optional`, `f.value` (not in `build` and `list`), `f.attrs` (below) and `f.type`, a witness of its type (`Type.t<'field>`), so a trait function that takes no value, such as `let schema: Type.t<self> => Http.Schema.t`, can be called for a field's type. The core module `Type` has the type `Type.t<'a>`, which holds nothing when the program runs, and `Type.make()`, whose type comes from an annotation, for code outside a derive: `let w: Type.t<user> = Type.make()` (D335). **A constructor** `c` has `c.name`, `c.index`, `c.payload` (`None`, `Tuple` or `Record`), `c.doc` (an `option<string>`: `Some` of its doc comment without the markers, as a hover shows it, or `None` when it has none or the comment is empty) and `c.attrs`; `self.name` is the type's name as its module writes it (`user`, `t`), `self.moduleName` the module it is in, as its own package names it (`Note`, `Html.Css`, D347), with its package before it when another package of the program has a module of that name (`Utils.Note`), `self.arguments` the types it is used with, as in `<int>` for `page<int>` and `""` for a type without parameters (D435), and `self.attrs` holds the attributes of the type. All of them are literals once unrolled, and a branch over them that cannot be taken is dropped.
- **Known while compiling:** the `f` or `c` of such a lambda is no variable, so it cannot be `mut` (D459); `let mut other = f` is one. The `acc` of `Fields.fold` can.
- **Payloads** are read as fields: by name for a record payload, and as `"0"`, `"1"` and so on for one by position.
- **Optional fields:** a field written `age?: int` and one of type `age: option<int>` are the same to a derive (D335): `f.optional` is `true` for both. `Fields.map`, `fold`, `build`, `tryBuild` and `list` take `~optional=`, a second lambda for them, in which `f.value` is an `option<'field>` and `'field` is the type inside the option (`int`); in `build` it gives an `option<'field>`, and in `list` `f.type` is a `Type.t<int>`. Without `~optional`, such a field goes to the first lambda as an `option<int>`.

**Attributes** of a derive are functions of its block marked `@attribute(...)` with the places they go: `Type`, `Constructor`, `Field` or `OptionalField`. One written on a type is checked as a call where it is written: `@min(0)` on `priority: int` is the call `min(0)` with `'field` as `int`, so its argument has the field's type, and one whose `where` the field's type does not meet, as `@maxLength(1)` on an `int`, is an ordinary trait error that points at the attribute. Its labeled parameters are given after the positional arguments, as `@min(0, ~message="must be positive")`, and an optional one left out takes its default (D338); the decorators of the language and the attributes of the built-in derives take no labeled arguments. On an optional field, an attribute that may go on one (`OptionalField`) has `'field` as the type inside the `option`, and one only for `Field` the whole `option`, where it is written and where it is read. So an attribute for both, whose value has `'field` in its type, is read where the optional fields have a function of their own, `~optional=`. One that the block reads only in functions for the required fields, beside an `~optional=` that does not read it, is an error on an optional field, where it would do nothing (D476). An argument may name the `'a` of its type, as `@with((v: 'a) => ...)` in a `type range<'a>`. The arguments are code of the file they are written in, also where a type spread copies the field into a type of another file. A short one stays the attribute of the derive that it belongs to where it is written: `@maxLength(3)` of a type with `Validate` is no `@Query.Table.maxLength` in a type that copies the field (D472). A place counts for the shape of the block: with `hide` for a `Field` in the `record` block and for a `Constructor` in the `variant` one, `@hide` on a field of a constructor is an error. On the type (`Type`), `'field` is the type itself, so `(f: 'field => bool)` takes the whole record. A derive cannot read an attribute whose result has another type variable, or `'field` on a constructor: nothing tells which type a use chose. An attribute that takes nothing is a value: `let skip = ()`. The type of an attribute is known where it is written, from its value, its annotation or the code before it (D459).

An attribute is made once, for every type that writes it, and has only its arguments (D472). So `self` and the intrinsics of `Fields` and `Constructors` are errors in it, and belong in an operation of the derive. One that is computed, and not a function or a constant, has one type, so it is not generic in `'field`. One on a `Constructor` names `'field` in its type or not at all, as there is no field that says what it is. And a function in an argument asks nothing of the `'a` of its type: `@with((x: 'a) where 'a: Eq => ...)` is an error in a `type range<'a>`, as the type does not promise it.

- **Reading them.** The derive reads its attributes by name: `f.attrs.min` is an `option` of what the call gave, `Some` or `None` as known when the type is unrolled. It reads the attributes of another derive that is `pub` by that derive's name, `f.attrs.Json.key`, which is `None` when the type does not ask for that derive; writing attributes follows the rules above (D152).
- **The same rules** as for the built-in derives: the short form (`@min` for `@Validate.min`), the decorators of the language, and an attribute written twice (D177, D178). An attribute that names a type, as `@Query.Table.references(user)`, is for built-in derives only.
- **Paths** to a field, for messages, are built by the derive's code from `f.name` and the indexes it holds.

```rescript
pub trait Redact = { let redact: self => Json.t }

pub derive Redact for record where 'field: Json.Codec = {
  @attribute(Field)
  let hide = ()

  let redact = value =>
    Json.object(Fields.map(value, f =>
      switch f.attrs.hide {
      | Some(_) => (f.name, Json.string("***"))
      | None => (f.name, Json.toJson(f.value))
      }))
}

@deriving(Redact)
type login = {user: string, @hide password: string}
```

- **Where a derive lives.** A `derive` is private, `pub(package)` or `pub`, and is written in the module of its trait, one block per shape. So two derives never implement one trait for a type, and `@deriving(X)` beside an `impl X` written by hand stays an error.
- **Naming it.** `@deriving(Encode)` names the trait, or a module that declares exactly one derive (above); one of another package is named through the package, as `@deriving(Slugify.Encode)`.
- **Permission.** `@deriving` is written on the declaration of a type, by its module, and that is the permission: the derive reads every field of the type, also of an `opaque` one. A derive never names a field, and nothing gives a derive to a type of another module.
- **Errors** for a type that asks for a derive point at the field, the constructor or the attribute: ``field `s` of `user` is a `secret`, which has no `Encode` ``, with the help to add `@deriving(Encode)` to `secret` when the trait has a derive.

A derive reads and builds values field by field and constructor by constructor. What else the built-in derives do stays in the compiler and is not open to derives written in Hex: computing and checking at compile time (the paths of `Http.Route`, or an error of a derive's own other than a type error), making new types (the insert type of `Query.Table`, the handlers and client of `Http.Contract`), and reading lambdas as code (`Query`). Macros that rewrite source code, like Rust's procedural macros or ReScript's PPX, are deliberately avoided, because they slow compilation and produce confusing errors.

## 9. Modules and visibility

Every `.hex` file is a module, and its items are private unless marked `pub`. The module is named by its file alone: the file name without `.hex`, with its first letter raised and nothing else changed. The folder is no part of the name, so a file moves to another folder with no change in the code.

| File | Module |
| --- | --- |
| `Http.hex`, `http.hex`, `net/Http.hex` | `Http` |
| `HttpClient.hex`, `httpClient.hex` | `HttpClient` |
| `http_client.hex` | `Http_client` |

A capital first letter (`HttpClient.hex`) is the convention, not a rule.

```rescript
// Geometry.hex
pub type point = {x: float, y: float}
pub opaque type id = int        // name exported, representation hidden

pub module Vec = {
  pub let add = (a: point, b: point) => {x: a.x + b.x, y: a.y + b.y}
}

let epsilon = 1e-9              // private to Geometry.hex

// main.hex
open Geometry
let p = Vec.add({x: 1.0, y: 0.0}, {x: 0.0, y: 2.0})
```

| Marker | Visible to |
| --- | --- |
| none | This file only |
| `pub(package)` | Any module in the same package |
| `pub` | Any package that depends on this one |
| `pub opaque type` | Type name exported; constructors and fields stay private |

What is `pub` names no private type, as the other packages would get a value of a type they cannot name: that holds of a `let`, a type, and the operations of a trait (D472), and in the same way of `pub(package)` for the other files.

In its own file an `opaque` type that names another type (`id` above) is also that type: `let n: id = 5` and `n + 1` work there, and an operator, `${}`, `compare` or `hash` on such a value is the one of the type it names, whatever `impl` the alias has. Its own `impl`s count there where the value is inside another type (`[a] == [b]`, a key of a `Map`) and in a `for` over it, as they do everywhere in other files. Where a function asks a trait of a value there, as `where 'a: Num` does, the alias needs it, and so does the type it names (D455). So it is for a value whose type the module leaves open and another file finds: with `pub let last = Shared.make(None)` and an `==` on what `last` holds in the module, a file that puts an `id` in `last` needs both `id` and `int` to have `Eq` (D468). An alias with its own `Eq` or `Hash` does not fit the type it names as the key of a `Map` or `Set`: a `Map.t<string, int>` is no `Map.t<name, int>` then, as its keys are where the `Hash` of `string` put them (D453), and nor does a type that holds such a map fit: with `type index<'k> = {m: Map.t<'k, int>}`, an `index<string>` is no `index<name>` (D455). Inside a type with an `impl` of `Eq` or `Hash` of its own no alias of the file fits what it names in a key: with an `impl Hash` for a `box`, whether for `box<'a>`, `box<name>` or `box<string>`, a `Map.t<box<string>, int>` is no `Map.t<box<name>, int>`, as such a `Hash` may tell them apart in any way (D469). An alias without an `impl` that names a type with `@noEq` has no `==` in its file either, and one with an `impl Eq` has it in the other files only.

The test file of a module (`Geometry.test.hex`, Standard library, section 7) sees inside its module's `opaque` types as the module does: it reads and builds their fields and builds and matches their constructors; every other file, including another module's test file, does not. An `opaque` type that names another type is that type there too, as in the module: `Test.equal(cents(5) + 1, 6)` for `opaque type t = int`, with the operators of `int`. Only what an `#[opaque]` type of a native crate holds is hidden from every file, `native.test.hex` too: it is Rust's (section 13).

A derive that builds values opens an `opaque` type all the same (D267 (ae)): `@deriving(Json)` on a `pub opaque type` lets every module that can name the type build its values through the derived functions, with whatever fields the JSON holds, past the module's own functions and what they check (`Json.Codec.fromJson` gives a `Money.t` of `-5` cents when `Money.make` refuses one). `opaque` hides the representation from other code, not from what its module derives, so a type whose functions guard what its values may hold derives no trait that builds them, and is stored through functions of its module.

- Folders only keep files in order: `src/net/Http.hex` is `Http`, and `Net.Http` is an error that says so. A module inside a module is written with `module X = { ... }` in a file.
- A module name is used once in a package. Two files that give the same name (`admin/Users.hex` and `api/Users.hex`, or `Http.hex` and `http.hex`) are an error that names both; the fix is a more exact name, such as `AdminUsers.hex`.
- A folder named `testdata` is never read for modules.
- Modules that use each other, two of them or a cycle of more, are an error that names them: a module is checked after the modules it uses, so what they share goes into another module.
- A file does not name its own module: in `Geometry.hex`, `Geometry.epsilon` is an error that says `Geometry` is this file's own module, and its items are written without `Geometry.`. Its test file may, as a test in Go names the package it tests: `Geometry.test.hex` writes them with or without the name. `open Geometry` is an error in both.
- **Top-level values** that are not functions are computed once, before `main`: those of a module in the order they are written, after those of the modules it uses. A name is only known below its declaration, but an `impl` or a derive runs where its trait is used, without being named there. A value that may read a later one that way is an error that names both, also when the function that reads it is only kept and not called.
- A file built on its own, with no `hex.toml` (`hex build hello.hex`), sees only the `.hex` files beside it, not those in folders below.
- **There is no `import`.** A module is used by its name, and the name is looked for in four places, in this order: the package's own modules; the names of its `hex.toml`, which are its dependencies, each named by the last part of its name or by `as`, and the names `[modules]` gives (section 13); the modules built into the compiler, such as `Http` and `Fs` (Standard library, section 2); and the core modules (`Array`, `Json` and the others of the Standard library, section 3). An earlier place hides a later one, with no error, so a module added to a later compiler never breaks a program: `src/array.hex` is `Array` in its package. When a name is not found in such a module, the error says which file the module is and what it hides. A module of a dependency stays under the dependency's name, as in `Slugify.Text`, in whatever folder of that package its file is; the one named like the package, `src/slugify.hex` in `slugify`, is the package itself, so its `make` is `Slugify.make` (section 13, D382). A dependency may not have the name of a core module: that is an error that suggests `as`.
- The built-in traits, such as `Eq`, `Hash` and `Show` (section 8), are in every file under their own names, and nothing hides them but a `module` or `trait` in the file itself. A module of the package or a name in `hex.toml` that is also the name of such a trait is therefore not reached, and using the name (`Hash.hash` beside a `Hash.hex`) is an error that says so; the fix is another name.
- A package sees its own dependencies only, not those of the packages it depends on.
- `open` brings `pub` items into scope; inside a block it lasts only for that block. A name it brings is no definition of the module, so a module that opens `Html.Css.Selector` may define a constructor `Small` of its own. Where no type is expected, the module's own definition wins over one from `open`, and a later `open` over an earlier one, as for other names; where a type is expected, that type's constructor is taken (section 7; D331).
- `include` copies another module's items into the current one.

## 10. Ownership and memory

Hex has no ownership annotations. The compiler tracks who holds each value: values that never leave their function live on the stack, values nothing else holds are changed in place, and anything else is copied on its first write.

```rescript
let sum = (xs: array<int>) => xs->Array.reduce(0, (a, b) => a + b)
// sum only reads xs: no count updates, and a temporary array passed in can stay on the stack

let normalize = (mut v: array<float>) => {
  let len = v->Array.reduce(0.0, (acc, x) => acc + x * x)->Math.sqrt
  for i in 0 to v->Array.length - 1 { v[i] = v->Array.unsafeGet(i) / len }
  v
}

let buf = Array.make(1024, 1.0)
let buf = normalize(buf)    // buf is not used again, so v is changed in place
```

- **Stack or heap is automatic.** Escape analysis puts values that never leave their function on the stack, and borrow inference skips count updates for parameters a function only reads.
- **Mutable parameters:** `mut v` lets a function change its argument. The caller's data never changes: if the caller still holds it, the first write copies it.
- **Uniqueness is automatic.** The compiler and runtime track when a value has a single holder and change it in place then.
- **Finding costs:** `hex prof` reports unexpected heap allocations and large copies made by copy-on-write.
- **Mutable variables stay local** (section 4): they cannot be returned as variables, captured to be changed later, or sent to another task.

## 11. Errors

Hex has no exceptions and no effect annotations. Failure is a value of type `result`, and functions that do io are written like any other function: the runtime suspends the task while it waits.

Errors are typed and visible in signatures:

```rescript
type dbError = NotFound(int) | Timeout

@deriving(From)
type appError = Database(dbError) | Config(configError)

let loadUser = (id: int): result<user, dbError> => {
  let row = try Db.queryOne("select * from users where id = $1", [id])
  let Some(user) = row->User.fromRow else { return Error(NotFound(id)) }
  Ok(user)
}

let start = (): result<unit, appError> => {
  let config = try Config.load("app.toml")    // configError becomes appError
  let admin = try loadUser(config.adminId)    // dbError becomes appError
  Console.log(`admin: ${admin.name}`)
  Ok()
}
```

- **`try x`** on a `result` is shorthand for `switch x { | Ok(v) => v | Error(e) => return Error(From.from(e)) }`: it gives the `Ok` value, or returns the error converted through `From`. For an `option`, use `??`, `let ... else` or `try x->Option.okOr(err)`.
- **`try x catch { | pattern => value }`** handles the error in place (D410). It is shorthand for a `switch` whose `| Ok(v) => v` is left out: the cases match the error, `x`'s own and not converted, and must cover all of it. A case gives a value of the `Ok` type, or leaves with `return`, `break` or `continue`.
- **`return Error(e)`** leaves a function early with an error of its own; `return` works the same way with any value (section 4).
- **Collections:** mapping a function that can fail gives `array<result<...>>`; `Result.all` turns it into one `result` and stops at the first error.
- **`panic(msg)`** is for bugs. It stops only the current task and is not tracked in types: in a server, that one request fails with a 500 while the others keep running; it makes the surrounding `Task.scope` fail; and a panic in `main` exits the program with status 101.

```rescript
let user = try loadUser(id) catch {
| NotFound(_) => guest
| Timeout => return Error(Busy)
}
```

There is no `raise`, and `try` and `catch` are not those of JavaScript: `catch` handles the error of the one `result` after `try`, not whatever fails in a block, and never a panic. Expected failures are `result` values, and a bug panics its task. Code that must survive bugs elsewhere, such as a job runner, runs the risky part with `Task.isolate`, which turns a panic into an `Error` (section 12).

```rescript
switch Task.isolate(() => runJob(job)) {
| Ok(output) => save(output)
| Error(panic) => Log.error(`job ${job.id} panicked: ${panic.message}`)
}
```

Its `result` works with `try` and `catch` too, for a value to go on with:

```rescript
let output = try Task.isolate(() => runJob(job)) catch {
| panic => `job ${job.id} panicked: ${panic.message}`
}
```

What the code did before it panicked is not undone, except a change inside `Shared.update` or `Shared.modify`, which leaves the old value (section 12).

Applications that only need to report a failure can skip defining their own error type and use the standard library's `Error.t`: any error converts into it through `try`, and `Error.context` adds what the program was doing, as in `try Fs.readText(path)->Error.context("reading config")`. The Standard library, section 3, covers the full module.

## 12. Concurrency

Concurrency uses three library modules and no special syntax: `Task` runs work at the same time, `Shared` holds a value many tasks read and change, and `Channel` passes values between tasks. The HTTP server already runs every request in its own task, so most code uses none of them.

```rescript
// Task: run things at once, wait for all of them
let (user, orders) = Task.both(() => Db.findUser(id), () => Db.findOrders(id))
let pages = urls->Task.map(url => Http.fetch(url))
let page = Task.timeout(~ms=5000, () => Http.fetch(url))

// Shared: one value, read and changed by many tasks
let hits = Shared.make(0)
hits->Shared.update(n => n + 1)
let current = hits->Shared.get

// Channel: a queue between tasks
let (tx, rx) = Channel.bounded(100)
Task.scope(s => {
  s->Task.spawn(() => for i in 1 to 1000 { tx->Channel.send(i) })
  s->Task.spawn(() => for n in rx { Console.log(n * n) })
})
```

| Function | Does |
| --- | --- |
| `Task.both(f, g)` | Runs two functions at once and returns both results |
| `Task.map(xs, f)` | Runs `f` on every item at once and returns the results in order |
| `Task.timeout(~ms, f)` | Runs `f`, returning `Error(Timeout)` if it takes longer than `ms`. A file call, name lookup, SQLite call or blocking export that has begun runs to its end; one that still waits for its turn is not made (D436). What `f` ends with is given, also when such a call came back long after the time was up |
| `Task.sleep(~ms)` | Pauses the current task |
| `Task.isolate(f)` | Runs f and returns Error(panic) if it panics, so one buggy job cannot stop the others; f runs on the calling task, with the rest of its stack |
| `Task.scope(f)`, `s->Task.spawn(f)` | Advanced: start tasks by hand; all finish before the scope returns |
| `Shared.make(v)` | Wraps a value for sharing between tasks |
| `Shared.get(s)` | Returns the current value; never waits |
| `Shared.update(s, f)` | Replaces the value with `f(value)` and returns the new value |
| `Shared.modify(s, f)` | Gives `f` the value as a `mut` parameter to change in place, and returns what `f` returns |
| `SharedMap.make()` | A map many tasks change: `get`, `has`, `set`, `update`, `delete`, `size`, `entries`, `forEach`; a change locks and copies one of 64 parts (D320) |
| `Channel.bounded(n)` | Returns a sender and a receiver with room for `n` values |
| `Channel.send(tx, v)` | Sends, waiting while the channel is full; the value is shared, never copied |
| `Channel.trySend(tx, v)` | Sends without waiting: `Error(Full)` when the channel is full, `Error(Closed)` when its receiver is dropped |
| `Channel.receive(rx)` | Waits for the next value: `None` once the last sender is dropped and the channel is empty |
| `for x in rx` | Receives until the last sender is dropped |

- **Reads never wait.** `get` returns an immutable snapshot, so readers and writers never block each other; updates to one `Shared` value run one at a time, taking turns in no fixed order, though one that has waited a millisecond goes next.
- **All or nothing.** `modify` gives `f` a copy to change and stores it when `f` returns, so a panic in `f` leaves the old value. The copy is shallow: only the parts `f` changes are copied. A `Map` copies the arrays that hold its entries, so a change to a `Shared` map costs its size; a large map that tasks change often belongs in a `SharedMap`, whose change copies one part. A `SharedMap` has no change across several keys, and its `size`, `entries` and `forEach` read the parts one after another rather than one snapshot.
- **Hex picks the method.** A number updates with a single atomic instruction and larger values with a short internal lock; code never sees a lock. For an `int`, `n => n + e` and `n => n - e` are atomic when `e` calls no function.
- **Crossing tasks:** a task may capture immutable values, `Shared` values and channels; `let mut` variables cannot cross.
- **Turns.** Tasks that wait at one `Channel` are served in the order they came, though a task that runs may take a value, or room, before the one that is just being woken. One that has waited a millisecond is not overtaken again (D451), and so with what is built on a channel, such as `Sql.Pool`.
- **The end of a channel** says that no sender is left, not that all went well. A sender goes right after its last use, and when its task panics, which may be before the scope is cancelled: when the values count only as a whole, send a last message that says so (D490).
- **Cancellation** takes effect at io calls and other suspension points. A `Task.scope` whose tasks were cut short does not return: its own task stops too. A read that has what it waited for gives it all the same (`Net`, `Tls`, `Dgram`, `File`, `Process`, `Channel`, `Http.WebSocket`), so `Task.timeout(~ms, () => s->Net.Socket.read)` loses no bytes when the time is up just then (D438). A cancelled task is never told that a channel has ended: the senders of tasks cancelled with it go too, and that is not the end of what they had to send (D490). What follows the read in the same function may be cut, and what was read is then gone with it: handle it outside, as in `Task.timeout(~ms, () => s->Net.Socket.read)->handle`.
- **Asking a task** and **publishing to many**: `receive` waits for one answer, with `Task.timeout` as its limit, and `trySend` lets a publisher drop a message for a subscriber that is behind and forget one that is gone. `Closed` wins when a channel is both full and closed.

```rescript
type msg = Add(int) | Get(Channel.sender<int>)

let get = (counter: Channel.sender<msg>) => {
  let (reply, answer) = Channel.bounded(1)
  counter->Channel.send(Get(reply))
  Task.timeout(~ms=100, () => answer->Channel.receive) // result<option<int>, taskError>
}

let publish = (subs: Shared.t<Map.t<string, Channel.sender<string>>>, text) =>
  for (id, tx) in subs->Shared.get->Map.entries {
    switch tx->Channel.trySend(text) {
    | Ok() => ()
    | Error(Channel.Full) => Log.warn(`${id} is behind; dropped a message`)
    | Error(Channel.Closed) => { let _ = subs->Shared.modify((mut m) => m->Map.delete(id)) }
    }
  }
```
- **Later versions** may add Go-style `select` over several channels; `Task.timeout` covers its most common use.

**Task stacks.** A task's stack takes RAM only for the pages it has touched, so a waiting task usually costs one page (4 KB on Linux, 16 KB on Apple silicon). The stack may grow to 1 MB, a limit on how deep calls go and not memory each task uses; it is reserved as addresses only, with a guard below it. A stack overflow panics that task alone, and tail calls never grow the stack. Only a function that by itself needs more than 64 KB of stack, such as one that keeps many thousands of values at once or a `#[export]` function in Rust that recurses, blocking or not, may end the whole program instead: with the message `panic: stack overflow` and status 101, and never by writing past the stack. A later runtime may switch to small stacks that are copied as they grow, as Go does, without any change to Hex code.

## 13. Programs and packages

A program is a package whose `src/main.hex` exports `main`, and `hex build` turns it into one native binary.

```
myapp/
  hex.toml
  hex.lock              // the exact versions and commits, written by hex
  src/
    main.hex
    net/
      Http.hex          // module Http: the folder is no part of the name
      Http.test.hex     // tests for Http
      testdata/         // fixtures and golden files, never read for modules
  migrations/           // one folder per database schema (Standard library, section 6)
```

```toml
[package]
name = "myapp"
version = "0.1.0"
hex = "0.1"

[dependencies]
slugify = "1.2"
```

```rescript
// src/main.hex
pub let main = (args: array<string>): result<unit, appError> => {
  let config = try Config.load(args)
  Server.run(config)
}
```

- If `main` returns an `Error`, Hex prints it through `Show` and exits with status 1; if `main` itself panics, the program exits with status 101.
- Tests live in `.test.hex` files beside the code they test and run with `hex test`; the Standard library, section 7, gives the conventions.
- `hex.toml` pins the language version, so new editions never silently change old code.
- **Files read when building** (D326): a program can hold the contents of a file, read when it is built, through a function of the standard library that takes a literal path and gives one file, as a `string` or as `Bytes`. The path starts at the package's folder, and one outside it is refused; a file that is not there is a compile error at the call. A change to the file rebuilds what uses it, and `hex publish` puts the file in the archive.

### hex.toml

| Section | Keys | For |
| --- | --- | --- |
| `[package]` | `name`, `version`, `hex` | The package and the language version it is written in |
| `[dependencies]` | one line per package | Packages from a registry, a folder or a git repository |
| `[workspace]` | `members` | Several packages in one repository; in the root `hex.toml` only |
| `[workspace.dependencies]` | one line per package | A source and version written once for every member |
| `[modules]` | `Name = "hex/<module>"` | Another name for a built-in module |
| `[build]` | `tzdata`, `windows-console` | How the binary is built: `tzdata = true` adds the time zone database (Standard library, section 4); `windows-console = false` makes a program for Windows open no console window, as a game wants (D403) |
| `[scripts]` | `name = "command"` | Commands that `hex run` runs by name (below) |
| `[registry]` | `path` or `url` | A registry other than the default |
| `[native]` | `crate` | Native code from Rust (below) |

With `windows-console = false`, what the program prints, and the message of a panic, is seen only where its output is redirected, as in `game.exe > log.txt`. The line changes nothing on other systems, and only the program's own `hex.toml` is read for it, not a dependency's.

`hex.toml` says nothing about databases: a driver is chosen in code (Standard library, section 6), and `[sql]` or `[db]` is an error that says so. A module under `hex/` is built in, so listing one under `[dependencies]` is an error too.

```toml
[dependencies]
slugify  = "1.2"                                    # a registry: the newest 1.x from 1.2 on
utils    = { path = "../utils" }                    # a folder, read as it is
fiber    = { git = "https://github.com/gofiber/fiber", tag = "v3.0.0", dir = "v3" }
tools    = { git = "../tools", branch = "dev" }     # a git repository on this machine
"acme/http" = { version = "2.0", as = "AcmeHttp" } # used as AcmeHttp in code
contract = { workspace = true }                     # a member, or a line of [workspace.dependencies]

[modules]
HexHttp = "hex/http"       # when a package of your own is named Http
```

- **Names.** The key is the package's name: its name in the registry, or for a folder or a git repository the `name` in its own `hex.toml`; another key is an error that says the right one. In code the package is the module named by the last part of the key with a capital (`acme/slugify` is `Slugify`), or by `as`.
- **The main module** (D382). The module of a package that is named like the package, `src/slugify.hex` in `acme/slugify`, is the package itself: a program writes `Slugify.make` and `Slugify.t` for what is in it, `@deriving(Slugify)` and `open Slugify` name it, and errors show its types as `Slugify.t`. The package's other modules stay beside it, as `Slugify.Text`; a file comes before a nested module of the main module with the same name. `as` renames all of it: with `as = "Slug"` it is `Slug.make`. A package needs no main module; without one, its name alone is not a module.
- **`path`** reads a folder as it is now, with the changes that are not committed.
- **`git`** (D111, D139, D317) reads one commit, of a URL or of a folder on this machine. One of `tag`, `rev` (the full sha of a commit) or `branch` is required. `dir` names the package's folder in the repository, for a repository that holds several; its `path` dependencies stay inside the repository, and its `git` dependencies are URLs. `hex.lock` records the commit and a checksum of its contents (the files, not an archive), so a tag that was moved is an error when the commit has to be downloaded, and a `branch` moves only with `hex update`. A commit is downloaded once into `~/.hex/cache/git`, from the archive of GitHub, GitLab or Codeberg, or with the `git` command for any other host, a private repository or a folder; `hex` keeps no credentials. A package with a git dependency cannot be published to a registry.
- **Workspaces** (D110, D139). The root `hex.toml` lists the member folders, and is a member too when it has `[package]`. There is one `hex.lock` and one `target/`, in the root, and one version of each package for all members: building one member chooses versions for all of them, and a registry is named in the root only. `hex build`, `hex check`, `hex test` and `hex fmt` run for every member from the root, or for one with `-p <member>` (the binary of a member is written in its folder; the members share the compile cache in the root's `target/`). `{ workspace = true }` takes the member of that name (its `[package].name`), or the line of that name in `[workspace.dependencies]`, and may add `as`; a name that is both is an error in the root. `hex add` in a member writes that member's `hex.toml` and the lock in the root. Members that depend on each other in a circle are an error; types that two members share go in a member of their own.

```toml
# hex.toml in the root
[workspace]
members = ["api", "web", "contract"]

[workspace.dependencies]
slugify = "1.2"
```

| Command | Does |
| --- | --- |
| `hex add slugify`, `hex add slugify@1.2` | Adds a package from the registry |
| `hex add --path ../utils` | Adds a folder |
| `hex add --git <url> --tag v3.0.0 --dir v3` | Adds a commit of a git repository; `--rev` and `--branch` instead of `--tag`, and `--as`; without a ref, its highest version tag is taken |
| `hex add github.com/gofiber/fiber@v3.0.0` | The same, shorter: an argument that starts with a host is a git repository, and without `@` its highest version tag is taken; `@<ref>` is a tag, then a branch, then a commit |
| `hex update` | Moves the `branch` dependencies to their newest commits |
| `hex fetch` | Downloads what `hex.lock` names, so that a build needs no network; `--locked` fails when `hex.lock` would change |
| `hex cache clean` | Empties the cache of downloaded packages in `~/.hex/cache` |

### Scripts

`[scripts]` gives names to the commands a project needs, and `hex run` runs them (D463).

```toml
[scripts]
bundle = "cd bundle && hex build && ./bundle"
```

| Command | Does |
| --- | --- |
| `hex run bundle` | Runs the script `bundle` |
| `hex run bundle -- --sign "My Name"` | The same, with these arguments added to the end of the command, each as one word |
| `hex run -p desktop bundle` | Runs the script of a member of the workspace |
| `hex run` | Lists the scripts, in the root of a workspace also those of the members |

- **A script** is one string, a command line for `/bin/sh`, so it is written for a POSIX shell and not for the shell a person uses. Its name has letters, digits, `-` and `_`. A longer one goes in a file of its own that the script calls.
- **Where it runs:** in the folder of the `hex.toml` that has it, which is the folder `hex run` is called in, or the member's with `-p`. The root of a workspace may have scripts, with or without `[package]`; there `hex run` runs the root's script once, not one for each member, and a member does not inherit the scripts of the root.
- **What it gets:** the environment of `hex run`, with the folder of the running `hex` first in `PATH`, so `hex` in a script is the same `hex`. The command is printed to stderr first.
- **How it ends:** the shell takes the place of `hex`, so the exit status and the signals are the script's own. A name that is no script exits with status 1.
- **Nothing runs a script by itself.** Only `hex run` with its name does: there are no hooks before or after a command, such as `postinstall`, and a script named `build` does not change `hex build`. The scripts of a dependency are never run, listed or read.

### Native code from Rust

Hex has no direct C interface and no raw pointers. Native code is written in Rust, marked with `#[export]` from the crate `hex_ffi`, and `hex build` compiles it and generates safe Hex bindings. C libraries are reached through their Rust crates, such as `rusqlite` for SQLite.

```rust
// native/src/lib.rs
use hex_ffi::export;

#[export]
pub fn slugify(title: String) -> String {
    slug::slugify(title)
}

#[export(blocking)]
pub fn resize_image(bytes: Vec<u8>, width: u32) -> Result<Vec<u8>, String> {
    // uses the image crate; long-running, so it runs off the scheduler
}
```

```toml
# hex.toml
[native]
crate = "native"   # a Cargo crate, built by hex build and linked into the binary
```

```rescript
// Generated by hex build as src/native.hex
pub let slugify: string => string
pub let resizeImage: (array<u8>, u32) => result<array<u8>, string>

// Used like any Hex function
let slug = Native.slugify("Halo Dunia")      // "halo-dunia"
```

| Rust | Hex |
| --- | --- |
| `String`, `&str` | `string` |
| `Vec<T>` | `array<T>` |
| `Option<T>` | `option<T>` |
| `Result<T, E>` | `result<T, E>` |
| `i32`, `u8`, `f64` and other numbers | `i32`, `u8`, `float` and other numbers |
| `#[record] struct` | Record |
| `#[variant] enum` | Variant |
| `#[opaque] struct` | Opaque type; Rust's `Drop` runs when the last Hex holder is done |

- **Names** are converted to Hex style: `resize_image` becomes `resizeImage`. A type whose name becomes that of a built-in one (`Float`), and a type or a field that becomes a word of Hex's syntax (`type`), are errors, as is `#[cfg]` on a field or a case.
- **One name each:** no two native crates of a program, those of its dependencies too, have the same `name` in their `Cargo.toml`, as it is part of the symbols of their functions; `hex build` refuses them (D440), and a crate with the name `hex-runtime`, which is the runtime's own (D469). A crate that a native crate depends on may have any name, also that of a native crate of the program in another version: Hex reads nothing of it, so its functions have no symbol, and its types are not those that Hex knows by their names (D472).
- **What a crate brings is its own** (D472): its allocator (`#[global_allocator]`), the Rust standard library, and the C and C++ code in it. Other native crates of the program, and the runtime, have theirs, also where the names are the same: of functions and data, and of the sections that the linker gathers into a table, as the crate `linkme` has them (D473). What Rust code adds to such a table is there, also when nothing else of its module or crate is used, as in a program that `cargo` builds (D475). Sections that a crate looks for by name while it runs, as with `getsectiondata` on macOS, cannot be told apart: two crates that have one of the same name are an error then.
- **What a program has once** (D473), whatever its native crates bring:
  - **SQLite**, that of the runtime, also for a crate with its own (`rusqlite` with `bundled`, sqlx): two of them in one process undo each other's locks on a file. A crate whose SQLite has functions that the runtime's has not, as a fork with encryption, keeps its own; do not open one file with both. Nor should a crate open the file of a database that the program has open, if another program writes to it too, not even to read it for a checksum or a copy: on Unix, closing it gives back SQLite's locks on it in the whole process, and what one of the two programs wrote can be lost. Read it with `Fs.readBytes`, which knows of this (D479), and give the crate the `Bytes` (D488). A database in memory with a name (`file:a?mode=memory&cache=shared`) is one crate's, and another one's, or that of `Sqlite.connect`, is another database (D475). What a crate sets for the whole of SQLite, as with `sqlite3_auto_extension`, holds for all of them. Another library that guards its files by a list in the process, as RocksDB does, has one list for each crate that brings it: two crates may not open the same files with it.
  - **`malloc`**, and `operator new` of C++, if a crate defines it; two crates that do are an error. On macOS a crate that uses mimalloc 3 uses the runtime's.
  - **The environment.** What `std::env::set_var` sets in one crate the others and `Env.get` read, also at the same time.
  - **The working folder.** Where a crate goes with `std::env::set_current_dir` the whole program goes, and a relative name means another file there. A SQLite database stays the file it was when it was opened (D496). Close it before the file, or a folder above it, gets another name: a call that needs a further connection is an error then, and so is each one outside a transaction when the database has no `journal_mode=wal`; what has the file open goes on in it. This is so for the connections of crates too, and for attached databases, and no file of the database that took the name is read, changed or deleted (D500). A crate that makes a file system for SQLite out of the default one does so after the program has opened a database: a copy made before that has none of it (D501).
  - **What is open.** On macOS a program that a crate starts (`std::process::Command`, `fork`, `posix_spawn`) starts while the runtime makes no pipe and no socket, as it would have those too, and the reader of one would wait for it to end (D491). That holds for the runtime's own: a pipe that a crate makes may still be open in a program that another thread starts at that moment, as in every program in Rust there, and `system` and `popen` of C start theirs by themselves. A start that takes longer than a second holds up the runtime for that second, and no longer (D493, D495).
  - **A child of `fork`** has only the thread that made it, and none of the tasks of the program. It runs another program, or ends, by `_exit` or by `exit` (D493); it calls nothing of Hex. One whose code comes back to Hex, by a panic, by `?` or by `return`, ends there with status 101 (D495): it would be a second program that does over what the first one does. So a crate cannot make a daemon of the program, unless a constructor of it forks before `main`: the child that goes on to `main` is the program then (D498).
  - **Standard output.** What a crate writes comes out at the end of each line, and the rest when the program ends. Standard input is read by one of them only: each has a buffer of its own.
- **What Hex reads:** `hex build` reads the crate's source and finds the attributes by their names, `#[export]` or `#[hex_ffi::export]`, `#[record]` and so on. One that it does not find, because a macro writes it or it has another name (`use hex_ffi::record as row`), is an error where the crate is built, as Hex would not know what is there (D469). So is an attribute below `#[record]` or `#[variant]` that gives a field another type (D487).
- **Types that hold themselves** do not cross: `enum Tree { Leaf(i64), Node(Vec<Tree>) }` stays in Rust, in an `#[opaque]` type that Hex holds, or crosses as a `Vec` of its parts that name each other by their index.
- **One type of each name:** a crate has one type with `#[record]`, `#[variant]` or `#[opaque]` of each name, whatever modules they are in, as Hex knows them by that name. A macro or a file that writes a second one stops the crate's build: "symbol `hex_type_<crate>_<Name>` is already defined" (D471).
- **`src/native.hex`** is the only file whose functions are in Rust, and only in the package whose `hex.toml` has `[native]`. A file of that name elsewhere is an ordinary module (D469).
- **`#[export(blocking)]`** is for a call that may take long. It runs on the stack of the worker thread while the Hex task waits, so a short call costs no switch to another thread; when a call lasts, another worker thread takes over that worker's tasks, so the scheduler never stalls (D130). The stack has 8 MB on every thread but the first, which has what the system gives it: as much too, unless `ulimit -s` says otherwise, and less on Windows. A call that needs more ends the program with `panic: stack overflow` (D487, D488). At most 16 long calls run at once, and further ones wait for their turn. Hex's own calls for files, SQLite and looking up names share these places. So a call that waits for something that may never come, as for the next message of a queue, belongs on a thread of the crate, which an export asks for what has come. A task cancelled while it waits does not make the call, nor does one that was cancelled before and would have to wait. The code that ends a `Sql.transaction` runs it at once all the same, so that a driver can undo what the transaction did (D436).
- **Panics** in Rust are caught at the boundary and become ordinary Hex panics, also in a crate whose profile has `panic = "abort"`, which `hex build` leaves out (D487). A thread that the crate starts is its own: a panic there ends that thread, and a stack overflow there the program.
- **`Drop`** of an `#[opaque]` value runs where the last Hex holder is done, in the middle of a task, and holds up the others of its worker thread for as long as it takes. What lasts, such as joining a thread or writing a log back, belongs in a `#[export(blocking)]` function that closes the value.
- **Signals.** A write of the crate to a pipe or a socket that nobody reads any more is an `Err`, as in every program in Rust, and does not end the program (D487). That is so for the crate alone: a program of Hex whose output nobody reads any more ends when it prints (D488). A handler with `SA_ONSTACK` has 256 KB of stack on the threads of the program, and one that needs more ends it (D493).
- **Copies:** strings and arrays are copied across the boundary; `Bytes` crosses without a copy.
- **`hex-ffi`:** the crate names it by version (`hex-ffi = "0.0.1"` in `Cargo.toml`; its version is its own, not that of `hex`), and `hex build` gives cargo the copy that goes with the compiler, so a package from a registry builds wherever it is unpacked. Cargo runs in the folder where `hex` runs, so a `rust-toolchain.toml` or a `.cargo/config.toml` goes beside `hex.toml`; one in the crate's folder is not read.
- **Locked versions:** `hex publish` puts the crate's `Cargo.lock` in the archive and refuses a native package without one. All that the crate needs is in its own folder or has a version: `hex publish` refuses a `path` that leads out of it, also of `hex-ffi` or of a crate inside, a `[patch]` with a folder outside, and a crate that is part of a Cargo workspace outside (D490, D491, D493). A package from a registry is built with `cargo --locked`, so everyone builds the versions its author built (D119). The program's own crate and path dependencies are not locked this way.
- **Distribution:** packages with native code ship prebuilt binaries per platform, as napi-rs packages do, so users do not need a Rust toolchain. `hex publish --native-targets all` builds the crate for each target into `<crate>/prebuilt/<target>/` in the archive, under its checksum (D89, D128): the four of `hex build --target` for Linux and macOS, plus `x86_64-linux-gnu` and `aarch64-linux-gnu` for builds on Linux with its own C library. A build uses the library for its target when one exists and was made by the same `hex` of the source that is there, down to the last byte of every file of the crate (its C code, `build.rs` and `Cargo.lock` too), and builds the crate from source otherwise.
- **Async Rust** (Tokio) is not called directly; wrap it in a `blocking` export.

## 14. Design choices

Choices made for v0.1, with the main alternative to each.

| Decision | Chosen here | Main alternative |
| --- | --- | --- |
| Integer overflow | Panics in every build | Wrap in release builds, as Rust does |
| `a[i]` out of bounds | Returns `option`; `Array.unsafeGet` and `a[i] = v` panic | Panics on a read, as Rust's `[]` does |
| `String.slice` inside a character | Returns `option`; `String.unsafeSlice` panics | Panics, as a byte offset that is not a boundary |
| `Array.with` out of bounds | Returns `option`; `Array.unsafeWith` panics | Panics, as JavaScript throws `RangeError` |
| Early exit | `return`, `try`, `let ... else`, `break` | No `return`; early errors written as `try Error(e)` |
| Passing an error on | `try x`, and `try x catch { ... }` to handle it | `x?` after the value, as in Rust |
| Ad-hoc polymorphism | Small traits, without dyn or associated types | Built-in capabilities only |
| Custom operators | None | User-defined operators |
| Bitwise operators | None; bit operations are library functions | Bitwise operators, as in C and Rust |
| Visibility keyword | `pub` | `public` |
| Program arguments | Parameter of `main` | Read through `Env.args()` |
| Test discovery | Name prefixes such as test and bench, as in Go | @test decorators |
| Imports | None; a module is found by its name, in the package, in hex.toml, among the built-in modules, then among the core modules | An import in every file, as in Go and Node |
| Database choice | In code: the driver opens the database, and its type carries the dialect | A list of drivers or dialects in hex.toml |
| SQLite engines | SQLite itself in `Sqlite`; Turso (SQLite written again in Rust, in beta) is the package `turso`, for transactions that write at once (D371) | Turso under `Sqlite`, or Turso as a built-in module |
| Functors | Left out of v0.1 | OCaml-style functors |
| Polymorphic variants | Left out of v0.1 | ReScript-style #tags |
| Record extension | Type spread copies fields into a new nominal type; no subtyping | Structural subtyping, as in TypeScript extends |
| Generics | Monomorphization in every build | Dictionary passing in debug builds |
| Errors | result only, converted by From | A fail effect |
| Custom deriving | A derive written in Hex implements a trait from the shape of a type and is checked once; computing at compile time, making types and reading lambdas stay with the built-in derives | Source-rewriting macros, like Rust proc macros or ReScript PPX |
| Sequences | array only; \[x, ...rest\] takes a slice without copying | A built-in linked list with list{} syntax |
| Concatenation | String interpolation and functions such as Array.concat | A ++ operator, as in ReScript |
| Mutation | let mut with copy-on-write; no unique keyword | Unique ownership checked at compile time, as in Rust |
| Field mutability | Fields immutable unless mut; changing one also needs let mut | Every field changeable through let mut, as in Rust |
| Ownership annotations | None; stack, heap and in-place updates are inferred, and hex prof reports surprises | local and unique modes, as in OCaml's modes and Rust |
| Effects | None; the runtime suspends tasks on io, and stdlib io offers task-local test overrides | Typed effects with handlers, as in Koka |
| Foreign code | Rust only, through #\[export\] of hex\_ffi; no raw pointers in Hex | Direct C through @extern in unsafe modules |
| Code generation | Native code through Cranelift and LLVM | Emit Rust source and let rustc compile it |
| Float equality | NaN equals NaN and sorts last; 0.0 equals -0.0 (SameValueZero) | IEEE comparison, with floats excluded from Eq, Ord and Hash as in Rust |
| Task stacks | RAM only for the pages a task touches, usually one while it waits; overflow panics the task | Small stacks copied as they grow, as in Go |
| Development reload | hex dev rebuilds and restarts on every save | Hot code swapping that keeps in-memory state |
| Expressions that never finish | No named type; return, panic, break and continue fit any expected type | A never type, as in TypeScript and Rust |
| Catching failures | No exceptions: `catch` handles the error of one `result`, and Task.isolate turns a panic into a `result` | Exceptions with try/catch, as in OCaml and JavaScript |
| Closures and let mut | Closures that run on the spot may change let mut; inferred, no annotation | Closures never change let mut variables, or an @escaping marker as in Swift |
