// WebSockets in Bun (bench/ws): Bun.serve's built-in WebSocket server,
// without permessage-deflate. `/echo` sends each message back; `/room`
// publishes each message to the topic every connection there is subscribed
// to, Bun's own way of sending to many.
const port = Number(process.argv[2] || 8080);
const server = Bun.serve({
  port,
  fetch(req, server) {
    const path = new URL(req.url).pathname;
    if (path !== "/echo" && path !== "/room") return new Response(null, { status: 404 });
    if (server.upgrade(req, { data: { room: path === "/room" } })) return;
    return new Response(null, { status: 400 });
  },
  websocket: {
    perMessageDeflate: false,
    open(ws) {
      if (ws.data.room) ws.subscribe("room");
    },
    message(ws, message) {
      if (ws.data.room) server.publish("room", message);
      else ws.send(message);
    },
  },
});
