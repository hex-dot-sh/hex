// WebSockets in Node (bench/ws): node:http with `ws`, Node's usual
// WebSocket library, without permessage-deflate. `/echo` sends each message
// back; `/room` sends each message to every connection.
const http = require("node:http");
const { WebSocketServer } = require("ws");

const port = Number(process.argv[2] || 8080);
const echo = new WebSocketServer({ noServer: true, perMessageDeflate: false });
const room = new WebSocketServer({ noServer: true, perMessageDeflate: false });

echo.on("connection", (ws) => {
  ws.on("message", (data, isBinary) => ws.send(data, { binary: isBinary }));
});
room.on("connection", (ws) => {
  ws.on("message", (data, isBinary) => {
    for (const member of room.clients) member.send(data, { binary: isBinary });
  });
});

const server = http.createServer((_, res) => res.writeHead(404).end());
server.on("upgrade", (req, socket, head) => {
  const wss = req.url === "/echo" ? echo : req.url === "/room" ? room : null;
  if (!wss) return socket.destroy();
  wss.handleUpgrade(req, socket, head, (ws) => wss.emit("connection", ws, req));
});
server.listen(port);
