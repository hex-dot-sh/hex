// Written by `hex build --target wasm32-browser`; the next build writes it
// again. `start` runs the program in the file beside this one.

// The JavaScript that packages bring, by the name of the package; the files
// of one beside its first are `<package>.<file>`, after that.
const packages = {};

const file = new URL("./@PROGRAM@", import.meta.url);

/**
 * Loads the program and runs its `main`, which stays in the page. Fails
 * when the program cannot be loaded, when `main` gives an `Error`, and when
 * it panics; what the program says of it is in the console.
 *
 * `files` is for its packages: the bytes of each file by its name, or a
 * promise of them, which the program is loaded beside. `loaded` is called
 * with the number of bytes of the program that came, as they come.
 */
export async function start({ files = {}, loaded } = {}) {
  const [given, module] = await Promise.all([files, load(loaded)]);
  const out = lines((text) => console.log(text));
  const err = lines((text) => console.error(text));
  let memory;
  const exports = {};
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
    now: () => Date.now(),
    monotonic: () => performance.now(),
    random(address, length) {
      // The browser gives at most this much at once.
      for (let at = 0; at < length; at += 65536) {
        const size = Math.min(65536, length - at);
        // A view of its own: the memory may not be filled in place.
        const bytes = crypto.getRandomValues(new Uint8Array(size));
        new Uint8Array(memory.buffer, address + at, size).set(bytes);
      }
    },
    local_offset: (ms) => offset(ms, localOffset),
    zone_name(address, length, out, room) {
      let name;
      try {
        name = zone(text(address, length)).resolvedOptions().timeZone;
      } catch {
        return -1;
      }
      const bytes = new TextEncoder().encode(name);
      if (bytes.length > room) return -1;
      new Uint8Array(memory.buffer, out, bytes.length).set(bytes);
      return bytes.length;
    },
    zone_offset: (address, length, ms) =>
      offset(ms, (date) => zoneOffset(zone(text(address, length)), date)),
  };
  const forms = [
    (x) => String(x),
    (x, places) => x.toFixed(places),
    (x, places) => x.toPrecision(places),
    (x, places) => x.toExponential(places < 0 ? undefined : places),
  ];
  let changed;
  Object.assign(hex, {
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
  });
  const text = (address, length) =>
    new TextDecoder().decode(new Uint8Array(memory.buffer, address, length));
  const program = {
    files: given,
    get memory() {
      return memory;
    },
    get exports() {
      return exports;
    },
  };
  const imports = { hex };
  for (const name in packages) {
    const first = imports[name.split(".")[0]];
    imports[name] = packages[name](program, first);
  }
  const instance = await WebAssembly.instantiate(module, imports);
  memory = instance.exports.memory;

  // Once the program has ended, nothing in its memory can be relied on, so
  // it is not called again: an event does nothing then.
  let ended = null;
  let calls = 0;
  const flush = () => {
    out.flush();
    err.flush();
  };
  const enter = (call) => (...args) => {
    if (ended !== null) return undefined;
    calls += 1;
    try {
      return call(...args);
    } catch (error) {
      if (ended === null) {
        flush();
        const reason = trap(error);
        if (reason !== null) console.error(reason);
        ended = new Error("the program panicked", { cause: error });
      }
      throw ended;
    } finally {
      calls -= 1;
      if (calls === 0) flush();
    }
  };
  for (const [name, value] of Object.entries(instance.exports)) {
    if (typeof value === "function" && !name.startsWith("hex_")) {
      exports[name] = enter(value);
    }
  }
  if (enter(instance.exports.hex_start)(0) !== 0) {
    ended = new Error("the program ended with an error");
    throw ended;
  }
}

/** The program, compiled. */
async function load(loaded) {
  const response = await fetch(file);
  if (!response.ok) {
    throw new Error(`cannot load ${file}: status ${response.status}`);
  }
  // Compiling while loading needs a server that names the type.
  const type = response.headers.get("content-type") ?? "";
  if (loaded !== undefined) count(response.clone(), loaded).catch(() => {});
  if (type.startsWith("application/wasm")) {
    return WebAssembly.compileStreaming(response);
  }
  return WebAssembly.compile(await response.arrayBuffer());
}

/** Tells `loaded` how many bytes came, each time that some do. */
async function count(response, loaded) {
  const parts = response.body.getReader();
  for (;;) {
    const { done, value } = await parts.read();
    if (done) return;
    loaded(value.length);
  }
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

/** `find` of the date at `ms`, and 0 for a time that no `Date` can be. */
function offset(ms, find) {
  const date = new Date(ms);
  return Number.isNaN(date.getTime()) ? 0 : find(date);
}

const minute = 60000;
const localOffset = (date) => Math.round(-date.getTimezoneOffset() * minute);

const zones = new Map();

/** What writes dates in the time zone `name`; throws when there is none. */
function zone(name) {
  let found = zones.get(name);
  if (found === undefined) {
    found = new Intl.DateTimeFormat("en-US", {
      timeZone: name,
      calendar: "gregory",
      numberingSystem: "latn",
      hourCycle: "h23",
      era: "short",
      year: "numeric",
      month: "numeric",
      day: "numeric",
      hour: "numeric",
      minute: "numeric",
      second: "numeric",
    });
    zones.set(name, found);
  }
  return found;
}

/** The offset of a zone from UTC at `date`: what its clocks show, less UTC. */
function zoneOffset(zone, date) {
  const shown = {};
  for (const { type, value } of zone.formatToParts(date)) shown[type] = value;
  const year = shown.era.startsWith("B") ? 1 - shown.year : Number(shown.year);
  const clocks = new Date(0);
  clocks.setUTCFullYear(year, shown.month - 1, shown.day);
  clocks.setUTCHours(shown.hour, shown.minute, shown.second);
  return clocks.getTime() - Math.floor(date.getTime() / 1000) * 1000;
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
