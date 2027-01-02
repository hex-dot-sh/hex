"""Writes the project of bench/tools/rust/src/bin/gen-project.rs in Blood:
the same modules, the same functions and the same `main`, for the build-time
rows of docs/bench/blood.md.

    python3 -I bench/blood/gen_project.py <dir> [modules]

`gen-project <hex> <go> 100000` prints how many modules it wrote; pass that
number here, so both projects hold the same functions.
"""

import pathlib
import sys

GROUPS = 20

GROUP = """pub struct Item{j} {{
    id: i64,
    name: str,
    score: f64,
}}

pub fn make{j}(n: i64) -> Vec<Item{j}> {{
    let out: Vec<Item{j}> = []
    for i in 0..n {{
        out.push(Item{j} {{ id: i + {j}, name: "item ${{i}}", score: i.to_f64() * 1.5 }})
    }}
    out
}}

pub fn total{j}(items: Vec<Item{j}>) -> f64 {{
    items.fold(0.0) {{ acc, it => acc + it.score }}
}}

pub fn classify{j}(x: i64) -> str {{
    match x % 3 {{
        0 => "fizz",
        1 => "buzz ${{x}}",
        _ => "none",
    }}
}}

pub fn step{j}(x: i64) -> i64 {{ if x % 2 == 0 {{ x / 2 }} else {{ 3 * x + 1 }} }}

"""


def main() -> None:
    out = pathlib.Path(sys.argv[1])
    modules = int(sys.argv[2])
    out.mkdir(parents=True, exist_ok=True)
    (out / "package.blood").write_text(
        'Package {\n    name: "big"\n    version: "0.1.0"\n    entry: "big.main"\n}\n'
    )
    lines = 0
    for k in range(modules):
        text = f"namespace big.part{k}\n\n"
        text += "".join(GROUP.format(j=j) for j in range(GROUPS))
        text += "pub fn run() -> f64 {\n    let sum: f64 = 0.0\n"
        for j in range(GROUPS):
            text += (
                f"    sum += total{j}(make{j}(3))"
                f" + (step{j}(7) + classify{j}(4).len().to_i64()).to_f64()\n"
            )
        text += "    sum\n}\n"
        lines += text.count("\n")
        (out / f"part{k}.blood").write_text(text)
    text = "namespace big\n\npub fn main() fails { std.sys.IoError } {\n"
    text += "    provide { std.sys.Host } {\n        let sum: f64 = 0.0\n"
    text += "".join(f"        sum += big.part{k}.run()\n" for k in range(modules))
    text += '        std.sys.Stdio.write_out("${sum}\\n")?\n    }\n}\n'
    lines += text.count("\n")
    (out / "main.blood").write_text(text)
    print(f"{modules} modules: {lines} lines of Blood")


if __name__ == "__main__":
    main()
