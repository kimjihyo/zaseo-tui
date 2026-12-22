local M = {}

-- TypeScript 7 loads a project some ten times faster than the versions before,
-- but dropped options that older projects need. So it serves the projects that
-- have it, by any of the names it can be installed beside an older one.
local NATIVE_TYPESCRIPT = {
  { package = "typescript", program = "tsc" },
  { package = "typescript-7", program = "tsc" },
  { package = "@typescript/native-preview", program = "tsgo" },
}
local FIRST_NATIVE_VERSION = 7

local function first_executable(candidates)
  for _, candidate in ipairs(candidates) do
    local path = vim.fn.exepath(candidate)
    if path ~= "" then
      return path
    end
  end
end

-- Prefers the project's own copy, then what script/setup installed.
local function resolve(root, name)
  local candidates = {}
  for directory in vim.fs.parents(root .. "/_") do
    candidates[#candidates + 1] = directory .. "/node_modules/.bin/" .. name
  end
  candidates[#candidates + 1] = vim.env.ZASEO_TOOLS .. "/servers/node_modules/.bin/" .. name
  candidates[#candidates + 1] = name
  return first_executable(candidates)
end

local function major_version(package)
  local file = io.open(package .. "/package.json")
  if not file then
    return 0
  end
  local content = file:read("*a")
  file:close()
  return tonumber(content:match('"version"%s*:%s*"(%d+)')) or 0
end

local function native_typescript(root)
  for directory in vim.fs.parents(root .. "/_") do
    for _, candidate in ipairs(NATIVE_TYPESCRIPT) do
      local package = directory .. "/node_modules/" .. candidate.package
      if major_version(package) >= FIRST_NATIVE_VERSION then
        local program = vim.fn.exepath(package .. "/bin/" .. candidate.program)
        if program ~= "" then
          return program
        end
      end
    end
  end
end

local function older_typescript(root)
  return not native_typescript(root) and resolve(root, "vtsls") or nil
end

local WEB = { "javascript", "javascriptreact", "typescript", "typescriptreact" }

local TYPESCRIPT_SETTINGS = {
  -- The syntax server would answer while the project loads, with the import
  -- instead of what it names.
  tsserver = { maxTsServerMemory = 8192, useSyntaxServer = "never" },
  updateImportsOnFileMove = { enabled = "always" },
}

local TYPESCRIPT_MARKERS = { { "tsconfig.json", "jsconfig.json" }, "package.json", ".git" }

local SERVERS = {
  typescript = {
    find = native_typescript,
    arguments = { "--lsp", "--stdio" },
    filetypes = WEB,
    markers = TYPESCRIPT_MARKERS,
  },
  vtsls = {
    find = older_typescript,
    arguments = { "--stdio" },
    filetypes = WEB,
    markers = TYPESCRIPT_MARKERS,
    settings = {
      typescript = TYPESCRIPT_SETTINGS,
      javascript = TYPESCRIPT_SETTINGS,
      vtsls = { autoUseWorkspaceTsdk = true },
    },
  },
  oxlint = {
    arguments = { "--lsp" },
    filetypes = WEB,
    markers = { { ".oxlintrc.json", "oxlint.config.ts" } },
    is_optional = true,
  },
  biome = {
    arguments = { "lsp-proxy" },
    filetypes = vim.list_extend({ "json", "jsonc", "css" }, WEB),
    markers = { { "biome.json", "biome.jsonc" } },
    is_optional = true,
  },
  ["rust-analyzer"] = {
    arguments = {},
    filetypes = { "rust" },
    markers = { "Cargo.lock", "Cargo.toml" },
  },
  gopls = {
    arguments = {},
    filetypes = { "go", "gomod" },
    markers = { "go.work", "go.mod" },
  },
}

function M.find_program(name, root)
  local find = SERVERS[name].find
  if find then
    return find(root)
  end
  return resolve(root, name)
end

local function configure(name, server)
  vim.lsp.config(name, {
    filetypes = server.filetypes,
    settings = server.settings,
    -- Not calling back leaves the server off: without its config file, or
    -- when it isn't installed.
    root_dir = function(buffer, start)
      local path = vim.api.nvim_buf_get_name(buffer)
      local root = path ~= "" and vim.bo[buffer].buftype == "" and vim.fs.root(buffer, server.markers)
      if root and M.find_program(name, root) then
        start(root)
      end
    end,
    cmd = function(dispatchers, config)
      local program = assert(M.find_program(name, config.root_dir))
      local command = vim.list_extend({ program }, server.arguments)
      return vim.lsp.rpc.start(command, dispatchers, { cwd = config.root_dir })
    end,
  })
  vim.lsp.enable(name)
end

function M.setup()
  for name, server in pairs(SERVERS) do
    configure(name, server)
  end
  vim.api.nvim_create_autocmd("LspAttach", {
    callback = function(event)
      local client = vim.lsp.get_client_by_id(event.data.client_id)
      if client and client:supports_method("textDocument/completion") then
        vim.lsp.completion.enable(true, client.id, event.buf, { autotrigger = true })
      end
    end,
  })
end

return M
