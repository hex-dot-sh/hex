-- Headless check of the Neovim setup (T441), run by
-- crates/hex-cli/tests/editors.rs:
--   nvim --clean --headless -l check.lua <neovim folder> <hex> <file.hex> [parser folder]
-- Prints one `ok <what>` line per check, or `fail <what>: <why>` and exits 1.
local dir, hex, file, parsers = arg[1], arg[2], arg[3], arg[4]
vim.opt.rtp:prepend(dir)
if parsers then
  vim.opt.rtp:prepend(parsers)
end
vim.g.hex_server_path = hex
vim.cmd("runtime! plugin/hex.lua")

local failed = false
local function check(what, ok, why)
  if ok then
    print("ok " .. what)
  else
    print("fail " .. what .. ": " .. tostring(why))
    failed = true
  end
end

vim.cmd("edit " .. vim.fn.fnameescape(file))
local buf = vim.api.nvim_get_current_buf()
check("filetype", vim.bo[buf].filetype == "hex", vim.bo[buf].filetype)

local ok_parser, parser = pcall(vim.treesitter.get_parser, buf, "hex")
check("parser", ok_parser, parser)
if ok_parser then
  local tree = parser:parse()[1]
  check("tree without errors", not tree:root():has_error(), tree:root():sexpr())
  check("highlighting on", vim.treesitter.highlighter.active[buf] ~= nil, "not started")
  -- `pub` on the first line of code, and `Console` beside it.
  local function captures_at(word)
    for row, line in ipairs(vim.api.nvim_buf_get_lines(buf, 0, -1, false)) do
      local col = line:find(word, 1, true)
      if col then
        local names = {}
        for _, c in ipairs(vim.treesitter.get_captures_at_pos(buf, row - 1, col - 1)) do
          table.insert(names, c.capture)
        end
        return table.concat(names, " ")
      end
    end
    return ""
  end
  local pub = captures_at("pub let")
  check("`pub` is a keyword", pub:find("keyword", 1, true), pub)
  local console = captures_at("Console")
  check("`Console` is a module", console:find("module", 1, true), console)
end

local attached = vim.wait(20000, function()
  return #vim.lsp.get_clients({ bufnr = buf, name = "hex" }) > 0
end, 50)
check("hex lsp attached", attached, "no client")
if attached then
  local client = vim.lsp.get_clients({ bufnr = buf, name = "hex" })[1]
  local line, col
  for row, text in ipairs(vim.api.nvim_buf_get_lines(buf, 0, -1, false)) do
    local c = text:find("Console.log", 1, true)
    if c then
      line, col = row - 1, c + 8
      break
    end
  end
  local params = {
    textDocument = vim.lsp.util.make_text_document_params(buf),
    position = { line = line, character = col },
  }
  local result = client:request_sync("textDocument/hover", params, 20000, buf)
  local text = result and result.result and vim.inspect(result.result.contents) or vim.inspect(result)
  check("hover", text:find("log", 1, true) ~= nil, text)
  local fmt = client:request_sync("textDocument/formatting", {
    textDocument = vim.lsp.util.make_text_document_params(buf),
    options = { tabSize = 2, insertSpaces = true },
  }, 20000, buf)
  check("format", fmt and fmt.err == nil, fmt and fmt.err)
  -- What `hex lsp` reported for the file, for the test to compare.
  vim.wait(5000, function()
    return #vim.diagnostic.get(buf) > 0
  end, 50)
  print("diagnostics " .. #vim.diagnostic.get(buf))
  client:stop(true)
end
vim.cmd("qall!")
os.exit(failed and 1 or 0)
