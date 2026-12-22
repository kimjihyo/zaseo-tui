-- A preview is a buffer that gives up its place to the next one, until it is
-- edited or opened for good.
local M = {}

local function find()
  for _, buffer in ipairs(vim.api.nvim_list_bufs()) do
    if vim.api.nvim_buf_is_valid(buffer) and vim.b[buffer].zaseo_preview then
      return buffer
    end
  end
end

local function is_blank(buffer)
  return vim.api.nvim_buf_get_name(buffer) == ""
    and not vim.bo[buffer].modified
    and vim.bo[buffer].buftype == ""
    and vim.api.nvim_buf_line_count(buffer) == 1
end

function M.keep(buffer)
  vim.b[buffer].zaseo_preview = nil
  vim.cmd.redrawtabline()
end

-- Runs `show`, which leaves a buffer current, and makes that buffer the
-- preview if it wasn't open already.
function M.show(is_preview, show)
  local before = vim.api.nvim_get_current_buf()
  local previous = find()
  local was_open = {}
  for _, buffer in ipairs(require("zaseo.tabline").listed_buffers()) do
    was_open[buffer] = true
  end
  show()
  local shown = vim.api.nvim_get_current_buf()
  if not is_preview then
    M.keep(shown)
  elseif not was_open[shown] then
    vim.b[shown].zaseo_preview = true
    if previous and previous ~= shown and not vim.bo[previous].modified then
      vim.api.nvim_buf_delete(previous, {})
    end
  end
  if before ~= shown and vim.api.nvim_buf_is_valid(before) and is_blank(before) then
    vim.api.nvim_buf_delete(before, {})
  end
end

function M.close_current()
  local buffer = vim.api.nvim_get_current_buf()
  if vim.bo[buffer].modified then
    vim.notify("Save or undo the changes first", vim.log.levels.WARN)
    return
  end
  local buffers = require("zaseo.tabline").listed_buffers()
  if #buffers > 1 then
    vim.cmd.bprevious()
  else
    vim.cmd.enew()
  end
  if vim.api.nvim_buf_is_valid(buffer) then
    vim.api.nvim_buf_delete(buffer, {})
  end
end

function M.setup()
  vim.api.nvim_create_autocmd("OptionSet", {
    pattern = "modified",
    callback = function(event)
      if vim.bo[event.buf].modified and vim.b[event.buf].zaseo_preview then
        M.keep(event.buf)
      end
    end,
  })
end

return M
