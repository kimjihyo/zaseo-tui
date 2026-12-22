local M = {}

local LANGUAGES = {
  tsx = "typescriptreact",
  javascript = "javascriptreact",
  bash = "sh",
  json = "jsonc",
}

--- Colors a buffer with the language's parser, or else with Vim's own syntax.
function M.start(buffer, filetype)
  local language = vim.treesitter.language.get_lang(filetype) or filetype
  if not pcall(vim.treesitter.start, buffer, language) then
    vim.bo[buffer].syntax = filetype
  end
end

function M.setup()
  for language, filetype in pairs(LANGUAGES) do
    vim.treesitter.language.register(language, filetype)
  end
  vim.api.nvim_create_autocmd("FileType", {
    group = vim.api.nvim_create_augroup("zaseo_syntax", {}),
    callback = function(event)
      M.start(event.buf, event.match)
    end,
  })
end

return M
