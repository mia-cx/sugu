---
"@sugu/web": patch
---

When a JSON number doesn't fit an `Int`, the message says what holds it: a `Float` up to 2^53, or its text from `json#number`.
