local option = vim.opt

for _, plugin in ipairs({ "remote_plugins", "netrw", "netrwPlugin", "tutor_mode_plugin" }) do
  vim.g["loaded_" .. plugin] = 1
end
for _, provider in ipairs({ "node", "perl", "python3", "ruby" }) do
  vim.g["loaded_" .. provider .. "_provider"] = 0
end

option.termguicolors = true
option.number = true
option.relativenumber = true
option.cursorline = true
option.signcolumn = "yes:1"
option.scrolloff = 3
option.sidescrolloff = 8
option.wrap = false
option.linebreak = true
option.laststatus = 0
option.cmdheight = 0
option.ruler = false
option.showmode = true
option.showtabline = 2
option.fillchars = { eob = " ", vert = "│", fold = " ", foldopen = "▾", foldclose = "▸" }
option.shortmess:append("IcW")
option.splitright = true
option.splitbelow = true

option.expandtab = true
option.shiftwidth = 2
option.tabstop = 2
option.smartindent = true
option.ignorecase = true
option.smartcase = true
option.updatetime = 300
option.timeoutlen = 400

option.foldmethod = "expr"
option.foldexpr = "v:lua.vim.treesitter.foldexpr()"
option.foldlevelstart = 99
option.foldtext = ""

-- Shift with an arrow selects, as in other editors.
option.keymodel = "startsel"

option.autoread = true
option.swapfile = false
option.undofile = true
option.clipboard = "unnamedplus"
option.mouse = "a"
option.completeopt = { "menuone", "noinsert", "popup", "fuzzy" }
option.complete = { ".", "w", "b" }
option.pumheight = 12
option.pummaxwidth = 60
option.shortmess:append("c")

-- Keeps normal mode working while the Korean input source is on.
local hangul = "ㅁa,ㅠb,ㅊc,ㅇd,ㄷe,ㄹf,ㅎg,ㅗh,ㅑi,ㅓj,ㅏk,ㅣl,ㅡm,ㅜn,ㅐo,ㅔp,ㅂq,ㄱr,ㄴs,ㅅt,ㅕu,ㅍv,ㅈw,ㅌx,ㅛy,ㅋz"
option.langmap = hangul .. ",ㅃQ,ㅉW,ㄸE,ㄲR,ㅆT,ㅒO,ㅖP"
option.langremap = false

vim.diagnostic.config({
  severity_sort = true,
  underline = true,
  virtual_text = { spacing = 2, prefix = "●" },
  signs = false,
  float = { border = "rounded" },
})
