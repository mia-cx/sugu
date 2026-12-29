local function trimmed(line) return (line:gsub(" +$", "")) end

return {
  version = "1.0.0", author = "Demo", needs = { "FileEdit" },
  command = {
    trim = function(line)
      for row = 0, lineCount() - 1 do
        local before = lineAt(row)
        local after = trimmed(before)
        if #after < #before then setLine(row, after) end
      end
      return trimmed(line)
    end,
  },
}
