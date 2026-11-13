// TechEmpower-style plaintext and JSON in JavaScript, as bench/hex and
// bench/go: Bun.serve under Bun, node:http under Node. The JSON is encoded
// on every request. Every answer has a Content-Length, which bench/load
// needs (Node would otherwise answer chunked). CLUSTER=n forks n workers
// with node:cluster (Node only: under Bun on macOS the workers do not share
// the connections).
const port = parseInt(process.argv[2] ?? "8080", 10);
const workers = parseInt(process.env.CLUSTER ?? "0", 10);
const cluster = require("node:cluster");
const hello = "Hello, World!";

if (workers > 0 && cluster.isPrimary) {
  for (let i = 0; i < workers; i++) cluster.fork();
} else if (typeof Bun !== "undefined") {
  Bun.serve({
    port,
    fetch(req) {
      const path = new URL(req.url).pathname;
      if (path === "/plaintext") {
        return new Response(hello, { headers: { "Content-Type": "text/plain; charset=utf-8" } });
      }
      if (path === "/json") {
        return new Response(JSON.stringify({ message: hello }), {
          headers: { "Content-Type": "application/json" },
        });
      }
      return new Response("not found", { status: 404 });
    },
  });
} else {
  require("node:http")
    .createServer((req, res) => {
      if (req.url === "/plaintext") {
        res.writeHead(200, { "Content-Type": "text/plain; charset=utf-8", "Content-Length": hello.length });
        res.end(hello);
      } else if (req.url === "/json") {
        const body = JSON.stringify({ message: hello });
        res.writeHead(200, { "Content-Type": "application/json", "Content-Length": Buffer.byteLength(body) });
        res.end(body);
      } else {
        res.writeHead(404, { "Content-Length": 0 });
        res.end();
      }
    })
    .listen(port);
}
