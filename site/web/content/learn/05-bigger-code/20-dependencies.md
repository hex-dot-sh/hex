# Dependencies

A package uses another package by naming it under `[dependencies]` in `hex.toml`. The other package comes from a folder, from a git repository, or from a registry.

## A folder

Here the program `shop` uses a package `slug` that lies in a folder beside its `src/`.

```toml run=shop file=hex.toml
[package]
name = "shop"
version = "0.1.0"
hex = "0.1"

[dependencies]
slug = { path = "slug" }
```

```toml run=shop file=slug/hex.toml
[package]
name = "slug"
version = "0.1.0"
hex = "0.1"
```

```hex run=shop file=slug/src/Text.hex
/** `text` in lower case, with `-` for each space. */
pub let slugify = (text: string): string =>
  text->String.toLowerCase->String.replaceAll(" ", "-")

let dash = "-"
```

```hex run=shop file=src/main.hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(Slug.Text.slugify("Hello Hex World"))
  Ok()
}
```

```text
hello-hex-world
```

- The key, `slug`, is the `name` in the other package's own `hex.toml`.
- In code the package is a module: `slug` is `Slug`. There is no `import`.
- Its files are modules under that name: `slug/src/Text.hex` is `Slug.Text`.
- Only `pub` items are seen from outside. `Slug.Text.dash` is an error that says `dash` is private.
- A `path` is read as the folder is now. Change `Text.hex` and the next `hex build` uses it.

`hex add --path slug` writes the line in `hex.toml` for you.

## Another name

Two things can ask for the same module name. `as` gives a dependency another name. `[modules]` gives a built-in module another name, for when a file of your own has taken it.

```toml run=names file=hex.toml
[package]
name = "shop"
version = "0.1.0"
hex = "0.1"

[dependencies]
slug = { path = "slug", as = "Names" }

[modules]
HexPath = "hex/path"
```

```toml run=names file=slug/hex.toml
[package]
name = "slug"
version = "0.1.0"
hex = "0.1"
```

```hex run=names file=slug/src/Text.hex
/** `text` in lower case, with `-` for each space. */
pub let slugify = (text: string): string =>
  text->String.toLowerCase->String.replaceAll(" ", "-")
```

```hex run=names file=src/Path.hex
/** Where the shop keeps its pages. */
pub let pages = "pages"
```

```hex run=names file=src/main.hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let name = Names.Text.slugify("Red Shoes")
  Console.log(HexPath.join([Path.pages, name]))
  Ok()
}
```

```text
pages/red-shoes
```

`Path` is now `src/Path.hex`, because a package's own modules come first. The built-in one is still there as `HexPath`.

A name is looked for in this order: your own modules, the names in `hex.toml`, the built-in modules, then the core modules such as `Array`. An earlier place hides a later one.

## A git repository

A dependency can be one commit of a git repository. These lines are not built on this page, because they need the network.

```toml
[dependencies]
fiber = { git = "https://github.com/gofiber/fiber", tag = "v3.0.0", dir = "v3" }
tools = { git = "../tools", branch = "dev" }
```

- One of `tag`, `rev` or `branch` is needed. `rev` is the full sha of a commit.
- `dir` names the package's folder, for a repository that holds several.
- The repository is a URL or a folder on this machine.

`hex add` writes such a line, from the address of the repository as you copy it from GitHub:

```text
$ hex add https://github.com/hex-dot-sh/htmx
```

```toml
[dependencies]
htmx = { git = "https://github.com/hex-dot-sh/htmx", tag = "v0.0.2" }
```

`https://` may be left out. `@v0.0.1` at the end asks for that version; without it, the highest version tag is taken. To share a package of your own, push it to a public repository and give it a tag such as `v0.1.0`.

## A registry

Hex has no central registry. A company can keep one of its own: a folder or a URL that holds published versions of packages. `hex.toml` names it under `[registry]`. `hex add` then finds the newest version:

```text
$ hex add slug
```

```toml
[registry]
path = "../registry"

[dependencies]
slug = "0.1"
```

A version such as `"1.2"` means the newest `1.x` from `1.2` on. `hex add slug@1.2` writes the version you ask for.

`hex publish --registry ../registry` puts a package into a registry that is a folder. Its `version` must be `x.y.z`, and none of its dependencies may be a `path`.

## hex.lock

`hex.toml` says which versions are allowed. `hex.lock` says which ones were chosen. `hex` writes it, and the next build takes the same versions.

```toml
# Written by `hex`: the exact version of each package.
manifest = "8f3faa8efe26c701bbdf13d47b856951078b9966d945f6f980fd0151bc23e9c0"

[[package]]
name = "slug"
version = "0.1.0"
checksum = "276b38a3279b8fd1851f818d6b852ae9e79120375bb3e0192caaf62d00113dca"
```

For a git dependency the lock holds the commit and a checksum of its files. A tag that was moved to another commit is then an error, not a silent change. A `branch` moves only when you run `hex update`.

A `path` dependency has no line in the lock: the folder is read as it is.

## A workspace

A workspace is several packages in one repository, built together. The `hex.toml` in the root lists the member folders. Here the root is a package too.

```toml run=work file=hex.toml
[package]
name = "shop"
version = "0.1.0"
hex = "0.1"

[workspace]
members = ["slug", "report"]

[dependencies]
slug = { workspace = true }
report = { workspace = true, as = "Paper" }
```

```toml run=work file=slug/hex.toml
[package]
name = "slug"
version = "0.1.0"
hex = "0.1"
```

```hex run=work file=slug/src/Text.hex
/** `text` in lower case, with `-` for each space. */
pub let slugify = (text: string): string =>
  text->String.toLowerCase->String.replaceAll(" ", "-")
```

```toml run=work file=report/hex.toml
[package]
name = "report"
version = "0.1.0"
hex = "0.1"

[dependencies]
slug = { workspace = true }
```

```hex run=work file=report/src/Line.hex
/** One line of a report: the title and its slug. */
pub let line = (title: string): string =>
  `${title} -> /${Slug.Text.slugify(title)}`
```

```hex run=work file=src/main.hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(Slug.Text.slugify("Hello Hex World"))
  Console.log(Paper.Line.line("Red Shoes"))
  Ok()
}
```

```text
hello-hex-world
Red Shoes -> /red-shoes
```

- `{ workspace = true }` takes the member of that name. No path is written.
- `report` uses `slug` too, and says so in its own `hex.toml`. A package sees its own dependencies only.
- There is one `hex.lock` and one `target/`, in the root, and one version of each package for all members.
- `hex build`, `hex test` and `hex fmt` in the root run for every member. `-p slug` runs one.
- Members may not depend on each other in a circle. What two members share goes in a third.

A root without `[package]` is only the list. `[workspace.dependencies]` in the root writes a version once, and a member takes it with `{ workspace = true }`.

## Commands

| Command | Does |
| --- | --- |
| `hex add slug` | add the newest version from the registry |
| `hex add slug@1.2` | add that version |
| `hex add --path ../slug` | add a folder |
| `hex add --git <url> --tag v1.0.0` | add a commit of a git repository |
| `hex update` | move the `branch` dependencies to their newest commits |
| `hex fetch` | download what `hex.lock` names, so a build needs no network |
| `hex fetch --locked` | the same, and fail when `hex.lock` would change |
| `hex publish --registry <dir>` | write this package to a registry |

To look it up later: [hex.toml](/learn/syntax#hextoml).

Next: generics.
