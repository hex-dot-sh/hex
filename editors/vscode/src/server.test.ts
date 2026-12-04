import * as assert from "node:assert/strict";
import * as fs from "node:fs";
import * as os from "node:os";
import * as path from "node:path";
import { test } from "node:test";
import { Env, findServer, systemEnv } from "./server";

const P = path.posix;

/** A fake machine: only the files in `files` exist, and `notHex` are other programs. */
function machine(files: string[], over: Partial<Env> = {}, notHex: string[] = []): Env {
  const set = new Set(files.map((f) => path.normalize(f)));
  return {
    configured: "",
    workspaceRoots: [],
    home: "/home/ada",
    pathVar: "/usr/bin:/opt/bin",
    platform: "linux",
    isFile: (file) => set.has(path.normalize(file)),
    isHex: async (file) => !notHex.includes(file),
    ...over,
  };
}

const REPO = "/work/hex";
const REPO_MARK = `${REPO}/crates/hex-cli/Cargo.toml`;

test("the setting wins over everything else", async () => {
  const env = machine(["/x/hex", "/home/ada/.hex/bin/hex", "/usr/bin/hex"], { configured: "/x/hex" });
  assert.deepEqual(await findServer(env), { kind: "found", command: "/x/hex", source: "setting" });
});

test("a setting that points nowhere is reported, not replaced", async () => {
  const env = machine(["/home/ada/.hex/bin/hex"], { configured: "/nope/hex" });
  assert.deepEqual(await findServer(env), { kind: "bad-setting", configured: "/nope/hex" });
});

test("a setting starting with ~ means the home folder", async () => {
  const env = machine(["/home/ada/bin/hex"], { configured: "~/bin/hex" });
  assert.deepEqual(await findServer(env), {
    kind: "found",
    command: path.join("/home/ada", "bin/hex"),
    source: "setting",
  });
});

test("a blank setting counts as unset", async () => {
  const env = machine(["/home/ada/.hex/bin/hex"], { configured: "   " });
  assert.equal((await findServer(env)).kind, "found");
});

test("the Hex repository's own build comes before the installed one", async () => {
  const env = machine([REPO_MARK, `${REPO}/target/debug/hex`, `${REPO}/target/release/hex`, "/home/ada/.hex/bin/hex"], {
    workspaceRoots: [REPO],
  });
  assert.deepEqual(await findServer(env), {
    kind: "found",
    command: path.join(REPO, "target/debug/hex"),
    source: "repo",
  });
});

test("release is used when there is no debug build", async () => {
  const env = machine([REPO_MARK, `${REPO}/target/release/hex`], { workspaceRoots: [REPO] });
  const found = await findServer(env);
  assert.equal(found.kind === "found" && found.command, path.join(REPO, "target/release/hex"));
});

test("a target folder in another project is not used", async () => {
  // Not the Hex repository: no crates/hex-cli, so its target/debug/hex is
  // somebody else's program.
  const env = machine(["/work/app/target/debug/hex", "/home/ada/.hex/bin/hex"], { workspaceRoots: ["/work/app"] });
  const found = await findServer(env);
  assert.equal(found.kind === "found" && found.source, "home");
});

test("~/.hex/bin/hex comes before PATH", async () => {
  const env = machine(["/home/ada/.hex/bin/hex", "/usr/bin/hex"]);
  const found = await findServer(env);
  assert.equal(found.kind === "found" && found.source, "home");
});

test("hex on PATH is found, first entry first", async () => {
  const env = machine(["/opt/bin/hex", "/usr/bin/hex"]);
  assert.deepEqual(await findServer(env), {
    kind: "found",
    command: path.join("/usr/bin", "hex"),
    source: "path",
  });
});

test("another program called hex on PATH is skipped", async () => {
  const env = machine(["/usr/bin/hex", "/opt/bin/hex"], {}, [path.join("/usr/bin", "hex")]);
  const found = await findServer(env);
  assert.equal(found.kind === "found" && found.command, path.join("/opt/bin", "hex"));
});

test("only another hex on PATH is the same as none", async () => {
  const env = machine(["/usr/bin/hex"], {}, [path.join("/usr/bin", "hex")]);
  assert.deepEqual(await findServer(env), { kind: "missing" });
});

test("nothing anywhere, and an unset PATH, is missing", async () => {
  assert.deepEqual(await findServer(machine([])), { kind: "missing" });
  assert.deepEqual(await findServer(machine([], { pathVar: undefined })), { kind: "missing" });
  assert.deepEqual(await findServer(machine([], { pathVar: "::" })), { kind: "missing" });
});

test("on Windows the program is hex.exe and PATH splits on ;", async () => {
  const env = machine([P.join("C:/hex", "hex.exe")], { platform: "win32", pathVar: "C:/other;C:/hex" });
  const found = await findServer(env);
  assert.equal(found.kind === "found" && found.source, "path");
  assert.ok(found.kind === "found" && found.command.endsWith("hex.exe"));
});

test("the real isHex tells the compiler from another program", { skip: process.platform === "win32" }, async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "hex-ext-"));
  try {
    const script = (name: string, body: string): string => {
      const file = path.join(dir, name);
      fs.writeFileSync(file, `#!/bin/sh\n${body}\n`, { mode: 0o755 });
      return file;
    };
    const env = systemEnv("", []);
    const compiler = script("hex", 'echo "hex lsp - language server for editors"');
    const other = script("hex-other", 'echo "mix hex.info: not the compiler" >&2; exit 1');
    const silent = script("hex-silent", "exit 0");
    assert.equal(await env.isHex(compiler), true);
    assert.equal(await env.isHex(other), false);
    assert.equal(await env.isHex(silent), false);
    assert.equal(await env.isHex(path.join(dir, "missing")), false);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});
