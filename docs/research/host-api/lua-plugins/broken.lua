return {
  version = "1.0.0", author = "Demo", needs = { "FileEdit" },
  command = {
    crash = function(line)
      setLine(0, "HALF DONE")
      return tostring(1 // (#line - #line))
    end,
    spin = function() while true do end end,
    greedy = function(line)
      while true do line = line .. line .. "x" end
    end,
  },
}
