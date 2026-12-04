// Where the `hex` compiler is: the part of the extension that does not need
// VS Code, so it can be tested with plain Node.

import * as fs from "node:fs";
import * as os from "node:os";
import * as path from "node:path";
import { execFile } from "node:child_process";

/** What `findServer` needs from the machine; tests give it a fake one. */
export interface Env {
  /** The `hex.serverPath` setting, `""` when unset. */
  configured: string;
  /** The folders open in the editor. */
  workspaceRoots: string[];
  home: string;
  /** The `PATH` variable, `undefined` when unset. */
  pathVar: string | undefined;
  platform: NodeJS.Platform;
  /** Is there a file at this path? */
  isFile(file: string): boolean;
  /** Is the program at this path the Hex compiler (and not another `hex`)? */
  isHex(file: string): Promise<boolean>;
}

export type Found =
  | { kind: "found"; command: string; source: "setting" | "repo" | "home" | "path" }
  /** `hex.serverPath` is set, and there is no program there. */
  | { kind: "bad-setting"; configured: string }
  | { kind: "missing" };

/**
 * The `hex` to start as `hex lsp`, searched in this order:
 *
 * 1. `hex.serverPath`. When it is set and wrong, nothing else is tried: the
 *    person asked for that program, so a silent other one would mislead.
 * 2. `target/debug/hex`, then `target/release/hex`, in a folder that is the
 *    Hex repository itself (the compiler people work on is the one they want).
 * 3. `~/.hex/bin/hex`, where `scripts/install.sh` puts it.
 * 4. `hex` on `PATH`, if it is the Hex compiler: other programs are called
 *    `hex` too.
 */
export async function findServer(env: Env): Promise<Found> {
  const exe = env.platform === "win32" ? "hex.exe" : "hex";

  const configured = env.configured.trim();
  if (configured) {
    const file = expandHome(configured, env.home);
    return env.isFile(file)
      ? { kind: "found", command: file, source: "setting" }
      : { kind: "bad-setting", configured };
  }

  for (const root of env.workspaceRoots) {
    if (!env.isFile(path.join(root, "crates", "hex-cli", "Cargo.toml"))) {
      continue;
    }
    for (const profile of ["debug", "release"]) {
      const file = path.join(root, "target", profile, exe);
      if (env.isFile(file)) {
        return { kind: "found", command: file, source: "repo" };
      }
    }
  }

  const installed = path.join(env.home, ".hex", "bin", exe);
  if (env.isFile(installed)) {
    return { kind: "found", command: installed, source: "home" };
  }

  const separator = env.platform === "win32" ? ";" : ":";
  for (const dir of (env.pathVar ?? "").split(separator)) {
    if (!dir) {
      continue;
    }
    const file = path.join(dir, exe);
    if (env.isFile(file) && (await env.isHex(file))) {
      return { kind: "found", command: file, source: "path" };
    }
  }
  return { kind: "missing" };
}

function expandHome(file: string, home: string): string {
  if (file === "~") {
    return home;
  }
  return file.startsWith("~/") || file.startsWith("~\\") ? path.join(home, file.slice(2)) : file;
}

/** The real machine. */
export function systemEnv(configured: string, workspaceRoots: string[]): Env {
  return {
    configured,
    workspaceRoots,
    home: os.homedir(),
    pathVar: process.env.PATH,
    platform: process.platform,
    isFile: (file) => {
      try {
        return fs.statSync(file).isFile();
      } catch {
        return false;
      }
    },
    isHex: (file) =>
      new Promise((resolve) => {
        // `hex lsp --help` prints a line that names the language server and
        // exits; another program called `hex` does not.
        execFile(file, ["lsp", "--help"], { timeout: 5000 }, (error, stdout) => {
          resolve(!error && stdout.includes("language server"));
        });
      }),
  };
}

/** The message when `hex` is not found. Colouring works without it. */
export const NOT_FOUND_MESSAGE =
  "Hex: the `hex` compiler was not found, so there are no types on hover, diagnostics or formatting. " +
  "Syntax highlighting works without it.";

export const INSTALL_URL = "https://hex.sh/install";
