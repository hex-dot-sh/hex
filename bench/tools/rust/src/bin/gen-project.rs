//! Writes the same project of about `lines` lines in Hex and in Go, for
//! the compile-time benchmark (Performance plan: "Debug build of a
//! 100,000-line project", T80): modules of record types, loops, `switch`,
//! string interpolation and closures, each called from `main`, so every
//! function is compiled (Hex lowers only what is used).
//!
//!     gen-project <hex dir> <go dir> [lines]

use std::fmt::Write as _;
use std::path::Path;

/// Groups of functions in a module.
const GROUPS: usize = 20;

fn hex_group(out: &mut String, j: usize) {
    let _ = write!(
        out,
        "pub type item{j} = {{id: int, name: string, score: float}}

pub let make{j} = (n: int): array<item{j}> => {{
  let mut out: array<item{j}> = []
  for i in 0 to n - 1 {{
    out->Array.push({{id: i + {j}, name: `item ${{i}}`, score: Int.toFloat(i) * 1.5}})
  }}
  out
}}

pub let total{j} = (items: array<item{j}>): float =>
  items->Array.reduce(0.0, (acc, it) => acc + it.score)

pub let classify{j} = (x: int): string =>
  switch x % 3 {{
  | 0 => \"fizz\"
  | 1 => `buzz ${{x}}`
  | _ => \"none\"
  }}

pub let step{j} = (x: int): int => if x % 2 == 0 {{ x / 2 }} else {{ 3 * x + 1 }}

"
    );
}

fn go_group(out: &mut String, k: usize, j: usize) {
    let _ = write!(
        out,
        "type Item{k}_{j} struct {{
\tID    int
\tName  string
\tScore float64
}}

func Make{k}_{j}(n int) []Item{k}_{j} {{
\tout := []Item{k}_{j}{{}}
\tfor i := 0; i < n; i++ {{
\t\tout = append(out, Item{k}_{j}{{ID: i + {j}, Name: fmt.Sprintf(\"item %d\", i), Score: float64(i) * 1.5}})
\t}}
\treturn out
}}

func Total{k}_{j}(items []Item{k}_{j}) float64 {{
\tacc := 0.0
\tfor _, it := range items {{
\t\tacc += it.Score
\t}}
\treturn acc
}}

func Classify{k}_{j}(x int) string {{
\tswitch x % 3 {{
\tcase 0:
\t\treturn \"fizz\"
\tcase 1:
\t\treturn fmt.Sprintf(\"buzz %d\", x)
\tdefault:
\t\treturn \"none\"
\t}}
}}

func Step{k}_{j}(x int) int {{
\tif x%2 == 0 {{
\t\treturn x / 2
\t}}
\treturn 3*x + 1
}}

"
    );
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (hex, go) = (Path::new(&args[0]), Path::new(&args[1]));
    let lines: usize = args.get(2).and_then(|a| a.parse().ok()).unwrap_or(100_000);
    std::fs::create_dir_all(hex.join("src")).unwrap();
    std::fs::create_dir_all(go).unwrap();
    std::fs::write(
        hex.join("hex.toml"),
        "[package]\nname = \"big\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n",
    )
    .unwrap();
    std::fs::write(go.join("go.mod"), "module big\n\ngo 1.19\n").unwrap();
    let (mut hex_lines, mut go_lines, mut modules) = (0, 0, 0);
    while hex_lines < lines {
        let k = modules;
        let mut text = String::new();
        let mut run = String::from("pub let run = (): float => {\n  let mut sum = 0.0\n");
        let mut go_text = String::from("package main\n\nimport \"fmt\"\n\n");
        let mut go_run = format!("func Run{k}() float64 {{\n\tsum := 0.0\n");
        for j in 0..GROUPS {
            hex_group(&mut text, j);
            go_group(&mut go_text, k, j);
            let _ = writeln!(
                run,
                "  sum = sum + total{j}(make{j}(3)) + Int.toFloat(step{j}(7) + String.length(classify{j}(4)))"
            );
            let _ = writeln!(
                go_run,
                "\tsum += Total{k}_{j}(Make{k}_{j}(3)) + float64(Step{k}_{j}(7)+len(Classify{k}_{j}(4)))"
            );
        }
        run.push_str("  sum\n}\n");
        go_run.push_str("\treturn sum\n}\n");
        text.push_str(&run);
        go_text.push_str(&go_run);
        hex_lines += text.lines().count();
        go_lines += go_text.lines().count();
        std::fs::write(hex.join("src").join(format!("part{k}.hex")), text).unwrap();
        std::fs::write(go.join(format!("part{k}.go")), go_text).unwrap();
        modules += 1;
    }
    let mut main = String::from(
        "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  let mut sum = 0.0\n",
    );
    let mut go_main =
        String::from("package main\n\nimport \"fmt\"\n\nfunc main() {\n\tsum := 0.0\n");
    for k in 0..modules {
        let _ = writeln!(main, "  sum = sum + Part{k}.run()");
        let _ = writeln!(go_main, "\tsum += Run{k}()");
    }
    main.push_str("  Console.log(sum)\n  Ok()\n}\n");
    go_main.push_str("\tfmt.Println(sum)\n}\n");
    hex_lines += main.lines().count();
    go_lines += go_main.lines().count();
    std::fs::write(hex.join("src/main.hex"), main).unwrap();
    std::fs::write(go.join("main.go"), go_main).unwrap();
    println!("{modules} modules: {hex_lines} lines of Hex, {go_lines} lines of Go");
}
