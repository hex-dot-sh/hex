// Starts a program for the browser in Node, as a page does: imports the
// module beside it and calls `start`. Node reads no file with `fetch`, so
// that is answered here, with the type in the second argument. The console
// goes to stdout and stderr, each message with its line break, and what
// `start` fails with to stderr.
import { readFile } from "node:fs/promises";
import { pathToFileURL } from "node:url";

const [module, type] = process.argv.slice(2);
globalThis.fetch = async (url) => {
  try {
    return new Response(await readFile(url), {
      headers: { "content-type": type },
    });
  } catch {
    return new Response("", { status: 404 });
  }
};
const { start } = await import(pathToFileURL(module));
try {
  await start();
} catch (error) {
  console.error(`start: ${error.message}`);
  process.exitCode = 1;
}
