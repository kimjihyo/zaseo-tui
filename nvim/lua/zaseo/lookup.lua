-- Asks language servers about what is under the cursor. One that starts or
-- loads the project answers late, so the question waits for it, and moving on
-- drops the question: a late jump would come as a surprise.
local M = {}

local RETRY_MS = 50

local current

local function here()
  local cursor = vim.api.nvim_win_get_cursor(0)
  return { vim.api.nvim_get_current_win(), vim.api.nvim_get_current_buf(), cursor[1], cursor[2] }
end

local function is_starting(buffer)
  return vim.iter(vim.lsp.get_clients({ bufnr = buffer, _uninitialized = true })):any(function(client)
    return not client.initialized
  end)
end

local function finish(lookup)
  if current == lookup then
    current = nil
  end
  if lookup.cancel then
    lookup.cancel()
  end
  lookup.hide()
end

local function has_answer(responses)
  for _, response in pairs(responses) do
    if response.result and not vim.tbl_isempty(response.result) then
      return true
    end
  end
  return false
end

local function try(lookup)
  if current ~= lookup then
    return
  end
  local function try_later()
    vim.defer_fn(function()
      try(lookup)
    end, RETRY_MS)
  end
  local buffer = lookup.place[2]
  if #vim.lsp.get_clients({ bufnr = buffer, method = lookup.method }) == 0 then
    if is_starting(buffer) then
      try_later()
    else
      finish(lookup)
      lookup.on_unsupported()
    end
    return
  end
  if lookup.is_answered and require("zaseo.activity").is_loading() then
    try_later()
    return
  end
  local function params(client)
    return lookup.params(vim.lsp.util.make_position_params(lookup.place[1], client.offset_encoding))
  end
  lookup.cancel = vim.lsp.buf_request_all(buffer, lookup.method, params, function(responses)
    if current ~= lookup then
      return
    end
    lookup.cancel = nil
    -- Some servers find nothing until they have read the whole project.
    if not has_answer(responses) and not lookup.is_answered and require("zaseo.activity").is_loading() then
      lookup.is_answered = true
      try_later()
      return
    end
    finish(lookup)
    lookup.on_answer(responses)
  end)
end

-- Takes { label, method, on_answer, on_unsupported }, and `params` to add to
-- the position that is sent.
function M.ask(lookup)
  M.drop()
  lookup.place = here()
  lookup.params = lookup.params or function(position)
    return position
  end
  lookup.hide = require("zaseo.activity").begin(lookup.label)
  current = lookup
  try(lookup)
end

function M.drop()
  if current then
    finish(current)
  end
end

function M.setup()
  vim.api.nvim_create_autocmd({ "CursorMoved", "WinEnter", "BufEnter", "InsertEnter" }, {
    callback = function()
      -- The event also comes late, for the move that led here.
      if current and not vim.deep_equal(current.place, here()) then
        M.drop()
      end
    end,
  })
  -- A server that ended never answers.
  vim.api.nvim_create_autocmd("LspDetach", {
    callback = function(event)
      if current and current.place[2] == event.buf then
        M.drop()
      end
    end,
  })
end

return M
