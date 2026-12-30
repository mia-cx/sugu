---
"@sugu/web": minor
---

The editor now accepts `&xs[i]` and `&mut xs[i]`. Use `replace(&mut xs[i], next)` to keep the previous element without shifting the others. `Array#copy(&xs)` gives you an independent array when its elements can be copied.
