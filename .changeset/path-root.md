---
"@sugu/web": patch
---

`path#join(".", name)` now returns `name`, so the same loop works at the root and in subfolders.
