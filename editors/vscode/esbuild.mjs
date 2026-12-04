// Bundles src/extension.ts and vscode-languageclient into dist/extension.js,
// so the .vsix needs no node_modules. `vscode` itself is provided by the editor.
import { build } from "esbuild";

await build({
  entryPoints: ["src/extension.ts"],
  bundle: true,
  platform: "node",
  format: "cjs",
  target: "node18",
  external: ["vscode"],
  minify: process.argv.includes("--minify"),
  sourcemap: false,
  outfile: "dist/extension.js",
  logLevel: "info",
});
