-- What the app calls, and what it is told. The Rust side is
-- crates/editor/src/session.rs.
local M = {}

local function notify(event, details)
  for _, interface in ipairs(vim.api.nvim_list_uis()) do
    vim.rpcnotify(interface.chan, "zaseo", event, details or vim.empty_dict())
  end
end

local function relative(path)
  local root = vim.uv.cwd()
  local real = vim.uv.fs_realpath(path) or path
  return vim.fs.relpath(vim.uv.fs_realpath(root) or root, real)
end

local function leave_other_modes()
  if vim.api.nvim_get_mode().mode ~= "n" then
    vim.cmd("stopinsert")
    vim.api.nvim_feedkeys(vim.keycode("<Esc>"), "nx", false)
  end
end

function M.open(path, position, is_preview)
  leave_other_modes()
  require("zaseo.previews").show(is_preview, function()
    local buffer = vim.fn.bufadd(path)
    vim.bo[buffer].buflisted = true
    if vim.api.nvim_get_current_buf() ~= buffer then
      vim.cmd("normal! m'")
      vim.api.nvim_set_current_buf(buffer)
    end
  end)
  if position and position ~= vim.NIL then
    local line = math.min(position.line, vim.api.nvim_buf_line_count(0))
    vim.api.nvim_win_set_cursor(0, { line, math.max(position.column - 1, 0) })
    vim.cmd("normal! zvzz")
  end
end

function M.show_diff(diff, is_preview)
  leave_other_modes()
  require("zaseo.previews").show(is_preview, function()
    require("zaseo.diff").show(diff)
  end)
end

function M.update_diff(diff)
  require("zaseo.diff").update(diff)
end

function M.move(key)
  local before = vim.api.nvim_get_current_win()
  vim.cmd.wincmd(key)
  return vim.api.nvim_get_current_win() ~= before
end

function M.selection()
  local buffer = vim.api.nvim_get_current_buf()
  local first, last = vim.fn.line("v"), vim.fn.line(".")
  if first > last then
    first, last = last, first
  end
  leave_other_modes()
  local diff = require("zaseo.diff")
  local first_target, last_target = diff.target(buffer, first), diff.target(buffer, last)
  if first_target and last_target then
    return { path = first_target.path, first_line = first_target.line, last_line = last_target.line }
  end
  local name = vim.api.nvim_buf_get_name(buffer)
  if name == "" or vim.bo[buffer].buftype ~= "" then
    return vim.empty_dict()
  end
  return { path = relative(name) or name, first_line = first, last_line = last }
end

function M.show_comments(marks)
  require("zaseo.comments").show(marks)
end

function M.refresh()
  vim.cmd("silent! checktime")
  require("zaseo.signs").refresh()
end

function M.go_to(position)
  leave_other_modes()
  vim.cmd("normal! m'")
  local line = math.min(position.line, vim.api.nvim_buf_line_count(0))
  vim.api.nvim_win_set_cursor(0, { line, math.max(position.column - 1, 0) })
  vim.cmd("normal! zvzz")
end

function M.save_as(path)
  vim.cmd("silent keepalt saveas " .. vim.fn.fnameescape(path))
  vim.bo.buflisted = true
end

function M.list_places(kind, query)
  require("zaseo.places").list(kind, query, function(places)
    notify("places", { kind = kind, query = query, places = places })
  end)
end

-- Shows a problem in the app, where it doesn't wait for a key.
function M.complain(message)
  notify("failed", { message = message })
end

-- Shows what the editor waits for, or nothing.
function M.show_activity(text)
  notify("activity", { text = text })
end

function M.ask_for_name()
  notify("unnamed")
end

M.relative = relative

local function report_active_file()
  local name = vim.api.nvim_buf_get_name(0)
  local diff = vim.b.zaseo_diff
  local path = diff and diff.path or (vim.bo.buftype == "" and name ~= "" and relative(name) or nil)
  notify("active_file", { path = path, open_count = #require("zaseo.tabline").listed_buffers() })
end

local function report_unsaved()
  local unsaved = vim.tbl_filter(function(buffer)
    return vim.bo[buffer].modified and vim.bo[buffer].buftype == ""
  end, vim.api.nvim_list_bufs())
  notify("unsaved", { count = #unsaved })
end

function M.setup()
  require("zaseo.comments").setup()
  vim.api.nvim_create_autocmd("BufEnter", { callback = vim.schedule_wrap(report_active_file) })
  vim.api.nvim_create_autocmd("OptionSet", { pattern = "modified", callback = vim.schedule_wrap(report_unsaved) })
  vim.api.nvim_create_autocmd("BufWritePost", {
    callback = function()
      notify("saved")
    end,
  })
end

return M
