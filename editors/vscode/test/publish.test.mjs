// scripts/vscode-publish.sh sends one checked .vsix to both stores, and
// nothing at all when a token is missing or it is a dry run (T439). `npx` is
// a stand-in that writes down how it was called.
import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { chmodSync, existsSync, mkdtempSync, mkdirSync, readFileSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { after, before, beforeEach, test } from "node:test";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../..");
const publish = path.join(root, "scripts/vscode-publish.sh");
const manifest = JSON.parse(readFileSync(path.join(root, "editors/vscode/package.json"), "utf8"));
const work = realpathSync(mkdtempSync(path.join(tmpdir(), "hex-publish-")));
const vsix = path.join(work, "hex.vsix");
const calls = path.join(work, "calls");
const tools = spawnSync("zip", ["-v"]).status === 0;

before(() => {
  execFileSync(path.join(root, "scripts/vscode-package.sh"), [vsix], { stdio: "pipe" });
  mkdirSync(path.join(work, "bin"));
  const npx = path.join(work, "bin/npx");
  writeFileSync(npx, `#!/bin/sh\necho "$*" >>"${calls}"\ncase "$*" in *"$FAILS"*) exit 1 ;; esac\n`);
  chmodSync(npx, 0o755);
});
beforeEach(() => rmSync(calls, { force: true }));
after(() => rmSync(work, { recursive: true, force: true }));

function run(args, env = {}) {
  const { VSCE_PAT, OVSX_PAT, ACTIONS_ID_TOKEN_REQUEST_URL, ...clean } = process.env;
  const result = spawnSync(publish, args, {
    encoding: "utf8",
    env: { ...clean, FAILS: "nothing fails", ...env, PATH: `${work}/bin:${process.env.PATH}` },
  });
  const sent = existsSync(calls) ? readFileSync(calls, "utf8").trim().split("\n") : [];
  return { ...result, sent };
}
const both = { VSCE_PAT: "secret-one", OVSX_PAT: "secret-two" };

test("a dry run needs no token and sends nothing", () => {
  const { status, stdout, stderr, sent } = run(["--dry-run", vsix]);
  assert.equal(status, 0, stderr);
  assert.match(stdout, new RegExp(`Marketplace: hex-dot-sh\\.hex-lang ${manifest.version} \\(no token\\)`));
  assert.match(stdout, /Open VSX: hex-dot-sh\.hex-lang/);
  assert.deepEqual(sent, []);
});

test("both stores get the same file, and no token is on a command line", () => {
  const { status, stdout, stderr, sent } = run([vsix], both);
  assert.equal(status, 0, stderr);
  assert.deepEqual(sent, [
    `--no-install vsce publish --packagePath ${vsix} --skip-duplicate`,
    `--yes ovsx@1.5.0 publish ${vsix} --skip-duplicate`,
  ]);
  assert.doesNotMatch(stdout + stderr + sent.join(), /secret/);
});

test("a missing token stops it before anything is sent", () => {
  for (const [name, env] of [["VSCE_PAT", { OVSX_PAT: "x" }], ["OVSX_PAT", { VSCE_PAT: "x" }]]) {
    const { status, stderr, sent } = run([vsix], env);
    assert.equal(status, 1);
    assert.match(stderr, new RegExp(`${name} is not set; nothing was published`));
    assert.deepEqual(sent, []);
  }
});

test("in GitHub Actions the Marketplace needs no token", () => {
  const { status, stderr, sent } = run(["--only", "marketplace", vsix], { ACTIONS_ID_TOKEN_REQUEST_URL: "https://x" });
  assert.equal(status, 0, stderr);
  assert.deepEqual(sent, [`--no-install vsce publish --packagePath ${vsix} --skip-duplicate --oidc`]);
});

test("a store that fails makes the script fail", () => {
  const { status, sent } = run([vsix], { ...both, FAILS: "vsce publish" });
  assert.equal(status, 1);
  assert.equal(sent.length, 1);
});

test("another publisher or a version without changes is refused", { skip: !tools }, () => {
  const altered = (name, change) => {
    const dir = path.join(work, name);
    execFileSync("unzip", ["-q", vsix, "-d", dir]);
    const file = path.join(dir, "extension/package.json");
    const m = JSON.parse(readFileSync(file, "utf8"));
    change(m);
    writeFileSync(file, JSON.stringify(m));
    // -D: no entries for folders, as vsce writes none.
    execFileSync("zip", ["-qrD", `${dir}.vsix`, "."], { cwd: dir });
    return `${dir}.vsix`;
  };
  const other = run([altered("other", (m) => (m.publisher = "someone"))], both);
  assert.equal(other.status, 1);
  assert.match(other.stderr, /the publisher is someone, not hex-dot-sh/);
  const next = run([altered("next", (m) => (m.version = "9.9.9"))], both);
  assert.equal(next.status, 1);
  assert.match(next.stderr, /no section "## 9\.9\.9"/);
  assert.deepEqual([...other.sent, ...next.sent], []);
});
