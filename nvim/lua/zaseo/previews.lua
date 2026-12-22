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

-- Files that were closed, the last one at the end.
local closed = {}

local function remember(buffer)
  local name = vim.api.nvim_buf_get_name(buffer)
  if name == "" or vim.bo[buffer].buftype ~= "" or vim.b[buffer].zaseo_preview then
    return
  end
  closed[#closed + 1] = { name = name, cursor = vim.api.nvim_buf_get_mark(buffer, '"') }
end

local SAVE, DISCARD = 1, 2

-- Whether the changes of a buffer are dealt with, so that it can close.
local function settle_changes(buffer)
  if not vim.bo[buffer].modified or vim.bo[buffer].buftype ~= "" then
    return true
  end
  local name = vim.fn.fnamemodify(vim.api.nvim_buf_get_name(buffer), ":t")
  local question = ("Save the changes to %s?"):format(name == "" and "the untitled file" or name)
  local answer = vim.fn.confirm(question, "&Save\n&Discard\n&Cancel", SAVE)
  if answer == SAVE and name == "" then
    vim.api.nvim_set_current_buf(buffer)
    require("zaseo.bridge").ask_for_name()
    return false
  elseif answer == SAVE then
    vim.api.nvim_buf_call(buffer, function()
      vim.cmd("silent write")
    end)
  end
  return answer == SAVE or answer == DISCARD
end

-- Says whether the buffer is closed.
function M.close(buffer)
  if not settle_changes(buffer) then
    return false
  end
  if buffer == vim.api.nvim_get_current_buf() then
    if #require("zaseo.tabline").listed_buffers() > 1 then
      vim.cmd.bprevious()
    else
      vim.cmd.enew()
    end
  end
  if vim.api.nvim_buf_is_valid(buffer) and buffer ~= vim.api.nvim_get_current_buf() then
    remember(buffer)
    vim.api.nvim_buf_delete(buffer, { force = true })
  end
  return true
end

function M.close_current()
  M.close(vim.api.nvim_get_current_buf())
end

-- Opens the file closed last. Says whether there was one.
function M.reopen()
  local file = table.remove(closed)
  while file and not vim.uv.fs_stat(file.name) do
    file = table.remove(closed)
  end
  if not file then
    return false
  end
  M.show(false, function()
    vim.cmd.edit(vim.fn.fnameescape(file.name))
  end)
  local line = math.min(math.max(file.cursor[1], 1), vim.api.nvim_buf_line_count(0))
  vim.api.nvim_win_set_cursor(0, { line, file.cursor[2] })
  return true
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
