-- What the editor is waiting for: a question to a language server, or a server
-- that still loads the project. The app shows it beside the title.
local M = {}

-- Most answers come sooner, and a flash of text would only distract.
local DELAY_MS = 120
-- Servers load in stages, with short breaks between them.
local QUIET_MS = 500

local loading = {}
local order = 0
local loaded_at = -math.huge
local question
local told

local function loading_text()
  local latest
  for client_id, tasks in pairs(loading) do
    local client = vim.lsp.get_client_by_id(client_id)
    if not client or client:is_stopped() then
      loading[client_id] = nil
    else
      for _, task in pairs(tasks) do
        if not latest or task.order > latest.order then
          latest = task
        end
      end
    end
  end
  return latest and latest.text
end

local function describe(task)
  local title = task.title or "Loading"
  return task.percentage and ("%s %d%%"):format(title, task.percentage) or title
end

local function tell()
  local parts = {}
  if question and question.is_slow then
    parts[1] = question.label
  end
  parts[#parts + 1] = loading_text()
  local text = #parts > 0 and table.concat(parts, " · ") or nil
  if text ~= told then
    told = text
    require("zaseo.bridge").show_activity(text)
  end
end

function M.is_loading()
  return loading_text() ~= nil or vim.uv.now() - loaded_at < QUIET_MS
end

-- Shows a label until the returned function is called.
function M.begin(label)
  local mine = { label = label }
  question = mine
  vim.defer_fn(function()
    mine.is_slow = true
    tell()
  end, DELAY_MS)
  return function()
    if question == mine then
      question = nil
      tell()
    end
  end
end

local function follow(event)
  local client_id = event.data.client_id
  local token, value = event.data.params.token, event.data.params.value
  if type(value) ~= "table" or not value.kind then
    return
  end
  local tasks = loading[client_id] or {}
  loading[client_id] = tasks
  if value.kind == "end" then
    tasks[token] = nil
    loaded_at = vim.uv.now()
  else
    order = order + 1
    -- Only the first message has the title.
    local task = vim.tbl_extend("force", tasks[token] or { order = order }, value)
    task.text = describe(task)
    tasks[token] = task
  end
  tell()
end

function M.setup()
  vim.api.nvim_create_autocmd("LspProgress", { callback = follow })
  -- The server is still there while the event runs.
  vim.api.nvim_create_autocmd("LspDetach", { callback = vim.schedule_wrap(tell) })
end

return M
