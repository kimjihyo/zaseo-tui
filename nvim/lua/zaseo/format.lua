-- Formats on save with whichever formatter the project configures, and with
-- the language server for languages that have one standard formatter.
local M = {}

local TIMEOUT_MS = 5000

local FORMATTERS = {
  {
    name = "oxfmt",
    files = { ".oxfmtrc.json", ".oxfmtrc.jsonc", "oxfmt.config.ts" },
    package = "oxfmt",
    arguments = function(path)
      return { "--stdin-filepath", path }
    end,
  },
  {
    name = "biome",
    files = { "biome.json", "biome.jsonc" },
    package = "@biomejs/biome",
    arguments = function(path)
      return { "format", "--stdin-file-path=" .. path }
    end,
  },
  {
    name = "prettier",
    files = {
      ".prettierrc",
      ".prettierrc.json",
      ".prettierrc.json5",
      ".prettierrc.yaml",
      ".prettierrc.yml",
      ".prettierrc.toml",
      ".prettierrc.js",
      ".prettierrc.cjs",
      ".prettierrc.mjs",
      ".prettierrc.ts",
      "prettier.config.js",
      "prettier.config.cjs",
      "prettier.config.mjs",
      "prettier.config.ts",
    },
    package = "prettier",
    arguments = function(path)
      return { "--stdin-filepath", path }
    end,
  },
}

local WEB_FILETYPES = {
  javascript = true,
  javascriptreact = true,
  typescript = true,
  typescriptreact = true,
  json = true,
  jsonc = true,
  css = true,
  scss = true,
  graphql = true,
  html = true,
  markdown = true,
  yaml = true,
}

local SERVER_FILETYPES = { rust = true, go = true }

local function declares(directory, package)
  local file = io.open(directory .. "/package.json")
  if not file then
    return false
  end
  local content = file:read("*a")
  file:close()
  return content:find('"' .. package .. '"%s*:') ~= nil
end

local function has_any(directory, names)
  return vim.iter(names):any(function(name)
    return vim.uv.fs_stat(directory .. "/" .. name) ~= nil
  end)
end

local function find_binary(directory, name)
  for parent in vim.fs.parents(directory .. "/_") do
    local candidate = parent .. "/node_modules/.bin/" .. name
    if vim.fn.executable(candidate) == 1 then
      return candidate
    end
  end
end

-- The nearest configured formatter: { name, binary, directory, arguments }.
function M.find(path)
  for directory in vim.fs.parents(path) do
    if directory == vim.env.HOME then
      return
    end
    for _, by_file in ipairs({ true, false }) do
      for _, formatter in ipairs(FORMATTERS) do
        local is_used = by_file and has_any(directory, formatter.files)
          or not by_file and declares(directory, formatter.package)
        if is_used then
          return {
            name = formatter.name,
            binary = find_binary(vim.fs.dirname(path), formatter.name),
            directory = directory,
            arguments = formatter.arguments(path),
          }
        end
      end
    end
  end
end

-- Replaces only the lines that differ, so the cursor and marks stay put.
local function replace(buffer, text)
  local old = vim.api.nvim_buf_get_lines(buffer, 0, -1, false)
  local new = vim.split((text:gsub("\n$", "")), "\n")
  local hunks = vim.text.diff(table.concat(old, "\n") .. "\n", table.concat(new, "\n") .. "\n", { result_type = "indices" })
  for index = #hunks, 1, -1 do
    local old_start, old_count, new_start, new_count = unpack(hunks[index])
    local first = old_count == 0 and old_start or old_start - 1
    vim.api.nvim_buf_set_lines(
      buffer,
      first,
      first + old_count,
      false,
      vim.list_slice(new, new_start, new_start + new_count - 1)
    )
  end
end

local function run(buffer, formatter)
  if not formatter.binary then
    vim.notify(formatter.name .. " is configured but not installed", vim.log.levels.WARN)
    return
  end
  local command = vim.list_extend({ formatter.binary }, formatter.arguments)
  local input = table.concat(vim.api.nvim_buf_get_lines(buffer, 0, -1, false), "\n") .. "\n"
  local result = vim.system(command, { cwd = formatter.directory, stdin = input, text = true }):wait(TIMEOUT_MS)
  if result.code ~= 0 then
    vim.notify(formatter.name .. " couldn't format this file", vim.log.levels.WARN)
  elseif result.stdout ~= "" then
    replace(buffer, result.stdout)
  end
end

function M.format(buffer)
  local filetype = vim.bo[buffer].filetype
  if WEB_FILETYPES[filetype] then
    local formatter = M.find(vim.api.nvim_buf_get_name(buffer))
    if formatter then
      run(buffer, formatter)
    end
  elseif SERVER_FILETYPES[filetype] then
    if #vim.lsp.get_clients({ bufnr = buffer, method = "textDocument/formatting" }) > 0 then
      vim.lsp.buf.format({ bufnr = buffer, timeout_ms = TIMEOUT_MS })
    end
  end
end

function M.setup()
  vim.api.nvim_create_autocmd("BufWritePre", {
    callback = function(event)
      M.format(event.buf)
    end,
  })
end

return M
