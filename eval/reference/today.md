# Sugu

A small, statically typed language. It looks like Rust without lifetimes, methods, traits or macros. Use only what is described here; nothing else exists.

## Basics

- Types: `Int` (32-bit signed; overflow stops the program), `Bool`, `String`, `Array<T>`, `Map<K, V>`, structs. Nothing converts by itself.
- `fn add(a: Int, b: Int) -> Int { return a + b }`. The result needs `return`, on every path. Without `->` there is no result.
- `let x = 1` declares and `x = x + 1` assigns. A variable from `let` can always be changed; there is no `let mut` and no `+=`. A name cannot be declared again while it is visible.
- `if a { } else if b { } else { }`, `while a { }`, `for i in 0..n { }` without `n` itself, `for x in &xs { }` to read each `x`, and `for x in &mut xs { }` to change it. `break` leaves the innermost loop and `continue` starts its next round. `if` gives no value.
- `+ - * / %` on `Int`; `/` drops the fraction. `< <= > >=` on `Int`; `== !=` on `Int`, `Bool` and `String`; `and or not`.
- A line end finishes a statement; there are no semicolons. Break a long line inside parentheses or after an operator. Comments start with `//`.
- `print(a, b)` writes numbers, booleans and strings with spaces between them.

## Data

- A struct has one field per line:

  ```
  struct Size {
      width: Int
      height: Int
  }
  ```

  Build it with `Size(width: 2, height: 1)`, giving every field. Read and assign `size.width`.
- `let xs: Array<Int> = []` or `[1, 2]`, `xs[i]`, `xs[i] = 3`. `Array#len(&xs)`, `Array#push(&mut xs, item)`, `Array#remove(&mut xs, index)` gives back the item, and `Array#copy(&xs)` if its elements can be copied.
- `let m: Map<String, Int> = Map()`; keys are `String` or `Int`. `m[key] = 1` adds or replaces. `m[key]` stops the program if the key is missing, so ask first: `Map#has(&m, key)`, `Map#get(&m, key)` gives an `Option`, `Map#getOr(&m, key, 0)`. `Map#remove(&mut m, key)` gives back an `Option`, `Map#len(&m)`. `for key in &m { }` visits keys in the order they were added.
- Strings are UTF-8 and copy freely. `a + b` joins. `String#len(s)` and positions count bytes. `String#byteAt(s, i)` gives 0 to 255, `String#slice(s, start, end)` leaves out `end`, and both must lie between characters; `String#join(&parts, separator)`, `String#fromInt(n)`.
- There are no methods and no closures. Arguments go by position, then by name: `math#clamp(x, low: 0, high: 9)`.

## Ownership

- A parameter `x: T` gets its own copy, or the value itself if it has one owner. `x: &T` only reads the caller's value and `x: &mut T` can change it. The caller writes the same mark: `f(x)`, `f(&x)`, `f(&mut x)`. Write it again when passing a borrowed parameter on: `g(&x)`.
- `&` and `&mut` lend a variable, field or element. Put a literal or the result of a call in a variable first. They appear only on parameters, arguments and after `in`.
- An array or map has one owner, and so does a struct that holds one, which must be declared `move struct`. Hand over a whole variable with `move x`, also in `return move x`; it is gone until assigned again. A new value needs no `move`.
- A field or element cannot move out. `replace(&mut slot, next)` puts `next` there and gives back the old value.
- One call cannot take `&mut x` and also lend or move `x`. While a loop runs over a list or map, nothing else can change it.

## Failures

- `Result<T, E>` is `Ok(value)` or `Err(error)`. `Option<T>` is `Some(value)` or `None`. They take their type from where they stand: a return, an argument, a field, or `let at: Option<Int> = None`.
- `try f()` gives the value, or returns the `Err` or `None` from this function at once. The function must return a `Result` with the same error type, or an `Option`.
- `match` looks at both sides. It is a statement and gives no value. An arm is one statement or a block:

  ```
  match text#find(line, part: "=") {
      Some(at) => print(at)
      None => return Err("no key")
  }
  ```

- A `Result` cannot be ignored. An index outside an array, an overflow or a division by zero stops the program and cannot be caught.

## Modules

- `shape.sg` is module `shape`. After `import shape`, write `shape#area(s)` for a function and `shape::Shape` for a type. `import shape as s` renames it. Functions and structs cannot have the name of an import; variables can.
- `export` makes a function or struct public. The order is `export move struct`.

The standard library, after `import std::math` or `import std::text`:

