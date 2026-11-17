// JSON parse and print in JavaScript, as bench/json/hex/parse_print.hex: the
// file is read once, then parsed and printed compactly the given number of
// times; prints the total length in bytes. JavaScript prints a float with
// no fraction as an integer (2.00 as 2, where Hex and Rust print 2.0), so
// the total is 100 bytes shorter for 5000 records.
const fs = require("node:fs");
const path = process.argv[2] ?? "data.json";
const rounds = parseInt(process.argv[3] ?? "20", 10);
const text = fs.readFileSync(path, "utf8");
let printed = 0;
for (let i = 0; i < rounds; i++) {
  printed += Buffer.byteLength(JSON.stringify(JSON.parse(text)));
}
console.log(printed);
