// TechEmpower-style single and multiple database queries in JavaScript, as
// bench/db/hex and bench/db/go: Bun.serve with Bun.sql under Bun, node:http
// with pg (node-postgres) under Node. The count of the multiple test is in
// the path, /queries/20, as in the others. POOL connections in all (32);
// CLUSTER=n forks n Node workers that share them (Node only: under Bun on
// macOS the workers do not share the connections).
const port = parseInt(process.argv[2] ?? "8080", 10);
const workers = parseInt(process.env.CLUSTER ?? "0", 10);
const pool = parseInt(process.env.POOL ?? "32", 10);
const url = process.env.DATABASE_URL;
const cluster = require("node:cluster");
const query = "SELECT id, randomnumber FROM world WHERE id = $1";

const count = (text) => {
  const n = parseInt(text, 10);
  return Number.isNaN(n) || n < 1 ? 1 : n > 500 ? 500 : n;
};
const randomId = () => 1 + Math.floor(Math.random() * 10000);

if (workers > 0 && cluster.isPrimary) {
  for (let i = 0; i < workers; i++) cluster.fork();
} else if (typeof Bun !== "undefined") {
  const sql = new Bun.SQL(url, { max: pool });
  const one = async () => {
    const [row] = await sql.unsafe(query, [randomId()]);
    return { id: row.id, randomNumber: row.randomnumber };
  };
  const json = (body) =>
    new Response(JSON.stringify(body), { headers: { "Content-Type": "application/json" } });
  Bun.serve({
    port,
    async fetch(req) {
      const path = new URL(req.url).pathname;
      if (path === "/db") return json(await one());
      if (path.startsWith("/queries/")) {
        const rows = [];
        for (let i = count(path.slice(9)); i > 0; i--) rows.push(await one());
        return json(rows);
      }
      return new Response("not found", { status: 404 });
    },
  });
} else {
  const { Pool } = require("pg");
  const share = workers > 0 ? Math.max(1, Math.floor(pool / workers)) : pool;
  const db = new Pool({ connectionString: url, max: share });
  const one = async () => {
    const { rows } = await db.query({ name: "world", text: query, values: [randomId()] });
    return { id: rows[0].id, randomNumber: rows[0].randomnumber };
  };
  const send = (res, body) => {
    const text = JSON.stringify(body);
    res.writeHead(200, {
      "Content-Type": "application/json",
      "Content-Length": Buffer.byteLength(text),
    });
    res.end(text);
  };
  require("node:http")
    .createServer(async (req, res) => {
      try {
        if (req.url === "/db") return send(res, await one());
        if (req.url.startsWith("/queries/")) {
          const rows = [];
          for (let i = count(req.url.slice(9)); i > 0; i--) rows.push(await one());
          return send(res, rows);
        }
        res.writeHead(404).end();
      } catch (e) {
        res.writeHead(500).end(String(e));
      }
    })
    .listen(port);
}
