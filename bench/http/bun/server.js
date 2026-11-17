// TechEmpower-style plaintext and JSON in Bun, as bench/http/hex.
// The JSON is encoded on every request. Every answer has a Content-Length,
// which bench/load needs.
const port = parseInt(process.argv[2] ?? "8080", 10);
const hello = "Hello, World!";

Bun.serve({
  port,
  fetch(req) {
    const path = new URL(req.url).pathname;
    if (path === "/plaintext") {
      return new Response(hello, {
        headers: {
          "Content-Type": "text/plain; charset=utf-8",
          "Content-Length": String(Buffer.byteLength(hello)),
        },
      });
    }
    if (path === "/json") {
      const body = JSON.stringify({ message: hello });
      return new Response(body, {
        headers: {
          "Content-Type": "application/json",
          "Content-Length": String(Buffer.byteLength(body)),
        },
      });
    }
    return new Response("not found", { status: 404, headers: { "Content-Length": "9" } });
  },
});
