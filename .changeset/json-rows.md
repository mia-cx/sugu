---
"@sugu/web": patch
---

`json#decode` reads a list into a struct, with the items in the order of its fields. `["Ada", 30]` fits `struct Row { name: String, age: Int }`.
