---
"@sugu/web": patch
---

Use `path#normalize` to simplify paths like `docs/../README.md` to `README.md` without reading the filesystem.
