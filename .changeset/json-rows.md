---
"@sugu/web": patch
---

`json#decode` reads a list into a struct, with the items in the order of its fields. For example, `["Ada", 30]` fits a struct with `name: String` followed by `age: Int`.
