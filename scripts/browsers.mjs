#!/usr/bin/env node
// Runs `examples/browser` in real browsers, one after the other, with the
// checks that the tests run in Node (`tests/browser/rows_check.mjs`):
//
//   scripts/browsers.mjs [chrome] [firefox] [webkit]    # all, by default
//
// Build the example first, beside its `index.html`, with
// `hex build --release --target wasm32-browser`. Chrome and Firefox are
// looked for where macOS and Linux install them, or at $CHROME and $FIREFOX.
// WebKit is the one of macOS, in a window of `swift`. Each gets a profile of
// its own, removed at the end.
import { spawn } from "node:child_process";
import { existsSync } from "node:fs";
import { mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("..", import.meta.url));
const example = process.env.HEX_EXAMPLE ?? join(root, "examples/browser");
const checks = join(root, "crates/hex-cli/tests/browser/rows_check.mjs");
const seconds = 60;

const webkit = `
import AppKit
import WebKit
let app = NSApplication.shared
app.setActivationPolicy(.accessory)
let settings = WKWebViewConfiguration()
settings.websiteDataStore = .nonPersistent()
let view = WKWebView(frame: NSRect(x: 0, y: 0, width: 800, height: 600), configuration: settings)
view.load(URLRequest(url: URL(string: CommandLine.arguments[1])!))
app.run()
`;

const found = (...paths) => paths.find((path) => path && existsSync(path));
const browsers = {
  chrome: (page, profile) => [
    found(
      process.env.CHROME,
      "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
      "/usr/bin/google-chrome",
      "/usr/bin/chromium",
    ),
    ["--headless=new", "--no-first-run", `--user-data-dir=${profile}`, page],
  ],
  firefox: (page, profile) => [
    found(
      process.env.FIREFOX,
      "/Applications/Firefox.app/Contents/MacOS/firefox",
      "/usr/bin/firefox",
      "/usr/bin/firefox-esr",
    ),
    ["--headless", "--no-remote", "--profile", profile, page],
  ],
  webkit: async (page, profile) => {
    const source = join(profile, "page.swift");
    await writeFile(source, webkit);
    return [
      process.platform === "darwin" ? found("/usr/bin/swift") : undefined,
      [source, page],
    ];
  },
};

const script = `<script type="module">
  import { check } from "/rows_check.mjs";
  addEventListener("unhandledrejection", (event) => tell({ error: String(event.reason) }));
  const tell = (result) => fetch("/result", {
    method: "POST",
    body: JSON.stringify({ ...result, agent: navigator.userAgent }),
  });
  try { tell(await check(document)); } catch (error) { tell({ error: String(error) }); }
</script></body>`;

const files = {
  "/rows.js": ["text/javascript", join(example, "rows.js")],
  "/rows.rows.js": ["text/javascript", join(example, "rows.rows.js")],
  "/rows.wasm": ["application/wasm", join(example, "rows.wasm")],
  "/rows_check.mjs": ["text/javascript", checks],
};

let answer;
const server = createServer(async (request, response) => {
  if (request.url === "/result") {
    let body = "";
    for await (const part of request) body += part;
    response.end();
    answer(JSON.parse(body));
  } else if (request.url === "/") {
    const page = await readFile(join(example, "index.html"), "utf8");
    response.setHeader("content-type", "text/html");
    response.end(page.replace("</body>", script));
  } else if (files[request.url]) {
    const [type, path] = files[request.url];
    response.setHeader("content-type", type);
    response.end(await readFile(path));
  } else {
    response.statusCode = 404;
    response.end();
  }
});
await new Promise((ready) => server.listen(0, "127.0.0.1", ready));
const page = `http://127.0.0.1:${server.address().port}/`;

const names = process.argv.slice(2);
for (const name of names.length > 0 ? names : Object.keys(browsers)) {
  const profile = await mkdtemp(join(tmpdir(), "hex-browser-"));
  const result = new Promise((resolve) => {
    answer = resolve;
    setTimeout(resolve, seconds * 1000, {
      error: `no result in ${seconds} seconds`,
    }).unref();
  });
  const [program, args] = await browsers[name](page, profile);
  let said = { error: "not found on this machine" };
  if (program) {
    const running = spawn(program, args, { stdio: "ignore" });
    const ended = new Promise((resolve) => running.on("close", resolve));
    said = await result;
    running.kill();
    await ended;
  }
  await rm(profile, { recursive: true, force: true, maxRetries: 5 });
  console.log(`${name}: ${said.error ? "FAILED" : "ok"} ${JSON.stringify(said)}`);
  if (said.error) process.exitCode = 1;
}
server.close();
server.closeAllConnections();
