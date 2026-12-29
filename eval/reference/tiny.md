# Sugu

Like Rust, with these differences. Nothing else exists.

- Types: `Int`, `Bool`, `String`, `Array<T>`, structs. No methods, closures, `for`, `match`, `break`, `+=` or semicolons. `and or not`. `let` variables can be changed. Results need `return`.
- Build structs with `Size(width: 2)`. `Array#push(&mut xs, x)`, `Array#pop(&mut xs)`, `Array#length(&xs)`. `std::text`: `length(&s)`, `byteAt(&s, i)`, `join(a, b)`, `lines(&s)`, `fromInt(n)`.
- `&` and `&mut` only on parameters and arguments; no `*`. A `move struct` cannot be copied: pass `move x`. A struct holding one is a `move struct`.
- `import app::shape`, then `shape#area(s)` and `shape::Shape`. `export` makes public; `export opaque struct` hides fields.
- Exported functions list effects after the result: `needs {FileRead, Log}`. `print` needs `Log`. Callbacks: `fn(Int) needs E`.
