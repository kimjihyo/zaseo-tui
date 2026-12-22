local M = {}

local namespace = vim.api.nvim_create_namespace("zaseo_diff")
local buffers = {}

local STYLES = {
  added = { line_hl_group = "ZaseoDiffAdded", sign_text = "+", sign_hl_group = "ZaseoDiffAddedSign" },
  removed = { line_hl_group = "ZaseoDiffRemoved", sign_text = "-", sign_hl_group = "ZaseoDiffRemovedSign" },
  gap = { line_hl_group = "ZaseoDiffGap" },
}

local GAP_TEXT = "⋯"

local function highlight_as(buffer, path)
  local filetype = vim.filetype.match({ filename = path, buf = buffer })
  if not filetype then
    return
  end
  -- Setting the filetype would start language servers on the diff.
  local language = vim.treesitter.language.get_lang(filetype) or filetype
  if not pcall(vim.treesitter.start, buffer, language) then
    vim.bo[buffer].syntax = filetype
  end
end

local function open_file()
  local target = M.target(vim.api.nvim_get_current_buf(), vim.fn.line("."))
  if not target then
    return
  end
  if not vim.uv.fs_stat(target.path) then
    vim.notify(target.path .. " isn't in the working tree", vim.log.levels.WARN)
    return
  end
  local column = vim.fn.col(".")
  require("zaseo.bridge").open(target.path, { line = target.line, column = column }, false)
end

local function create(key)
  local buffer = vim.api.nvim_create_buf(true, true)
  vim.api.nvim_buf_set_name(buffer, "zaseo://diff/" .. key)
  vim.bo[buffer].buflisted = true
  for _, lhs in ipairs({ "<CR>", "o" }) do
    vim.keymap.set("n", lhs, open_file, { buffer = buffer, desc = "Open the file at this line" })
  end
  buffers[key] = buffer
  return buffer
end

local function first_change(lines)
  for row, line in ipairs(lines) do
    if line.kind == "added" or line.kind == "removed" then
      return row
    end
  end
  return 1
end

-- `diff` is { key, title, path, lines = { { kind, line, text } } }.
local function fill(buffer, diff)
  local texts = vim.tbl_map(function(line)
    return line.kind == "gap" and GAP_TEXT or (line.text:gsub("\n", " "))
  end, diff.lines)
  vim.bo[buffer].modifiable = true
  vim.api.nvim_buf_set_lines(buffer, 0, -1, false, #texts > 0 and texts or { "No changes" })
  vim.bo[buffer].modifiable = false
  vim.api.nvim_buf_clear_namespace(buffer, namespace, 0, -1)
  local file_lines = {}
  for row, line in ipairs(diff.lines) do
    file_lines[row] = line.line
    if STYLES[line.kind] then
      vim.api.nvim_buf_set_extmark(buffer, namespace, row - 1, 0, STYLES[line.kind])
    end
  end
  vim.b[buffer].zaseo_title = diff.title
  vim.b[buffer].zaseo_diff = { path = diff.path, file_lines = file_lines }
end

local function find(key)
  local buffer = buffers[key]
  return buffer and vim.api.nvim_buf_is_valid(buffer) and buffer or nil
end

function M.update(diff)
  local buffer = find(diff.key)
  if buffer then
    fill(buffer, diff)
  end
end

function M.show(diff)
  local buffer = find(diff.key)
  local was_shown = buffer == vim.api.nvim_get_current_buf()
  if not buffer then
    buffer = create(diff.key)
    fill(buffer, diff)
    highlight_as(buffer, diff.path)
  else
    fill(buffer, diff)
  end
  vim.api.nvim_set_current_buf(buffer)
  if not was_shown then
    vim.api.nvim_win_set_cursor(0, { first_change(diff.lines), 0 })
    vim.cmd("normal! zz")
  end
end

-- The file and line that a line of a diff buffer shows.
function M.target(buffer, row)
  local diff = vim.b[buffer].zaseo_diff
  if diff then
    return { path = diff.path, line = diff.file_lines[row] or 1 }
  end
end

-- The rows where each run of changed lines starts.
function M.change_rows(buffer)
  local rows, previous = {}, nil
  for _, mark in ipairs(vim.api.nvim_buf_get_extmarks(buffer, namespace, 0, -1, { details = true })) do
    local row, is_gap = mark[2] + 1, mark[4].line_hl_group == "ZaseoDiffGap"
    if not is_gap then
      if row - 1 ~= previous then
        rows[#rows + 1] = row
      end
      previous = row
    end
  end
  return rows
end

return M
