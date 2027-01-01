// Runs a program for the browser in Node: prints what it prints, and ends
// with its status, or with 101 and the reason when it stops.
import { readFileSync, writeSync } from "node:fs";

const decoder = new TextDecoder();
let memory;
const text = (at, length) =>
  decoder.decode(new Uint8Array(memory.buffer, at, length));
// Numbers and capitals, as `crates/hex-cli/src/browser.js` has them.
const forms = [
  (x) => String(x),
  (x, places) => x.toFixed(places),
  (x, places) => x.toPrecision(places),
  (x, places) => x.toExponential(places < 0 ? undefined : places),
];
let changed;
const hex = {
  digits(x, form, places, out) {
    const bytes = new TextEncoder().encode(forms[form](x, places));
    new Uint8Array(memory.buffer, out, bytes.length).set(bytes);
    return bytes.length;
  },
  number: (address, length) => Number(text(address, length)),
  change_case(address, length, capital) {
    const whole = text(address, length);
    changed = new TextEncoder().encode(
      capital ? whole.toUpperCase() : whole.toLowerCase(),
    );
    return changed.length;
  },
  take(out) {
    new Uint8Array(memory.buffer, out, changed.length).set(changed);
  },
  write(stream, at, length) {
    writeSync(stream, text(at, length));
  },
};
const { instance } = await WebAssembly.instantiate(
  readFileSync(process.argv[2]),
  { hex },
);
memory = instance.exports.memory;
try {
  const status = instance.exports.hex_start(true);
  const left = instance.exports.hex_finish();
  if (left !== 0) writeSync(2, `${left} objects left\n`);
  process.exitCode = status;
} catch (error) {
  writeSync(2, `stopped: ${error.message}\n`);
  process.exitCode = 101;
}
