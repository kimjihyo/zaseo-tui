-- Lists the app picks from: symbols, references and problems, each with where
-- it is.
local M = {}

local MAX_PLACES = 2000

local function place(name, detail, path, range)
  return {
    name = name,
    detail = detail,
    path = require("zaseo.bridge").relative(path) or path,
    line = range.start.line + 1,
    column = range.start.character + 1,
  }
end

local function kind_name(kind)
  return (vim.lsp.protocol.SymbolKind[kind] or "symbol"):lower()
end

local function gather(responses, add)
  local places = {}
  for _, response in pairs(responses) do
    for _, item in ipairs(response.result or {}) do
      add(places, item)
    end
  end
  return vim.list_slice(places, 1, MAX_PLACES)
end

local function ask(method, params, add, done)
  if #vim.lsp.get_clients({ bufnr = 0, method = method }) == 0 then
    require("zaseo.bridge").complain("No language server here can do that")
    done({})
    return
  end
  vim.lsp.buf_request_all(0, method, params, function(responses)
    done(gather(responses, add))
  end)
end

local function list_symbols(_, done)
  local path = vim.api.nvim_buf_get_name(0)
  local function add(places, symbol, parent)
    local range = symbol.selectionRange or symbol.location.range
    local detail = kind_name(symbol.kind) .. (parent and " in " .. parent or "")
    places[#places + 1] = place(symbol.name, detail, path, range)
    for _, child in ipairs(symbol.children or {}) do
      add(places, child, symbol.name)
    end
  end
  local params = { textDocument = vim.lsp.util.make_text_document_params() }
  ask("textDocument/documentSymbol", params, add, done)
end

local function list_workspace_symbols(query, done)
  local function add(places, symbol)
    local range = symbol.location.range or { start = { line = 0, character = 0 } }
    local path = vim.uri_to_fname(symbol.location.uri)
    local found = place(symbol.name, "", path, range)
    found.detail = kind_name(symbol.kind) .. " in " .. found.path
    places[#places + 1] = found
  end
  ask("workspace/symbol", { query = query }, add, done)
end

local function list_problems(_, done)
  local problems = vim.tbl_filter(function(problem)
    return vim.api.nvim_buf_get_name(problem.bufnr) ~= ""
  end, vim.diagnostic.get())
  table.sort(problems, function(left, right)
    if left.severity ~= right.severity then
      return left.severity < right.severity
    end
    return left.lnum < right.lnum
  end)
  done(vim.tbl_map(function(problem)
    local range = { start = { line = problem.lnum, character = problem.col } }
    local found = place(vim.split(problem.message, "\n")[1], "", vim.api.nvim_buf_get_name(problem.bufnr), range)
    found.detail = ("%s:%d"):format(found.path, found.line)
    return found
  end, vim.list_slice(problems, 1, MAX_PLACES)))
end

-- Tells what went wrong instead of ending in an empty list, which nobody
-- opened yet.
local function list_references(_, done)
  local method = "textDocument/references"
  local client = vim.lsp.get_clients({ bufnr = 0, method = method })[1]
  if not client then
    require("zaseo.bridge").complain("No language server here can do that")
    return
  end
  local params = vim.lsp.util.make_position_params(0, client.offset_encoding)
  params.context = { includeDeclaration = false }
  client:request(method, params, function(_, locations)
    local items = vim.lsp.util.locations_to_items(locations or {}, client.offset_encoding)
    if #items == 0 then
      require("zaseo.bridge").complain("No references found")
      return
    end
    done(vim.tbl_map(function(item)
      local range = { start = { line = item.lnum - 1, character = item.col - 1 } }
      local found = place(vim.trim(item.text), "", item.filename, range)
      found.detail = ("%s:%d"):format(found.path, found.line)
      return found
    end, vim.list_slice(items, 1, MAX_PLACES)))
  end)
end

local LISTS = {
  symbols = list_symbols,
  workspace_symbols = list_workspace_symbols,
  problems = list_problems,
  references = list_references,
}

-- Calls `done` with places of a kind: { name, detail, path, line, column }.
function M.list(kind, query, done)
  LISTS[kind](query, done)
end

return M
