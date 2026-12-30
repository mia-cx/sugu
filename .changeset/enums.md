---
"@sugu/web": minor
---

The editor now supports enums. Declare cases such as `Word(String)` and `End`, then use `match` to handle them. The checker names missing cases. Use `match &value` to read an enum, result or option and keep the original value.
