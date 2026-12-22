local choose = require("zaseo.definition").choose

local function at(uri, line)
  return { location = { targetUri = uri, line = line } }
end

local function is_current(location)
  return location.targetUri == "here" and location.line == 1
end

local other_file = choose({ at("here", 1), at("here", 9), at("there", 3) }, "here", is_current)
assert(other_file.location.targetUri == "there", "another file wins")

local same_file = choose({ at("here", 1), at("here", 9) }, "here", is_current)
assert(same_file.location.line == 9, "the line under the cursor loses")

assert(choose({ at("here", 1) }, "here", is_current).location.line == 1, "the only one is taken")
assert(choose({}, "here", is_current) == nil, "nothing found")
