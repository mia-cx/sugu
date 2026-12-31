---
"@sugu/web": patch
---

When a function receives `xs: &Array<Int>` or `xs: &mut Array<Int>`, it can read the array with `Array#len(xs)` and `for x in xs`. Calls and loops that can change it still need `&mut`.
