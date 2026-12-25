// Written by `hex build --target wasm32-browser`; the next build writes it
// again. `start` runs the program in the file beside this one.

const program = new URL("./@PROGRAM@", import.meta.url);

/**
 * Loads the program and runs its `main`, which stays in the page. Fails
 * when the program cannot be loaded, when `main` gives an `Error`, and when
 * it panics; what the program says of it is in the console.
 */
export async function start() {
  const out = lines((text) => console.log(text));
  const err = lines((text) => console.error(text));
  let memory;
  const hex = {
    write(stream, address, length) {
      const bytes = new Uint8Array(memory.buffer, address, length);
      if (stream === 1) {
        out.write(bytes);
      } else {
        out.flush();
        err.write(bytes);
      }
    },
  };
  const { instance } = await load({ hex });
  memory = instance.exports.memory;
  let status;
  try {
    status = instance.exports.hex_start(0);
  } catch (error) {
    out.flush();
    err.flush();
    const reason = trap(error);
    if (reason !== null) console.error(reason);
    throw new Error("the program panicked", { cause: error });
  }
  out.flush();
  err.flush();
  if (status !== 0) throw new Error("the program ended with an error");
}

async function load(imports) {
  const response = await fetch(program);
  if (!response.ok) {
    throw new Error(`cannot load ${program}: status ${response.status}`);
  }
  // Compiling while loading needs a server that names the type.
  const type = response.headers.get("content-type") ?? "";
  if (type.startsWith("application/wasm")) {
    return WebAssembly.instantiateStreaming(response, imports);
  }
  return WebAssembly.instantiate(await response.arrayBuffer(), imports);
}

/**
 * Prints text as it comes, but only whole lines: the console breaks the
 * line after each message, and a character may come in two parts.
 */
function lines(print) {
  const decoder = new TextDecoder("utf-8", { ignoreBOM: true });
  let rest = "";
  return {
    write(bytes) {
      rest += decoder.decode(bytes, { stream: true });
      const end = rest.lastIndexOf("\n");
      if (end < 0) return;
      print(rest.slice(0, end));
      rest = rest.slice(end + 1);
    },
    flush() {
      if (rest !== "") print(rest);
      rest = "";
    },
  };
}

/** What to say of the `error` that stopped the program, if it did not. */
function trap(error) {
  const text = String(error?.message);
  // Where a panic ends, after its message.
  if (/unreachable/i.test(text)) return null;
  // The browser's stack is full, or the program's own.
  if (/call stack|recursion|out of bounds/i.test(text)) {
    return "panic: stack overflow";
  }
  return error;
}
