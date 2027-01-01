// Runs `examples/browser` in Node, on elements that have only what it uses.
import { readFile } from "node:fs/promises";
import { pathToFileURL } from "node:url";
import { gzipSync } from "node:zlib";

import { check } from "./rows_check.mjs";

class Page {
  childNodes = [];
  parentNode = null;
  attributes = {};
  dataset = {};
  listeners = {};
  value = "";

  constructor(localName, data) {
    this.localName = localName;
    this.data = data;
  }

  get firstChild() {
    return this.childNodes[0] ?? null;
  }

  get content() {
    return this;
  }

  get textContent() {
    return this.data ?? this.childNodes.map((node) => node.textContent).join("");
  }

  // The HTML that the program writes: no comments, and no `>` in attributes.
  set innerHTML(html) {
    const parts = /<(\/?)(\w+)([^>]*)>|([^<]+)/g;
    let at = this;
    for (const [, end, tag, attributes, text] of html.matchAll(parts)) {
      if (end) {
        at = at.parentNode;
        continue;
      }
      const node = new Page(tag, text && unescape(text));
      for (const [, name, value] of (attributes ?? "").matchAll(
        /([\w-]+)="([^"]*)"/g,
      )) {
        node.attributes[name] = value;
        if (name.startsWith("data-")) node.dataset[name.slice(5)] = value;
      }
      at.append(node);
      if (tag && tag !== "input") at = node;
    }
  }

  append(node) {
    const nodes = node.localName === "template" ? node.childNodes : [node];
    for (const child of nodes) child.parentNode = this;
    this.childNodes.push(...nodes);
  }

  replaceWith({ childNodes }) {
    const { parentNode } = this;
    for (const child of childNodes) child.parentNode = parentNode;
    const at = parentNode.childNodes.indexOf(this);
    parentNode.childNodes.splice(at, 1, ...childNodes);
    this.parentNode = null;
  }

  // One of `tag`, `#id`, `.class` and `[name="value"]`.
  matches(selector) {
    const [, kind, name, value] = /^([#.[]?)([\w-]+)(?:="(.*)"\])?$/.exec(selector);
    if (kind === "#") return this.attributes.id === name;
    if (kind === ".") return this.attributes.class === name;
    if (kind === "[") return this.attributes[name] === value;
    return this.localName === name;
  }

  querySelectorAll(selector) {
    return this.childNodes.flatMap((node) => [
      ...(node.matches(selector) ? [node] : []),
      ...node.querySelectorAll(selector),
    ]);
  }

  querySelector(selector) {
    return this.querySelectorAll(selector)[0] ?? null;
  }

  addEventListener(type, listener) {
    this.listeners[type] = listener;
  }

  dispatchEvent({ type }) {
    for (let node = this; node; node = node.parentNode) {
      node.listeners[type]?.({ target: this });
    }
  }

  click() {
    this.dispatchEvent({ type: "click" });
  }

  focus() {
    document.activeElement = this;
  }

  getElementById(id) {
    return this.querySelector(`#${id}`);
  }

  createElement(tag) {
    return new Page(tag);
  }
}

const unescape = (text) => text.replaceAll("&lt;", "<").replaceAll("&amp;", "&");

const [module] = process.argv.slice(2);
globalThis.document = new Page("html");
document.innerHTML = '<div id="root"></div>';
let size;
let memory;
globalThis.fetch = async (url) => {
  const file = await readFile(url);
  size = gzipSync(file, { level: 9 }).length;
  return new Response(file, { headers: { "content-type": "application/wasm" } });
};
const instantiate = WebAssembly.instantiateStreaming;
WebAssembly.instantiateStreaming = async (...args) => {
  const made = await instantiate(...args);
  memory = made.instance.exports.memory;
  return made;
};

const { start } = await import(pathToFileURL(module));
await start();
await check(document);
// A program that keeps what it no longer needs grows with each event.
const before = memory.buffer.byteLength;
for (let i = 0; i < 1000; i += 1) document.getElementById("more").click();
console.log(`${size} ${memory.buffer.byteLength - before}`);
