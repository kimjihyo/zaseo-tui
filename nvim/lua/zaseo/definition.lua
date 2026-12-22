local M = {}

local function is_here(location)
  local range = location.targetSelectionRange or location.range
  local uri = location.targetUri or location.uri
  local row = vim.fn.line(".") - 1
  return uri == vim.uri_from_bufnr(0) and row >= range.start.line and row <= range["end"].line
end

local function collect(responses)
  local found = {}
  for _, response in pairs(responses or {}) do
    local result = response.result
    if result then
      local locations = vim.islist(result) and result or { result }
      for _, location in ipairs(locations) do
        found[#found + 1] = { location = location, client = response.context and response.context.client_id }
      end
    end
  end
  return found
end

-- One definition out of many: a function and its type, or an import and what
-- it names, so another file wins and the line under the cursor loses.
function M.choose(found, here_uri, is_current)
  local elsewhere = vim.tbl_filter(function(entry)
    return not is_current(entry.location)
  end, found)
  for _, entry in ipairs(elsewhere) do
    if (entry.location.targetUri or entry.location.uri) ~= here_uri then
      return entry
    end
  end
  return elsewhere[1] or found[1]
end

local LABELS = {
  ["textDocument/definition"] = "Finding the definition",
  ["textDocument/typeDefinition"] = "Finding the type definition",
  ["textDocument/implementation"] = "Finding the implementation",
}

local function jump(responses)
  local entry = M.choose(collect(responses), vim.uri_from_bufnr(0), is_here)
  if not entry then
    vim.notify("No definition found")
    return
  end
  local client = vim.lsp.get_client_by_id(entry.client)
  local encoding = client and client.offset_encoding or "utf-16"
  vim.lsp.util.show_document(entry.location, encoding, { focus = true, reuse_win = false })
  vim.bo.buflisted = true
  vim.cmd("normal! zz")
end

function M.go(method)
  require("zaseo.lookup").ask({
    label = LABELS[method],
    method = method,
    on_answer = jump,
    on_unsupported = function()
      local is_found = method == "textDocument/definition" and pcall(vim.cmd, "normal! gd")
      if not is_found then
        vim.notify("No language server here can do that", vim.log.levels.WARN)
      end
    end,
  })
end

return M
