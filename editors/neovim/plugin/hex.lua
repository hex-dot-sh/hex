-- Hex for Neovim 0.11 and later (T441): `.hex` files, `hex lsp` as the
-- language server, and highlighting from the tree-sitter grammar in
-- editors/tree-sitter-hex, with no plugin.
--
-- Put this folder on the runtimepath (`vim.opt.rtp:append(path)`, or a
-- plugin manager's `dir`), and build the parser once with `build.sh`.

vim.filetype.add({ extension = { hex = "hex" } })

-- `hex` from the setting below, the installer's `~/.hex/bin`, then PATH.
local function hex_command()
  local configured = vim.g.hex_server_path
  if configured and configured ~= "" then
    return configured
  end
  local installed = vim.fs.joinpath(vim.env.HOME or "", ".hex", "bin", "hex")
  if vim.uv.fs_stat(installed) then
    return installed
  end
  return "hex"
end

vim.lsp.config("hex", {
  cmd = { hex_command(), "lsp" },
  filetypes = { "hex" },
  root_markers = { "hex.toml", ".git" },
})
vim.lsp.enable("hex")

vim.api.nvim_create_autocmd("FileType", {
  pattern = "hex",
  callback = function(args)
    vim.bo[args.buf].commentstring = "// %s"
    vim.bo[args.buf].shiftwidth = 2
    vim.bo[args.buf].tabstop = 2
    vim.bo[args.buf].expandtab = true
    -- Highlighting only when the parser is built (`build.sh`).
    if pcall(vim.treesitter.start, args.buf, "hex") then
      return
    end
  end,
})
