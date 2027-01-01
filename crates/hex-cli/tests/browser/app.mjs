// Opens the page of an app that `hex build` made for a web server, in Node:
// runs the script of `index.html` in the folder of the first argument, with
// as much of a browser as it needs. Prints what the program says, then what
// the page shows at the end. The second argument is the scheme of the
// address, and the third code to run once the program has started.
import { readFile, writeFile } from "node:fs/promises";
import { join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const [folder, protocol = "https:", events] = process.argv.slice(2);
const types = { wasm: "application/wasm" };
globalThis.fetch = async (url) => {
  const path = url instanceof URL ? fileURLToPath(url) : join(folder, decodeURIComponent(url));
  const type = types[path.split(".").pop()] ?? "application/octet-stream";
  const body = await readFile(path).catch(() => null);
  return new Response(body, {
    status: body === null ? 404 : 200,
    headers: { "content-type": type },
  });
};
globalThis.location = { protocol };

const shown = { bar: true, text: "", width: "0%", loading: true };
const bar = {
  firstChild: { style: { set width(width) { shown.width = width; } } },
  remove: () => (shown.bar = false),
};
const loading = {
  remove: () => (shown.loading = false),
  querySelector: () => ({ set textContent(text) { shown.text = text; } }),
};
globalThis.document = {
  getElementById: (id) => ({ bar, loading })[id],
  addEventListener: (name) => console.log(`listens to ${name}`),
};
// What the page writes there is for whoever made it.
console.error = () => {};

const html = await readFile(join(folder, "index.html"), "utf8");
const [, script] = html.match(/<script type="module">(.*)<\/script>/s);
const file = resolve(folder, "opened.mjs");
await writeFile(file, script);
await import(pathToFileURL(file));
if (events) new Function(events)();
if (!shown.loading) console.log(`started at ${shown.width}`);
else console.log(`${shown.bar ? "the bar" : "the text"}: ${shown.text}`);
