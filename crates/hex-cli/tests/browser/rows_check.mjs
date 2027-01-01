// What `examples/browser` must do in a page: in Node with the elements of
// `rows.mjs`, and in browsers with `scripts/browsers.sh`. Returns what was
// measured, and throws at the first thing that is wrong.
const same = (what, found, expected) => {
  if (found !== expected) {
    throw new Error(`${what}: ${found}, not ${expected}`);
  }
};

export async function check(document) {
  const one = (selector) => document.querySelector(selector);
  const text = (selector) => one(selector).textContent;
  const press = (target) => one(`[data-on="${target}"]`).click();

  while (!one("main")) await new Promise((next) => setTimeout(next, 5));
  same("rows", document.querySelectorAll("li").length, 1000);
  same("count", text("h1"), "Count: 0");

  // An event is answered before `click` returns.
  const times = [];
  for (let i = 1; i <= 300; i += 1) {
    const before = performance.now();
    press("more");
    times.push(performance.now() - before);
    same("count", text("h1"), `Count: ${i}`);
  }

  const input = one("#name");
  input.focus();
  for (const name of ["Ayu", "Ayu <b>&amp; 你好", ""]) {
    input.value = name;
    input.dispatchEvent(new Event("input", { bubbles: true }));
    same("name", text("p"), `Hello, ${name}!`);
  }
  same("the input is kept", one("#name"), input);
  same("the focus is kept", document.activeElement, input);

  const row = one('[data-on="toggle:899"]').parentNode;
  press("toggle:899");
  same("done", document.querySelectorAll(".done").length, 1);
  same("done", text(".done"), "✓Row 899");
  same("only this row is new", row.parentNode, null);
  press("toggle:899");
  same("done", document.querySelectorAll(".done").length, 0);
  same("rows", document.querySelectorAll("li").length, 1000);

  times.sort((a, b) => a - b);
  return { click_ms: times[times.length >> 1], slowest_ms: times.at(-1) };
}
