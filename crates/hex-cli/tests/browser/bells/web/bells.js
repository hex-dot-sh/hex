// The page's side of the package.
export default (program) => {
  let next;
  const ring = (text, times) => {
    next = new TextEncoder().encode(text);
    program.exports.bells_event(next.length, times);
  };
  globalThis.bells = { ring, exports: program.exports };
  return {
    show_text(address, length) {
      const bytes = new Uint8Array(program.memory.buffer, address, length);
      console.log(`page: ${new TextDecoder().decode(bytes)}`);
    },
    read_event(address) {
      new Uint8Array(program.memory.buffer, address, next.length).set(next);
    },
  };
};
