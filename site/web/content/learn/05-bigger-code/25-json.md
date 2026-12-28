# JSON

JSON is the text format that programs on the web send to each other. Hex reads and writes it by the type of the data, so you do not write the code that does it.

Add `@deriving(Json)` above a type. Then `Json.toJson` turns a value of that type into JSON, and `Json.fromJson` turns JSON back into a value.

```hex
@deriving(Json)
type user = {id: int, name: string, age?: int, tags: array<string>}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let ada = {id: 1, name: "Ada", tags: ["admin"]}
  Console.log(Json.print(Json.toJson(ada)))
  Ok()
}
```

```text
{"id":1,"name":"Ada","tags":["admin"]}
```

The keys are the names of the fields. `age` is an optional field with no value, so it is left out.

## Reading JSON

`Json.parse` reads text into a `Json.t`. `Json.fromJson` then reads that into your type. Both can fail, so both give a `result`, and `try` carries the error out.

```hex
@deriving(Json)
type user = {id: int, name: string, age?: int, tags: array<string>}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let text = `{"id": 2, "name": "Linus", "age": 54, "tags": []}`
  let linus: user = try Json.fromJson(try Json.parse(text))
  Console.log(linus)
  Ok()
}
```

```text
{id: 2, name: "Linus", age: Some(54), tags: []}
```

The type is written on `linus`. `Json.fromJson` works for any type with the derive, so the compiler needs to know which one you want.

## When the data is wrong

The data comes from outside, so it may not fit. Hex does not guess. It tells you which part failed.

```hex
@deriving(Json)
type user = {id: int, name: string, age?: int, tags: array<string>}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let text = `{"id": "two", "name": "X", "tags": []}`
  let bad: result<user, Json.decodeError> = Json.fromJson(try Json.parse(text))
  Console.log(bad)
  Console.log(Json.parse("{oops")->Result.isError)
  Ok()
}
```

```text
Error(expected int at $.id, found string)
true
```

`$.id` is the place in the JSON: the field `id` of the top value. A field that is required and missing is an error too. An optional one is `None`.

## Where it is used

A web server reads a request body with `Http.Request.jsonAs` and answers with `Http.json(value)`. Both use the same derive. The lesson on the web server shows it.

Numbers go in a JSON number and are checked against their type: `300` does not decode to a `u8`.

To look it up later: [The attributes of Json](/learn/attributes#json). Every function is in the library: [Json](/std/Json).

Next: your own derive.
