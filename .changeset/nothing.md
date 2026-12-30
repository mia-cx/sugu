---
"@sugu/web": minor
---

The editor now supports functions that can fail but have nothing to give back. They return `Result<Nothing, E>`, end with `return Ok()`, and `try save()` stands alone as a statement.
