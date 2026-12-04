// The .vsix that scripts/vscode-package.sh writes holds what it should, and
// scripts/vscode-check-vsix.sh notices when it does not (T437).
import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { cpSync, mkdtempSync, readFileSync, rmSync, mkdirSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { after, before, test } from "node:test";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(here, "../../..");
const pack = path.join(root, "scripts/vscode-package.sh");
const check = path.join(root, "scripts/vscode-check-vsix.sh");

const work = mkdtempSync(path.join(tmpdir(), "hex-vsix-"));
const vsix = path.join(work, "hex.vsix");
const tools = spawnSync("zip", ["-v"]).status === 0 && spawnSync("unzip", ["-v"]).status === 0;

before(() => {
  execFileSync(pack, [vsix], { stdio: "pipe" });
});
after(() => rmSync(work, { recursive: true, force: true }));

const run = (file) => spawnSync(check, [file], { encoding: "utf8" });

/** The package unpacked into a new folder, for `change` to alter, and packed again. */
function altered(name, change) {
  const dir = path.join(work, name);
  mkdirSync(dir);
  execFileSync("unzip", ["-q", vsix, "-d", dir]);
  change(path.join(dir, "extension"));
  const out = path.join(work, `${name}.vsix`);
  execFileSync("zip", ["-qr", out, "."], { cwd: dir });
  return out;
}

test("the package passes its own check", () => {
  const result = run(vsix);
  assert.equal(result.status, 0, result.stderr);
});

test("the package holds the grammar, the configuration and one bundled file", () => {
  const listing = execFileSync("unzip", ["-Z1", vsix], { encoding: "utf8" }).split("\n").filter(Boolean);
  for (const wanted of [
    "extension/syntaxes/hex.tmLanguage.json",
    "extension/language-configuration.json",
    "extension/dist/extension.js",
    "extension/media/icon.png",
    "extension/package.json",
  ]) {
    assert.ok(listing.includes(wanted), `${wanted} is not in ${listing.join(", ")}`);
  }
  // No sources, no dependencies, no maps.
  const unwanted = listing.filter((p) => /node_modules|\/src\/|\.ts$|\.map$|\/out\/|\/test\//.test(p));
  assert.deepEqual(unwanted, []);
});

test("the grammar in the package is the one in the repository", () => {
  const inPackage = execFileSync("unzip", ["-p", vsix, "extension/syntaxes/hex.tmLanguage.json"], {
    encoding: "utf8",
  });
  assert.equal(inPackage, readFileSync(path.join(here, "../syntaxes/hex.tmLanguage.json"), "utf8"));
});

test("the check fails on a source file", { skip: !tools }, () => {
  const bad = altered("src", (ext) => {
    mkdirSync(path.join(ext, "src"));
    writeFileSync(path.join(ext, "src/extension.ts"), "export {}");
  });
  const result = run(bad);
  assert.equal(result.status, 1);
  assert.match(result.stderr, /does not belong in the package: extension\/src\/extension\.ts/);
});

test("the check fails on node_modules", { skip: !tools }, () => {
  const bad = altered("modules", (ext) => {
    mkdirSync(path.join(ext, "node_modules/x"), { recursive: true });
    writeFileSync(path.join(ext, "node_modules/x/index.js"), "");
  });
  const result = run(bad);
  assert.equal(result.status, 1);
  assert.match(result.stderr, /node_modules\/x\/index\.js/);
});

test("the check fails when the grammar is missing", { skip: !tools }, () => {
  const bad = altered("nogrammar", (ext) => rmSync(path.join(ext, "syntaxes"), { recursive: true }));
  const result = run(bad);
  assert.equal(result.status, 1);
  assert.match(result.stderr, /missing extension\/syntaxes\/hex\.tmLanguage\.json/);
  assert.match(result.stderr, /package\.json names syntaxes\/hex\.tmLanguage\.json, which is not in the package/);
});

test("the check fails when the client is not bundled", { skip: !tools }, () => {
  const bad = altered("unbundled", (ext) => {
    const file = path.join(ext, "dist/extension.js");
    writeFileSync(file, readFileSync(file, "utf8") + '\nrequire("vscode-languageclient/node");\n');
  });
  const result = run(bad);
  assert.equal(result.status, 1);
  assert.match(result.stderr, /still requires vscode-languageclient/);
});

test("the check fails when package.json lists dependencies", { skip: !tools }, () => {
  const bad = altered("deps", (ext) => {
    const file = path.join(ext, "package.json");
    const manifest = JSON.parse(readFileSync(file, "utf8"));
    manifest.dependencies = { "vscode-languageclient": "^9.0.1" };
    writeFileSync(file, JSON.stringify(manifest));
  });
  const result = run(bad);
  assert.equal(result.status, 1);
  assert.match(result.stderr, /has dependencies/);
});
