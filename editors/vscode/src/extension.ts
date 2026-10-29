import * as fs from "node:fs";
import * as path from "node:path";
import { ExtensionContext, window, workspace } from "vscode";
import { LanguageClient, LanguageClientOptions, ServerOptions } from "vscode-languageclient/node";

let client: LanguageClient | undefined;

export function activate(context: ExtensionContext): void {
  const serverOptions: ServerOptions = {
    command: serverCommand(context),
    args: ["lsp"],
  };
  const clientOptions: LanguageClientOptions = {
    documentSelector: [{ language: "hex" }],
    outputChannelName: "Hex",
  };
  client = new LanguageClient("hex", "Hex", serverOptions, clientOptions);
  void client.start().catch((err: unknown) => {
    const message = err instanceof Error ? err.message : String(err);
    void window.showErrorMessage(`Hex language server failed to start: ${message}`);
  });
  context.subscriptions.push({
    dispose: () => {
      void client?.stop();
    },
  });
}

export function deactivate(): Thenable<void> | undefined {
  return client?.stop();
}

/// The configured executable, a `target/debug/hex` built in this repo, or `hex` on PATH.
///
/// `extensionPath` is often a symlink under `~/.cursor/extensions`. Joining
/// `..` onto that path leaves the symlink and misses the compiler, then PATH
/// can be a different program also named `hex`.
function serverCommand(context: ExtensionContext): string {
  const configured = workspace.getConfiguration("hex").get<string>("serverPath")?.trim();
  if (configured) {
    return configured;
  }
  for (const candidate of compilerCandidates(context)) {
    if (fs.existsSync(candidate)) {
      return candidate;
    }
  }
  return "hex";
}

function compilerCandidates(context: ExtensionContext): string[] {
  const roots: string[] = [];
  try {
    roots.push(path.resolve(fs.realpathSync(context.extensionPath), "..", ".."));
  } catch {
    // The extension directory can disappear while Cursor is shutting it down.
  }
  for (const folder of workspace.workspaceFolders ?? []) {
    roots.push(folder.uri.fsPath);
  }
  const names = ["debug", "release"];
  return roots.flatMap((root) => names.map((name) => path.join(root, "target", name, "hex")));
}
