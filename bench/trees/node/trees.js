// Binary trees in JavaScript, single-threaded, as bench/trees/hex/trees.hex.
// With LEAVES=1 the leaves are objects, as in Hex and Rust; without, they
// are null, as in the Benchmarks Game program, so only nodes are allocated.
const leaves = process.env.LEAVES === "1";
class Leaf {}
class Node {
  constructor(left, right) { this.left = left; this.right = right; }
}
const leaf = () => (leaves ? new Leaf() : null);
function make(depth) {
  return depth === 0 ? new Node(leaf(), leaf()) : new Node(make(depth - 1), make(depth - 1));
}
function check(t) {
  return t instanceof Node ? 1 + check(t.left) + check(t.right) : 0;
}
const n = parseInt(process.argv[2] ?? "18", 10);
const maxDepth = Math.max(6, n);
const stretch = maxDepth + 1;
console.log(`stretch tree of depth ${stretch}\t check: ${check(make(stretch))}`);
const long = make(maxDepth);
for (let depth = 4; depth <= maxDepth; depth += 2) {
  const iterations = 2 ** (maxDepth - depth + 4);
  let total = 0;
  for (let i = 0; i < iterations; i++) total += check(make(depth));
  console.log(`${iterations}\t trees of depth ${depth}\t check: ${total}`);
}
console.log(`long lived tree of depth ${maxDepth}\t check: ${check(long)}`);
