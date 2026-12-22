local M = {}

local MAX_NAME = 32

function M.listed_buffers()
  return vim.tbl_filter(function(buffer)
    return vim.bo[buffer].buflisted and vim.api.nvim_buf_is_valid(buffer)
  end, vim.api.nvim_list_bufs())
end

local function label(buffer)
  local title = vim.b[buffer].zaseo_title
  local name = title or vim.fn.fnamemodify(vim.api.nvim_buf_get_name(buffer), ":t")
  if name == "" then
    name = "untitled"
  end
  return vim.fn.strcharpart(name, 0, MAX_NAME):gsub("%%", "%%%%")
end

function M.render()
  local current = vim.api.nvim_get_current_buf()
  local parts = {}
  for _, buffer in ipairs(M.listed_buffers()) do
    local group = buffer == current and "TabLineSel" or "TabLine"
    if vim.b[buffer].zaseo_preview then
      group = group .. "Preview"
    end
    local mark = vim.bo[buffer].modified and " ●" or ""
    parts[#parts + 1] = ("%%%d@v:lua.ZaseoOpenTab@%%#%s# %s%s %%X"):format(buffer, group, label(buffer), mark)
  end
  local path = vim.fn.fnamemodify(vim.api.nvim_buf_get_name(0), ":.")
  if vim.bo.buftype ~= "" then
    path = ""
  end
  return table.concat(parts) .. "%#TabLineFill#%=%<" .. path:gsub("%%", "%%%%") .. " "
end

function M.setup()
  _G.ZaseoTabline = M.render
  _G.ZaseoOpenTab = function(buffer)
    vim.api.nvim_set_current_buf(buffer)
  end
  vim.o.tabline = "%!v:lua.ZaseoTabline()"
end

return M
