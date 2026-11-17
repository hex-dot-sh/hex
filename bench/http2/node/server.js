// HTTP/2 over TLS 1.3 in Node, as bench/http2/hex. ALPN offers h2 then
// http/1.1. allowHTTP1 stays off, so a connection that is not h2 is not
// served. The JSON is encoded on every request.
const fs = require("node:fs");
const http2 = require("node:http2");

const port = parseInt(process.argv[2] ?? "8443", 10);
const cert = process.argv[3] ?? "cert.pem";
const key = process.argv[4] ?? "key.pem";
const hello = "Hello, World!";

const server = http2.createSecureServer({
  key: fs.readFileSync(key),
  cert: fs.readFileSync(cert),
  minVersion: "TLSv1.3",
  ALPNProtocols: ["h2", "http/1.1"],
});
server.on("stream", (stream, headers) => {
  const path = headers[":path"];
  if (path === "/plaintext") {
    stream.respond({
      ":status": 200,
      "content-type": "text/plain; charset=utf-8",
      "content-length": Buffer.byteLength(hello),
    });
    stream.end(hello);
  } else if (path === "/json") {
    const body = JSON.stringify({ message: hello });
    stream.respond({
      ":status": 200,
      "content-type": "application/json",
      "content-length": Buffer.byteLength(body),
    });
    stream.end(body);
  } else {
    stream.respond({ ":status": 404, "content-length": 0 });
    stream.end();
  }
});
server.listen(port);
