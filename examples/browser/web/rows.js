// The page's side of the program: makes the changes that it sends to
// `#root`, and tells it what happens to an element with `data-on`.
export default (program) => {
  const root = document.getElementById("root");
  let event;

  const text = (address, length) =>
    new TextDecoder().decode(
      new Uint8Array(program.memory.buffer, address, length),
    );
  // `/0/2` is the third child of the first child of the program's element.
  const find = (path) =>
    path
      .split("/")
      .slice(1)
      .reduce((node, index) => node.childNodes[index], root.firstChild);
  const send = (target, value) => {
    const encoder = new TextEncoder();
    const name = encoder.encode(target);
    event = new Uint8Array([...name, ...encoder.encode(value)]);
    program.exports.rows_event(name.length, event.length);
  };

  root.addEventListener("click", ({ target }) => {
    if (target.localName === "button") send(target.dataset.on, "");
  });
  root.addEventListener("input", ({ target }) => {
    send(target.dataset.on, target.value);
  });

  return {
    set_text(path, pathLength, address, length) {
      find(text(path, pathLength)).data = text(address, length);
    },
    set_html(path, pathLength, address, length) {
      const made = document.createElement("template");
      made.innerHTML = text(address, length);
      if (root.firstChild) {
        find(text(path, pathLength)).replaceWith(made.content);
      } else {
        root.append(made.content);
      }
    },
    read_event(address) {
      new Uint8Array(program.memory.buffer, address, event.length).set(event);
    },
  };
};
