import { commands, env, ExtensionContext, Uri, window, workspace } from "vscode";
import { LanguageClient, LanguageClientOptions, ServerOptions } from "vscode-languageclient/node";
import { findServer, INSTALL_URL, NOT_FOUND_MESSAGE, systemEnv } from "./server";

let client: LanguageClient | undefined;

export async function activate(context: ExtensionContext): Promise<void> {
  // Colouring comes from the grammar and needs nothing from here, so every
  // way this function ends early leaves it working.
  const configured = workspace.getConfiguration("hex").get<string>("serverPath") ?? "";
  // A compiler built inside the open folder is only run when the folder is
  // trusted: a folder from anywhere could hold a program of that name.
  const roots = workspace.isTrusted
    ? (workspace.workspaceFolders ?? []).map((folder) => folder.uri.fsPath)
    : [];
  const found = await findServer(systemEnv(configured, roots));

  if (found.kind === "bad-setting") {
    const open = "Open settings";
    const choice = await window.showErrorMessage(
      `Hex: \`hex.serverPath\` is "${found.configured}", but there is no program there.`,
      open,
    );
    if (choice === open) {
      void commands.executeCommand("workbench.action.openSettings", "hex.serverPath");
    }
    return;
  }
  if (found.kind === "missing") {
    const install = "How to install";
    const choice = await window.showInformationMessage(NOT_FOUND_MESSAGE, install);
    if (choice === install) {
      void env.openExternal(Uri.parse(INSTALL_URL));
    }
    return;
  }

  const serverOptions: ServerOptions = { command: found.command, args: ["lsp"] };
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
