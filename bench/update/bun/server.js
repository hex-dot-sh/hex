// One request reads a JSON record, updates it, and sends it back, as
// bench/update/hex (T194). The parsed object is changed in place.
// Every answer has a Content-Length, which bench/load needs.
const port = parseInt(process.argv[2] ?? "8080", 10);

Bun.serve({
  port,
  async fetch(req) {
    const path = new URL(req.url).pathname;
    if (req.method !== "POST" || path !== "/update") {
      return new Response("", { status: 404, headers: { "Content-Length": "0" } });
    }
    const item = JSON.parse(await req.text());
    item.count += 1;
    item.name += "!";
    const body = JSON.stringify(item);
    return new Response(body, {
      headers: {
        "Content-Type": "application/json",
        "Content-Length": String(Buffer.byteLength(body)),
      },
    });
  },
});
