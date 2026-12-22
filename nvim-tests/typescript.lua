local root = vim.fn.tempname()

local function install(path, version, programs)
  local package = root .. "/" .. path
  vim.fn.mkdir(package .. "/bin", "p")
  vim.fn.writefile({ '{ "name": "typescript", "version": "' .. version .. '" }' }, package .. "/package.json")
  for _, program in ipairs(programs) do
    vim.fn.writefile({ "#!/bin/sh" }, package .. "/bin/" .. program)
    vim.uv.fs_chmod(package .. "/bin/" .. program, 493)
  end
  return package .. "/bin/" .. programs[1]
end

vim.fn.mkdir(root .. "/app/node_modules/.bin", "p")
local older = root .. "/app/node_modules/.bin/vtsls"
vim.fn.writefile({ "#!/bin/sh" }, older)
vim.uv.fs_chmod(older, 493)
vim.env.ZASEO_TOOLS = root

local find_program = require("zaseo.lsp").find_program
local app = root .. "/app"

install("app/node_modules/typescript", "5.7.3", { "tsc" })
assert(find_program("typescript", app) == nil, "an older TypeScript has no server of its own")
assert(find_program("vtsls", app) == older, "so another one serves it")

local above = install("node_modules/@typescript/native-preview", "7.0.0-dev.1", { "tsgo" })
assert(find_program("typescript", app) == above, "the workspace's own counts for its packages")

local beside = install("app/node_modules/typescript-7", "7.0.1-rc", { "tsc" })
assert(find_program("typescript", app) == beside, "the nearest wins")
assert(find_program("vtsls", app) == nil, "one server is enough")
vim.fn.delete(root, "rf")
