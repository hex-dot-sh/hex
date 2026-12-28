# How Hex works

You can write Hex without this page. It says what happens under the code, and why the language is the way it is.

## What it is for

Hex is for backend services, web apps that make their pages on the server, command line programs and infrastructure: the work that people do in Go and Rust. The aim is to run faster than Go and close to Rust, with memory that is always safe, and with nothing to write about lifetimes.

|  | Go | Rust | Hex |
| --- | --- | --- | --- |
| Memory | a garbage collector | a borrow checker | reference counts, placed by the compiler |
| Two tasks that change one value | possible | does not build | does not build |
| No value | `nil` | `Option` | `option` |
| Missed case in a `switch` | builds | does not build | does not build |
| Waiting | any function | `async` functions | any function |
| Lifetimes in the code | no | sometimes | no |

## Memory

There is no garbage collector, so there are no pauses. The compiler counts who holds each value, and frees it when the last holder is gone. You never write any of this.

- **No cycles.** A value never changes after it is made, so plain data cannot point back at itself, and counting frees all of it. Only a `Shared` value can be put inside itself. That leaks, and is still safe.
- **Few counts.** A function that only reads an argument does not count it.
- **Stack or heap.** A value that never leaves its function lives on the stack. The compiler decides.
- **Changed in place.** When nobody else holds a value, the change is made right there. When somebody does, the first change makes a copy, and the ones after it are free.

This is why data that never changes is not slow. The loop here fills one array, and copies nothing:

```hex
let squares = (n: int): array<int> => {
  let mut out = []
  for i in 1 to n { out->Array.push(i * i) }
  out
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let first = squares(3)
  let mut second = first
  second->Array.push(100)
  second->Array.push(200)
  Console.log(first)
  Console.log(second)
  Ok()
}
```

```text
[1, 4, 9]
[1, 4, 9, 100, 200]
```

`second` is copied once, at the first `push`, because `first` still holds the array. The second `push` copies nothing. `hex prof` shows the copies of a program, and where they are made.

In a web server, each request has its own piece of memory, and all of it is freed in one step when the answer is sent. `Arena.scope` does the same for other work.

## Tasks

A task is not a thread of the system. The runtime runs many tasks on a few threads, and when one waits for a file or a socket, another one runs. So a function that waits looks like any other function.

A task that waits holds little memory: usually one page of stack, which is 4 KB on Linux and 16 KB on Apple silicon. The stack grows as calls go deeper, up to 1 MB. Going past that is a panic of that task alone.

Two tasks can never change the same data by accident. Values do not change, a `let mut` name cannot go into another task, and what many tasks change lives in `Shared`. Code that breaks this does not build.

## Errors

A function that can fail says so in its type, with `result`. Nothing is thrown, so nothing can fly past you. An error is an ordinary value that is returned, and it costs nothing when all goes well.

A panic is for bugs. It ends one task: in a server, one request answers 500 and the others go on.

## From code to a binary

`hex build` checks the types, places the counts, and makes machine code. It keeps what it made, so the next build does only what changed. `hex build --release` takes longer and makes a faster program.

A generic function is compiled again for each type it is used with, so it is as fast as one written for that type. A call of a trait costs the same as any other call.

The result is one file, with the runtime in it. It needs nothing else on the machine.

## What Hex leaves out

| Left out | In its place |
| --- | --- |
| `null` | `option` |
| exceptions | `result` and `try` |
| `async` and `await` | functions that wait |
| `import` | the name of the module |
| operators of your own | functions |
| wrapping on overflow | a panic, and `+%` when you want it to wrap |
| pointers and calls into C | code in [Rust](/learn/rust) |
| macros | [a derive of your own](/learn/your-own-derive) |

Each one is a choice with a cost. The [full specification](https://github.com/hex-dot-sh/hex/blob/main/docs/spec/reference.md) lists them beside what was not chosen.

Next: the project.
