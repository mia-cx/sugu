return {
  version = "1.0.0", author = "Demo",
  status = {
    words = function(line)
      local _, count = line:gsub("%S+", "")
      return tostring(count)
    end,
  },
}
