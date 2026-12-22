-- Shows the comments waiting to be sent to the chat next to their lines.
local M = {}

local namespace = vim.api.nvim_create_namespace("zaseo_comments")
local marks = {}

local function row_of(buffer, line)
  local diff = vim.b[buffer].zaseo_diff
  if not diff then
    return line
  end
  for row = #diff.file_lines, 1, -1 do
    if diff.file_lines[row] == line then
      return row
    end
  end
end

local function path_of(buffer)
  local diff = vim.b[buffer].zaseo_diff
  return diff and diff.path or vim.fn.fnamemodify(vim.api.nvim_buf_get_name(buffer), ":.")
end

local function draw(buffer)
  vim.api.nvim_buf_clear_namespace(buffer, namespace, 0, -1)
  local path = path_of(buffer)
  for _, mark in ipairs(marks) do
    local row = mark.path == path and row_of(buffer, mark.line)
    if row and row <= vim.api.nvim_buf_line_count(buffer) then
      local lines = {}
      for text in vim.gsplit(mark.text, "\n") do
        lines[#lines + 1] = { { "  ┃ ", "ZaseoCommentBar" }, { text, "ZaseoComment" } }
      end
      vim.api.nvim_buf_set_extmark(buffer, namespace, row - 1, 0, { virt_lines = lines })
    end
  end
end

function M.show(new_marks)
  marks = new_marks
  for _, buffer in ipairs(vim.api.nvim_list_bufs()) do
    if vim.api.nvim_buf_is_loaded(buffer) then
      draw(buffer)
    end
  end
end

function M.setup()
  vim.api.nvim_create_autocmd("BufWinEnter", {
    callback = function(event)
      draw(event.buf)
    end,
  })
end

return M
