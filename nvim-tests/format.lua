local find = require("zaseo.format").find

local root = vim.fn.tempname()
local function write(path, content)
  vim.fn.mkdir(vim.fs.dirname(root .. "/" .. path), "p")
  vim.fn.writefile({ content }, root .. "/" .. path)
end

write("package.json", '{ "devDependencies": { "prettier": "3" } }')
write("node_modules/.bin/prettier", "")
vim.fn.setfperm(root .. "/node_modules/.bin/prettier", "rwxr-xr-x")
write("packages/app/biome.json", "{}")

local by_package = find(root .. "/src/a.ts")
assert(by_package.name == "prettier", "a package.json entry counts")
assert(by_package.binary == root .. "/node_modules/.bin/prettier", "the project's own binary runs")

local nearest = find(root .. "/packages/app/src/a.ts")
assert(nearest.name == "biome", "the nearest configuration wins")
assert(nearest.binary == nil, "a missing binary is reported, not guessed")
