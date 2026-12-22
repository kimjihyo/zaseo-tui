-- What the app's shortcuts and command palette do in the editor, by name.
-- They run in whatever mode the editor is in and leave it there if they can.
local M = {}

local function mode()
  return vim.api.nvim_get_mode().mode
end

local function is_visual()
  return mode():find("^[vV\22]") ~= nil
end

local function complain(message)
  require("zaseo.bridge").complain(message)
end

-- Types keys as the user would, so that they repeat at every cursor. They go
-- before what the user typed meanwhile, so a command can do this only once.
local function type_keys(keys, text, more_keys)
  local all = vim.keycode(keys) .. (text or "") .. vim.keycode(more_keys or "")
  vim.api.nvim_feedkeys(all, "nti", false)
end

local function type_in_normal(keys, text, more_keys)
  type_keys((mode() == "n" and "" or "<Esc>") .. keys, text, more_keys)
end

-- The first and last selected lines, or the cursor's.
local function selected_lines()
  local first, last = vim.fn.line("v"), vim.fn.line(".")
  if not is_visual() then
    first = last
  end
  return math.min(first, last), math.max(first, last)
end

local function selected_text()
  if not is_visual() then
    return
  end
  local lines = vim.fn.getregion(vim.fn.getpos("v"), vim.fn.getpos("."), { type = vim.fn.mode() })
  return table.concat(lines, "\n")
end

local function literal_pattern(text)
  return "\\V" .. (vim.fn.escape(text, "\\/"):gsub("\n", "\\n"))
end

-- Tabs --------------------------------------------------------------------

function M.save()
  if vim.bo.buftype ~= "" then
    return
  end
  if vim.api.nvim_buf_get_name(0) == "" then
    require("zaseo.bridge").ask_for_name()
    return
  end
  vim.cmd("silent write")
end

function M.save_all()
  vim.cmd("silent! wall")
end

function M.new_file()
  vim.cmd.enew()
end

function M.close_tab()
  require("zaseo.previews").close_current()
end

local function close_where(is_wanted)
  local previews = require("zaseo.previews")
  for _, buffer in ipairs(require("zaseo.tabline").listed_buffers()) do
    if is_wanted(buffer) and not previews.close(buffer) then
      return
    end
  end
end

function M.close_other_tabs()
  local current = vim.api.nvim_get_current_buf()
  close_where(function(buffer)
    return buffer ~= current
  end)
end

function M.close_all_tabs()
  close_where(function()
    return true
  end)
end

function M.close_saved_tabs()
  close_where(function(buffer)
    return not vim.bo[buffer].modified
  end)
end

function M.reopen_tab()
  if not require("zaseo.previews").reopen() then
    complain("No closed file to reopen")
  end
end

function M.keep_tab()
  require("zaseo.previews").keep(vim.api.nvim_get_current_buf())
end

function M.next_tab()
  vim.cmd.bnext()
end

function M.previous_tab()
  vim.cmd.bprevious()
end

function M.last_used_tab()
  local other = vim.fn.bufnr("#")
  if other > 0 and vim.bo[other].buflisted then
    vim.api.nvim_set_current_buf(other)
  else
    vim.cmd.bprevious()
  end
end

function M.split_right()
  vim.cmd.vsplit()
end

function M.split_down()
  vim.cmd.split()
end

local function copy(text)
  vim.fn.setreg("+", text)
  vim.notify("Copied " .. text)
end

local function file_name(modifiers)
  local name = vim.api.nvim_buf_get_name(0)
  if name == "" or vim.bo.buftype ~= "" then
    complain("Open a file first")
    return
  end
  return vim.fn.fnamemodify(name, modifiers)
end

function M.copy_path()
  local name = file_name(":p")
  if name then
    copy(name)
  end
end

function M.copy_relative_path()
  local name = file_name(":.")
  if name then
    copy(name)
  end
end

function M.reveal_in_finder()
  local name = file_name(":p")
  if name then
    vim.system({ "open", "-R", name })
  end
end

-- Moving ------------------------------------------------------------------

function M.go_back()
  type_in_normal("<C-o>")
end

function M.go_forward()
  type_in_normal("<C-i>")
end

function M.go_to_bracket()
  vim.cmd("normal! %")
end

local function lsp(name, ...)
  local arguments = { ... }
  return function()
    vim.lsp.buf[name](unpack(arguments))
  end
end

local function definition(method)
  return function()
    require("zaseo.definition").go("textDocument/" .. method)
  end
end

M.go_to_definition = definition("definition")
M.go_to_type_definition = definition("typeDefinition")
M.go_to_implementation = definition("implementation")
M.find_references = function()
  require("zaseo.bridge").list_places("references", "")
end
M.show_hover = lsp("hover")
M.show_signature = lsp("signature_help")
M.rename_symbol = lsp("rename")
M.quick_fix = lsp("code_action")
M.organize_imports = lsp("code_action", { context = { only = { "source.organizeImports" }, diagnostics = {} }, apply = true })

function M.open_definition_to_the_side()
  vim.cmd.vsplit()
  M.go_to_definition()
end

function M.suggest()
  if mode():find("^i") then
    require("zaseo.completion").suggest()
  end
end

function M.next_problem()
  vim.diagnostic.jump({ count = 1, float = true })
end

function M.previous_problem()
  vim.diagnostic.jump({ count = -1, float = true })
end

function M.next_change()
  require("zaseo.signs").jump(1)
end

function M.previous_change()
  require("zaseo.signs").jump(-1)
end

-- Finding -----------------------------------------------------------------

local function search_for(pattern)
  vim.fn.setreg("/", pattern)
  vim.v.searchforward = 1
  vim.v.hlsearch = 1
end

function M.find()
  local text = selected_text()
  type_in_normal("/", text and literal_pattern(text))
end

function M.find_next()
  type_in_normal(vim.v.searchforward == 1 and "n" or "N")
end

function M.find_previous()
  type_in_normal(vim.v.searchforward == 1 and "N" or "n")
end

function M.replace()
  local text = selected_text() or vim.fn.expand("<cword>")
  type_in_normal(":", "%s/" .. literal_pattern(text) .. "//gc", "<Left><Left><Left>")
end

-- Selecting ---------------------------------------------------------------

function M.select_all()
  type_in_normal("ggVG")
end

function M.select_line()
  if mode() == "V" then
    type_keys("j")
  else
    type_in_normal("V")
  end
end

local function has_cursors()
  local namespace = vim.api.nvim_create_namespace("nvim.multicursor")
  return #vim.api.nvim_buf_get_extmarks(0, namespace, 0, -1, { limit = 1 }) > 0
end

local function select_word()
  type_in_normal("viw")
end

-- The first press selects the word, and each one after that also the next
-- place it appears.
function M.add_next_occurrence()
  local text = selected_text()
  if not text then
    type_in_normal("viw")
    return
  end
  if not has_cursors() then
    search_for("\\C" .. literal_pattern(text))
  end
  type_keys("<Esc>1Qngn")
end

function M.select_all_occurrences()
  local text = selected_text() or vim.fn.expand("<cword>")
  if text == "" then
    return
  end
  search_for("\\C" .. literal_pattern(text))
  type_in_normal("zqngv")
end

function M.add_cursor_below()
  type_in_normal("1Qj")
end

function M.add_cursor_above()
  type_in_normal("1Qk")
end

function M.expand_selection()
  vim.cmd(is_visual() and "normal an" or "normal van")
end

function M.shrink_selection()
  if is_visual() then
    vim.cmd("normal in")
  end
end

-- Editing -----------------------------------------------------------------

-- Undoing goes to where normal mode was, which jumps away while typing.
local function change_history(command)
  local before = vim.api.nvim_win_get_cursor(0)
  vim.cmd("silent " .. command)
  local after = vim.api.nvim_win_get_cursor(0)
  if mode():find("^i") and after[1] == before[1] then
    vim.api.nvim_win_set_cursor(0, before)
  end
end

function M.undo()
  change_history("undo")
end

function M.redo()
  change_history("redo")
end

function M.copy()
  vim.cmd(is_visual() and 'normal! "+y' or 'normal! "+yy')
end

function M.cut()
  vim.cmd(is_visual() and 'normal! "+d' or 'normal! "+dd')
end

local function get_lines(first, last)
  return vim.api.nvim_buf_get_lines(0, first - 1, last, false)
end

-- Shifts the cursor, and the selection with it.
local function shift_selection(count)
  if is_visual() then
    local other, here = vim.fn.getpos("v"), vim.fn.getpos(".")
    local kind = vim.fn.mode()
    vim.cmd("normal! \27")
    vim.api.nvim_win_set_cursor(0, { other[2] + count, other[3] - 1 })
    vim.cmd("normal! " .. kind)
    vim.api.nvim_win_set_cursor(0, { here[2] + count, here[3] - 1 })
  else
    local cursor = vim.api.nvim_win_get_cursor(0)
    vim.api.nvim_win_set_cursor(0, { cursor[1] + count, cursor[2] })
  end
end

function M.move_line_down()
  local first, last = selected_lines()
  if last == vim.api.nvim_buf_line_count(0) then
    return
  end
  local moved = get_lines(first, last)
  local below = get_lines(last + 1, last + 1)
  vim.api.nvim_buf_set_lines(0, first - 1, last + 1, false, vim.list_extend(below, moved))
  shift_selection(1)
end

function M.move_line_up()
  local first, last = selected_lines()
  if first == 1 then
    return
  end
  local moved = get_lines(first, last)
  local above = get_lines(first - 1, first - 1)
  vim.api.nvim_buf_set_lines(0, first - 2, last, false, vim.list_extend(moved, above))
  shift_selection(-1)
end

function M.copy_line_down()
  local first, last = selected_lines()
  vim.api.nvim_buf_set_lines(0, last, last, false, get_lines(first, last))
  shift_selection(last - first + 1)
end

function M.copy_line_up()
  local first, last = selected_lines()
  vim.api.nvim_buf_set_lines(0, last, last, false, get_lines(first, last))
end

function M.delete_line()
  local first, last = selected_lines()
  local column = vim.fn.col(".") - 1
  if is_visual() then
    vim.cmd("normal! \27")
  end
  vim.api.nvim_buf_set_lines(0, first - 1, last, false, {})
  local line = math.min(first, vim.api.nvim_buf_line_count(0))
  vim.api.nvim_win_set_cursor(0, { line, math.min(column, #get_lines(line, line)[1]) })
end

function M.insert_line_below()
  type_in_normal("o")
end

function M.insert_line_above()
  type_in_normal("O")
end

local function indent(command)
  return function()
    local first, last = selected_lines()
    local cursor = vim.api.nvim_win_get_cursor(0)
    local before = #get_lines(cursor[1], cursor[1])[1]
    vim.cmd(("silent %d,%d%s"):format(first, last, command))
    local added = #get_lines(cursor[1], cursor[1])[1] - before
    vim.api.nvim_win_set_cursor(0, { cursor[1], math.max(cursor[2] + added, 0) })
  end
end

M.indent = indent(">")
M.outdent = indent("<")

function M.toggle_comment()
  vim.cmd(is_visual() and "normal gc" or "normal gcc")
end

function M.format_document()
  require("zaseo.format").format(vim.api.nvim_get_current_buf())
end

function M.format_selection()
  if #vim.lsp.get_clients({ bufnr = 0, method = "textDocument/rangeFormatting" }) == 0 then
    complain("No language server here can format a selection")
    return
  end
  vim.lsp.buf.format()
end

function M.trim_trailing_whitespace()
  local view = vim.fn.winsaveview()
  vim.cmd([[silent! keepjumps keeppatterns %s/\s\+$//e]])
  vim.fn.winrestview(view)
end

-- Showing -----------------------------------------------------------------

local function fold(keys)
  return function()
    -- Folding where there is no fold is an error to Neovim.
    pcall(vim.cmd, "normal! " .. keys)
  end
end

M.fold = fold("zc")
M.unfold = fold("zo")
M.toggle_fold = fold("za")
M.fold_all = fold("zM")
M.unfold_all = fold("zR")

function M.toggle_word_wrap()
  vim.wo.wrap = not vim.wo.wrap
end

return {
  names = M,
  run = function(name)
    local is_done, problem = pcall(M[name])
    if not is_done then
      complain((tostring(problem):gsub("^.-(E%d+: )", ""):gsub("^[^:]+:%d+: ", "")))
    end
  end,
}
