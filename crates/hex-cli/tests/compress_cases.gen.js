// T159: what Node's `zlib` gives, for `compress_cases.hex`.
//
// `node compress_cases.gen.js` rewrites `compress_cases.node`: one line
// per case, `name format option data expected`, tab-separated, with the
// bytes in base64. `data` is what Node compressed (or damaged on purpose)
// and `expected` the SHA-256 of what Node decompresses it into, or `!`
// and the error,
// as Hex names it: `UnexpectedEnd`, `InvalidData` or `TooLarge`. `option`
// is the level or quality Node compressed with, or the
// `maxOutputLength` it decompressed with (0 for none).
//
// `node compress_cases.gen.js --check < out` reads what the Hex program
// printed (`name format base64`, compressed by Hex from the same input)
// and has Node decompress each, printing `ok name` or why not.
const fs = require("fs");
const zlib = require("zlib");
const crypto = require("crypto");

const formats = {
  gzip: [zlib.gzipSync, zlib.gunzipSync],
  deflate: [zlib.deflateSync, zlib.inflateSync],
  deflateRaw: [zlib.deflateRawSync, zlib.inflateRawSync],
  brotli: [zlib.brotliCompressSync, zlib.brotliDecompressSync],
};

// A repeatable mix of bytes that compress badly.
const noise = (n) => {
  let x = 2463534242;
  const out = Buffer.alloc(n);
  for (let i = 0; i < n; i++) {
    x ^= x << 13; x >>>= 0;
    x ^= x >>> 17;
    x ^= x << 5; x >>>= 0;
    out[i] = x & 255;
  }
  return out;
};

const inputs = {
  empty: Buffer.alloc(0),
  short: Buffer.from("hello"),
  text: Buffer.from(
    Array.from({ length: 1000 }, (_, i) => `line ${i % 97}: héllo wörld ✓\n`).join(""),
  ),
  noise: noise(4000),
  zeros: Buffer.alloc(100000),
};

const options = (format) =>
  format === "brotli" ? [0, 4, 11] : [0, 1, 6, 9];

const compress = (format, data, option) =>
  format === "brotli"
    ? formats[format][0](data, {
        params: { [zlib.constants.BROTLI_PARAM_QUALITY]: option },
      })
    : formats[format][0](data, { level: option });

const errorName = (e) => {
  if (e.code === "ERR_BUFFER_TOO_LARGE") return "TooLarge";
  if (e.code === "Z_BUF_ERROR") return "UnexpectedEnd";
  return "InvalidData";
};

const decompress = (format, data, limit) => {
  try {
    const opts = limit ? { maxOutputLength: limit } : {};
    const out = formats[format][1](data, opts);
    return crypto.createHash("sha256").update(out).digest("hex");
  } catch (e) {
    return `!${errorName(e)}`;
  }
};

if (process.argv[2] === "--check") {
  const lines = fs.readFileSync(0, "utf8").split("\n").filter((l) => l);
  for (const line of lines) {
    const [name, format, packed] = line.split("\t");
    const [input] = name.split("/");
    try {
      const back = formats[format][1](Buffer.from(packed, "base64"));
      const same = back.equals(inputs[input]);
      console.log(same ? `ok ${name}` : `different ${name}`);
    } catch (e) {
      console.log(`failed ${name}: ${e.message}`);
    }
  }
  process.exit(0);
}

const rows = [];
const row = (name, format, option, data, limit) =>
  rows.push(
    [name, format, option, data.toString("base64"), decompress(format, data, limit)].join("\t"),
  );

for (const format of Object.keys(formats)) {
  for (const [input, data] of Object.entries(inputs)) {
    for (const option of options(format)) {
      // Zeros stored as they are only make the file large.
      if (input === "zeros" && option === 0) continue;
      row(`${input}/${option}`, format, option, compress(format, data, option), 0);
    }
  }
  const one = compress(format, inputs.text, 6);
  const other = compress(format, inputs.short, 6);
  row("truncated", format, 0, one.subarray(0, one.length - 5), 0);
  row("halved", format, 0, one.subarray(0, one.length >> 1), 0);
  row("header-only", format, 0, one.subarray(0, 2), 0);
  row("two-streams", format, 0, Buffer.concat([one, other]), 0);
  row("trailing-zeros", format, 0, Buffer.concat([one, Buffer.alloc(7)]), 0);
  row("trailing-junk", format, 0, Buffer.concat([one, Buffer.from("junk")]), 0);
  row("not-compressed", format, 0, Buffer.from("plain text, never compressed"), 0);
  const damaged = Buffer.from(one);
  damaged[damaged.length >> 1] ^= 0x55;
  row("damaged", format, 0, damaged, 0);
  row("limit-over", format, 1000, one, 1000);
  row("limit-exact", format, inputs.text.length, one, inputs.text.length);
}
fs.writeFileSync(`${__dirname}/compress_cases.node`, rows.join("\n") + "\n");
console.log(`${rows.length} cases`);
