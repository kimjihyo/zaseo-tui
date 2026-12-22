-- Marks lines that differ from the last commit, as Zed's gutter does.
local M = {}

local namespace = vim.api.nvim_create_namespace("zaseo_signs")
local DEBOUNCE_MS = 200

local bases = {}
local timers = {}

local function relative_path(buffer)
  if vim.bo[buffer].buftype ~= "" then
    return
  end
  local name = vim.api.nvim_buf_get_name(buffer)
  if name ~= "" and vim.uv.fs_stat(name) then
    return name
  end
end

local function mark(buffer, first, count, group)
  local last = math.min(first + count, vim.api.nvim_buf_line_count(buffer))
  for row = first, last - 1 do
    vim.api.nvim_buf_set_extmark(buffer, namespace, row, 0, { sign_text = "▎", sign_hl_group = group })
  end
end

local function draw(buffer)
  if not vim.api.nvim_buf_is_valid(buffer) then
    return
  end
  vim.api.nvim_buf_clear_namespace(buffer, namespace, 0, -1)
  local base = bases[buffer]
  if not base then
    return
  end
  local current = table.concat(vim.api.nvim_buf_get_lines(buffer, 0, -1, false), "\n") .. "\n"
  local hunks = vim.text.diff(base, current, { result_type = "indices", algorithm = "histogram" })
  local starts = {}
  for _, hunk in ipairs(hunks) do
    local old_count, new_start, new_count = hunk[2], hunk[3], hunk[4]
    starts[#starts + 1] = math.max(new_start, 1)
    if new_count == 0 then
      mark(buffer, math.max(new_start - 1, 0), 1, "ZaseoSignDeleted")
    else
      mark(buffer, new_start - 1, new_count, old_count == 0 and "ZaseoSignAdded" or "ZaseoSignModified")
    end
  end
  vim.b[buffer].zaseo_change_rows = starts
end

local function schedule_draw(buffer)
  local timer = timers[buffer] or assert(vim.uv.new_timer())
  timers[buffer] = timer
  timer:start(DEBOUNCE_MS, 0, vim.schedule_wrap(function()
    draw(buffer)
  end))
end

local function load_base(buffer)
  local path = relative_path(buffer)
  if not path then
    return
  end
  local directory, name = vim.fs.dirname(path), vim.fs.basename(path)
  vim.system(
    { "git", "--no-optional-locks", "show", "HEAD:./" .. name },
    { cwd = directory, text = true },
    vim.schedule_wrap(function(result)
      bases[buffer] = result.code == 0 and result.stdout or nil
      draw(buffer)
    end)
  )
end

function M.refresh()
  for _, buffer in ipairs(vim.api.nvim_list_bufs()) do
    if vim.api.nvim_buf_is_loaded(buffer) then
      load_base(buffer)
    end
  end
end

function M.jump(direction)
  local buffer, row = vim.api.nvim_get_current_buf(), vim.fn.line(".")
  local is_diff = vim.b[buffer].zaseo_diff ~= nil
  local rows = is_diff and require("zaseo.diff").change_rows(buffer) or vim.b[buffer].zaseo_change_rows or {}
  local target
  for _, candidate in ipairs(rows) do
    if direction > 0 and candidate > row then
      target = candidate
      break
    elseif direction < 0 and candidate < row then
      target = candidate
    end
  end
  if target then
    vim.cmd("normal! m'")
    vim.api.nvim_win_set_cursor(0, { math.min(target, vim.api.nvim_buf_line_count(buffer)), 0 })
    vim.cmd("normal! zz")
  end
end

function M.setup()
  vim.api.nvim_create_autocmd({ "BufReadPost", "BufWritePost" }, {
    callback = function(event)
      load_base(event.buf)
    end,
  })
  vim.api.nvim_create_autocmd({ "TextChanged", "InsertLeave", "TextChangedI" }, {
    callback = function(event)
      if bases[event.buf] then
        schedule_draw(event.buf)
      end
    end,
  })
  vim.api.nvim_create_autocmd("BufWipeout", {
    callback = function(event)
      bases[event.buf] = nil
      if timers[event.buf] then
        timers[event.buf]:close()
        timers[event.buf] = nil
      end
    end,
  })
end

return M
