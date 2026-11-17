// TechEmpower-style plaintext and JSON in Node, as bench/http/hex.
// The JSON is encoded on every request. Every answer has a Content-Length,
// which bench/load needs. CLUSTER=n forks n workers with node:cluster.
const http = require("node:http");
const cluster = require("node:cluster");

const port = parseInt(process.argv[2] ?? "8080", 10);
const workers = parseInt(process.env.CLUSTER ?? "0", 10);
const hello = "Hello, World!";

if (workers > 0 && cluster.isPrimary) {
  for (let i = 0; i < workers; i++) cluster.fork();
} else {
  http
    .createServer((req, res) => {
      if (req.url === "/plaintext") {
        res.writeHead(200, {
          "Content-Type": "text/plain; charset=utf-8",
          "Content-Length": Buffer.byteLength(hello),
        });
        res.end(hello);
      } else if (req.url === "/json") {
        const body = JSON.stringify({ message: hello });
        res.writeHead(200, {
          "Content-Type": "application/json",
          "Content-Length": Buffer.byteLength(body),
        });
        res.end(body);
      } else {
        res.writeHead(404, { "Content-Length": 0 });
        res.end();
      }
    })
    .listen(port);
}
