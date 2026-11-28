const fs = require("fs");
const mode = process.argv[2], rounds = +process.argv[3];
const text = fs.readFileSync("doc.json", "utf8");
const doc = JSON.parse(text);
let total = 0;
for (let r = 0; r < rounds; r++) {
  switch (mode) {
    case "decode": case "parse": { const p = JSON.parse(text); total += p.orders.length + p.count; break; }
    case "encode": case "print": total += Buffer.byteLength(JSON.stringify(doc)); break;
    default: total += Buffer.byteLength(JSON.stringify(JSON.parse(text)));
  }
}
console.log(total);
