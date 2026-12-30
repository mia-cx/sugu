---
"@sugu/web": minor
---

The editor now supports `Map<K, V>`. Look up a value with `m[key]`, count with `m[key] = Map#getOr(&m, key, 0) + 1` and visit the keys in order with `for key in &m`.
