local M = {}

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

local WEB = { "javascript", "javascriptreact", "typescript", "typescriptreact" }

local TYPESCRIPT_SETTINGS = {
  tsserver = { maxTsServerMemory = 8192 },
  updateImportsOnFileMove = { enabled = "always" },
}

local SERVERS = {
  vtsls = {
    arguments = { "--stdio" },
    filetypes = WEB,
    markers = { { "tsconfig.json", "jsconfig.json" }, "package.json", ".git" },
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

local function configure(name, server)
  vim.lsp.config(name, {
    filetypes = server.filetypes,
    settings = server.settings,
    -- Not calling back leaves the server off: without its config file, or
    -- when it isn't installed.
    root_dir = function(buffer, start)
      local path = vim.api.nvim_buf_get_name(buffer)
      local root = path ~= "" and vim.bo[buffer].buftype == "" and vim.fs.root(buffer, server.markers)
      if root and resolve(root, name) then
        start(root)
      end
    end,
    cmd = function(dispatchers, config)
      local program = assert(resolve(config.root_dir, name))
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
