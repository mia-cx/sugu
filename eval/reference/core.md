# Sugu

A small, statically typed language. It looks like Rust without lifetimes, methods, traits or macros. Use only what is described here; nothing else exists.

- Types: `Int` (32-bit signed; overflow stops the program), `Bool`, `String`. No conversions between them.
- `fn add(a: Int, b: Int) -> Int { return a + b }`. The result needs `return`. Without `->` there is no result.
- `let x = 1` declares and `x = x + 1` assigns. Every variable can be changed. There is no `mut` and no `+=`. A name cannot be declared again while it is visible.
- `if a { } else if b { } else { }` and `while a { }` are statements. There is no `for`, `break`, `continue` or `match`.
- Operators: `+ - * / %`, `== != < <= > >=`, `and or not`. `/` drops the fraction. Only `Int` is ordered. A function with a result must return on every path, also after a `while`.
- A line end finishes a statement; there are no semicolons. Break a long line inside parentheses or after an operator. Comments start with `//`.
- `print(x)` writes one `Int`, `Bool` or `String` and a line end.
