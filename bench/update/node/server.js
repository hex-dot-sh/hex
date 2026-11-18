// One request reads a JSON record, updates it, and sends it back, as
// bench/update/hex (T194). The parsed object is changed in place.
// Every answer has a Content-Length, which bench/load needs.
const http = require("node:http");

const port = parseInt(process.argv[2] ?? "8080", 10);

function update(raw) {
  const item = JSON.parse(raw);
  item.count += 1;
  item.name += "!";
  return JSON.stringify(item);
}

http
  .createServer((req, res) => {
    if (req.method !== "POST" || req.url !== "/update") {
      res.writeHead(404, { "Content-Length": "0" });
      res.end();
      return;
    }
    const chunks = [];
    req.on("data", (chunk) => chunks.push(chunk));
    req.on("end", () => {
      let body;
      try {
        body = update(Buffer.concat(chunks).toString("utf8"));
      } catch {
        res.writeHead(400, { "Content-Length": "0" });
        res.end();
        return;
      }
      res.writeHead(200, {
        "Content-Type": "application/json",
        "Content-Length": Buffer.byteLength(body),
      });
      res.end(body);
    });
  })
  .listen(port);
