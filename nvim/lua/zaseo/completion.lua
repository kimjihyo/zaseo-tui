-- Suggestions while typing. Neovim asks language servers by itself only after
-- characters like a dot, so this asks them for words too. Files without a
-- server get the words of the open files.
local M = {}

local METHOD = "textDocument/completion"
-- Here a new line ends a sentence more often than it picks a suggestion.
local PROSE = { "markdown", "text", "gitcommit", "help" }

local has_typed = false
-- Requests that are still open, by client and id.
local waiting = {}
-- Where the word starts that they are about.
local asked_place

local function servers(buffer)
  return vim.lsp.get_clients({ bufnr = buffer, method = METHOD })
end

local function typed_word()
  local column = vim.api.nvim_win_get_cursor(0)[2]
  return vim.api.nvim_get_current_line():sub(1, column):match("[%w_$\128-\255]*$")
end

local function word_place()
  local row, column = unpack(vim.api.nvim_win_get_cursor(0))
  return row .. ":" .. column - #typed_word()
end

-- An answer that comes after the word would offer everything there is.
local function forget_word()
  for _, request in pairs(waiting) do
    local client = vim.lsp.get_client_by_id(request.client_id)
    if client then
      client:cancel_request(request.id)
    end
  end
  waiting = {}
end

-- An answer is narrowed down by what was typed since, so one request will do
-- for a word. Asking anew for each letter would outrun a slow server.
local function ask_servers()
  local is_typed = has_typed
  has_typed = false
  if not is_typed or #servers(0) == 0 then
    return
  end
  if typed_word() == "" then
    forget_word()
  elseif next(waiting) == nil or asked_place ~= word_place() then
    vim.lsp.completion.get()
  end
end

local function follow_request(event)
  local request = event.data.request
  if request.method == METHOD then
    if request.type == "pending" then
      asked_place = word_place()
    end
    local client_id, id = event.data.client_id, event.data.request_id
    waiting[client_id .. ":" .. id] = request.type == "pending" and { client_id = client_id, id = id } or nil
  end
end

local function suggest_words(event)
  local buffer = event.buf
  local filetype = vim.bo[buffer].filetype
  vim.bo[buffer].autocomplete = filetype ~= ""
    and vim.bo[buffer].buftype == ""
    and not vim.list_contains(PROSE, filetype)
    and #servers(buffer) == 0
end

local function describe(item)
  local original = vim.tbl_get(item, "user_data", "nvim", "lsp", "completion_item") or {}
  local label = original.label or item.word or ""
  local filter = original.filterText or label
  local typed = typed_word()
  local rank = vim.startswith(filter, typed) and 2 or vim.startswith(filter:lower(), typed:lower()) and 1 or 0
  return {
    rank = rank,
    -- All that start with the word match equally well.
    score = rank == 0 and item._fuzzy_score or 0,
    order = original.sortText ~= "" and original.sortText or label,
  }
end

-- What starts with the typed word comes first, in the order of the server.
-- Neovim's own order lacks the first when a server sends only a part of its
-- list, and the second when it sends all.
local function is_better(a, b)
  a.standing = a.standing or describe(a)
  b.standing = b.standing or describe(b)
  for _, key in ipairs({ "rank", "score" }) do
    if a.standing[key] ~= b.standing[key] then
      return a.standing[key] > b.standing[key]
    end
  end
  return a.standing.order < b.standing.order
end

local function attach(event)
  local client = vim.lsp.get_client_by_id(event.data.client_id)
  if client and client:supports_method(METHOD, event.buf) then
    vim.bo[event.buf].autocomplete = false
    vim.lsp.completion.enable(true, client.id, event.buf, { autotrigger = true, cmp = is_better })
  end
end

function M.suggest()
  if #servers(0) > 0 then
    vim.lsp.completion.get()
  else
    vim.api.nvim_feedkeys(vim.keycode("<C-n>"), "n", false)
  end
end

-- The arrows only select, while Ctrl-N and Ctrl-P would type the selected word.
local function select_with(key, arrow)
  vim.keymap.set("i", key, function()
    return vim.fn.pumvisible() ~= 0 and arrow or key
  end, { expr = true, silent = true })
end

local function accept_or(key, accept, fallback)
  vim.keymap.set("i", key, function()
    return vim.fn.pumvisible() ~= 0 and accept() or fallback and fallback() or key
  end, { expr = true, silent = true })
end

local function has_selected()
  return vim.fn.complete_info({ "selected" }).selected >= 0
end

function M.setup()
  -- Words are only guesses, so Neovim selects none of them by itself. Enter
  -- then starts a line, while Tab takes the first.
  accept_or("<CR>", function()
    return has_selected() and "<C-y>"
  end)
  accept_or("<Tab>", function()
    return has_selected() and "<C-y>" or "<Down><C-y>"
  end, function()
    return vim.snippet.active({ direction = 1 }) and "<Cmd>lua vim.snippet.jump(1)<CR>"
  end)
  select_with("<C-n>", "<Down>")
  select_with("<C-p>", "<Up>")

  local on = vim.api.nvim_create_autocmd
  on("InsertCharPre", {
    callback = function()
      has_typed = true
    end,
  })
  -- A server that quit never answers.
  on("InsertEnter", {
    callback = function()
      waiting = {}
    end,
  })
  on("TextChangedI", { callback = ask_servers })
  on("LspRequest", { callback = follow_request })
  on("LspAttach", { callback = attach })
  on("FileType", { callback = suggest_words })
  on("LspDetach", { callback = vim.schedule_wrap(function(event)
    if vim.api.nvim_buf_is_valid(event.buf) then
      suggest_words(event)
    end
  end) })
end

return M
