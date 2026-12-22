local config = vim.env.ZASEO_CONFIG
vim.opt.runtimepath:prepend(config)
vim.opt.runtimepath:append(vim.env.ZASEO_TOOLS .. "/treesitter")

require("zaseo.options")
vim.cmd.colorscheme("zaseo")
require("zaseo.syntax").setup()
require("zaseo.keymaps")
require("zaseo.tabline").setup()
require("zaseo.previews").setup()
require("zaseo.signs").setup()
require("zaseo.format").setup()
require("zaseo.bridge").setup()
require("zaseo.activity").setup()
require("zaseo.lookup").setup()
require("zaseo.completion").setup()
if vim.env.ZASEO_LSP == "1" then
  require("zaseo.lsp").setup()
end

local own_init = vim.fn.stdpath("config") .. "/init.lua"
if vim.uv.fs_stat(own_init) then
  dofile(own_init)
end
