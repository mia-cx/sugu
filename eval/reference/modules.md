
## Data

- `struct Size { width: Int, height: Int = 1 }`, with one field per line or commas between them. Build one with `Size(width: 2)`. Read and assign `size.width`.
- `Array<T>`: `let xs: Array<Int> = []`, `[1, 2]`, `xs[i]`, `xs[i] = 3`. Its only functions are `Array#push(&mut xs, item)`, `Array#pop(&mut xs)`, which returns the last item, and `Array#length(&xs)`.
- There are no methods and no closures. Pass a function by its name. It sees only its own parameters.
- `==` works on every type; strings have no other operators. `import std::text` gives `text#length(&s) -> Int`, `text#byteAt(&s, index) -> Int`, `text#join(first, second) -> String`, `text#lines(&s) -> Array<String>` and `text#fromInt(value) -> String`.

## Ownership

- A parameter `x: T` gets its own copy, `x: &T` reads the caller's value and `x: &mut T` changes it. The caller writes the same mark: `f(x)`, `f(&x)`, `f(&mut x)`. Write it again when passing a `&` parameter on: `g(&x)`.
- Inside the function use `x` like any variable, without `*`.
- `&` and `&mut` appear only on parameters and arguments, never in `let`, fields or results.
- A `move struct` cannot be copied. Hand over a whole variable with `move x`, also in `return move x`; it is gone until assigned again. A field or element cannot move out. A new result needs no `move`. A struct with a move-only field must be a `move struct` too.
- One call cannot take `&mut x` and also borrow or move `x` in another argument.

## Modules

- `src/app/shape.sg` is module `app::shape`. After `import app::shape`, write `shape#area(s)` for a function and `shape::Shape` for a type. `import app::shape as s` renames it.
- `export` makes a function or struct public. `export opaque struct` hides its fields: only its own module can build it or use them. The order is `export opaque move struct`.
- A parameter can have a default: `fn grow(size: Size, by: Int = 1)`. Arguments go by position, then by name: `grow(size, by: 2)`.
- `needs {FileRead, Log}` after the result type lists what an exported function does to the outside, also through functions it calls. `print` needs `Log`. Private functions leave it out. A callback type `fn(Int) -> Bool needs E` accepts any function; the function that calls it then says `needs E` or `needs {FileRead, E}`.
