// Tokenizes .hex files with syntaxes/hex.tmLanguage.json, the way VS Code does
// (vscode-textmate and the Oniguruma regex engine), and prints text lines:
//
//   node test/tokenize.mjs file.hex ...
//   FILE<TAB>file.hex
//   0<TAB>3<TAB>keyword.other.hex
//   4<TAB>9<TAB>string.quoted.double.hex meta.foo.hex
//
// The numbers are the start and end of a token as byte offsets into the
// UTF-8 file, the unit the `hex-syntax` lexer uses, so the two can be
// compared (crates/hex-syntax/tests/textmate.rs does). The scopes are those
// of the token, outermost first, without `source.hex`. A token that is only
// whitespace and has no scope is left out.
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
import path from "node:path";

const require = createRequire(import.meta.url);
const vsctm = require("vscode-textmate");
const oniguruma = require("vscode-oniguruma");

const here = path.dirname(fileURLToPath(import.meta.url));
const grammarPath = path.join(here, "..", "syntaxes", "hex.tmLanguage.json");

export async function loadGrammar() {
  const wasm = readFileSync(path.join(path.dirname(require.resolve("vscode-oniguruma")), "onig.wasm"));
  await oniguruma.loadWASM(wasm.buffer.slice(wasm.byteOffset, wasm.byteOffset + wasm.byteLength));
  const registry = new vsctm.Registry({
    onigLib: Promise.resolve({
      createOnigScanner: (patterns) => new oniguruma.OnigScanner(patterns),
      createOnigString: (s) => new oniguruma.OnigString(s),
    }),
    loadGrammar: async (scopeName) =>
      scopeName === "source.hex"
        ? vsctm.parseRawGrammar(readFileSync(grammarPath, "utf8"), grammarPath)
        : null,
  });
  const grammar = await registry.loadGrammar("source.hex");
  if (!grammar) throw new Error(`could not load ${grammarPath}`);
  return grammar;
}

/** Tokens of `text`, with byte offsets. */
export function tokenize(grammar, text) {
  const tokens = [];
  let state = vsctm.INITIAL;
  let lineStart = 0; // byte offset of the current line
  // `split` keeps the line terminators, so the offsets add up.
  for (const line of text.split(/(?<=\n)/)) {
    const result = grammar.tokenizeLine(line, state);
    // Offsets from vscode-textmate count UTF-16 units of the line.
    const bytes = (index) => lineStart + Buffer.byteLength(line.slice(0, index), "utf8");
    for (const token of result.tokens) {
      const slice = line.slice(token.startIndex, token.endIndex);
      const scopes = token.scopes.filter((s) => s !== "source.hex");
      if (slice.trim() === "" && scopes.length === 0) continue;
      // A line terminator is not part of a token.
      const trimmed = slice.replace(/\r?\n$/, "");
      tokens.push({
        start: bytes(token.startIndex),
        end: bytes(token.startIndex) + Buffer.byteLength(trimmed, "utf8"),
        scopes,
      });
    }
    state = result.ruleStack;
    lineStart += Buffer.byteLength(line, "utf8");
  }
  return tokens;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const grammar = await loadGrammar();
  const lines = [];
  for (const file of process.argv.slice(2)) {
    lines.push(`FILE\t${file}`);
    for (const t of tokenize(grammar, readFileSync(file, "utf8"))) {
      lines.push(`${t.start}\t${t.end}\t${t.scopes.join(" ")}`);
    }
  }
  process.stdout.write(lines.join("\n") + "\n");
}
