// Runs a program for the browser in Node: prints what it prints, and ends
// with its status, or with 101 and the reason when it stops.
import { readFileSync, writeSync } from "node:fs";

const decoder = new TextDecoder();
let memory;
const hex = {
  write(stream, at, length) {
    const text = decoder.decode(new Uint8Array(memory.buffer, at, length));
    writeSync(stream, text);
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
