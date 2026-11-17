// Direct query benchmark for bench/db/run.sh. No HTTP. Each worker keeps
// its own connection. Postgres: node-postgres under Node, Bun.sql under
// Bun. SQLite: node:sqlite under Node, bun:sqlite under Bun. Workers are
// threads, because both SQLite APIs are synchronous.
const { isMainThread, Worker, workerData, parentPort } = require("node:worker_threads");

const next = (state) => (state * 48271) % 2147483647;

const open = async (engine) => {
  if (engine === "postgres") {
    const url = process.env.DATABASE_URL;
    const sql = "SELECT id, randomnumber FROM world WHERE id = $1";
    if (typeof Bun !== "undefined") {
      const db = new Bun.SQL(url, { max: 1 });
      return async (id) => {
        const [row] = await db.unsafe(sql, [id]);
        if (!row) throw new Error(`no world ${id}`);
      };
    }
    const client = new (require("pg").Client)({ connectionString: url });
    await client.connect();
    return async (id) => {
      const { rows } = await client.query(sql, [id]);
      if (!rows[0]) throw new Error(`no world ${id}`);
    };
  }
  const path = process.env.SQLITE_PATH;
  const sql = "SELECT id, randomnumber FROM world WHERE id = ?";
  if (typeof Bun !== "undefined") {
    const db = new (require("bun:sqlite").Database)(path);
    db.exec("PRAGMA busy_timeout = 5000");
    const stmt = db.prepare(sql);
    return (id) => {
      if (!stmt.get(id)) throw new Error(`no world ${id}`);
    };
  }
  const db = new (require("node:sqlite").DatabaseSync)(path);
  db.exec("PRAGMA busy_timeout = 5000");
  const stmt = db.prepare(sql);
  return (id) => {
    if (!stmt.get(id)) throw new Error(`no world ${id}`);
  };
};

const loop = async (query, per, seconds, seed) => {
  let state = seed;
  for (let i = 0; i < 20; i++) {
    for (let j = 0; j < per; j++) {
      state = next(state);
      await query(1 + (state % 10000));
    }
  }
  let n = 0;
  const deadline = Date.now() + seconds * 1000;
  while (Date.now() < deadline) {
    for (let j = 0; j < per; j++) {
      state = next(state);
      await query(1 + (state % 10000));
    }
    n += per;
  }
  return n;
};

const run = async ({ engine, per, seconds, seed }) => {
  const query = await open(engine);
  return loop(query, per, seconds, seed);
};

if (!isMainThread) {
  run(workerData).then(
    (n) => parentPort.postMessage(n),
    (err) => {
      console.error(err);
      process.exit(1);
    },
  );
} else {
  const [engine, test, secondsText, workersText] = process.argv.slice(2);
  const seconds = parseInt(secondsText, 10);
  const workers = parseInt(workersText, 10);
  if (!engine || !test || !(seconds > 0) || !(workers > 0)) {
    console.error("usage: server.js <postgres|sqlite> <single|queries20> <seconds> <workers>");
    process.exit(2);
  }
  const per = test === "queries20" ? 20 : 1;
  let left = workers;
  let total = 0;
  for (let w = 1; w <= workers; w++) {
    const worker = new Worker(__filename, {
      workerData: { engine, per, seconds, seed: w * 997 + 1 },
      env: process.env,
    });
    worker.on("message", (n) => {
      total += n;
      left -= 1;
      if (left === 0) {
        console.log(total);
        process.exit(0);
      }
    });
    worker.on("error", (err) => {
      console.error(err);
      process.exit(1);
    });
    worker.on("exit", (code) => {
      if (code !== 0) process.exit(code);
    });
  }
}
