// T157: the cases of `regex_cases.hex` and what Node's `RegExp` gives
// for them (`regex_cases.expected`). Run it in this folder with
// `node regex_cases.gen.js`; it rewrites both files.
//
// Each case is a pattern, Hex's flags (`i`, `m`, `s`), an input and a
// replacement. Node runs it with `u`, since Hex always matches by
// character (D158), and with `g` for `matchAll` and `replaceAll`. Indices
// become byte offsets, as Hex's are (D13). A case marked `unsupported`
// is one Node runs but Hex refuses, because it needs backtracking. The
// few places where Hex knowingly differs from JS are tested in
// `crates/hex-runtime/src/regex.rs` (`differences_from_js`).
const fs = require("fs");

const R = "[$&|$1|$2|$<y>|$`|$'|$$|$0|$9|$<]";
const cases = [
  // Literals, sets and escapes
  ["abc", "", "xabcabc", R],
  ["a.c", "", "abc a\nc a\rc a c aéc", R],
  ["a.c", "s", "a\nc a\rc a c", R],
  ["\\d+", "", "a12b345", R],
  ["\\D+", "", "a12b345", R],
  ["\\w+", "", "héllo wörld_1", R],
  ["\\W+", "", "héllo wörld_1", R],
  ["\\s+", "", "a \t\n\u000b\f\r  　﻿b\u0085c", R],
  ["\\S+", "", "a b\u0085c", R],
  ["\\bfoo\\b", "", "foo food afoo foo", R],
  ["\\Boo\\B", "", "foo food boot", R],
  ["\\bé", "", "é xé", R],
  ["[abc]+", "", "xxbcaxx", R],
  ["[^abc]+", "", "abxyzc", R],
  ["[a-c-e]+", "", "a-e-d", R],
  ["[-a]+|[a-]+", "", "x-a-", R],
  ["[\\]\\[]+", "", "a[]]b", R],
  ["[\\d.]+", "", "v1.25x", R],
  ["[\\w-]+", "", "my-slug_1!", R],
  ["[\\s\\S]", "", "\n", R],
  ["[^]", "", "\nx", R],
  ["a[]", "", "a", R],
  ["[\\b]", "", "a\bb", R],
  ["\\cJ", "", "a\nb", R],
  ["\\x41\\u0042\\u{43}", "", "ABC", R],
  ["\\u{1F600}+", "", "a😀😀b", R],
  ["\\uD83D\\uDE00", "", "a😀b", R],
  ["\\0", "", "a\u0000b", R],
  ["\\t\\n\\v\\f\\r", "", "\t\n\u000b\f\r", R],
  ["\\^\\$\\\\\\.\\*\\+\\?\\(\\)\\[\\]\\{\\}\\|\\/", "", "^$\\.*+?()[]{}|/", R],
  ["a/b", "", "a/b", R],
  ["[&&]+|~~|--", "", "a&&b~~c--", R],
  ["\\p{L}+", "", "ab1éñ中😀", R],
  ["\\P{L}+", "", "ab1éñ中😀", R],
  ["\\p{Lu}", "", "aBcÉ", R],
  ["\\p{Script=Greek}+", "", "abc αβγ", R],
  ["\\p{sc=Han}", "", "中文", R],
  ["[\\p{N}\\p{P}]+", "", "a1.2!b", R],
  // Unicode
  ["^.$", "", "😀", R],
  ["^..$", "", "é😀", R],
  ["é", "i", "É", R],
  ["[a-z]+", "i", "ABC", R],
  ["ß", "i", "SS ß ẞ", R],
  ["k", "i", "K k K", R],
  ["\\w", "i", "ſ", R],
  ["σ", "i", "Σ ς", R],
  ["", "", "é😀", R],
  // Anchors and flags
  ["^a", "", "ab\nab", R],
  ["^a", "m", "ab\nab", R],
  ["b$", "", "ab\nab", R],
  ["b$", "m", "ab\nab", R],
  ["^$", "m", "a\n\nb", R],
  ["^\\w+$", "m", "one\ntwo\nthree", R],
  ["^a", "m", "x\ra", R],
  ["x$", "m", "x\ry", R],
  ["(?i:a)b", "", "AB Ab ab", R],
  ["(?-i:a)b", "i", "AB Ab ab", R],
  ["(?s:.)a", "", "\na", R],
  ["(?m:^)b", "", "a\nb", R],
  ["(?i)", "", "a", R, "invalid"],
  // Quantifiers
  ["a*", "", "baaab", R],
  ["a+?", "", "aaa", R],
  ["a*?", "", "aa", R],
  ["a??b", "", "ab", R],
  ["a{2}", "", "aaaaa", R],
  ["a{2,}", "", "a aa aaaaa", R],
  ["a{2,3}", "", "aaaaaaa", R],
  ["a{2,3}?", "", "aaaaaaa", R],
  ["a{0}b", "", "ab", R],
  ["a{,3}", "", "a{,3}", R, "invalid"],
  ["x{001}", "", "x", R],
  ["(ab)+", "", "ababab", R],
  ["(a|b)+", "", "abab", R],
  ["(?:a|ab)(c|bcd)", "", "abcd", R],
  ["a|ab", "", "ab", R],
  ["ab|a", "", "ab", R],
  ["(a)|(b)", "", "b", R],
  // Groups
  ["(\\d{4})-(\\d{2})", "", "on 2026-11 and 2027-01", R],
  ["(?<y>\\d{4})-(?<m>\\d{2})", "", "on 2026-11 and 2027-01", "$<m>/$<y>"],
  ["(?<y>\\d{4})|(?<n>[a-z]+)", "", "abc 2026", "<$<y>,$<n>,$<zz>>"],
  ["(?<$x>a)(?<_y1>b)(?<é>c)", "", "abc", "$<$x>$<_y1>$<é>"],
  ["(?:x)(y)", "", "xy", R],
  ["((a)(b))", "", "ab", R],
  ["(a)?b", "", "b ab", R],
  ["(a)(b)(c)(d)(e)(f)(g)(h)(i)(j)(k)", "", "abcdefghijk", "$11 $10 $1 $01 $100 $011"],
  // Splitting and empty matches
  [",", "", "a,b,,c,", R],
  ["\\s*,\\s*", "", "a , b,c ,d", R],
  ["(,)", "", "a,b", R],
  ["(-)|(\\+)", "", "a-b+c", R],
  ["", "", "abc", R],
  ["", "", "", R],
  ["x*", "", "axbxxc", R],
  ["x*", "", "", R],
  ["a", "", "", R],
  ["$", "", "ab", R],
  ["^", "m", "a\nb", R],
  ["\\b", "", "ab cd", R],
  ["(?:)", "", "é😀a", R],
  // What Hex refuses
  ["(a)\\1", "", "aa", R, "unsupported"],
  ["\\1(a)", "", "a", R, "unsupported"],
  ["(?<x>a)\\k<x>", "", "aa", R, "unsupported"],
  ["a(?=b)", "", "ab", R, "unsupported"],
  ["a(?!b)", "", "ac", R, "unsupported"],
  ["(?<=a)b", "", "ab", R, "unsupported"],
  ["(?<!a)b", "", "cb", R, "unsupported"],
  ["a{", "", "", R, "invalid"],
  ["a}", "", "", R, "invalid"],
  ["]", "", "", R, "invalid"],
  ["*a", "", "", R, "invalid"],
  ["a**", "", "", R, "invalid"],
  ["(a", "", "", R, "invalid"],
  ["a)", "", "", R, "invalid"],
  ["[a", "", "", R, "invalid"],
  ["[z-a]", "", "", R, "invalid"],
  ["[\\d-z]", "", "", R, "invalid"],
  ["\\a", "", "", R, "invalid"],
  ["\\-", "", "", R, "invalid"],
  ["\\x4", "", "", R, "invalid"],
  ["\\u12", "", "", R, "invalid"],
  ["\\u{110000}", "", "", R, "invalid"],
  ["\\2(a)", "", "", R, "invalid"],
  ["\\01", "", "", R, "invalid"],
  ["\\c1", "", "", R, "invalid"],
  ["\\k", "", "", R, "invalid"],
  ["(?<a>x)(?<a>y)", "", "", R, "invalid"],
  ["(?<1a>x)", "", "", R, "invalid"],
  ["(?x:a)", "", "", R, "invalid"],
  ["(?ii:a)", "", "", R, "invalid"],
  ["(?-:a)", "", "", R, "invalid"],
  ["a{2,1}", "", "", R, "invalid"],
  ["\\p{Nope}", "", "", R, "invalid"],
  ["\\p", "", "", R, "invalid"],
  ["^*", "", "", R, "invalid"],
  ["\\b+", "", "", R, "invalid"],
  ["\\", "", "", R, "invalid"],
  // Groups that can never take part in a match, also the last ones
  ["(b)(a){0}", "", "xbby", R],
  ["(b)(?<y>a){0}", "", "xbby", R],
  ["(a){0}(b)", "", "xbby", R],
  ["(c)?b(a){0}", "", "bbb", R],
  ["(c)?(\\w)(a){0}", "", "wxyz", R],
  ["x(?:(a)|c){0}", "", "x-x", R],
  ["(b)(a[])?", "", "xbby", R],
  ["(b)|(a)[]", "", "xbby", R],
];

// UTF-16 index in `s` to UTF-8 byte offset.
const bytes = (s, i) => Buffer.byteLength(s.slice(0, i));
const match = (s, m) => ({
  text: m[0],
  index: bytes(s, m.index),
  captures: m.slice(1).map((c) => (c === undefined ? null : c)),
  groups: Object.entries(m.groups || {}).filter(([, v]) => v !== undefined),
});
// A string as a Hex literal.
const lit = (s) =>
  '"' +
  [...s]
    .map((c) => {
      if (c === "\\") return "\\\\";
      if (c === '"') return '\\"';
      if (c === "\n") return "\\n";
      if (c === "\t") return "\\t";
      const n = c.codePointAt(0);
      if (n < 0x20 || (n >= 0x7f && n < 0xa0) || n === 0x2028 || n === 0x2029 || n === 0xfeff || n === 0x85)
        return `\\u{${n.toString(16).toUpperCase()}}`;
      return c;
    })
    .join("") +
  '"';

const hex = [];
const out = [];
cases.forEach(([pattern, flags, input, replacement, refused], n) => {
  hex.push(`  run(${n + 1}, ${lit(pattern)}, ${lit(flags)}, ${lit(input)}, ${lit(replacement)})`);
  const line = (name, value) => out.push(`${n + 1} ${name} ${JSON.stringify(value)}`);
  let one, all;
  try {
    one = new RegExp(pattern, flags + "u");
    all = new RegExp(pattern, flags + "gu");
  } catch (e) {
    if (refused !== "invalid") throw new Error(`${pattern}: ${e.message}`);
    line("error", "invalid");
    return;
  }
  if (refused === "invalid") throw new Error(`${pattern}: Node accepts it`);
  if (refused === "unsupported") {
    line("error", "unsupported");
    return;
  }
  line("test", one.test(input));
  const m = one.exec(input);
  line("exec", m && match(input, m));
  line("matchAll", [...input.matchAll(all)].map((m) => match(input, m)));
  line("replace", input.replace(one, replacement));
  line("replaceAll", input.replace(all, replacement));
  line("split", input.split(one).map((p) => (p === undefined ? "" : p)));
});

const program = `// T157: \`Regex\` next to Node's \`RegExp\`. Written by
// \`regex_cases.gen.js\`, which also writes \`regex_cases.expected\`.

let flag = (flags: string, f: string): bool => flags->String.includes(f)

let capture = (c: option<string>): Json.t =>
  switch c {
  | Some(s) => Json.string(s)
  | None => Json.null
  }

let found = (m: Regex.match): Json.t => {
  let groups = m.groups->Map.entries->Array.map(((k, v)) => Json.array([k, v], Json.string))
  Json.object([
    ("text", Json.string(m.text)),
    ("index", Json.int(m.index)),
    ("captures", Json.array(m.captures, capture)),
    ("groups", Json.array(groups, g => g)),
  ])
}

let line = (n: int, name: string, value: Json.t) =>
  Console.log(\`\${n} \${name} \${Json.print(value)}\`)

let run = (n: int, pattern: string, flags: string, input: string, with: string) => {
  let made = Regex.make(
    pattern,
    ~ignoreCase=flag(flags, "i"),
    ~multiline=flag(flags, "m"),
    ~dotAll=flag(flags, "s"),
  )
  switch made {
  | Error(Regex.InvalidPattern(_)) => line(n, "error", Json.string("invalid"))
  | Error(Regex.Unsupported(_)) => line(n, "error", Json.string("unsupported"))
  | Ok(re) => {
    line(n, "test", Json.bool(re->Regex.test(input)))
    let first = switch re->Regex.exec(input) {
    | Some(m) => found(m)
    | None => Json.null
    }
    line(n, "exec", first)
    line(n, "matchAll", Json.array(input->Regex.matchAll(re), found))
    line(n, "replace", Json.string(input->Regex.replace(re, with)))
    line(n, "replaceAll", Json.string(input->Regex.replaceAll(re, with)))
    line(n, "split", Json.array(input->Regex.split(re), Json.string))
  }
  }
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
${hex.join("\n")}
  Ok(())
}
`;
fs.writeFileSync(__dirname + "/regex_cases.hex", program);
fs.writeFileSync(__dirname + "/regex_cases.expected", out.join("\n") + "\n");
console.log(`${cases.length} cases, ${out.length} lines`);
