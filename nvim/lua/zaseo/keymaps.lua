local map = vim.keymap.set

vim.g.mapleader = " "

map("i", "jk", "<Esc>")

map("n", "<Tab>", "<Cmd>bnext<CR>", { desc = "Next buffer" })
map("n", "<S-Tab>", "<Cmd>bprevious<CR>", { desc = "Previous buffer" })
-- Most terminals send Tab for Ctrl-I, so jumping forward needs another key.
map("n", "<C-n>", "<C-i>", { desc = "Jump forward" })
map("n", "<leader>w", function()
  require("zaseo.previews").close_current()
end, { desc = "Close buffer" })
map("n", "<Esc>", "<Cmd>nohlsearch<CR>")

map("n", "gd", function()
  require("zaseo.definition").go("textDocument/definition")
end, { desc = "Go to definition" })
map("n", "gy", function()
  require("zaseo.definition").go("textDocument/typeDefinition")
end, { desc = "Go to type definition" })
map("n", "gI", function()
  require("zaseo.definition").go("textDocument/implementation")
end, { desc = "Go to implementation" })
map("n", "gA", function()
  vim.lsp.buf.references({ includeDeclaration = false })
end, { desc = "References" })
map("n", "gh", vim.lsp.buf.hover, { desc = "Hover" })
map("n", "cd", vim.lsp.buf.rename, { desc = "Rename" })
map("n", "g.", vim.lsp.buf.code_action, { desc = "Code action" })
map("n", "]d", function()
  vim.diagnostic.jump({ count = 1, float = true })
end, { desc = "Next problem" })
map("n", "[d", function()
  vim.diagnostic.jump({ count = -1, float = true })
end, { desc = "Previous problem" })
map("n", "]c", function()
  require("zaseo.signs").jump(1)
end, { desc = "Next change" })
map("n", "[c", function()
  require("zaseo.signs").jump(-1)
end, { desc = "Previous change" })

for number = 1, 9 do
  map({ "n", "i", "x" }, ("<C-%d>"):format(number), function()
    local buffer = require("zaseo.tabline").listed_buffers()[number]
    if buffer then
      vim.api.nvim_set_current_buf(buffer)
    end
  end, { desc = "Go to tab " .. number })
end

-- The arrows of macOS: a motion for normal and visual mode, and the insert
-- mode key that does the same.
for keys, motion in pairs({
  ["D-Left"] = { "^", "<C-o>^" },
  ["D-Right"] = { "$", "<End>" },
  ["D-Up"] = { "gg", "<C-Home>" },
  ["D-Down"] = { "G", "<C-End>" },
  ["M-Left"] = { "b", "<C-Left>" },
  ["M-Right"] = { "e", "<C-o>e<Right>" },
}) do
  map({ "n", "x" }, "<" .. keys .. ">", motion[1])
  map("i", "<" .. keys .. ">", motion[2])
  map("n", "<S-" .. keys .. ">", "v" .. motion[1])
  map("x", "<S-" .. keys .. ">", motion[1])
  map("i", "<S-" .. keys .. ">", "<C-o>v" .. motion[1])
end
map({ "i", "c" }, "<D-BS>", "<C-u>")
map({ "i", "c" }, "<M-BS>", "<C-w>")
map("i", "<D-Del>", "<C-o>D")
map("i", "<M-Del>", "<C-o>de")
map("c", "<D-Left>", "<Home>")
map("c", "<D-Right>", "<End>")

-- Without a mapping, Neovim types the names of cmd keys into the text.
vim.on_key(function(key)
  if vim.fn.keytrans(key):find("^<[SCMT%-]*D%-.+>$") then
    return ""
  end
end)
