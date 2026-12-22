local shown = {}
package.loaded["zaseo.bridge"] = {
  show_activity = function(text)
    shown[#shown + 1] = text or "nothing"
  end,
}
local lookup = require("zaseo.lookup")
require("zaseo.activity").setup()
lookup.setup()

local METHOD = "textDocument/definition"

-- A server that does what it is told only when the test says so.
local function start_server()
  local server = { asked = 0 }
  local dispatchers
  local is_closing = false
  local function respond(callback, result)
    vim.schedule(function()
      callback(nil, result)
    end)
  end
  server.id = vim.lsp.start({
    name = "fake",
    cmd = function(given)
      dispatchers = given
      return {
        request = function(method, _, callback)
          if method == "initialize" then
            server.initialize = function()
              respond(callback, { capabilities = { definitionProvider = true } })
            end
          elseif method == METHOD then
            server.asked = server.asked + 1
            server.answer = function(result)
              respond(callback, result)
            end
          else
            respond(callback, nil)
          end
          return true, 1
        end,
        notify = function()
          return true
        end,
        is_closing = function()
          return is_closing
        end,
        terminate = function()
          is_closing = true
          dispatchers.on_exit(0, 0)
        end,
      }
    end,
  })
  function server.progress(value)
    dispatchers.notification("$/progress", { token = "load", value = value })
  end
  return server
end

local function eventually(what, condition)
  assert(vim.wait(2000, condition, 5), what .. "; shown: " .. vim.inspect(shown))
end

local function last_shown()
  return shown[#shown]
end

local outcomes = {}
local function ask()
  lookup.ask({
    label = "Finding",
    method = METHOD,
    on_answer = function(responses)
      local _, response = next(responses)
      outcomes[#outcomes + 1] = response.result and #response.result or "nothing found"
    end,
    on_unsupported = function()
      outcomes[#outcomes + 1] = "unsupported"
    end,
  })
end

vim.api.nvim_buf_set_lines(0, 0, -1, false, { "one", "two" })

ask()
assert(vim.deep_equal(outcomes, { "unsupported" }), "no server at all")

local server = start_server()
ask()
eventually("says that it waits", function()
  return last_shown() == "Finding"
end)
assert(#outcomes == 1, "waits for the server to start")
server.initialize()
eventually("asks once it started", function()
  return server.asked == 1
end)

server.progress({ kind = "begin", title = "Loading", percentage = 45 })
eventually("says what the server does", function()
  return last_shown() == "Finding · Loading 45%"
end)
server.answer({})
vim.wait(150)
assert(#outcomes == 1 and server.asked == 1, "an empty answer while loading isn't final")
server.progress({ kind = "end" })
vim.wait(100)
assert(server.asked == 1, "another stage may follow")
eventually("asks again once it loaded", function()
  return server.asked == 2
end)
server.answer({ {}, {} })
eventually("takes the answer", function()
  return outcomes[2] == 2
end)
assert(last_shown() == "nothing", "nothing is left to wait for")

ask()
vim.api.nvim_win_set_cursor(0, { 2, 0 })
vim.api.nvim_exec_autocmds("CursorMoved", {})
server.answer({ {} })
vim.wait(100)
assert(#outcomes == 2, "moving on drops the question")

ask()
vim.api.nvim_exec_autocmds("CursorMoved", {})
server.answer({ {} })
eventually("the event for an earlier move doesn't", function()
  return outcomes[3] == 1
end)

ask()
eventually("waits again", function()
  return last_shown() == "Finding"
end)
vim.lsp.get_client_by_id(server.id):stop(true)
eventually("a server that ended isn't waited for", function()
  return last_shown() == "nothing"
end)
